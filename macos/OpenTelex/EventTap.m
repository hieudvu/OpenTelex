//
//  OpenKey.m
//  OpenTelex
//
//  The event tap: every key-down goes to the Rust engine
//  (engine/include/opentelex_engine.h); its answer is applied here by sending
//  backspaces and Unicode text. Based on OpenKey by Tuyen Mai (GPL-3.0).
//

#import <Cocoa/Cocoa.h>
#import <Carbon/Carbon.h>
#import "AppDelegate.h"
#import "ViewController.h"
#import "Settings.h"
#import "opentelex_engine.h"

#define FRONT_APP [[NSWorkspace sharedWorkspace] frontmostApplication].bundleIdentifier
#define OTHER_CONTROL_KEY ((_flag & kCGEventFlagMaskCommand) || (_flag & kCGEventFlagMaskControl) || \
                           (_flag & kCGEventFlagMaskAlternate) || (_flag & kCGEventFlagMaskSecondaryFn) || \
                           (_flag & kCGEventFlagMaskNumericPad) || (_flag & kCGEventFlagMaskHelp))
#define LOAD_DATA(VAR, KEY) VAR = (int)[[NSUserDefaults standardUserDefaults] integerForKey:@#KEY]
// settings added after the first release: on until the user turns them off
#define LOAD_DATA_DEFAULT(VAR, KEY, DEF) VAR = [[NSUserDefaults standardUserDefaults] objectForKey:@#KEY] ? \
    (int)[[NSUserDefaults standardUserDefaults] integerForKey:@#KEY] : (DEF)
#define MAX_CHARS_PER_EVENT 16

extern AppDelegate* appDelegate;

// Key positions on a US keyboard, to map other layouts back (vPerformLayoutCompat).
static NSDictionary *keyStringToKeyCodeMap;

// apps that need a different "empty" character
static NSArray *_niceSpaceApp;
// apps where Shift+Left works better than an empty character (vFixChromiumBrowser)
static NSArray *_chromiumApp;
static NSArray *_recommendWorkaroundDisabledApp;

static OTEngine *_engine = NULL;
static uint16_t Today(void);
static void SaveLearnedIfChanged(void);
static OTOptions _options;
static OTAppMemory *_appMemory = NULL;

static CGEventSourceRef myEventSource = NULL;
static CGEventRef eventBackSpaceDown;
static CGEventRef eventBackSpaceUp;
static CGKeyCode _keycode;
static CGEventFlags _flag, _lastFlag = 0;
static CGEventTapProxy _proxy;
static bool _hasJustUsedHotKey = false;

static NSString* _frontMostApp = @"UnknownApp";

#pragma mark - Engine

static OTOptions CurrentOptions(void) {
    OTOptions o;
    memset(&o, 0, sizeof(o));
    o.method = vInputType == 0 ? OT_METHOD_TELEX : (vInputType == 3 ? OT_METHOD_SIMPLE_TELEX_2 : OT_METHOD_SIMPLE_TELEX_1);
    o.spell_check = vCheckSpelling ? 1 : 0;
    o.modern_tone = vUseModernOrthography ? 1 : 0;
    o.quick_telex = vQuickTelex ? 1 : 0;
    o.restore_invalid = vRestoreIfWrongSpelling ? 1 : 0;
    o.allow_zfwj = vAllowConsonantZFWJ ? 1 : 0;
    o.quick_start = vQuickStartConsonant ? 1 : 0;
    o.quick_end = vQuickEndConsonant ? 1 : 0;
    o.upper_first = vUpperCaseFirstChar ? 1 : 0;
    o.autocorrect = vAutoCorrect ? 1 : 0;
    o.keep_english = vKeepEnglish ? 1 : 0;
    o.learn = vLearn ? 1 : 0;
    return o;
}

/** The UI changes the globals directly; pick the changes up before each key. */
static void SyncEngineOptions(void) {
    OTOptions o = CurrentOptions();
    if (memcmp(&o, &_options, sizeof(o)) != 0) {
        _options = o;
        ot_engine_set_options(_engine, &_options);
    }
}

void RequestNewSession(void) {
    if (_engine) ot_engine_reset(_engine);
}

void OnSpellCheckingChanged(void) {
    if (_engine) SyncEngineOptions();
}

#pragma mark - Per-app Vietnamese / English

static void SaveAppMemory(void) {
    size_t size = ot_app_memory_encode(_appMemory, NULL, 0);
    NSMutableData *data = [NSMutableData dataWithLength:size];
    ot_app_memory_encode(_appMemory, data.mutableBytes, size);
    [[NSUserDefaults standardUserDefaults] setObject:data forKey:@"smartSwitchKey"];
}

static void QueryFrontMostApp(void) {
    NSRunningApplication *app = [[NSWorkspace sharedWorkspace] frontmostApplication];
    if ([app.bundleIdentifier isEqualToString:OPENKEY_BUNDLE]) return;
    _frontMostApp = app.bundleIdentifier ?: (app.localizedName ?: @"UnknownApp");
}

void OnActiveAppChanged(void) {
    QueryFrontMostApp();
    if (_engine) { ot_engine_learned_set_day(_engine, Today()); SaveLearnedIfChanged(); }
    int saved = ot_app_memory_get(_appMemory, _frontMostApp.UTF8String);
    if (saved < 0) { // first time in this app: remember the current language
        ot_app_memory_set(_appMemory, _frontMostApp.UTF8String, (uint8_t)vLanguage);
        SaveAppMemory();
    } else if ((saved & 1) != vLanguage) {
        vLanguage = saved & 1;
        [appDelegate onImputMethodChanged:NO];
        RequestNewSession();
    }
}

void OnInputMethodChanged(void) {
    if (vUseSmartSwitchKey) {
        QueryFrontMostApp();
        ot_app_memory_set(_appMemory, _frontMostApp.UTF8String, (uint8_t)vLanguage);
        SaveAppMemory();
    }
}

#pragma mark - Learned habits (engine/src/learn.rs)

// Saved in UserDefaults "Learned": single words and the keys typed for them, on this Mac only.
static uint16_t Today(void) {
    return (uint16_t)(([[NSDate date] timeIntervalSince1970] - 946684800.0) / 86400.0); // days since 2000-01-01
}

static void SaveLearned(void) {
    size_t size = ot_engine_learned_encode(_engine, NULL, 0);
    NSMutableData *data = [NSMutableData dataWithLength:size];
    ot_engine_learned_encode(_engine, data.mutableBytes, size);
    [[NSUserDefaults standardUserDefaults] setObject:data forKey:@"Learned"];
}

static void SaveLearnedIfChanged(void) {
    if (_engine && ot_engine_learned_take_dirty(_engine)) SaveLearned();
}

/** What was learned, strongest first: each @[keys, @"p", @"f" or @"k", word, points]. */
NSArray<NSArray<NSString *> *> *LearnedEntries(void) {
    NSMutableArray *out = [NSMutableArray array];
    if (!_engine) return out;
    ot_engine_learned_set_day(_engine, Today());
    SaveLearnedIfChanged();
    size_t size = ot_engine_learned_encode(_engine, NULL, 0);
    NSMutableData *data = [NSMutableData dataWithLength:size];
    ot_engine_learned_encode(_engine, data.mutableBytes, size);
    NSString *text = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
    NSArray *lines = [text componentsSeparatedByString:@"\n"];
    for (NSUInteger i = 1; i < lines.count; i++) {
        NSArray *f = [lines[i] componentsSeparatedByString:@"\t"];
        // habit lines only (not the "@" contexts or "=" style lines)
        if (f.count >= 4 && [@[@"p", @"f", @"k"] containsObject:f[1]]) [out addObject:@[f[0], f[1], f[2], f[3]]];
    }
    return out;
}

/** Forget one learned entry (keys), or everything (nil). */
void ForgetLearned(NSString *keys) {
    if (!_engine) return;
    ot_engine_learned_remove(_engine, keys.UTF8String);
    SaveLearnedIfChanged();
}

#pragma mark - Init

void OpenKeyInit(void) {
    LOAD_DATA(vCheckSpelling, Spelling);
    LOAD_DATA(vQuickTelex, QuickTelex);
    LOAD_DATA(vUseModernOrthography, ModernOrthography);
    LOAD_DATA_DEFAULT(vRestoreIfWrongSpelling, RestoreIfInvalidWord, 1);
    LOAD_DATA(vFixRecommendBrowser, FixRecommendBrowser);
    LOAD_DATA(vSendKeyStepByStep, SendKeyStepByStep);
    LOAD_DATA(vUseSmartSwitchKey, UseSmartSwitchKey);
    LOAD_DATA(vUpperCaseFirstChar, UpperCaseFirstChar);
    LOAD_DATA_DEFAULT(vAutoCorrect, AutoCorrect, 1);
    LOAD_DATA_DEFAULT(vKeepEnglish, KeepEnglish, 1);
    LOAD_DATA_DEFAULT(vLearn, Learn, 1);
    LOAD_DATA(vTempOffSpelling, vTempOffSpelling);
    LOAD_DATA(vAllowConsonantZFWJ, vAllowConsonantZFWJ);
    LOAD_DATA(vQuickEndConsonant, vQuickEndConsonant);
    LOAD_DATA(vQuickStartConsonant, vQuickStartConsonant);
    LOAD_DATA(vOtherLanguage, vOtherLanguage);
    LOAD_DATA(vTempOffOpenKey, vTempOffOpenKey);
    LOAD_DATA(vFixChromiumBrowser, vFixChromiumBrowser);
    LOAD_DATA(vPerformLayoutCompat, vPerformLayoutCompat);

    keyStringToKeyCodeMap = @{
        // number row
        @"`": @50, @"~": @50, @"1": @18, @"!": @18, @"2": @19, @"@": @19, @"3": @20, @"#": @20, @"4": @21, @"$": @21,
        @"5": @23, @"%": @23, @"6": @22, @"^": @22, @"7": @26, @"&": @26, @"8": @28, @"*": @28, @"9": @25, @"(": @25,
        @"0": @29, @")": @29, @"-": @27, @"_": @27, @"=": @24, @"+": @24,
        // first row
        @"q": @12, @"w": @13, @"e": @14, @"r": @15, @"t": @17, @"y": @16, @"u": @32, @"i": @34, @"o": @31, @"p": @35,
        @"[": @33, @"{": @33, @"]": @30, @"}": @30, @"\\": @42, @"|": @42,
        // second row
        @"a": @0, @"s": @1, @"d": @2, @"f": @3, @"g": @5, @"h": @4, @"j": @38, @"k": @40, @"l": @37,
        @";": @41, @":": @41, @"'": @39, @"\"": @39,
        // third row
        @"z": @6, @"x": @7, @"c": @8, @"v": @9, @"b": @11, @"n": @45, @"m": @46,
        @",": @43, @"<": @43, @".": @47, @">": @47, @"/": @44, @"?": @44
    };
    _niceSpaceApp = @[@"com.sublimetext.3", @"com.sublimetext.2"];
    _chromiumApp = @[@"com.google.Chrome", @"com.brave.Browser", @"com.microsoft.edgemac.Dev",
                     @"com.microsoft.edgemac.Beta", @"com.microsoft.Edge.Dev", @"com.microsoft.Edge"];
    _recommendWorkaroundDisabledApp = @[@"com.apple.Spotlight"];

    myEventSource = CGEventSourceCreate(kCGEventSourceStatePrivate);
    eventBackSpaceDown = CGEventCreateKeyboardEvent(myEventSource, kVK_Delete, true);
    eventBackSpaceUp = CGEventCreateKeyboardEvent(myEventSource, kVK_Delete, false);

    if (_engine == NULL) _engine = ot_engine_new();
    _options = CurrentOptions();
    ot_engine_set_options(_engine, &_options);

    NSData *data = [[NSUserDefaults standardUserDefaults] objectForKey:@"smartSwitchKey"];
    if (_appMemory) ot_app_memory_free(_appMemory);
    _appMemory = ot_app_memory_new(data.bytes, data.length);

    NSData *learned = [[NSUserDefaults standardUserDefaults] objectForKey:@"Learned"];
    ot_engine_learned_load(_engine, learned.bytes, learned.length);
    ot_engine_learned_set_day(_engine, Today());
    SaveLearnedIfChanged();
}

#pragma mark - Sending

static void PostKey(CGKeyCode code, CGEventFlags flags) {
    CGEventRef down = CGEventCreateKeyboardEvent(myEventSource, code, true);
    CGEventRef up = CGEventCreateKeyboardEvent(myEventSource, code, false);
    CGEventSetFlags(down, flags);
    CGEventSetFlags(up, flags);
    CGEventTapPostEvent(_proxy, down);
    CGEventTapPostEvent(_proxy, up);
    CFRelease(down);
    CFRelease(up);
}

static void SendString(const UniChar *chars, int count) {
    for (int start = 0; start < count; start += MAX_CHARS_PER_EVENT) {
        int n = MIN(MAX_CHARS_PER_EVENT, count - start);
        CGEventRef down = CGEventCreateKeyboardEvent(myEventSource, 0, true);
        CGEventRef up = CGEventCreateKeyboardEvent(myEventSource, 0, false);
        CGEventKeyboardSetUnicodeString(down, n, chars + start);
        CGEventKeyboardSetUnicodeString(up, n, chars + start);
        CGEventTapPostEvent(_proxy, down);
        CGEventTapPostEvent(_proxy, up);
        CFRelease(down);
        CFRelease(up);
    }
}

static void SendBackspace(void) {
    CGEventTapPostEvent(_proxy, eventBackSpaceDown);
    CGEventTapPostEvent(_proxy, eventBackSpaceUp);
}

static void SendEmptyCharacter(void) {
    UniChar ch = [_niceSpaceApp containsObject:FRONT_APP] ? 0x200C : 0x202F;
    SendString(&ch, 1);
}

static void SendShiftAndLeftArrow(void) {
    CGEventRef probe = CGEventCreateKeyboardEvent(myEventSource, kVK_LeftArrow, true);
    CGEventFlags flags = CGEventGetFlags(probe) | kCGEventFlagMaskShift;
    CFRelease(probe);
    PostKey(kVK_LeftArrow, flags);
}

static BOOL IsSpotlightVisible(void) {
    NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
                                                                    kCGNullWindowID));
    for (NSDictionary *window in windows) {
        if ([[window objectForKey:(__bridge NSString *)kCGWindowOwnerName] isEqualToString:@"Spotlight"]) {
            return YES;
        }
    }
    return NO;
}

