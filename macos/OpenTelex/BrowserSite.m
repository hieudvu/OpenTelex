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

static id CopyAttr(AXUIElementRef e, CFStringRef name) {
    CFTypeRef v = NULL;
    if (AXUIElementCopyAttributeValue(e, name, &v) != kAXErrorSuccess) return nil;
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

/// The first AXWebArea under `e` (breadth first, a bounded number of elements).
static NSString *WebAreaHost(AXUIElementRef root) {
    NSMutableArray *queue = [NSMutableArray arrayWithObject:(__bridge id)root];
    for (int visited = 0; queue.count && visited < 400; visited++) {
        AXUIElementRef e = (__bridge AXUIElementRef)queue.firstObject;
        [queue removeObjectAtIndex:0];
        if ([CopyAttr(e, kAXRoleAttribute) isEqual:@"AXWebArea"])
            return HostOf(CopyAttr(e, CFSTR("AXURL")));
        NSArray *children = CopyAttr(e, kAXChildrenAttribute);
        if (children) [queue addObjectsFromArray:children];
    }
    return nil;
}

NSString *FrontBrowserHost(NSRunningApplication *app) {
    if (!IsSiteAwareBrowser(app.bundleIdentifier)) return nil;
    AXUIElementRef ax = AXUIElementCreateApplication(app.processIdentifier);
    if (!ax) return nil;
    AXUIElementSetMessagingTimeout(ax, 0.15);
    // Chromium builds its accessibility tree only for assistive apps that ask
    static NSMutableSet *asked;
    if (!asked) asked = [NSMutableSet set];
    if (![asked containsObject:@(app.processIdentifier)]) {
        AXUIElementSetAttributeValue(ax, CFSTR("AXManualAccessibility"), kCFBooleanTrue);
        [asked addObject:@(app.processIdentifier)];
    }
    NSString *host = nil;
    id window = CopyAttr(ax, kAXFocusedWindowAttribute) ?: [CopyAttr(ax, kAXWindowsAttribute) firstObject];
    if (window) {
        // the window's document is the tab's URL (Safari and Chromium); else find the page itself
        id doc = CopyAttr((__bridge AXUIElementRef)window, kAXDocumentAttribute);
        host = doc ? HostOf(doc) : WebAreaHost((__bridge AXUIElementRef)window);
    }
    CFRelease(ax);
    return host;
}
