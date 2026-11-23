//
//  KeyLog.h
//  DevTools builds only (make b, make dev; OPENTELEX_DEVTOOLS): every key the tap sees, what the
//  engine answered and what was sent to the app, one line each, in
//  ~/Library/Logs/OpenTelex/keys-<date>.log (keys-latest.log points at today's), kept 7 days,
//  so a typing bug can be read back afterwards ("asap" came out "assap": which app, which keys,
//  how many backspaces). Nothing is written while secure input is on (password fields) or when
//  switched off in the menu. A shipped build (make release, CI) has none of it.
//

#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN
#ifdef __cplusplus
extern "C" {
#endif

/// Compiled in (a DevTools build)?
bool KeyLogAvailable(void);
/// Writing now (DevTools build and the menu switch on; default on).
bool KeyLogEnabled(void);
void KeyLogSetEnabled(bool on);
/// The folder with the logs.
NSString *KeyLogFolder(void);

#ifdef OPENTELEX_DEVTOOLS
void KeyLogLine(NSString *format, ...) NS_FORMAT_FUNCTION(1, 2);
/// Text made readable on one line: ⏎ for a new line, ⇥ for a tab, \u{…} for invisible characters.
NSString *KeyLogText(NSString *_Nullable text);
#define KLOG(...) do { if (KeyLogEnabled()) KeyLogLine(__VA_ARGS__); } while (0)
#else
#define KLOG(...) do { } while (0)
#endif

#ifdef __cplusplus
}
#endif
NS_ASSUME_NONNULL_END