static BOOL ShouldUseRecommendWorkaround(NSString* topApp) {
    if (!vFixRecommendBrowser) return NO;
    if (IsSpotlightVisible()) return NO;
    if (topApp == nil) return YES;
    return ![_recommendWorkaroundDisabledApp containsObject:topApp];
}

static BOOL ShouldUseSelectionReplacement(NSString* topApp) {
    return IsSpotlightVisible() || [_recommendWorkaroundDisabledApp containsObject:topApp];
}

/** Delete `r->backspaces` characters, type `r->text`, then (REPLACE_THEN_KEY) the pressed key. */
static void ApplyResult(const OTResult *r, CGEventRef event) {
    NSString *app = FRONT_APP;
    int backspaces = r->backspaces;

    // Autocomplete in browsers selects the suggested rest of the word: the first
    // backspace would only remove that selection. Type an empty character first.
    if (backspaces > 0 && ShouldUseRecommendWorkaround(app)) {
        if (vFixChromiumBrowser && [_chromiumApp containsObject:app]) {
            SendShiftAndLeftArrow();
            if (backspaces == 1) backspaces--;
        } else {
            SendEmptyCharacter();
            backspaces++;
        }
    }
    if (backspaces > 0 && ShouldUseSelectionReplacement(app)) {
        for (int i = 0; i < backspaces; i++) SendShiftAndLeftArrow();
        backspaces = 0;
    }
    for (int i = 0; i < backspaces; i++) SendBackspace();

    UniChar chars[OT_MAX_TEXT * 2 + 8];
    int n = 0;
    for (int i = 0; i < r->len; i++) {
        uint32_t cp = r->text[i];
        if (cp > 0xFFFF) { // never for Vietnamese, but keep the UTF-16 right
            cp -= 0x10000;
            chars[n++] = (UniChar)(0xD800 + (cp >> 10));
            chars[n++] = (UniChar)(0xDC00 + (cp & 0x3FF));
        } else {
            chars[n++] = (UniChar)cp;
        }
    }
    bool sendKeyAfter = false;
    if (r->action == OT_ACTION_REPLACE_THEN_KEY) {
        // the key itself, as the keyboard layout typed it (space, ".", "?"…)
        UniChar typed[4];
        UniCharCount len = 0;
        CGEventKeyboardGetUnicodeString(event, 4, &len, typed);
        if (len > 0 && typed[0] >= 0x20 && typed[0] != 0x7F) {
            for (UniCharCount i = 0; i < len; i++) chars[n++] = typed[i];
        } else {
            sendKeyAfter = true; // Enter, Tab, arrows: send the key itself
        }
    }
    if (vSendKeyStepByStep) {
        for (int i = 0; i < n; i++) SendString(&chars[i], 1);
    } else {
        SendString(chars, n);
    }
    if (sendKeyAfter) {
        PostKey(_keycode, CGEventGetFlags(event));
    }
}

