//
//  BrowserSite.m
//

#import "BrowserSite.h"
#import <ApplicationServices/ApplicationServices.h>

static NSSet<NSString *> *Browsers(void) {
    static NSSet *set;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        set = [NSSet setWithArray:@[
            @"com.apple.Safari", @"com.apple.SafariTechnologyPreview",
            @"com.google.Chrome", @"com.google.Chrome.beta", @"com.google.Chrome.canary",
            @"company.thebrowser.Browser", @"com.microsoft.edgemac", @"com.microsoft.edgemac.Beta",
            @"com.brave.Browser", @"com.brave.Browser.beta", @"org.chromium.Chromium",
        ]];
    });
    return set;
}

BOOL IsSiteAwareBrowser(NSString *bundleId) {
    return bundleId != nil && [Browsers() containsObject:bundleId];
}

/// `e` is an AXUIElement, passed as an object so ARC keeps it alive for the call (a bare
/// AXUIElementRef is not retained: its element could be gone by the time it was asked).
static id CopyAttr(id e, CFStringRef name) {
    CFTypeRef v = NULL;
    if (AXUIElementCopyAttributeValue((__bridge AXUIElementRef)e, name, &v) != kAXErrorSuccess) return nil;
    return CFBridgingRelease(v);
}

static NSString *HostOf(id value) {
    NSURL *url = [value isKindOfClass:[NSURL class]] ? value
               : [value isKindOfClass:[NSString class]] ? [NSURL URLWithString:value] : nil;
    NSString *scheme = url.scheme.lowercaseString;
    if (![scheme isEqualToString:@"http"] && ![scheme isEqualToString:@"https"]) return nil;
    NSString *host = url.host.lowercaseString;
    if ([host hasPrefix:@"www."]) host = [host substringFromIndex:4];
    if (!host.length) return nil;
    // a port names its own site (localhost:4321 is not localhost:3000)
    return url.port ? [NSString stringWithFormat:@"%@:%@", host, url.port] : host;
}

/// The first AXWebArea under `root` (breadth first, a bounded number of elements, and a bounded
/// time: this is the main thread, a busy browser must not hold up the keyboard).
static NSString *WebAreaHost(id root) {
    NSMutableArray *queue = [NSMutableArray arrayWithObject:root];
    CFAbsoluteTime end = CFAbsoluteTimeGetCurrent() + 0.25;
    for (int visited = 0; queue.count && visited < 400 && CFAbsoluteTimeGetCurrent() < end; visited++) {
        id e = queue.firstObject;
        [queue removeObjectAtIndex:0];
        AXUIElementSetMessagingTimeout((__bridge AXUIElementRef)e, 0.1);
        if ([CopyAttr(e, kAXRoleAttribute) isEqual:@"AXWebArea"])
            return HostOf(CopyAttr(e, CFSTR("AXURL")));
        NSArray *children = CopyAttr(e, kAXChildrenAttribute);
        if ([children isKindOfClass:[NSArray class]]) [queue addObjectsFromArray:children];
    }
    return nil;
}

NSString *FrontBrowserHost(NSRunningApplication *app) {
    if (!IsSiteAwareBrowser(app.bundleIdentifier)) return nil;
    id ax = CFBridgingRelease(AXUIElementCreateApplication(app.processIdentifier));
    if (!ax) return nil;
    AXUIElementSetMessagingTimeout((__bridge AXUIElementRef)ax, 0.15);
    // Chromium builds its accessibility tree only for assistive apps that ask
    static NSMutableSet *asked;
    if (!asked) asked = [NSMutableSet set];
    if (![asked containsObject:@(app.processIdentifier)]) {
        AXUIElementSetAttributeValue((__bridge AXUIElementRef)ax, CFSTR("AXManualAccessibility"), kCFBooleanTrue);
        [asked addObject:@(app.processIdentifier)];
    }
    NSString *host = nil;
    id window = CopyAttr(ax, kAXFocusedWindowAttribute);
    if (!window) {
        id windows = CopyAttr(ax, kAXWindowsAttribute);
        window = [windows isKindOfClass:[NSArray class]] ? [windows firstObject] : nil;
    }
    if (window) {
        AXUIElementSetMessagingTimeout((__bridge AXUIElementRef)window, 0.15);
        // the window's document is the tab's URL (Safari and Chromium); else find the page itself
        id doc = CopyAttr(window, kAXDocumentAttribute);
        host = doc ? HostOf(doc) : WebAreaHost(window);
    }
    return host;
}
