// Vikey with its iOS auto-correct (Engine/TouchModel, key centres only: no touch data) applied to
// each word before it is typed, through Engine/Driver (the iOS keyboard's logic). The strongest
// Vikey baseline for typos: its macOS app has no auto-correct.
// Built by compare.sh against a Vikey checkout. usage: vikey_touch units.tsv > screen.txt
#include "Driver.h"
#include "TouchModel.h"
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>
int vLanguage = 1, vSwitchKeyStatus = 0, vCheckSpelling = 1, vUseModernOrthography = 1, vRestoreIfWrongSpelling = 1,
    vFixRecommendBrowser = 1, vUseSmartSwitchKey = 1, vOtherLanguage = 1, vAutoSwitchByTyping = 1;

static bool keyFor(char c, Uint16& key, bool& shift) {
    static const Uint16 L[26] = {KEY_A,KEY_B,KEY_C,KEY_D,KEY_E,KEY_F,KEY_G,KEY_H,KEY_I,KEY_J,KEY_K,KEY_L,KEY_M,KEY_N,KEY_O,KEY_P,KEY_Q,KEY_R,KEY_S,KEY_T,KEY_U,KEY_V,KEY_W,KEY_X,KEY_Y,KEY_Z};
    static const Uint16 D[10] = {KEY_0,KEY_1,KEY_2,KEY_3,KEY_4,KEY_5,KEY_6,KEY_7,KEY_8,KEY_9};
    shift = false;
    if (c >= 'a' && c <= 'z') { key = L[c - 'a']; return true; }
    if (c >= 'A' && c <= 'Z') { key = L[c - 'A']; shift = true; return true; }
    if (c >= '0' && c <= '9') { key = D[c - '0']; return true; }
    switch (c) {
        case ' ': key = KEY_SPACE; return true;   case ',': key = KEY_COMMA; return true;
        case '.': key = KEY_DOT; return true;     case ';': key = KEY_SEMICOLON; return true;
        case ':': key = KEY_SEMICOLON; shift = true; return true;
        case '?': key = KEY_SLASH; shift = true; return true;
        case '!': key = KEY_1; shift = true; return true;
        case '\'': key = KEY_QUOTE; return true;  case '"': key = KEY_QUOTE; shift = true; return true;
        case '(': key = KEY_9; shift = true; return true;  case ')': key = KEY_0; shift = true; return true;
        case '-': key = KEY_MINUS; return true;   case '/': key = KEY_SLASH; return true;
        case '\n': key = KEY_RETURN; return true;
    }
    return false;
}

static std::string utf8(const std::u16string& s) {
    std::string o;
    for (char16_t c : s) {
        if (c < 0x80) o += (char)c;
        else if (c < 0x800) { o += (char)(0xC0 | (c >> 6)); o += (char)(0x80 | (c & 0x3F)); }
        else { o += (char)(0xE0 | (c >> 12)); o += (char)(0x80 | ((c >> 6) & 0x3F)); o += (char)(0x80 | (c & 0x3F)); }
    }
    return o;
}

int main(int argc, char** argv) {
    const float W = 402, side = 6.67f, gap = 6, key = (W - 2 * side - 9 * gap) / 10, h = 43, pitch = 54;
    std::vector<TMKey> keys;
    const char* rows[3] = {"qwertyuiop", "asdfghjkl", "zxcvbnm"};
    float x0[3] = {side, side + (key + gap) / 2, side + (key + gap) * 1.5f};
    for (int r = 0; r < 3; r++) for (int i = 0; rows[r][i]; i++) keys.push_back({rows[r][i], x0[r] + i * (key + gap), r * pitch, key, h});
    VikeyDriver d;
    std::u16string screen;
    auto type = [&](const std::string& s) {
        for (char c : s) {
            Uint16 k; bool sh;
            if (!keyFor(c, k, sh)) continue;
            VKEdit e = d.press(k, sh, 0);
            for (int i = 0; i < e.deleteCount && !screen.empty(); i++) screen.pop_back();
            screen += e.text;
        }
    };
    FILE* f = fopen(argv[1], "r");
    char line[512];
    std::string last;
    while (fgets(line, sizeof line, f)) {
        line[strcspn(line, "\n")] = 0;
        if (line[0] == 'W') {
            std::string w = line + 2; w = w.substr(0, w.find('\t'));
            std::string low = w; bool cap = !w.empty() && w[0] >= 'A' && w[0] <= 'Z', ok = w.size() >= 3;
            for (size_t i = 0; i < w.size(); i++) {
                char c = w[i];
                if (i == 0 && cap) low[i] = c + 32;
                else if (c < 'a' || c > 'z') ok = false;
            }
            if (ok && low.size() < 30) {
                TMCandidate cand[8];
                int n = TouchModel::candidates(low.c_str(), nullptr, nullptr, d.language(), keys.data(), (int)keys.size(), cand, 8);
                if (TouchModel::shouldCorrect(low.c_str(), cand, n)) {
                    w = cand[0].letters;
                    if (cap && !w.empty()) w[0] -= 32;
                }
            }
            type(w); last = w;
        } else if (line[0] == 'S') {
            type(line + 2); last = line + 2;
        } else if (line[0] == 'N') {
            if (last.empty() || last.back() != ' ') type(" ");   // Enter sends what is on screen
            type("\n");
            std::string out = utf8(screen);
            while (!out.empty() && (out.back() == '\n' || out.back() == ' ')) out.pop_back();
            printf("%s\n", out.c_str());
            screen.clear(); last.clear();
        }
    }
}
