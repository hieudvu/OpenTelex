//
//  EventTap.m
//  OpenTelex
//
//  The event tap: every key-down goes to the Rust engine
//  (engine/include/opentelex_engine.h); its answer is applied here by sending
//  backspaces and Unicode text. Also remembers Vietnamese / English per app and site.
//  The way keys are sent comes from OpenKey by Tuyen Mai (GPL-3.0).
//

#import <Cocoa/Cocoa.h>
#import <Carbon/Carbon.h>
#import "EventTap.h"
#import "opentelex_engine.h"
#import "BrowserSite.h"
#import "CaretText.h"
#import "KeyLog.h"
#import <mach/mach_time.h>

#define FRONT_APP [[NSWorkspace sharedWorkspace] frontmostApplication].bundleIdentifier
#define OTHER_CONTROL_KEY ((_flag & kCGEventFlagMaskCommand) || (_flag & kCGEventFlagMaskControl) || \
                           (_flag & kCGEventFlagMaskAlternate) || (_flag & kCGEventFlagMaskSecondaryFn) || \
                           (_flag & kCGEventFlagMaskNumericPad) || (_flag & kCGEventFlagMaskHelp))
// defaults are registered by the app (Settings/Defaults.swift)
#define LOAD_DATA(VAR, KEY) VAR = (int)[[NSUserDefaults standardUserDefaults] integerForKey:@#KEY]
#define MAX_CHARS_PER_EVENT 16

// see Settings.h
int vLanguage = 1;
int vInputType = 2;
int vCheckSpelling = 1;
int vUseModernOrthography = 0;
int vSwitchKeyStatus = OT_DEFAULT_SWITCH_KEY;
int vRestoreIfWrongSpelling = 1;
int vFixRecommendBrowser = 1;
int vSendKeyStepByStep = 0;
int vUseSmartSwitchKey = 1;
int vRememberPerSite = 1;
int vUpperCaseFirstChar = 1;
int vAutoCorrect = 1;
int vKeepEnglish = 1;
int vLearn = 1;
int vRegionalSpelling = 0;
int vTempOffSpelling = 0;
int vAllowConsonantZFWJ = 1;
int vOtherLanguage = 1;
int vTempOffOpenKey = 0;
int vPerformLayoutCompat = 0;
int vFixChromiumBrowser = 0;

// Key positions on a US keyboard, to map other layouts back (vPerformLayoutCompat).
static NSDictionary *keyStringToKeyCodeMap;

// apps that need a different "empty" character
static NSArray *_niceSpaceApp;
// apps where Shift+Left works better than an empty character (vFixChromiumBrowser)
static NSArray *_chromiumApp;
static NSArray *_recommendWorkaroundDisabledApp;

static OTEngine *_engine = NULL;
static bool _caretMoved = false; // a click or an arrow key: the next letter may land inside a word
static CFMachPortRef _tap;
static CFRunLoopSourceRef _tapSource;
static uint16_t Today(void);
static void QueryFrontMostApp(void);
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

/// Terminals: commands and tokens must never be autocorrected or learned.
static bool IsTerminalApp(NSString *bundleId) {
    static NSSet *apps;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        apps = [NSSet setWithArray:@[
            @"com.apple.Terminal", @"com.googlecode.iterm2", @"com.mitchellh.ghostty", @"dev.warp.Warp-Stable",
            @"net.kovidgoyal.kitty", @"org.alacritty", @"com.github.wez.wezterm", @"co.zeit.hyper"]];
    });
    return [apps containsObject:bundleId];
}

/// Virtual machines and remote desktops: the keys go on to another computer as key codes, so
/// typed text never arrives there, only the backspaces ("cos" gave "c" in VMware Fusion, like
/// Raycast on the M4). OpenTelex stays out; the other computer types with its own input method.
static bool IsRemoteApp(NSString *bundleId) {
    static NSSet *apps;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        apps = [NSSet setWithArray:@[
            @"com.vmware.fusion", @"com.parallels.desktop.console", @"com.parallels.desktop",
            @"com.utmapp.UTM", @"org.virtualbox.app.VirtualBoxVM", @"org.virtualbox.app.VirtualBox",
            @"com.microsoft.rdc.macos", @"com.microsoft.rdc.macos.beta", @"com.citrix.receiver.icaviewer.mac",
            @"com.teamviewer.TeamViewer", @"com.anydesk.anydeskmacos", @"com.realvnc.vncviewer",
            @"com.edovia.screens.mac", @"com.edovia.screens5.mac", @"com.p5sys.jump.mac.viewer",
            @"com.apple.ScreenSharing", @"com.omnissa.horizon.client.mac", @"com.vmware.horizon",
            // Continuo controls another Mac, which has its own OpenTelex: English here still
            // fixed "thees" to "these" on the way, and the M4's VMware Windows got "ta"
            @"dev.hieuvd.continuo"]];
    });
    return [apps containsObject:bundleId];
}

/// Terminals and code editors: a line there is a command or code, not a sentence ("ls" ⏎
/// "git status" must not become "Git status"), and habits / regional spelling stay off.
static bool IsCodeApp(NSString *bundleId) {
    static NSSet *apps;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        apps = [NSSet setWithArray:@[
            @"com.microsoft.VSCode", @"com.microsoft.VSCodeInsiders", @"com.todesktop.230313mzl4w4u92", // Cursor
            @"com.exafunction.windsurf", @"dev.zed.Zed", @"dev.zed.Zed-Preview", @"com.apple.dt.Xcode",
            @"com.sublimetext.4", @"com.sublimetext.3", @"com.panic.Nova", @"com.barebones.bbedit",
            @"org.vim.MacVim", @"com.neovide.neovide", @"com.google.android.studio"]];
    });
    return IsTerminalApp(bundleId) || [apps containsObject:bundleId] || [bundleId hasPrefix:@"com.jetbrains."];
}

