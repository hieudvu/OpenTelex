//
//  EventTap.h
//  OpenTelex
//
//  The C side the app (Swift) talks to: the event tap, the engine, and what is remembered.
//

#import <Cocoa/Cocoa.h>
#import "Settings.h"

NS_ASSUME_NONNULL_BEGIN

/// Read the settings globals (Settings.h) from UserDefaults; defaults are registered first.
void OTLoadSettings(void);

/// Start / stop the event tap (needs Accessibility). Starting also loads the engine.
bool OTEventTapStart(void);
void OTEventTapStop(void);
bool OTEventTapRunning(void);

/// The person switched Vietnamese / English (menu, settings, hot key): remembered for the
/// front app or site.
void OTSetLanguage(int vietnamese);
/// Implemented by the app: vLanguage changed (by the person, or for the front app or site).
void OTLanguageDidChange(void);

/// While the settings record a new switch key: the tap hands every key down here and to no one
/// else (the old switch key, or another app's shortcut, would take it first), and leaves the
/// modifier keys alone. Only while OpenTelex is the active app. nil: typing as usual.
void OTRecordKeys(void (^_Nullable onKeyDown)(NSEvent *));

/// Start a new word (the cursor may have moved).
void RequestNewSession(void);
/// Pick up a changed spelling option at once.
void OnSpellCheckingChanged(void);

/// The front app changed, or its browser tab may have.
void OnActiveAppChanged(void);
void RefreshFrontApp(void);
/// A virtual machine or remote desktop app: OpenTelex is always off there.
bool OTIsRemoteApp(NSString *bundleId);
void CheckFrontSite(void);

/// The site in the front browser tab, if any, and what is remembered for it (-1: nothing).
NSString *_Nullable CurrentSiteHost(void);
int CurrentSiteRemembered(void);
void SetCurrentSiteRemembered(BOOL on);

/// Vietnamese / English remembered per app and per site: @[key, @"0" or @"1"]; keys are
/// "bundle id" or "bundle id|host".
NSArray<NSArray<NSString *> *> *RememberedEntries(void);
void SetRemembered(NSString *key, BOOL vietnamese);
void ForgetRemembered(NSString *key);

/// What was learned, strongest first: each @[keys, @"p", @"f" or @"k", word, points].
NSArray<NSArray<NSString *> *> *LearnedEntries(void);
/// Forget one learned entry (keys), or everything (nil).
void ForgetLearned(NSString *_Nullable keys);

/// Gõ thử: record the keys typed while OpenTelex itself is active.
extern int vRecordTypedKeys;
NSString *TypedKeys(void);
void ClearTypedKeys(void);

NS_ASSUME_NONNULL_END
