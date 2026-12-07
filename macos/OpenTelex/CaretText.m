//
//  CaretText.m
//

#import "CaretText.h"
#import <ApplicationServices/ApplicationServices.h>

/// `e` is an AXUIElement, passed as an object so ARC keeps it alive for the call (a bare
/// AXUIElementRef is not retained: its element could be gone by the time it was asked).
static id CopyAttr(id e, CFStringRef name) {
    CFTypeRef v = NULL;
    if (AXUIElementCopyAttributeValue((__bridge AXUIElementRef)e, name, &v) != kAXErrorSuccess) return nil;
    return CFBridgingRelease(v);
}

/// The attribute if it is text: another app may answer with anything.
static NSString *CopyText(id e, CFStringRef name) {
    id v = CopyAttr(e, name);
    return [v isKindOfClass:[NSString class]] ? v : nil;
}

BOOL ReadTextAroundCaret(NSString **before, NSString **after) {
    *before = nil;
    *after = nil;
    id system = CFBridgingRelease(AXUIElementCreateSystemWide());
    AXUIElementSetMessagingTimeout((__bridge AXUIElementRef)system, 0.05);
    id focused = CopyAttr(system, kAXFocusedUIElementAttribute);
    if (!focused) return NO;
    AXUIElementSetMessagingTimeout((__bridge AXUIElementRef)focused, 0.05);

    NSString *role = CopyText(focused, kAXRoleAttribute);
    NSString *subrole = CopyText(focused, kAXSubroleAttribute);
    if ([subrole isEqualToString:(__bridge NSString *)kAXSecureTextFieldSubrole]) return NO;
    if (![role isEqualToString:(__bridge NSString *)kAXTextFieldRole] &&
        ![role isEqualToString:(__bridge NSString *)kAXTextAreaRole] &&
        ![role isEqualToString:(__bridge NSString *)kAXComboBoxRole] &&
        ![role isEqualToString:@"AXSearchField"]) return NO;

    id rangeValue = CopyAttr(focused, kAXSelectedTextRangeAttribute);
    CFRange caret;
    if (!rangeValue || CFGetTypeID((__bridge CFTypeRef)rangeValue) != AXValueGetTypeID() || !AXValueGetValue((__bridge AXValueRef)rangeValue, kAXValueTypeCFRange, &caret) || caret.length != 0 || caret.location < 0)
        return NO;

    id count = CopyAttr(focused, kAXNumberOfCharactersAttribute);
    CFIndex total = [count isKindOfClass:[NSNumber class]] ? [count integerValue] : -1;
    // an empty field: some apps (Electron, web views) report its grey placeholder ("Ask
    // anything…") as its text, which would look like a word right after the cursor
    if (total == 0) {
        *before = @"";
        *after = @"";
        return YES;
    }
    // a web editor marked empty: its text is the hint (Zalo: "Nhập @, tin nhắn tới Vy" as the
    // value, the cursor after "Vy", no description; only the "empty" class tells). A key then
    // went on the name: "HIỀN" + e gave "ÈNe", "than" + j stayed "thanj".
    id classes = CopyAttr(focused, CFSTR("AXDOMClassList"));
    if ([classes isKindOfClass:[NSArray class]]) {
        for (id c in (NSArray *)classes) {
            if ([c isKindOfClass:[NSString class]] &&
                ([c isEqualToString:@"empty"] || [c isEqualToString:@"is-empty"] || [c isEqualToString:@"is-editor-empty"])) {
                *before = @"";
                *after = @"";
                return YES;
            }
        }
    }
    // (Orca and other web views put the hint in the value and repeat it as the description:
    // "Ask anything, @ to mention files, / for commands" with no placeholder attribute)
    NSCharacterSet *blank = [NSCharacterSet whitespaceAndNewlineCharacterSet];
    // (also when the field gives no character count: the hint can still be its value)
    NSString *value = total <= 2000 ? CopyAttr(focused, kAXValueAttribute) : nil;
    // a value longer or shorter than the count the field gives: the cursor is counted in
    // other units than the text (Orca counts an image chip as one, its value spells it
    // "Image #1"), so the text around it can't be found
    if ([value isKindOfClass:[NSString class]] && total > 0 && (CFIndex)value.length != total) return NO;
    if ([value isKindOfClass:[NSString class]] && value.length <= 2000) {
        NSString *shown = [value stringByTrimmingCharactersInSet:blank];
        for (NSString *name in @[@"AXPlaceholderValue", (__bridge NSString *)kAXDescriptionAttribute,
                                 (__bridge NSString *)kAXTitleAttribute, (__bridge NSString *)kAXHelpAttribute]) {
            NSString *hint = CopyAttr(focused, (__bridge CFStringRef)name);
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
        if (AXUIElementCopyParameterizedAttributeValue((__bridge AXUIElementRef)focused, kAXStringForRangeParameterizedAttribute, param, &s) == kAXErrorSuccess)
            text = CFBridgingRelease(s);
        CFRelease(param);
    }
    if (![text isKindOfClass:[NSString class]]) {
        // no ranged reads: the whole value, if it is not huge
        NSString *value = CopyAttr(focused, kAXValueAttribute);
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