static OTOptions CurrentOptions(void) {
    OTOptions o;
    memset(&o, 0, sizeof(o));
    bool en = (vLanguage == 0);
    bool term = IsTerminalApp(_frontMostApp);
    bool code = IsCodeApp(_frontMostApp);
    o.method = vInputType == 0 ? OT_METHOD_TELEX : (vInputType == 3 ? OT_METHOD_SIMPLE_TELEX_2 : OT_METHOD_SIMPLE_TELEX_1);
    o.spell_check = vCheckSpelling ? 1 : 0;
    o.modern_tone = vUseModernOrthography ? 1 : 0;
    o.restore_invalid = vRestoreIfWrongSpelling ? 1 : 0;
    o.allow_zfwj = vAllowConsonantZFWJ ? 1 : 0;
    o.upper_first = !en && vUpperCaseFirstChar && !code ? 1 : 0;
    o.autocorrect = vAutoCorrect && !term ? 1 : 0;
    o.keep_english = vKeepEnglish ? 1 : 0;
    o.learn = vLearn && !code ? 1 : 0;
    o.regional = !en && vRegionalSpelling && !code ? 1 : 0;
    o.english_mode = en ? 1 : 0;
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
    _caretMoved = true; // wherever the cursor is now, it may be inside a word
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

static NSString *_frontHost = nil;   // site in the front browser tab (vRememberPerSite), or nil
static BOOL _frontExcluded = NO;     // the front app is in "Tắt OpenTelex trong" (or a remote app)

/// A mouse button is down: a window, a tab or text may be being dragged. The browser is not asked
/// about its page then: reading the page is a synchronous call into the browser's main thread.
static BOOL MouseButtonDown(void) {
    return CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState, kCGMouseButtonLeft) ||
           CGEventSourceButtonState(kCGEventSourceStateCombinedSessionState, kCGMouseButtonRight);
}

/// A panel of another app has the keyboard while the front app stays in front (Raycast, Alfred:
/// they never become the active app): its bundle id, or nil.
static NSString *_panelApp = nil;

static void QueryFrontMostApp(void) {
    if (_panelApp) {
        _frontMostApp = _panelApp;
        _frontHost = nil;
        _frontExcluded = [[[NSUserDefaults standardUserDefaults] arrayForKey:@"ExcludedApps"] containsObject:_panelApp];
        return;
    }
    NSRunningApplication *app = [[NSWorkspace sharedWorkspace] frontmostApplication];
    if ([app.bundleIdentifier isEqualToString:NSBundle.mainBundle.bundleIdentifier]) return;
    NSString *bundle = app.bundleIdentifier ?: (app.localizedName ?: @"UnknownApp");
    BOOL sameApp = [bundle isEqualToString:_frontMostApp];
    _frontMostApp = bundle;
    if (!vUseSmartSwitchKey || !vRememberPerSite)
        _frontHost = nil;
    else if (!MouseButtonDown())
        _frontHost = FrontBrowserHost(app);
    else if (!sameApp) // clicked to the front: the 1 s check reads its site after the button is up
        _frontHost = nil;
    _frontExcluded = [[[NSUserDefaults standardUserDefaults] arrayForKey:@"ExcludedApps"] containsObject:_frontMostApp] ||
                     IsRemoteApp(_frontMostApp);
}

/// "bundle id|host": how a site is saved next to the apps.
static NSString *SiteKey(void) {
    return _frontHost ? [NSString stringWithFormat:@"%@|%@", _frontMostApp, _frontHost] : nil;
}

/// Switch to what was remembered for the front site, else for the front app.
static void ApplyRemembered(void) {
    if (!vUseSmartSwitchKey || !_appMemory || [_frontMostApp isEqualToString:@"UnknownApp"]) return;
    NSString *site = SiteKey();
    int saved = site ? ot_app_memory_get(_appMemory, site.UTF8String) : -1;
    if (saved < 0) saved = ot_app_memory_get(_appMemory, _frontMostApp.UTF8String);
    // nothing remembered: Vietnamese, the language OpenTelex is for. Not whatever the last app
    // had, which would spread English to every app opened after it. Remembered once switched.
    if (saved < 0) saved = 1;
    if ((saved & 1) != vLanguage) {
        vLanguage = saved & 1;
        RequestNewSession();
        OTLanguageDidChange();
    }
}

void OnActiveAppChanged(void) {
    QueryFrontMostApp();
    KLOG(@"app         now in front (Vietnamese %d)%@", vLanguage,
         IsRemoteApp(_frontMostApp) ? @": keys go to another computer, OpenTelex stays out" : @"");
    if (_engine) { ot_engine_learned_set_day(_engine, Today()); SaveLearnedIfChanged(); }
    ApplyRemembered();
}

/// The app whose window has the keyboard, by accessibility, if it is not the front app.
static NSRunningApplication *FocusedPanelOwner(void) {
    AXUIElementRef wide = AXUIElementCreateSystemWide();
    AXUIElementSetMessagingTimeout(wide, 0.1);
    CFTypeRef focused = NULL;
    AXUIElementCopyAttributeValue(wide, kAXFocusedApplicationAttribute, &focused);
    CFRelease(wide);
    if (!focused) return nil;
    pid_t pid = 0;
    if (CFGetTypeID(focused) == AXUIElementGetTypeID()) AXUIElementGetPid((AXUIElementRef)focused, &pid);
    CFRelease(focused);
    NSRunningApplication *front = [[NSWorkspace sharedWorkspace] frontmostApplication];
    if (pid <= 0 || pid == front.processIdentifier || pid == getpid()) return nil;
    NSRunningApplication *owner = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
    return owner.bundleIdentifier ? owner : nil;
}

/// After a shortcut (⌘Space, ⌥Space…) a launcher panel may have opened: type there with what is
/// remembered for its app, the menu bar letter too; when it closes, back to the front app.
static void CheckFocusedPanel(void) {
    if (!OTEventTapRunning()) return;
    NSString *owner = FocusedPanelOwner().bundleIdentifier;
    if (owner) {
        if (![owner isEqualToString:_panelApp]) {
            _panelApp = owner;
            QueryFrontMostApp();
            KLOG(@"app         panel has the keys (Vietnamese %d)", vLanguage);
            RequestNewSession();
            if (vUseSmartSwitchKey) ApplyRemembered();
        }
        // watch it until it closes
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 300 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{ CheckFocusedPanel(); });
    } else if (_panelApp) {
        _panelApp = nil;
        RequestNewSession();
        if (vUseSmartSwitchKey) OnActiveAppChanged(); else QueryFrontMostApp();
    }
}

