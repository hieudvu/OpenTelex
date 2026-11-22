//
//  Settings.h
//  OpenTelex
//
//  Settings shared by the event tap and the app. Defined in EventTap.m, loaded from
//  UserDefaults by OTLoadSettings(); the defaults are registered in Settings/Defaults.swift.
//

#ifndef Settings_h
#define Settings_h

extern int vLanguage;               // 0 English, 1 Vietnamese
extern int vInputType;              // 0 Telex, 2 Simple Telex 1, 3 Simple Telex 2 (1 was VNI)
extern int vCheckSpelling;
extern int vUseModernOrthography;   // oà, uý
extern int vQuickTelex;             // cc=ch, gg=gi, kk=kh, nn=ng, qq=qu, pp=ph, tt=th (first key of a word)
extern int vRestoreIfWrongSpelling;
extern int vAllowConsonantZFWJ;
extern int vUpperCaseFirstChar;
extern int vAutoCorrect;            // at a space, fix a slip: nguwowf -> người (⌫⌫ undoes)
extern int vLearn;                  // learn typos the person repairs and fixes they undo (engine/src/learn.rs)
extern int vKeepEnglish;            // keep the keys of an English word: test, not tét (⌫⌫ undoes)
extern int vRegionalSpelling;       // fix n/l, s/x, tr/ch, d/gi/r slips by the word next to them: nàm việc -> làm việc
extern int vTempOffSpelling;        // tap Control: spell check off for the word
extern int vTempOffOpenKey;         // tap Command: Telex off for the word
extern int vUseSmartSwitchKey;      // remember Vi/En per app
extern int vRememberPerSite;        // ... and per website in Safari / Chromium browsers
extern int vOtherLanguage;          // off while a non-English keyboard layout is active
extern int vFixRecommendBrowser;    // empty character before backspaces (autocomplete)
extern int vFixChromiumBrowser;
extern int vSendKeyStepByStep;
extern int vPerformLayoutCompat;    // map other layouts back to US key positions

/*
 * vSwitchKeyStatus: low byte key code (0xFE = modifiers only),
 * 0x100 Control, 0x200 Option, 0x400 Command, 0x800 Shift, 0x8000 beep.
 */
extern int vSwitchKeyStatus;

/// ⌥Z
#define OT_DEFAULT_SWITCH_KEY 0x7A000206

#define GET_SWITCH_KEY(data) ((data) & 0xFF)
#define HAS_CONTROL(data) (((data) & 0x100) ? 1 : 0)
#define HAS_OPTION(data) (((data) & 0x200) ? 1 : 0)
#define HAS_COMMAND(data) (((data) & 0x400) ? 1 : 0)
#define HAS_SHIFT(data) (((data) & 0x800) ? 1 : 0)
#define HAS_BEEP(data) ((data) & 0x8000)
#define GET_BOOL(data) ((data) ? 1 : 0)

#endif /* Settings_h */
