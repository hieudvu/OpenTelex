//
//  EngineBridge.cpp
//  OpenTelex
//
//  The legacy engine API (legacy-engine/Engine.h) implemented on top of the
//  Rust engine (engine/include/opentelex_engine.h), so OpenKey.mm keeps
//  sending keys and applying vKeyHookState exactly as before.
//  legacy-engine/Engine.cpp is no longer compiled.
//

#include "Engine.h"
#include "opentelex_engine.h"

static vKeyHookState HookState;
static OTEngine *_engine = nullptr;
static OTOptions _options = {};
static std::wstring_convert<std::codecvt_utf8_utf16<wchar_t>> converter;

wstring utf8ToWideString(const string& str) {
    return converter.from_bytes(str.c_str());
}

string wideStringToUtf8(const wstring& str) {
    return converter.to_bytes(str.c_str());
}

/** Options from the app's globals; vInputType: 0 Telex, 2 Simple Telex 1, 3 Simple Telex 2. */
static OTOptions currentOptions() {
    OTOptions o = {};
    switch (vInputType) {
        case vTelex: o.method = OT_METHOD_TELEX; break;
        case vSimpleTelex2: o.method = OT_METHOD_SIMPLE_TELEX_2; break;
        default: o.method = OT_METHOD_SIMPLE_TELEX_1; break;
    }
    o.spell_check = vCheckSpelling ? 1 : 0;
    o.modern_tone = vUseModernOrthography ? 1 : 0;
    o.quick_telex = vQuickTelex ? 1 : 0;
    o.restore_invalid = vRestoreIfWrongSpelling ? 1 : 0;
    o.allow_zfwj = vAllowConsonantZFWJ ? 1 : 0;
    o.quick_start = vQuickStartConsonant ? 1 : 0;
    o.quick_end = vQuickEndConsonant ? 1 : 0;
    o.upper_first = vUpperCaseFirstChar ? 1 : 0;
    return o;
}

static void syncOptions() {
    OTOptions o = currentOptions();
    if (memcmp(&o, &_options, sizeof(o)) != 0) {
        _options = o;
        ot_engine_set_options(_engine, &_options);
    }
}

static void doNothing() {
    HookState.code = vDoNothing;
    HookState.backspaceCount = 0;
    HookState.newCharCount = 0;
    HookState.extCode = 0;
}

void* vKeyInit() {
    if (_engine == nullptr) {
        _engine = ot_engine_new();
    }
    _options = currentOptions();
    ot_engine_set_options(_engine, &_options);
    doNothing();
    return &HookState;
}

void startNewSession() {
    if (_engine) ot_engine_reset(_engine);
    HookState.backspaceCount = 0;
    HookState.newCharCount = 0;
}

/** The key the engine understands for a (US layout) mac key code. */
static uint32_t engineKey(const Uint16& keyCode) {
    switch (keyCode) {
        case KEY_DELETE: return OT_KEY_BACKSPACE;
        case KEY_TAB: return OT_KEY_TAB;
        case KEY_ENTER:
        case KEY_RETURN: return OT_KEY_ENTER;
        case KEY_ESC: return OT_KEY_ESC;
        case KEY_LEFT:
        case KEY_RIGHT:
        case KEY_UP:
        case KEY_DOWN: return OT_KEY_NAVIGATION;
    }
    Uint16 ch = keyCodeToCharacter(keyCode); // unshifted: 'a', '1', '.', ' '
    if (ch >= 0x20 && ch < 0x7F) return ch;
    return OT_KEY_OTHER;
}

void vKeyHandleEvent(const vKeyEvent& event,
                     const vKeyEventState& state,
                     const Uint16& data,
                     const Uint8& capsStatus,
                     const bool& otherControlKey) {
    doNothing();
    if (_engine == nullptr) vKeyInit();
    if (event != vKeyEvent::Keyboard || state != vKeyEventState::KeyDown) {
        ot_engine_reset(_engine); // mouse click: the cursor may have moved
        return;
    }
    syncOptions();
    OTResult r;
    ot_engine_key(_engine, engineKey(data), capsStatus == 1, capsStatus == 2, otherControlKey, &r);
    if (r.action == OT_ACTION_PASS) {
        if (data == KEY_DELETE) HookState.extCode = 2;
        return;
    }
    if (r.len > MAX_BUFF || r.backspaces >= MAX_BUFF) {
        // longer than the app can send in one go; never happens with real words
        ot_engine_reset(_engine);
        return;
    }
    // the replacement is sent after the backspaces; when nothing is deleted there is
    // no autocomplete selection to work around
    HookState.code = r.action == OT_ACTION_REPLACE ? vWillProcess : vRestore; // vRestore: OpenKey.mm sends the key too
    HookState.backspaceCount = (Byte)r.backspaces;
    HookState.newCharCount = (Byte)r.len;
    HookState.extCode = r.backspaces == 0 ? 4 : 0;
    for (int i = 0; i < r.len; i++) {
        HookState.charData[r.len - 1 - i] = r.text[i] | CHAR_CODE_MASK; // reversed, as Engine.cpp did
    }
}

void vEnglishMode(const vKeyEventState& state, const Uint16& data, const bool& isCaps, const bool& otherControlKey) {
    doNothing(); // OpenTelex has no macros
}

void vTempOffSpellChecking() {
    if (_engine) ot_engine_temp_off_spelling(_engine);
}

void vSetCheckSpelling() {
    if (_engine) syncOptions();
}

void vTempOffEngine(const bool& off) {
    if (_engine && off) ot_engine_temp_off(_engine);
}

/** Engine.cpp's character table lookup, still used by Macro.cpp. */
Uint32 getCharacterCode(const Uint32& data) {
    int capsElem = (data & CAPS_MASK) ? 0 : 1;
    Uint32 key = data & CHAR_MASK;
    if (data & MARK_MASK) {
        int markElem = -2;
        switch (data & MARK_MASK) {
            case MARK1_MASK: markElem = 0; break;
            case MARK2_MASK: markElem = 2; break;
            case MARK3_MASK: markElem = 4; break;
            case MARK4_MASK: markElem = 6; break;
            case MARK5_MASK: markElem = 8; break;
        }
        markElem += capsElem;
        switch (key) {
            case KEY_A:
            case KEY_O:
            case KEY_U:
            case KEY_E:
                if ((data & TONE_MASK) == 0 && (data & TONEW_MASK) == 0)
                    markElem += 4;
                break;
        }
        if (data & TONE_MASK) {
            key |= TONE_MASK;
        } else if (data & TONEW_MASK) {
            key |= TONEW_MASK;
        }
        if (_codeTable[vCodeTable].find(key) == _codeTable[vCodeTable].end())
            return data;
        return _codeTable[vCodeTable][key][markElem] | CHAR_CODE_MASK;
    }
    if (_codeTable[vCodeTable].find(key) == _codeTable[vCodeTable].end())
        return data;
    if (data & TONE_MASK) {
        return _codeTable[vCodeTable][key][capsElem] | CHAR_CODE_MASK;
    } else if (data & TONEW_MASK) {
        return _codeTable[vCodeTable][key][capsElem + 2] | CHAR_CODE_MASK;
    }
    return data;
}