/// The tab may have changed (click, ⌘L, ⌘T, ⌃Tab, Return, or the 1 s check): read the site again.
void CheckFrontSite(void) {
    if (!vUseSmartSwitchKey || !vRememberPerSite || !IsSiteAwareBrowser(_frontMostApp)) {
        _frontHost = nil;
        return;
    }
    if (MouseButtonDown()) return; // the 1 s check reads it once the button is up
    NSRunningApplication *app = [[NSWorkspace sharedWorkspace] frontmostApplication];
    if (![app.bundleIdentifier isEqualToString:_frontMostApp]) return;
    NSString *host = FrontBrowserHost(app);
    if (host == _frontHost || [host isEqualToString:_frontHost]) return;
    _frontHost = host;
    RequestNewSession();
    ApplyRemembered();
}

static void CheckFrontSiteSoon(void) {
    if (!vUseSmartSwitchKey || !vRememberPerSite || !IsSiteAwareBrowser(_frontMostApp)) return;
    // never in the tap callback: AX calls can take a while
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 300 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{ CheckFrontSite(); });
}

static void RememberLanguage(void) {
    if (vUseSmartSwitchKey) {
        QueryFrontMostApp();
        if ([_frontMostApp isEqualToString:@"UnknownApp"]) return;
        // in a browser tab the switch belongs to the site; the app keeps its own default
        NSString *key = SiteKey() ?: _frontMostApp;
        ot_app_memory_set(_appMemory, key.UTF8String, (uint8_t)vLanguage);
        SaveAppMemory();
    }
}

#pragma mark - Remembered apps and sites (settings window, menu)

NSString *CurrentSiteHost(void) { return vUseSmartSwitchKey ? _frontHost : nil; }

/// The value saved for the front site, or -1.
int CurrentSiteRemembered(void) {
    NSString *site = SiteKey();
    return site && _appMemory ? ot_app_memory_get(_appMemory, site.UTF8String) : -1;
}

/// Remember the current language for the front site, or forget the site (it then follows the app).
void SetCurrentSiteRemembered(BOOL on) {
    NSString *site = SiteKey();
    if (!site || !_appMemory) return;
    if (on) ot_app_memory_set(_appMemory, site.UTF8String, (uint8_t)vLanguage);
    else ot_app_memory_remove(_appMemory, site.UTF8String);
    SaveAppMemory();
}

/// Everything remembered: @[key, @"0" or @"1"], keys "bundle id" or "bundle id|host".
NSArray<NSArray<NSString *> *> *RememberedEntries(void) {
    NSMutableArray *out = [NSMutableArray array];
    if (!_appMemory) return out;
    size_t n = ot_app_memory_count(_appMemory);
    char key[512];
    for (size_t i = 0; i < n; i++) {
        int v = ot_app_memory_entry(_appMemory, i, key, sizeof key);
        if (v < 0) break;
        [out addObject:@[[NSString stringWithUTF8String:key] ?: @"", (v & 1) ? @"1" : @"0"]];
    }
    return out;
}

void SetRemembered(NSString *key, BOOL vietnamese) {
    if (!_appMemory || !key.length) return;
    ot_app_memory_set(_appMemory, key.UTF8String, vietnamese ? 1 : 0);
    SaveAppMemory();
    QueryFrontMostApp();
    ApplyRemembered();
}

void ForgetRemembered(NSString *key) {
    if (!_appMemory) return;
    ot_app_memory_remove(_appMemory, key.UTF8String);
    SaveAppMemory();
}

BOOL FrontAppExcluded(void) { return _frontExcluded; }

void RefreshFrontApp(void) { QueryFrontMostApp(); }

bool OTIsRemoteApp(NSString *bundleId) { return IsRemoteApp(bundleId); }

#pragma mark - Learned habits (engine/src/learn.rs)

// Saved in UserDefaults "Learned": single words and the keys typed for them, on this Mac only.
static uint16_t Today(void) {
    return (uint16_t)(([[NSDate date] timeIntervalSince1970] - 946684800.0) / 86400.0); // days since 2000-01-01
}

static void SaveLearned(void) {
    static dispatch_queue_t queue;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        queue = dispatch_queue_create("dev.hieuvd.opentelex.learned-save", DISPATCH_QUEUE_SERIAL);
    });
    size_t size = ot_engine_learned_encode(_engine, NULL, 0);
    NSMutableData *data = [NSMutableData dataWithLength:size];
    ot_engine_learned_encode(_engine, data.mutableBytes, size);
    NSData *snapshot = [data copy];
    // Never block the event-tap callback on UserDefaults IPC.
    dispatch_async(queue, ^{
        [[NSUserDefaults standardUserDefaults] setObject:snapshot forKey:@"Learned"];
    });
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

void OTSetLanguage(int vietnamese) {
    vLanguage = vietnamese ? 1 : 0;
    KLOG(@"language    %@", vLanguage ? @"Vietnamese" : @"English");
    RememberLanguage();
    RequestNewSession();
    OTLanguageDidChange();
}

