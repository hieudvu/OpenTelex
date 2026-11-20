// Oracle: drives the legacy OpenKey C++ engine (legacy-engine/) outside the app,
// applying its output to a text buffer exactly like the old macos/OpenTelex/OpenKey.mm did
// (Unicode code table, no macros). Used by the Rust engine's differential tests.
//
// stdin : one test per line; each character is a key ('<' = backspace, '|' = mouse
//         click / new session, uppercase = shift). Lines starting with '#' are skipped.
// stdout: "<input>\t<resulting text>" per line.
// flags : --type telex|simple1|simple2  --spelling 0|1  --modern 0|1  --quick-telex 0|1
//         --restore 0|1  --zfwj 0|1  --quick-start 0|1  --quick-end 0|1  --upper-first 0|1
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>
#include <map>
#include "../../legacy-engine/Engine.h"

int vLanguage = 1, vInputType = 2, vFreeMark = 0, vCodeTable = 0, vCheckSpelling = 1,
    vUseModernOrthography = 1, vQuickTelex = 0, vSwitchKeyStatus = 0, vRestoreIfWrongSpelling = 0,
    vFixRecommendBrowser = 0, vUseMacro = 0, vUseMacroInEnglishMode = 0, vAutoCapsMacro = 0,
    vSendKeyStepByStep = 0, vUseSmartSwitchKey = 0, vUpperCaseFirstChar = 0, vTempOffSpelling = 0,
    vAllowConsonantZFWJ = 0, vQuickStartConsonant = 0, vQuickEndConsonant = 0, vRememberCode = 0,
    vOtherLanguage = 0, vTempOffOpenKey = 0;

static std::map<char, int> keymap() {
    std::map<char, int> m = {
        {'a',KEY_A},{'b',KEY_B},{'c',KEY_C},{'d',KEY_D},{'e',KEY_E},{'f',KEY_F},{'g',KEY_G},{'h',KEY_H},
        {'i',KEY_I},{'j',KEY_J},{'k',KEY_K},{'l',KEY_L},{'m',KEY_M},{'n',KEY_N},{'o',KEY_O},{'p',KEY_P},
        {'q',KEY_Q},{'r',KEY_R},{'s',KEY_S},{'t',KEY_T},{'u',KEY_U},{'v',KEY_V},{'w',KEY_W},{'x',KEY_X},
        {'y',KEY_Y},{'z',KEY_Z},{'1',KEY_1},{'2',KEY_2},{'3',KEY_3},{'4',KEY_4},{'5',KEY_5},{'6',KEY_6},
        {'7',KEY_7},{'8',KEY_8},{'9',KEY_9},{'0',KEY_0},{' ',KEY_SPACE},{'[',KEY_LEFT_BRACKET},
        {']',KEY_RIGHT_BRACKET},{'.',KEY_DOT},{',',KEY_COMMA},{';',KEY_SEMICOLON},{'\'',KEY_QUOTE},
        {'/',KEY_SLASH},{'-',KEY_MINUS},{'=',KEY_EQUALS},{'\\',KEY_BACK_SLASH},{'`',KEY_BACKQUOTE},
        {'<',KEY_DELETE},{'\n',KEY_RETURN},{'\t',KEY_TAB}};
    return m;
}

static void utf8(std::string& out, Uint32 c) {
    if (c < 0x80) out += (char)c;
    else if (c < 0x800) { out += (char)(0xC0 | (c >> 6)); out += (char)(0x80 | (c & 0x3F)); }
    else { out += (char)(0xE0 | (c >> 12)); out += (char)(0x80 | ((c >> 6) & 0x3F)); out += (char)(0x80 | (c & 0x3F)); }
}

static Uint32 decode(Uint32 d) {
    if (d & PURE_CHARACTER_MASK) return d & ~PURE_CHARACTER_MASK;
    if (!(d & CHAR_CODE_MASK)) return keyCodeToCharacter(d);
    return d & CHAR_MASK;
}

int main(int argc, char** argv) {
    for (int i = 1; i + 1 < argc; i += 2) {
        std::string k = argv[i], v = argv[i + 1];
        int n = atoi(v.c_str());
        if (k == "--type") vInputType = v == "telex" ? vTelex : v == "simple2" ? vSimpleTelex2 : vSimpleTelex1;
        else if (k == "--spelling") vCheckSpelling = n;
        else if (k == "--modern") vUseModernOrthography = n;
        else if (k == "--quick-telex") vQuickTelex = n;
        else if (k == "--restore") vRestoreIfWrongSpelling = n;
        else if (k == "--zfwj") vAllowConsonantZFWJ = n;
        else if (k == "--quick-start") vQuickStartConsonant = n;
        else if (k == "--quick-end") vQuickEndConsonant = n;
        else if (k == "--upper-first") vUpperCaseFirstChar = n;
        else { fprintf(stderr, "unknown flag %s\n", k.c_str()); return 2; }
    }
    vKeyHookState* st = (vKeyHookState*)vKeyInit();
    vSetCheckSpelling();
    auto km = keymap();
    char line[4096];
    while (fgets(line, sizeof line, stdin)) {
        size_t len = strlen(line);
        if (len && line[len - 1] == '\n') line[--len] = 0;
        if (len == 0 || line[0] == '#') continue;
        startNewSession();
        vKeyHandleEvent(vKeyEvent::Mouse, vKeyEventState::MouseDown, 0);
        std::vector<Uint32> text;
        for (size_t i = 0; i < len; i++) {
            char ch = line[i];
            if (ch == '|') { vKeyHandleEvent(vKeyEvent::Mouse, vKeyEventState::MouseDown, 0); continue; }
            bool caps = ch >= 'A' && ch <= 'Z';
            char lower = caps ? ch - 'A' + 'a' : ch;
            auto it = km.find(lower);
            if (it == km.end()) { fprintf(stderr, "unmapped key '%c'\n", ch); return 2; }
            Uint16 code = (Uint16)it->second;
            vKeyHandleEvent(vKeyEvent::Keyboard, vKeyEventState::KeyDown, code, caps ? 1 : 0, false);
            if (st->code == vDoNothing) {
                if (code == KEY_DELETE) { if (!text.empty()) text.pop_back(); }
                else text.push_back((Uint32)(unsigned char)ch);
                continue;
            }
            // vWillProcess / vRestore / vRestoreAndStartNewSession
            for (int b = 0; b < st->backspaceCount && !text.empty(); b++) text.pop_back();
            for (int c = st->newCharCount - 1; c >= 0; c--) text.push_back(decode(st->charData[c]));
            if (st->code == vRestore || st->code == vRestoreAndStartNewSession) {
                Uint32 c = keyCodeToCharacter(code | (caps ? CAPS_MASK : 0));
                if (c) text.push_back(c);
                if (st->code == vRestoreAndStartNewSession) startNewSession();
            }
        }
        std::string out;
        for (Uint32 c : text) utf8(out, c);
        printf("%s\t%s\n", line, out.c_str());
    }
    return 0;
}
