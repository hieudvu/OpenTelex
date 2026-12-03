//
//  KeyLog.m
//  See KeyLog.h. Lines are written on a background queue: the tap never waits for the disk.
//

#import <Cocoa/Cocoa.h>
#import <Carbon/Carbon.h>
#import "KeyLog.h"
#import <sys/stat.h>

static NSString *const kEnabledKey = @"DevKeyLog";

NSString *KeyLogFolder(void) {
    return [NSHomeDirectory() stringByAppendingPathComponent:@"Library/Logs/OpenTelex"];
}

#ifdef OPENTELEX_DEVTOOLS

bool KeyLogAvailable(void) { return true; }

static bool _enabled = true;
static dispatch_once_t _loaded;

bool KeyLogEnabled(void) {
    dispatch_once(&_loaded, ^{
        NSUserDefaults *d = NSUserDefaults.standardUserDefaults;
        _enabled = [d objectForKey:kEnabledKey] ? [d boolForKey:kEnabledKey] : true;
    });
    // a password field (or Terminal's Secure Keyboard Entry): never written down
    return _enabled && !IsSecureEventInputEnabled();
}

void KeyLogSetEnabled(bool on) {
    KeyLogEnabled(); // loaded first, so this wins
    _enabled = on;
    [NSUserDefaults.standardUserDefaults setBool:on forKey:kEnabledKey];
}

static dispatch_queue_t Queue(void) {
    static dispatch_queue_t q;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ q = dispatch_queue_create("opentelex.keylog", DISPATCH_QUEUE_SERIAL); });
    return q;
}

/// Today's file, opened for appending (on the queue).
static NSFileHandle *FileFor(NSString *day) {
    static NSFileHandle *handle;
    static NSString *openDay;
    // a cleaner app (Mole) may delete ~/Library/Logs/OpenTelex while the file is open: the
    // lines would go on into a file no longer on disk, so it is made again
    struct stat st;
    bool gone = handle && (fstat(handle.fileDescriptor, &st) != 0 || st.st_nlink == 0);
    if (handle && !gone && [openDay isEqualToString:day]) return handle;
    [handle closeAndReturnError:nil];
    handle = nil;
    NSFileManager *fm = NSFileManager.defaultManager;
    NSString *dir = KeyLogFolder();
    [fm createDirectoryAtPath:dir withIntermediateDirectories:YES attributes:@{NSFilePosixPermissions: @0700} error:nil];
    NSString *name = [NSString stringWithFormat:@"keys-%@.log", day];
    NSString *path = [dir stringByAppendingPathComponent:name];
    if (![fm fileExistsAtPath:path]) {
        [fm createFileAtPath:path contents:nil attributes:@{NSFilePosixPermissions: @0600}];
        NSDictionary *info = NSBundle.mainBundle.infoDictionary;
        NSString *head = [NSString stringWithFormat:@"# OpenTelex %@ (%@) DevTools key log. Columns: time  app  event\n"
                                                    @"# key 's' = a key typed; engine = the engine's answer (pass, or bs=<n> \"text\" [+key]);\n"
                                                    @"# sent = what was sent to the app (backspaces, text, workarounds); resume = text read around the caret\n",
                          info[@"CFBundleShortVersionString"], info[@"CFBundleVersion"]];
        [head writeToFile:path atomically:NO encoding:NSUTF8StringEncoding error:nil];
    }
    NSString *latest = [dir stringByAppendingPathComponent:@"keys-latest.log"];
    [fm removeItemAtPath:latest error:nil];
    [fm createSymbolicLinkAtPath:latest withDestinationPath:name error:nil];
    // keep a week
    for (NSString *f in [fm contentsOfDirectoryAtPath:dir error:nil]) {
        if (![f hasPrefix:@"keys-2"] || ![f hasSuffix:@".log"]) continue;
        NSDate *m = [fm attributesOfItemAtPath:[dir stringByAppendingPathComponent:f] error:nil].fileModificationDate;
        if (m && -m.timeIntervalSinceNow > 7 * 86400) [fm removeItemAtPath:[dir stringByAppendingPathComponent:f] error:nil];
    }
    handle = [NSFileHandle fileHandleForWritingAtPath:path];
    [handle seekToEndReturningOffset:nil error:nil];
    openDay = day;
    return handle;
}

void KeyLogLine(NSString *format, ...) {
    va_list args;
    va_start(args, format);
    NSString *msg = [[NSString alloc] initWithFormat:format arguments:args];
    va_end(args);
    NSDate *now = [NSDate date];
    NSString *app = NSWorkspace.sharedWorkspace.frontmostApplication.bundleIdentifier ?: @"?";
    dispatch_async(Queue(), ^{
        static NSDateFormatter *dayF, *timeF;
        if (!dayF) {
            dayF = [NSDateFormatter new];
            dayF.dateFormat = @"yyyyMMdd";
            timeF = [NSDateFormatter new];
            timeF.dateFormat = @"HH:mm:ss.SSS";
        }
        NSString *line = [NSString stringWithFormat:@"%@  %-28@  %@\n", [timeF stringFromDate:now], app, msg];
        [FileFor([dayF stringFromDate:now]) writeData:[line dataUsingEncoding:NSUTF8StringEncoding allowLossyConversion:YES] ?: NSData.data error:nil]; // (never throws: a full disk)
    });
}

NSString *KeyLogText(NSString *text) {
    if (!text) return @"(nil)";
    NSMutableString *s = [NSMutableString string];
    [text enumerateSubstringsInRange:NSMakeRange(0, text.length) options:NSStringEnumerationByComposedCharacterSequences
                          usingBlock:^(NSString *c, NSRange r, NSRange e, BOOL *stop) {
        unichar u = [c characterAtIndex:0];
        if (u == '\n' || u == '\r') [s appendString:@"⏎"];
        else if (u == '\t') [s appendString:@"⇥"];
        else if (u < 0x20 || u == 0x7F || (u >= 0x200B && u <= 0x200F) || u == 0x202F || u == 0xFEFF)
            [s appendFormat:@"\\u{%04X}", u];
        else [s appendString:c];
    }];
    return s;
}

#else

bool KeyLogAvailable(void) { return false; }
bool KeyLogEnabled(void) { return false; }
void KeyLogSetEnabled(bool on) { (void)on; }

#endif