void OTLoadSettings(void) {
    LOAD_DATA(vLanguage, InputMethod);
    LOAD_DATA(vInputType, InputType);
    if (vInputType < 0 || vInputType == 1 || vInputType > 3) vInputType = 2; // VNI is gone
    LOAD_DATA(vSwitchKeyStatus, SwitchKeyStatus);
    if (vSwitchKeyStatus == 0) vSwitchKeyStatus = OT_DEFAULT_SWITCH_KEY;
    LOAD_DATA(vCheckSpelling, Spelling);
    LOAD_DATA(vUseModernOrthography, ModernOrthography);
    LOAD_DATA(vRestoreIfWrongSpelling, RestoreIfInvalidWord);
    LOAD_DATA(vFixRecommendBrowser, FixRecommendBrowser);
    LOAD_DATA(vSendKeyStepByStep, SendKeyStepByStep);
    LOAD_DATA(vUseSmartSwitchKey, UseSmartSwitchKey);
    LOAD_DATA(vRememberPerSite, RememberPerSite);
    LOAD_DATA(vUpperCaseFirstChar, UpperCaseFirstChar);
    LOAD_DATA(vAutoCorrect, AutoCorrect);
    LOAD_DATA(vKeepEnglish, KeepEnglish);
    LOAD_DATA(vLearn, Learn);
    LOAD_DATA(vRegionalSpelling, RegionalSpelling);
    LOAD_DATA(vTempOffSpelling, vTempOffSpelling);
    LOAD_DATA(vAllowConsonantZFWJ, vAllowConsonantZFWJ);
    LOAD_DATA(vOtherLanguage, vOtherLanguage);
    LOAD_DATA(vTempOffOpenKey, vTempOffOpenKey);
    LOAD_DATA(vFixChromiumBrowser, vFixChromiumBrowser);
    LOAD_DATA(vPerformLayoutCompat, vPerformLayoutCompat);
}

static void EngineInit(void) {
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

    NSData *data = [[NSUserDefaults standardUserDefaults] dataForKey:@"smartSwitchKey"];
    if (_appMemory) ot_app_memory_free(_appMemory);
    _appMemory = ot_app_memory_new(data.bytes, data.length);

    NSData *learned = [[NSUserDefaults standardUserDefaults] dataForKey:@"Learned"];
    ot_engine_learned_load(_engine, learned.bytes, learned.length);
    ot_engine_learned_set_day(_engine, Today());
    SaveLearnedIfChanged();
    QueryFrontMostApp();
}

#pragma mark - Sending

static void PostKey(CGKeyCode code, CGEventFlags flags) {
    CGEventRef down = CGEventCreateKeyboardEvent(myEventSource, code, true);
    CGEventRef up = CGEventCreateKeyboardEvent(myEventSource, code, false);
    if (!down || !up) { // (the system gives none: out of resources)
        if (down) CFRelease(down);
        if (up) CFRelease(up);
        return;
    }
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
        if (!down || !up) {
            if (down) CFRelease(down);
            if (up) CFRelease(up);
            return;
        }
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
    if (probe) CFRelease(probe);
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
    if (_panelApp != nil || IsSpotlightVisible()) return NO;
    if (topApp == nil) return YES;
    // web apps installed from Chrome/Edge/Brave (Facebook, Messenger…) have no address bar to
    // autocomplete; the extra character and backspace only make heavy editors lag
    for (NSString *browser in @[@"com.google.Chrome.app.", @"com.microsoft.edgemac.app.", @"com.brave.Browser.app."])
        if ([topApp hasPrefix:browser]) return NO;
    return ![_recommendWorkaroundDisabledApp containsObject:topApp];
}

static BOOL ShouldUseSelectionReplacement(NSString* topApp) {
    return IsSpotlightVisible() || [_recommendWorkaroundDisabledApp containsObject:topApp];
}

/// Read the focused field's string value via Accessibility, or nil.
static NSString *CopyAXStringValue(AXUIElementRef field) {
    CFTypeRef val = NULL;
    if (AXUIElementCopyAttributeValue(field, kAXValueAttribute, &val) != kAXErrorSuccess || !val) return nil;
    NSString *s = (CFGetTypeID(val) == CFStringGetTypeID()) ? [(__bridge NSString *)val copy] : nil;
    CFRelease(val);
    return s;
}

/// A one-line text field (a launcher's search box): not a text area, not a rich editor.
static BOOL IsOneLineTextField(AXUIElementRef field) {
    CFTypeRef role = NULL;
    BOOL yes = AXUIElementCopyAttributeValue(field, kAXRoleAttribute, &role) == kAXErrorSuccess && role &&
               CFGetTypeID(role) == CFStringGetTypeID() && CFEqual(role, kAXTextFieldRole);
    if (role) CFRelease(role);
    return yes;
}

/// Replace the `backspaces` characters before the caret with `chars` in the focused text field,
/// by accessibility, and read the field back: a field may answer "done" and change nothing
/// (Raycast 2's search box, a web view, only selects the characters; the next key then typed
/// over them: "cos gif" gave "c g"). A one-line field is then written whole; anything else gets
/// its caret back and NO: type it instead.
static BOOL ReplaceByAccessibility(int backspaces, const UniChar *chars, int n) {
    AXUIElementRef wide = AXUIElementCreateSystemWide();
    AXUIElementSetMessagingTimeout(wide, 0.1);
    CFTypeRef focused = NULL;
    AXUIElementCopyAttributeValue(wide, kAXFocusedUIElementAttribute, &focused);
    CFRelease(wide);
    if (!focused) return NO;
    BOOL done = NO;
    AXUIElementRef field = (AXUIElementRef)focused;
    AXUIElementSetMessagingTimeout(field, 0.1);
    CFTypeRef rangeValue = NULL;
    CFRange range;
    if (CFGetTypeID(focused) == AXUIElementGetTypeID() &&
        AXUIElementCopyAttributeValue(field, kAXSelectedTextRangeAttribute, &rangeValue) == kAXErrorSuccess && rangeValue &&
        AXValueGetValue((AXValueRef)rangeValue, kAXValueTypeCFRange, &range) &&
        (range.length == 0 || backspaces == 0) && range.location >= backspaces) {
        CFRange replace = CFRangeMake(range.location - backspaces, backspaces + range.length);
        NSString *text = [NSString stringWithCharacters:chars length:n];
        NSString *oldValue = CopyAXStringValue(field);
        NSString *expected = (oldValue && replace.location + replace.length <= (CFIndex)oldValue.length)
            ? [oldValue stringByReplacingCharactersInRange:NSMakeRange(replace.location, replace.length) withString:text]
            : nil;
        CFRange newCaret = CFRangeMake(replace.location + (CFIndex)text.length, 0);

        AXValueRef replaceValue = AXValueCreate(kAXValueTypeCFRange, &replace);
        if (AXUIElementSetAttributeValue(field, kAXSelectedTextRangeAttribute, replaceValue) == kAXErrorSuccess &&
            AXUIElementSetAttributeValue(field, kAXSelectedTextAttribute, (__bridge CFStringRef)text) == kAXErrorSuccess) {
            if (expected) {
                NSString *after = CopyAXStringValue(field);
                done = [after isEqualToString:expected];
            } else {
                CFTypeRef afterRangeVal = NULL;
                CFRange afterRange;
                if (AXUIElementCopyAttributeValue(field, kAXSelectedTextRangeAttribute, &afterRangeVal) == kAXErrorSuccess &&
                    afterRangeVal && AXValueGetValue((AXValueRef)afterRangeVal, kAXValueTypeCFRange, &afterRange)) {
                    done = (afterRange.location == newCaret.location && afterRange.length == 0);
                }
                if (afterRangeVal) CFRelease(afterRangeVal);
            }
        }
        CFRelease(replaceValue);

        // The selected text was not replaced: write the whole value instead. Only in a one-line
        // field: a web view clears the field and types the value again, which would flatten a
        // note or a long message (Raycast Notes, AI chat) for one changed letter.
        if (!done && expected && IsOneLineTextField(field)) {
            AXValueRef caretValue = AXValueCreate(kAXValueTypeCFRange, &newCaret);
            if (AXUIElementSetAttributeValue(field, kAXValueAttribute, (__bridge CFStringRef)expected) == kAXErrorSuccess) {
                AXUIElementSetAttributeValue(field, kAXSelectedTextRangeAttribute, caretValue);
                NSString *after = CopyAXStringValue(field);
                done = [after isEqualToString:expected];
            }
            CFRelease(caretValue);
        }

        if (!done) {
            // Put the caret back so we never leave characters highlighted for the next key to overwrite.
            AXUIElementSetAttributeValue(field, kAXSelectedTextRangeAttribute, rangeValue);
            KLOG(@"sent        [accessibility refused/no-op, typing it]");
        }
    }
    if (rangeValue) CFRelease(rangeValue);
    CFRelease(focused);
    return done;
}