#pragma mark - Hot keys

static bool CheckHotKey(int hotKeyData, bool checkKeyCode) {
    if (GET_SWITCH_KEY(hotKeyData) == 0xFE && !HAS_CONTROL(hotKeyData) && !HAS_OPTION(hotKeyData) &&
        !HAS_COMMAND(hotKeyData) && !HAS_SHIFT(hotKeyData))
        return false;
    if (HAS_CONTROL(hotKeyData) ^ GET_BOOL(_lastFlag & kCGEventFlagMaskControl))
        return false;
    if (HAS_OPTION(hotKeyData) ^ GET_BOOL(_lastFlag & kCGEventFlagMaskAlternate))
        return false;
    if (HAS_COMMAND(hotKeyData) ^ GET_BOOL(_lastFlag & kCGEventFlagMaskCommand))
        return false;
    if (HAS_SHIFT(hotKeyData) ^ GET_BOOL(_lastFlag & kCGEventFlagMaskShift))
        return false;
    if (checkKeyCode && GET_SWITCH_KEY(hotKeyData) != _keycode)
        return false;
    return true;
}

static void SwitchLanguage(void) {
    vLanguage = vLanguage ? 0 : 1;
    if (HAS_BEEP(vSwitchKeyStatus))
        NSBeep();
    [appDelegate onImputMethodChanged:YES];
    RequestNewSession();
}

