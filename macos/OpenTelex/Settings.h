//
//  Settings.h
//  OpenTelex
//
//  Settings shared by the event tap (OpenKey.m) and the UI. Defined in
//  AppDelegate.m, loaded from NSUserDefaults in OpenKeyInit().
//

#ifndef Settings_h
#define Settings_h

extern int vLanguage;               // 0 English, 1 Vietnamese
extern int vInputType;              // 0 Telex, 2 Simple Telex 1, 3 Simple Telex 2 (1 was VNI)
extern int vCheckSpelling;
extern int vUseModernOrthography;   // oà, uý
extern int vQuickTelex;             // cc=ch, gg=gi, kk=kh, nn=ng, qq=qu, pp=ph, tt=th
extern int vRestoreIfWrongSpelling;
extern int vAllowConsonantZFWJ;
extern int vQuickStartConsonant;    // f->ph, j->gi, w->qu
extern int vQuickEndConsonant;      // g->ng, h->nh, k->ch
extern int vUpperCaseFirstChar;
extern int vAutoCorrect;            // at a space, fix a slip: nguwowf -> người (⌫⌫ undoes)
extern int vLearn;                  // learn typos the person repairs and fixes they undo (engine/src/learn.rs)
extern int vKeepEnglish;            // keep the keys of an English word: test, not tét (⌫⌫ undoes)
extern int vTempOffSpelling;        // tap Control: spell check off for the word
extern int vTempOffOpenKey;         // tap Command: Telex off for the word
extern int vUseSmartSwitchKey;      // remember Vi/En per app
extern int vOtherLanguage;          // off while a non-English keyboard layout is active
extern int vFixRecommendBrowser;    // empty character before backspaces (autocomplete)
extern int vFixChromiumBrowser;
extern int vSendKeyStepByStep;
extern int vPerformLayoutCompat;    // map other layouts back to US key positions
extern int vShowIconOnDock;

/*
 * vSwitchKeyStatus: low byte key code (0xFE = modifiers only),
 * 0x100 Control, 0x200 Option, 0x400 Command, 0x800 Shift, 0x8000 beep.
 */
extern int vSwitchKeyStatus;

#define GET_SWITCH_KEY(data) ((data) & 0xFF)
#define HAS_CONTROL(data) (((data) & 0x100) ? 1 : 0)
#define HAS_OPTION(data) (((data) & 0x200) ? 1 : 0)
#define HAS_COMMAND(data) (((data) & 0x400) ? 1 : 0)
#define HAS_SHIFT(data) (((data) & 0x800) ? 1 : 0)
#define HAS_BEEP(data) ((data) & 0x8000)
#define GET_BOOL(data) ((data) ? 1 : 0)

#endif /* Settings_h */