/** Delete `r->backspaces` characters, type `r->text`, then (REPLACE_THEN_KEY) the pressed key. */
static void ApplyResult(const OTResult *r, CGEventRef event) {
    NSString *app = FRONT_APP;
    int backspaces = r->backspaces;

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

    // Launcher panels (Raycast, Alfred): straight into the text field by accessibility. Some
    // drop the typed-text events (Raycast on an M4 kept the backspaces, lost the letters).
    if (_panelApp && ReplaceByAccessibility(backspaces, chars, n)) {
        if (sendKeyAfter) PostKey(_keycode, CGEventGetFlags(event));
        KLOG(@"sent        [accessibility] bs=%d \"%@\"%@", backspaces, KeyLogText([NSString stringWithCharacters:chars length:n]),
             sendKeyAfter ? @" +key" : @"");
        return;
    }

    // Autocomplete in browsers selects the suggested rest of the word: the first
    // backspace would only remove that selection. Type an empty character first.
#ifdef OPENTELEX_DEVTOOLS
    NSMutableString *workaround = [NSMutableString string];
#endif
    if (backspaces > 0 && ShouldUseRecommendWorkaround(app)) {
        if (vFixChromiumBrowser && [_chromiumApp containsObject:app]) {
            SendShiftAndLeftArrow();
            if (backspaces == 1) backspaces--;
#ifdef OPENTELEX_DEVTOOLS
            [workaround appendString:@"[⇧← chromium] "];
#endif
        } else {
            SendEmptyCharacter();
            backspaces++;
#ifdef OPENTELEX_DEVTOOLS
            [workaround appendString:@"[empty char +1 bs] "];
#endif
        }
    }
    if (backspaces > 0 && ShouldUseSelectionReplacement(app)) {
        for (int i = 0; i < backspaces; i++) SendShiftAndLeftArrow();
#ifdef OPENTELEX_DEVTOOLS
        [workaround appendFormat:@"[⇧←×%d select] ", backspaces];
#endif
        backspaces = 0;
    }
    for (int i = 0; i < backspaces; i++) SendBackspace();

    if (vSendKeyStepByStep) {
        for (int i = 0; i < n; i++) SendString(&chars[i], 1);
    } else {
        SendString(chars, n);
    }
    if (sendKeyAfter) {
        PostKey(_keycode, CGEventGetFlags(event));
    }
#ifdef OPENTELEX_DEVTOOLS
    KLOG(@"sent        %@bs=%d \"%@\"%@%@", workaround, backspaces, KeyLogText([NSString stringWithCharacters:chars length:n]),
         sendKeyAfter ? @" +key" : @"", vSendKeyStepByStep ? @" (step by step)" : @"");
#endif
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
    if (HAS_BEEP(vSwitchKeyStatus))
        NSBeep();
    OTSetLanguage(!vLanguage);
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

#pragma mark - Gõ thử (settings window)

// The keys typed into the settings window's Gõ thử field, so it can show them. Recorded only
// while that field asks for it and OpenTelex itself is the active app; never anywhere else.
int vRecordTypedKeys = 0;
static NSMutableString *_typedKeys;

NSString *TypedKeys(void) { return _typedKeys ? [_typedKeys copy] : @""; }
void ClearTypedKeys(void) { [_typedKeys setString:@""]; }

static void RecordTypedKey(CGEventRef event, CGKeyCode keycode, CGEventFlags flags) {
    if (!vRecordTypedKeys || !NSRunningApplication.currentApplication.isActive) return;
    if (flags & (kCGEventFlagMaskCommand | kCGEventFlagMaskControl)) return;
    if (!_typedKeys) _typedKeys = [NSMutableString string];
    if (keycode == kVK_Delete) {
        [_typedKeys appendString:@"⌫"];
    } else {
        UniChar typed[4];
        UniCharCount len = 0;
        CGEventKeyboardGetUnicodeString(event, 4, &len, typed);
        if (len == 0 || typed[0] < 0x20 || typed[0] == 0x7F) return;
        [_typedKeys appendString:[NSString stringWithCharacters:typed length:len]];
    }
    if (_typedKeys.length > 200)
        [_typedKeys deleteCharactersInRange:NSMakeRange(0, _typedKeys.length - 200)];
}

#pragma mark - Editing a word already on screen

static bool IsNavigationKey(CGKeyCode k) {
    return k == kVK_LeftArrow || k == kVK_RightArrow || k == kVK_UpArrow || k == kVK_DownArrow ||
           k == kVK_Home || k == kVK_End || k == kVK_PageUp || k == kVK_PageDown;
}

/// The engine key for this key-down, in `_engineKey`: the letter the layout typed (Dvorak,
/// Colemak: not the US key at that place), else the key's US position. False when the event
/// is text another tool types (keycode 0 with "é", a whole string): leave it alone.
static uint32_t _engineKey;
static bool EngineKeyFor(CGEventRef event) {
    _engineKey = ot_mac_key(_keycode);
    if (OTHER_CONTROL_KEY) return true;
    UniChar ch[4];
    UniCharCount len = 0;
    CGEventKeyboardGetUnicodeString(event, 4, &len, ch);
    bool keyIsLetter = _engineKey >= 'a' && _engineKey <= 'z';
    if (len == 1 && ch[0] < 0x80 && isalpha(ch[0])) {
        _engineKey = (uint32_t)tolower(ch[0]);
        return true;
    }
    // a letter key that typed something else, or several characters at once
    if (keyIsLetter && (len > 1 || (len == 1 && ch[0] >= 0x80))) return false;
    return true;
}

#ifdef OPENTELEX_DEVTOOLS
static NSString *ResultText(const OTResult *r) {
    if (r->action == OT_ACTION_PASS) return @"pass";
    NSMutableString *t = [NSMutableString string];
    for (int i = 0; i < r->len; i++) {
        uint32_t cp = r->text[i];
        [t appendString:[[NSString alloc] initWithBytes:&cp length:4 encoding:NSUTF32LittleEndianStringEncoding] ?: @"?"];
    }
    return [NSString stringWithFormat:@"bs=%d \"%@\"%@", r->backspaces, KeyLogText(t),
            r->action == OT_ACTION_REPLACE_THEN_KEY ? @" +key" : @""];
}

static NSString *KeyText(CGEventRef event) {
    UniChar ch[4];
    UniCharCount len = 0;
    CGEventKeyboardGetUnicodeString(event, 4, &len, ch);
    NSString *typed = [NSString stringWithCharacters:ch length:len];
    NSMutableString *mods = [NSMutableString string];
    if (_flag & kCGEventFlagMaskCommand) [mods appendString:@"⌘"];
    if (_flag & kCGEventFlagMaskControl) [mods appendString:@"⌃"];
    if (_flag & kCGEventFlagMaskAlternate) [mods appendString:@"⌥"];
    if (_flag & kCGEventFlagMaskShift) [mods appendString:@"⇧"];
    if (_flag & kCGEventFlagMaskAlphaShift) [mods appendString:@"⇪"];
    NSString *name;
    switch (_keycode) {
        case kVK_Delete: name = @"⌫"; break;
        case kVK_ForwardDelete: name = @"⌦"; break;
        case kVK_Return: name = @"⏎"; break;
        case kVK_Tab: name = @"⇥"; break;
        case kVK_Escape: name = @"esc"; break;
        case kVK_LeftArrow: name = @"←"; break;
        case kVK_RightArrow: name = @"→"; break;
        case kVK_UpArrow: name = @"↑"; break;
        case kVK_DownArrow: name = @"↓"; break;
        default: name = [NSString stringWithFormat:@"'%@'", KeyLogText(typed)];
    }
    // a shortcut's letter is not text typed
    if (OTHER_CONTROL_KEY && name.length > 2 && [name hasPrefix:@"'"]) name = [NSString stringWithFormat:@"kc%d", _keycode];
    return [NSString stringWithFormat:@"%@%@", mods, name];
}
#endif

/// A fix waiting for the end of the sentence, made now (the text is about to be left).
static void FlushPending(void) {
    if (!_engine) return;
    OTResult r;
    ot_engine_flush(_engine, &r);
#ifdef OPENTELEX_DEVTOOLS
    if (r.action != OT_ACTION_PASS) KLOG(@"flush       engine %@", ResultText(&r));
#endif
    if (r.action != OT_ACTION_PASS) ApplyResult(&r, NULL);
}

/// The letters (and digits) at the start of `s`: the rest of the word the cursor is in.
static NSString *LeadingWord(NSString *s) {
    NSCharacterSet *word = [NSCharacterSet alphanumericCharacterSet];
    NSUInteger n = 0;
    while (n < s.length && [word characterIsMember:[s characterAtIndex:n]]) n++;
    return [s substringToIndex:n];
}

/// The first letter after the cursor moved: if it lands in or right after a word, let the
/// engine carry on that word, so a tone or mark key changes it ("giu|a" + x → "giũa").
/// Returns the event to hand back (or NULL when it was replaced); `handled` says whether it did.
static CGEventRef ResumeWordAtCaret(CGEventRef event, bool shift, bool capsLock, bool *handled) {
    *handled = false;
    NSString *before, *after;
    if (!ReadTextAroundCaret(&before, &after)) return event;
    // an image chip shortly before the cursor (Orca: "[Image #1]", spelled out in the text but
    // one character where the cursor is counted): where the cursor is in that text is a guess
    // ("Image|·#4" for a new line under the chips), so the key starts a new word
    static NSRegularExpression *chip;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ chip = [NSRegularExpression regularExpressionWithPattern:@"Image #\\d+" options:0 error:nil]; });
    // (a label the cursor cuts in two counts too: "…Image" + " #4")
    NSString *around = [before stringByAppendingString:[after substringToIndex:MIN(after.length, (NSUInteger)6)]];
    NSTextCheckingResult *m = [chip firstMatchInString:around options:0 range:NSMakeRange(0, around.length)];
    if (m && m.range.location < before.length) {
#ifdef OPENTELEX_DEVTOOLS
        KLOG(@"resume      image chip before the cursor: new word");
#endif
        return event;
    }
    // only right after a letter: before a word ("tôi |là" + s) the key starts a new word, it
    // must not change the one after the cursor ("tôi lá")
    unichar last = before.length ? [before characterAtIndex:before.length - 1] : ' ';
    if (![[NSCharacterSet alphanumericCharacterSet] characterIsMember:last]) return event; // not at a word
    NSString *rest = LeadingWord(after);
    NSString *whole = [before stringByAppendingString:rest];
    ot_engine_resume(_engine, whole.UTF8String);
    OTResult r;
    ot_engine_key(_engine, _engineKey, shift, capsLock, OTHER_CONTROL_KEY, &r);
    *handled = true;
