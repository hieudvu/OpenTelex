//
//  BrowserSite.h
//  The site open in the front browser tab, read through Accessibility (no Apple Events, no
//  extra permission). Used to remember Vietnamese / English per website.
//

#import <Cocoa/Cocoa.h>

NS_ASSUME_NONNULL_BEGIN

/// Safari, Chrome, Arc, Edge, Brave (and their betas). Firefox does not expose the page URL.
BOOL IsSiteAwareBrowser(NSString *_Nullable bundleId);

/// The host of the page in the front window of this app ("github.com", no "www."), or nil when
/// it is not a supported browser, the tab is not http(s), or the window cannot be read.
/// Main thread only; takes a few milliseconds.
NSString *_Nullable FrontBrowserHost(NSRunningApplication *app);

NS_ASSUME_NONNULL_END
