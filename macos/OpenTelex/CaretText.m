//
//  CaretText.m
//

#import "CaretText.h"
#import <ApplicationServices/ApplicationServices.h>

static id CopyAttr(AXUIElementRef e, CFStringRef name) {
    CFTypeRef v = NULL;
    if (AXUIElementCopyAttributeValue(e, name, &v) != kAXErrorSuccess) return nil;
    return CFBridgingRelease(v);
}

BOOL ReadTextAroundCaret(NSString **before, NSString **after) {
    *before = nil;
    *after = nil;
    AXUIElementRef system = AXUIElementCreateSystemWide();
    AXUIElementSetMessagingTimeout(system, 0.05);
    id focused = CopyAttr(system, kAXFocusedUIElementAttribute);
    CFRelease(system);
    if (!focused) return NO;
    AXUIElementRef field = (__bridge AXUIElementRef)focused;
    AXUIElementSetMessagingTimeout(field, 0.05);

    NSString *role = CopyAttr(field, kAXRoleAttribute);
    NSString *subrole = CopyAttr(field, kAXSubroleAttribute);
    if ([subrole isEqualToString:(__bridge NSString *)kAXSecureTextFieldSubrole]) return NO;
    if (![role isEqualToString:(__bridge NSString *)kAXTextFieldRole] &&
        ![role isEqualToString:(__bridge NSString *)kAXTextAreaRole] &&
        ![role isEqualToString:(__bridge NSString *)kAXComboBoxRole] &&
        ![role isEqualToString:@"AXSearchField"]) return NO;

    id rangeValue = CopyAttr(field, kAXSelectedTextRangeAttribute);
    CFRange caret;
    if (!rangeValue || !AXValueGetValue((__bridge AXValueRef)rangeValue, kAXValueTypeCFRange, &caret) || caret.length != 0)
        return NO;

    NSNumber *count = CopyAttr(field, kAXNumberOfCharactersAttribute);
    CFIndex total = count ? count.integerValue : -1;
    // an empty field: some apps (Electron, web views) report its grey placeholder ("Ask
    // anything…") as its text, which would look like a word right after the cursor
    if (total == 0) {
        *before = @"";
        *after = @"";
        return YES;
    }
    // (Orca and other web views put the hint in the value and repeat it as the description:
    // "Ask anything, @ to mention files, / for commands" with no placeholder attribute)
    NSCharacterSet *blank = [NSCharacterSet whitespaceAndNewlineCharacterSet];
    // (also when the field gives no character count: the hint can still be its value)
    NSString *value = total <= 2000 ? CopyAttr(field, kAXValueAttribute) : nil;
    if ([value isKindOfClass:[NSString class]] && value.length <= 2000) {
        NSString *shown = [value stringByTrimmingCharactersInSet:blank];
        for (NSString *name in @[@"AXPlaceholderValue", (__bridge NSString *)kAXDescriptionAttribute,
                                 (__bridge NSString *)kAXTitleAttribute, (__bridge NSString *)kAXHelpAttribute]) {
            NSString *hint = CopyAttr(field, (__bridge CFStringRef)name);
            if (shown.length == 0 || ([hint isKindOfClass:[NSString class]] &&
                                      [[hint stringByTrimmingCharactersInSet:blank] isEqualToString:shown])) {
                *before = @"";
                *after = @"";
                return YES;
            }
        }
    }
    CFIndex start = MAX(0, caret.location - 64);
    NSString *text = nil;
    if (total >= caret.location) {
        CFRange want = CFRangeMake(start, MIN(total, caret.location + 32) - start);
        AXValueRef param = AXValueCreate(kAXValueTypeCFRange, &want);
        CFTypeRef s = NULL;
        if (AXUIElementCopyParameterizedAttributeValue(field, kAXStringForRangeParameterizedAttribute, param, &s) == kAXErrorSuccess)
            text = CFBridgingRelease(s);
        CFRelease(param);
    }
    if (![text isKindOfClass:[NSString class]]) {
        // no ranged reads: the whole value, if it is not huge
        NSString *value = CopyAttr(field, kAXValueAttribute);
        if (![value isKindOfClass:[NSString class]] || value.length > 200000 || (NSUInteger)caret.location > value.length) return NO;
        NSUInteger end = MIN(value.length, (NSUInteger)caret.location + 32);
        text = [value substringWithRange:NSMakeRange(start, end - start)];
    }
    NSUInteger split = (NSUInteger)(caret.location - start);
    if (split > text.length) return NO;
    // decomposed text (e + ◌̂ + ◌́) would not line up with the keys sent back
    if (![text isEqualToString:text.precomposedStringWithCanonicalMapping]) return NO;
    *before = [text substringToIndex:split];
    *after = [text substringFromIndex:split];
    return YES;
}