#ifdef OPENTELEX_DEVTOOLS
    KLOG(@"resume      before=\"%@\" after=\"%@\" → engine %@",
         KeyLogText(before.length > 24 ? [before substringFromIndex:before.length - 24] : before),
         KeyLogText(after.length > 12 ? [after substringToIndex:12] : after), ResultText(&r));
#endif
    if (r.action == OT_ACTION_PASS) {
        // a plain letter: it goes where the cursor is. Inside a word the engine can't follow
        // the text after it: start over from this letter, which it must still see (without
        // it "free" in a field that only looked mid-word would be "f" + "ree", frê)
        if (rest.length) {
            ot_engine_reset(_engine);
            ot_engine_key(_engine, _engineKey, shift, capsLock, OTHER_CONTROL_KEY, &r);
#ifdef OPENTELEX_DEVTOOLS
            KLOG(@"resume      mid-word: start over → engine %@", ResultText(&r));
#endif
            if (r.action != OT_ACTION_PASS) { // a lone w is ư
                ApplyResult(&r, event);
                return NULL;
            }
        }
        return event;
    }
    // the word changes: go to its end first, then the engine rewrites it from there
    for (NSUInteger i = 0; i < rest.length; i++) PostKey(kVK_RightArrow, 0);
    ApplyResult(&r, event);
    return NULL;
}

