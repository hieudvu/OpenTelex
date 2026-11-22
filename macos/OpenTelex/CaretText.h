//
//  CaretText.h
//  The text around the cursor in the focused field, read through Accessibility. Lets a tone key
//  typed after a click or an arrow key change the word already there ("giua" + x → "giũa").
//

#import <Cocoa/Cocoa.h>

NS_ASSUME_NONNULL_BEGIN

/// Up to 64 characters before the cursor and 32 after it, when the focused field can tell
/// (a plain text field, not a password one, nothing selected, precomposed text). NO otherwise.
/// Main thread; waits at most a few tens of milliseconds for the app.
BOOL ReadTextAroundCaret(NSString *_Nullable *_Nonnull before, NSString *_Nullable *_Nonnull after);

NS_ASSUME_NONNULL_END