static CGKeyCode LayoutCompatKeyCode(CGEventRef event, CGKeyCode fallback) {
    NSEvent *e = [NSEvent eventWithCGEvent:event];
    NSString *key = [e.charactersIgnoringModifiers lowercaseString];
    NSNumber *code = key ? keyStringToKeyCodeMap[key] : nil;
    return code ? (CGKeyCode)code.intValue : fallback;
}

/** Another keyboard layout (Japanese, Chinese…) is active: stay out of the way. */
static BOOL IsOtherLanguageLayout(void) {
    TISInputSourceRef source = TISCopyCurrentKeyboardInputSource();
    if (source == NULL) return NO;
    BOOL other = NO;
    CFArrayRef languages = (CFArrayRef)TISGetInputSourceProperty(source, kTISPropertyInputSourceLanguages);
    if (languages != NULL && CFArrayGetCount(languages) > 0) {
        NSString *lang = (__bridge NSString *)CFArrayGetValueAtIndex(languages, 0);
        other = ![lang isLike:@"en"];
    }
    CFRelease(source);
    return other;
}

#pragma mark - Event tap callback

CGEventRef OpenKeyCallback(CGEventTapProxy proxy, CGEventType type, CGEventRef event, void *refcon) {
    // our own events
    if (CGEventGetIntegerValueField(event, kCGEventSourceStateID) == CGEventSourceGetSourceStateID(myEventSource)) {
        return event;
    }

    _flag = CGEventGetFlags(event);
    _keycode = (CGKeyCode)CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode);

    if (type == kCGEventKeyDown && vPerformLayoutCompat) {
        _keycode = LayoutCompatKeyCode(event, _keycode);
    }

    // switch language hot key; tapping Control / Command
    if (type == kCGEventKeyDown) {
        if (GET_SWITCH_KEY(vSwitchKeyStatus) != _keycode) {
            _lastFlag = 0;
        } else if (CheckHotKey(vSwitchKeyStatus, GET_SWITCH_KEY(vSwitchKeyStatus) != 0xFE)) {
            SwitchLanguage();
            _lastFlag = 0;
            _hasJustUsedHotKey = true;
            return NULL;
        }
        _hasJustUsedHotKey = _lastFlag != 0;
    } else if (type == kCGEventFlagsChanged) {
        if (_lastFlag == 0 || _lastFlag < _flag) {
            _lastFlag = _flag;
        } else if (_lastFlag > _flag) {
            if (CheckHotKey(vSwitchKeyStatus, GET_SWITCH_KEY(vSwitchKeyStatus) != 0xFE)) {
                _lastFlag = 0;
                SwitchLanguage();
                _hasJustUsedHotKey = true;
                return NULL;
            }
            if (vTempOffSpelling && !_hasJustUsedHotKey && (_lastFlag & kCGEventFlagMaskControl)) {
                ot_engine_temp_off_spelling(_engine);
            }
            if (vTempOffOpenKey && !_hasJustUsedHotKey && (_lastFlag & kCGEventFlagMaskCommand)) {
                ot_engine_temp_off(_engine);
            }
            _lastFlag = 0;
            _hasJustUsedHotKey = false;
        }
    }

    if (type != kCGEventKeyDown && type != kCGEventKeyUp &&
        type != kCGEventLeftMouseDown && type != kCGEventRightMouseDown &&
        type != kCGEventLeftMouseDragged && type != kCGEventRightMouseDragged)
        return event;

    _proxy = proxy;

    if (vLanguage == 0) // English
        return event;

    // a click may move the cursor anywhere
    if (type != kCGEventKeyDown && type != kCGEventKeyUp) {
        RequestNewSession();
        return event;
    }

    if (vOtherLanguage && IsOtherLanguageLayout())
        return event;

    if (type != kCGEventKeyDown)
        return event;

    SyncEngineOptions();
    bool shift = (_flag & kCGEventFlagMaskShift) != 0;
    bool capsLock = !shift && (_flag & kCGEventFlagMaskAlphaShift) != 0; // Shift+Caps Lock is still upper case on a Mac
    OTResult r;
    ot_engine_key(_engine, ot_mac_key(_keycode), shift, capsLock, OTHER_CONTROL_KEY, &r);
    SaveLearnedIfChanged();
    if (r.action == OT_ACTION_PASS)
        return event;
    ApplyResult(&r, event);
    return NULL;
}