#pragma mark - Event tap callback

#ifdef OPENTELEX_DEVTOOLS
/// How long a key took to reach this tap, in ms (-1 if the event has no time). The key log shows
/// it when it is large: keys held up before OpenTelex saw them (a busy system, WindowServer, or
/// this app's main thread) are not OpenTelex being slow at a key.
static long KeyLateMs(CGEventRef event) {
    uint64_t ts = CGEventGetTimestamp(event);
    if (!ts) return -1;
    // the time is in nanoseconds or, on Apple silicon, in mach ticks: take the nearer clock
    uint64_t ticks = mach_absolute_time(), ns = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    uint64_t dTicks = ticks > ts ? ticks - ts : ts - ticks, dNs = ns > ts ? ns - ts : ts - ns;
    if (dTicks < dNs) {
        if (ts > ticks) return 0;
        mach_timebase_info_data_t tb;
        mach_timebase_info(&tb);
        return (long)(dTicks * tb.numer / tb.denom / 1000000);
    }
    return ts > ns ? 0 : (long)(dNs / 1000000);
}
#endif

static void (^_recordKeys)(NSEvent *) = nil;

void OTRecordKeys(void (^onKeyDown)(NSEvent *)) {
    _recordKeys = [onKeyDown copy];
    _lastFlag = 0;
    _hasJustUsedHotKey = false;
}

static CGEventRef TapCallback(CGEventTapProxy proxy, CGEventType type, CGEventRef event, void *refcon) {
    // macOS turns a slow tap off; turn it back on
    if (type == kCGEventTapDisabledByTimeout || type == kCGEventTapDisabledByUserInput) {
        KLOG(@"tap         turned off by macOS (%@): on again, new word",
             type == kCGEventTapDisabledByTimeout ? @"too slow" : @"user input");
        if (_tap) CGEventTapEnable(_tap, true);
        RequestNewSession(); // keys went by unseen: the word on screen is not the engine's
        return event;
    }
    // our own events
    if (CGEventGetIntegerValueField(event, kCGEventSourceStateID) == CGEventSourceGetSourceStateID(myEventSource)) {
        return event;
    }

    if (_recordKeys && NSApp.active) {
        if (type != kCGEventKeyDown) return event;
        NSEvent *key = [NSEvent eventWithCGEvent:event];
        // after the callback: what it shows must not hold the key up
        dispatch_async(dispatch_get_main_queue(), ^{ if (key && _recordKeys) _recordKeys(key); });
        return NULL;
    }

    // "Tắt OpenTelex trong": every key goes by untouched, English autocorrect and the switch
    // key too (a ⌃ tap kept back could leave a remote computer thinking ⌃ is held)
    if (_frontExcluded) {
        _lastFlag = 0;
        RequestNewSession();
        // a launcher opened from here (⌘Space) is not this app: it types as usual
        if (type == kCGEventKeyDown && !_panelApp &&
            (CGEventGetFlags(event) & (kCGEventFlagMaskCommand | kCGEventFlagMaskAlternate | kCGEventFlagMaskControl))) {
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 150 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{ CheckFocusedPanel(); });
            dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 450 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{ CheckFocusedPanel(); });
        }
        return event;
    }

    _flag = CGEventGetFlags(event);
    _keycode = (CGKeyCode)CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode);
    if (_keycode == kVK_ANSI_KeypadEnter) { // the keypad's Enter is Return, not a shortcut
        _keycode = kVK_Return;
        _flag &= ~kCGEventFlagMaskNumericPad;
    }

    if (type == kCGEventKeyDown && vPerformLayoutCompat) {
        _keycode = LayoutCompatKeyCode(event, _keycode);
    }

    // switch language hot key; tapping Control / Command
    if (type == kCGEventKeyDown) {
        if (GET_SWITCH_KEY(vSwitchKeyStatus) == _keycode && _hasJustUsedHotKey &&
            CGEventGetIntegerValueField(event, kCGKeyboardEventAutorepeat)) {
            return NULL; // the switch key held down: no "Ω" repeated into the app
        }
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

    if (type == kCGEventKeyDown)
        RecordTypedKey(event, _keycode, _flag);
    // a shortcut may open a launcher panel (never asked here: AX calls can take a while)
    if (type == kCGEventKeyDown && !_panelApp &&
        (_flag & (kCGEventFlagMaskCommand | kCGEventFlagMaskAlternate | kCGEventFlagMaskControl))) {
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 150 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{ CheckFocusedPanel(); });
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 450 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{ CheckFocusedPanel(); });
    }

    if (type != kCGEventKeyDown && type != kCGEventKeyUp &&
        type != kCGEventLeftMouseDown && type != kCGEventRightMouseDown)
        return event;

    _proxy = proxy;

    // the tab may change: a click, ⌘L / ⌘T / ⌘W / ⌘[ / ⌘], ⌃Tab, Return in the address bar
    if (type == kCGEventLeftMouseDown ||
        (type == kCGEventKeyDown && (((_flag & kCGEventFlagMaskCommand) && (_keycode == kVK_ANSI_L || _keycode == kVK_ANSI_T ||
                                       _keycode == kVK_ANSI_W || _keycode == kVK_ANSI_LeftBracket || _keycode == kVK_ANSI_RightBracket)) ||
                                     ((_flag & kCGEventFlagMaskControl) && _keycode == kVK_Tab) || _keycode == kVK_Return)))
        CheckFrontSiteSoon();

    if (type == kCGEventLeftMouseDown || type == kCGEventRightMouseDown ||
        (type == kCGEventKeyDown && IsNavigationKey(_keycode)))
        _caretMoved = true;

    if (vLanguage == 0 && (!vAutoCorrect || IsCodeApp(_frontMostApp))) // English without autocorrect
        return event;

    // a click may move the cursor anywhere; a fix waiting for the end of the sentence
    // ("giẵ." then Send clicked) is made first, while the cursor is still there
    if (type != kCGEventKeyDown && type != kCGEventKeyUp) {
        if (type == kCGEventLeftMouseDown || type == kCGEventRightMouseDown) {
            KLOG(@"click");
            FlushPending();
        }
        RequestNewSession();
        return event;
    }

    if (vOtherLanguage && IsOtherLanguageLayout()) {
        RequestNewSession(); // back in this layout later, the word typed before is gone
        return event;
    }

    if (type != kCGEventKeyDown)
        return event;

    SyncEngineOptions();
    // ⌘↩ / ⌃↩ sends the message: a fix waiting for the end of the sentence is made first
    if (_keycode == kVK_Return && OTHER_CONTROL_KEY) FlushPending();
    if (!EngineKeyFor(event)) { // text typed by another tool: not keys the engine can follow
#ifdef OPENTELEX_DEVTOOLS
        KLOG(@"key %@  not from the keyboard layout: passed, new word", KeyText(event));
#endif
        RequestNewSession();
        return event;
    }
    bool shift = (_flag & kCGEventFlagMaskShift) != 0;
    bool capsLock = !shift && (_flag & kCGEventFlagMaskAlphaShift) != 0; // Shift+Caps Lock is still upper case on a Mac
#ifdef OPENTELEX_DEVTOOLS
    long late = KeyLateMs(event);
    KLOG(@"key %-8@%@%@", KeyText(event), _caretMoved && !IsNavigationKey(_keycode) ? @"  (caret moved)" : @"",
         late >= 50 ? [NSString stringWithFormat:@"  (reached OpenTelex %ld ms late)", late] : @"");
#endif
    if (_caretMoved && !IsNavigationKey(_keycode)) {
        _caretMoved = false;
        // only a letter typed on its own can be a tone or mark key (Vietnamese mode only)
        if (vLanguage != 0 && !OTHER_CONTROL_KEY && !(_keycode == kVK_Delete || _keycode == kVK_ForwardDelete)) {
            UniChar ch[4];
            UniCharCount len = 0;
            CGEventKeyboardGetUnicodeString(event, 4, &len, ch);
            if (len == 1 && ((ch[0] >= 'a' && ch[0] <= 'z') || (ch[0] >= 'A' && ch[0] <= 'Z'))) {
                bool handled;
                CGEventRef out = ResumeWordAtCaret(event, shift, capsLock, &handled);
                if (handled) {
                    SaveLearnedIfChanged();
                    return out;
                }
            }
        }
    }

    OTResult r;
    ot_engine_key(_engine, _engineKey, shift, capsLock, OTHER_CONTROL_KEY, &r);
    SaveLearnedIfChanged();
#ifdef OPENTELEX_DEVTOOLS
    KLOG(@"engine      %@", ResultText(&r));
#endif
    if (r.action == OT_ACTION_PASS)
        return event;
    ApplyResult(&r, event);
    return NULL;
}

#pragma mark - Start / stop

bool OTEventTapRunning(void) { return _tap != NULL; }

bool OTEventTapStart(void) {
    if (_tap) return true;
    if (!_engine) EngineInit();
    CGEventMask mask = CGEventMaskBit(kCGEventKeyDown) | CGEventMaskBit(kCGEventKeyUp) |
                       CGEventMaskBit(kCGEventFlagsChanged) | CGEventMaskBit(kCGEventLeftMouseDown) |
                       CGEventMaskBit(kCGEventRightMouseDown);
    // Not the dragged events: the press already started a new word, and an active tap holds every
    // event until this app's main thread answers.
    _tap = CGEventTapCreate(kCGSessionEventTap, kCGHeadInsertEventTap, kCGEventTapOptionDefault, mask, TapCallback, NULL);
    if (!_tap) return false;
    _tapSource = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, _tap, 0);
    CFRunLoopAddSource(CFRunLoopGetMain(), _tapSource, kCFRunLoopCommonModes);
    CGEventTapEnable(_tap, true);
    return true;
}

void OTEventTapStop(void) {
    if (!_tap) return;
    CFRunLoopRemoveSource(CFRunLoopGetMain(), _tapSource, kCFRunLoopCommonModes);
    CFRelease(_tapSource);
    _tapSource = NULL;
    CFMachPortInvalidate(_tap);
    CFRelease(_tap);
    _tap = NULL;
}
