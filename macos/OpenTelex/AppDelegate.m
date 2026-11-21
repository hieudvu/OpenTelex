//
//  AppDelegate.m
//  ModernKey
//
//  Created by Tuyen on 1/18/19.
//  Copyright © 2019 Tuyen Mai. All rights reserved.
//

#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>
#import <Cocoa/Cocoa.h>
#import <ServiceManagement/ServiceManagement.h>
#include <libproc.h>
#include <sys/proc_info.h>
#import "AppDelegate.h"
#import "ViewController.h"
#import "OpenKeyManager.h"
#import "MJAccessibilityUtils.h"
#import <Sparkle/Sparkle.h>
#import "Settings.h"

AppDelegate* appDelegate;
extern ViewController* viewController;
extern void OnInputMethodChanged(void);
extern void RequestNewSession(void);
extern void OnActiveAppChanged(void);
extern NSArray<NSArray<NSString *> *> *LearnedEntries(void);
extern void ForgetLearned(NSString *keys);

// see Settings.h
int vLanguage = 1;
int vInputType = 2; // Simple Telex 1 (OpenTelex default)
int vFreeMark = 0;
int vCheckSpelling = 1;
int vUseModernOrthography = 1;
int vQuickTelex = 0;
#define DEFAULT_SWITCH_STATUS 0x7A000206 //default option + z
int vSwitchKeyStatus = DEFAULT_SWITCH_STATUS;
int vRestoreIfWrongSpelling = 1;
int vFixRecommendBrowser = 1;
int vSendKeyStepByStep = 0;
int vUseSmartSwitchKey = 1;
int vUpperCaseFirstChar = 0;
int vAutoCorrect = 1;
int vKeepEnglish = 1;
int vLearn = 1;
int vTempOffSpelling = 0;
int vAllowConsonantZFWJ = 0;
int vQuickStartConsonant = 0;
int vQuickEndConsonant = 0;
int vOtherLanguage = 1; //new on version 2.0
int vTempOffOpenKey = 0; //new on version 2.0

int vShowIconOnDock = 0; //new on version 2.0

int vPerformLayoutCompat = 0;

//beta feature
int vFixChromiumBrowser = 0; //new on version 2.0


@interface AppDelegate () <NSMenuDelegate>

@end


@implementation AppDelegate {
    NSWindowController *_mainWC;
    NSWindowController *_aboutWC;
    
    NSStatusItem *statusItem;
    SPUStandardUpdaterController *updaterController;
    NSMenu *theMenu;
    
    NSMenuItem* menuInputMethod;
    
    NSMenuItem* mnuTelex;
    NSMenuItem* mnuSimpleTelex1;
    NSMenuItem* mnuSimpleTelex2;
    NSMenuItem* mnuAutoCorrect;
    NSMenuItem* mnuKeepEnglish;
    NSMenuItem* mnuLearn;
    NSMenu* menuLearned;
}

-(void)askPermission {
    NSAlert *alert = [[NSAlert alloc] init];
    [alert setMessageText: [NSString stringWithFormat:@"OpenKey cần bạn cấp quyền để có thể hoạt động!"]];
    [alert setInformativeText:@"Vui lòng chạy lại ứng dụng sau khi cấp quyền."];

    [alert addButtonWithTitle:@"Không"];
    [alert addButtonWithTitle:@"Cấp quyền"];

    [alert.window makeKeyAndOrderFront:nil];
    [alert.window setLevel:NSStatusWindowLevel];

    NSModalResponse res = [alert runModal];

    if (res == 1001) {
        MJAccessibilityOpenPanel();
    }

    [NSApp terminate:0];
}

- (void)applicationDidFinishLaunching:(NSNotification *)aNotification {
    appDelegate = self;
    
    [self registerSupportedNotification];
    
    //set quick tooltip
    [[NSUserDefaults standardUserDefaults] setObject: [NSNumber numberWithInt: 50]
                                              forKey: @"NSInitialToolTipDelay"];
    
    //check whether this app has been launched before that or not
    //Only check instances owned by current user (for multi-user/Fast User Switching support)
    uid_t currentUID = getuid();
    NSArray<NSRunningApplication *>* runningApps = [[NSWorkspace sharedWorkspace] runningApplications];
    pid_t myPID = [[NSProcessInfo processInfo] processIdentifier];
    BOOL alreadyRunning = NO;

    for (NSRunningApplication *app in runningApps) {
        if ([app.bundleIdentifier isEqualToString:OPENKEY_BUNDLE] &&
            app.processIdentifier != myPID) {
            pid_t pid = app.processIdentifier;
            struct proc_bsdinfo proc;
            int size = proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &proc, sizeof(proc));
            if (size == sizeof(proc) && proc.pbi_uid == currentUID) {
                alreadyRunning = YES;
                break;
            }
        }
    }

    if (alreadyRunning) {
        [NSApp terminate:nil];
        return;
    }
    
    // check if user granted Accessabilty permission
    if (!MJAccessibilityIsEnabled()) {
        [self askPermission];
        return;
    }
    
    vShowIconOnDock = (int)[[NSUserDefaults standardUserDefaults] integerForKey:@"vShowIconOnDock"];
    if (vShowIconOnDock)
        [NSApp setActivationPolicy: NSApplicationActivationPolicyRegular];
    
    if (vSwitchKeyStatus & 0x8000)
        NSBeep();

    [self createStatusBarMenu];
    
    //init
    dispatch_async(dispatch_get_main_queue(), ^{
        if (![OpenKeyManager initEventTap]) {
            [self onControlPanelSelected];
        } else {
            NSInteger showui = [[NSUserDefaults standardUserDefaults] integerForKey:@"ShowUIOnStartup"];
            if (showui == 1) {
                [self onControlPanelSelected];
            }
        }
    });
    
    //load default config if is first launch
    if ([[NSUserDefaults standardUserDefaults] boolForKey:@"NonFirstTime"] == 0) {
        [self loadDefaultConfig];
    }
    [[NSUserDefaults standardUserDefaults] setInteger:1 forKey:@"NonFirstTime"];
    
    //updates (Sparkle, appcast on GitHub Releases)
    updaterController = [[SPUStandardUpdaterController alloc] initWithStartingUpdater:YES updaterDelegate:nil userDriverDelegate:nil];
    NSInteger dontCheckUpdate = [[NSUserDefaults standardUserDefaults] integerForKey:@"DontCheckUpdate"];
    updaterController.updater.automaticallyChecksForUpdates = !dontCheckUpdate;
    
    //correct run on startup
    NSInteger val = [[NSUserDefaults standardUserDefaults] integerForKey:@"RunOnStartup"];
    [appDelegate setRunOnStartup:val];
}

- (BOOL)applicationShouldHandleReopen:(NSApplication *)sender hasVisibleWindows:(BOOL)flag {
    [self onControlPanelSelected];
    return YES;
}

- (void)applicationWillTerminate:(NSNotification *)aNotification {
    // Insert code here to tear down your application
}

-(void) createStatusBarMenu {
    NSStatusBar *statusBar = [NSStatusBar systemStatusBar];
    statusItem = [statusBar statusItemWithLength:NSVariableStatusItemLength];
    statusItem.button.image = [NSImage imageNamed:@"MenuBarVi"];
    [statusItem.button.image setTemplate:YES];
    
    theMenu = [[NSMenu alloc] initWithTitle:@""];
    [theMenu setAutoenablesItems:NO];
    
    // OpenTelex: Telex family only, Unicode only, no macros / code conversion.
    menuInputMethod = [theMenu addItemWithTitle:@"Gõ Tiếng Việt"
                                         action:@selector(onInputMethodSelected)
                                  keyEquivalent:@""];
    [theMenu addItem:[NSMenuItem separatorItem]];
    NSMenuItem* menuInputType = [theMenu addItemWithTitle:@"Kiểu gõ" action:nil keyEquivalent:@""];
    // autocorrect and keep English (engine/src/correct.rs); Backspace twice after the space undoes either
    mnuAutoCorrect = [theMenu addItemWithTitle:@"Tự sửa lỗi gõ" action:@selector(onAutoCorrectSelected) keyEquivalent:@""];
    mnuAutoCorrect.target = self;
    mnuAutoCorrect.toolTip = @"Khi bấm cách, sửa từ gõ trượt một phím: nguwowf → người. Bấm ⌫ hai lần để trả lại.";
    mnuKeepEnglish = [theMenu addItemWithTitle:@"Giữ nguyên từ tiếng Anh" action:@selector(onKeepEnglishSelected) keyEquivalent:@""];
    mnuKeepEnglish.target = self;
    mnuKeepEnglish.toolTip = @"Từ tiếng Anh gõ lẫn giữ nguyên phím đã gõ: test, issue (không thành tét, isue). Không đổi chế độ gõ.";
    // habits learned on this Mac (engine/src/learn.rs)
    mnuLearn = [theMenu addItemWithTitle:@"Học thói quen gõ" action:@selector(onLearnSelected) keyEquivalent:@""];
    mnuLearn.target = self;
    mnuLearn.toolTip = @"Một lỗi gõ bạn sửa lại ba lần sẽ được tự sửa từ đó về sau. Một từ bạn bấm ⌫ hai lần để trả lại hai lần sẽ được để nguyên (cả tên riêng như kaya). Từ có trong hai thứ tiếng (car, test) được nhớ theo từ đứng trước. Chỉ lưu trên máy này.";
    NSMenuItem* mnuLearned = [theMenu addItemWithTitle:@"Đã học" action:nil keyEquivalent:@""];
    menuLearned = [[NSMenu alloc] initWithTitle:@"Đã học"];
    menuLearned.delegate = self;
    [menuLearned setAutoenablesItems:NO];
    mnuLearned.submenu = menuLearned;
    [theMenu addItem:[NSMenuItem separatorItem]];

    [theMenu addItemWithTitle:@"Cài đặt..." action:@selector(onControlPanelSelected) keyEquivalent:@","];
    NSMenuItem* menuUpdate = [theMenu addItemWithTitle:@"Kiểm tra bản mới..." action:@selector(checkForUpdates:) keyEquivalent:@""];
    menuUpdate.target = self;
    [theMenu addItemWithTitle:@"Giới thiệu OpenTelex" action:@selector(onAboutSelected) keyEquivalent:@""];
    [theMenu addItem:[NSMenuItem separatorItem]];

    [theMenu addItemWithTitle:@"Thoát OpenTelex" action:@selector(terminate:) keyEquivalent:@"q"];

    [self setInputTypeMenu:menuInputType];

    //set menu
    [statusItem setMenu:theMenu];
    
    [self fillData];
}

-(void)loadDefaultConfig {
    vLanguage = 1; [[NSUserDefaults standardUserDefaults] setInteger:vLanguage forKey:@"InputMethod"];
    vInputType = 2; [[NSUserDefaults standardUserDefaults] setInteger:vInputType forKey:@"InputType"];
    vFreeMark = 0; [[NSUserDefaults standardUserDefaults] setInteger:vFreeMark forKey:@"FreeMark"];
    vCheckSpelling = 1; [[NSUserDefaults standardUserDefaults] setInteger:vCheckSpelling forKey:@"Spelling"];
    [[NSUserDefaults standardUserDefaults] setInteger:0 forKey:@"CodeTable"];
    vSwitchKeyStatus = DEFAULT_SWITCH_STATUS; [[NSUserDefaults standardUserDefaults] setInteger:vSwitchKeyStatus forKey:@"SwitchKeyStatus"];
    vQuickTelex = 0; [[NSUserDefaults standardUserDefaults] setInteger:vQuickTelex forKey:@"QuickTelex"];
    vUseModernOrthography = 0; [[NSUserDefaults standardUserDefaults] setInteger:vUseModernOrthography forKey:@"ModernOrthography"];
    vRestoreIfWrongSpelling = 1; [[NSUserDefaults standardUserDefaults] setInteger:vRestoreIfWrongSpelling forKey:@"RestoreIfInvalidWord"];
    vFixRecommendBrowser = 1; [[NSUserDefaults standardUserDefaults] setInteger:vFixRecommendBrowser forKey:@"FixRecommendBrowser"];
    vSendKeyStepByStep = 0;[[NSUserDefaults standardUserDefaults] setInteger:vSendKeyStepByStep forKey:@"SendKeyStepByStep"];
    vUseSmartSwitchKey = 1;[[NSUserDefaults standardUserDefaults] setInteger:vUseSmartSwitchKey forKey:@"UseSmartSwitchKey"];
    vUpperCaseFirstChar = 0;[[NSUserDefaults standardUserDefaults] setInteger:vUpperCaseFirstChar forKey:@"UpperCaseFirstChar"];
    vAutoCorrect = 1;[[NSUserDefaults standardUserDefaults] setInteger:vAutoCorrect forKey:@"AutoCorrect"];
    vKeepEnglish = 1;[[NSUserDefaults standardUserDefaults] setInteger:vKeepEnglish forKey:@"KeepEnglish"];
    vLearn = 1;[[NSUserDefaults standardUserDefaults] setInteger:vLearn forKey:@"Learn"];
    vTempOffSpelling = 0;[[NSUserDefaults standardUserDefaults] setInteger:vTempOffSpelling forKey:@"vTempOffSpelling"];
    vAllowConsonantZFWJ = 0;[[NSUserDefaults standardUserDefaults] setInteger:vAllowConsonantZFWJ forKey:@"vAllowConsonantZFWJ"];
    vQuickStartConsonant = 0;[[NSUserDefaults standardUserDefaults] setInteger:vQuickStartConsonant forKey:@"vQuickStartConsonant"];
    vQuickEndConsonant = 0;[[NSUserDefaults standardUserDefaults] setInteger:vQuickEndConsonant forKey:@"vQuickEndConsonant"];
    vOtherLanguage = 1;[[NSUserDefaults standardUserDefaults] setInteger:vOtherLanguage forKey:@"vOtherLanguage"];
    vTempOffOpenKey = 0;[[NSUserDefaults standardUserDefaults] setInteger:vTempOffOpenKey forKey:@"vTempOffOpenKey"];
    vShowIconOnDock = 0;[[NSUserDefaults standardUserDefaults] setInteger:vShowIconOnDock forKey:@"vShowIconOnDock"];
    vFixChromiumBrowser = 0;[[NSUserDefaults standardUserDefaults] setInteger:vFixChromiumBrowser forKey:@"vFixChromiumBrowser"];
    vPerformLayoutCompat = 0;[[NSUserDefaults standardUserDefaults] setInteger:vPerformLayoutCompat forKey:@"vPerformLayoutCompat"];

    [[NSUserDefaults standardUserDefaults] setInteger:1 forKey:@"GrayIcon"];
    [[NSUserDefaults standardUserDefaults] setInteger:1 forKey:@"RunOnStartup"];

    [self fillData];
    [viewController fillData];
}

-(void)setRunOnStartup:(BOOL)val {
    SMAppService *service = [SMAppService mainAppService];
    NSError *error = nil;
    if (val && service.status != SMAppServiceStatusEnabled) {
        if (![service registerAndReturnError:&error])
            NSLog(@"OpenTelex: login item register failed: %@", error);
    } else if (!val && service.status == SMAppServiceStatusEnabled) {
        if (![service unregisterAndReturnError:&error])
            NSLog(@"OpenTelex: login item unregister failed: %@", error);
    }
}

#pragma mark -Updates

-(void)checkForUpdates:(id)sender {
    if (updaterController == nil)
        updaterController = [[SPUStandardUpdaterController alloc] initWithStartingUpdater:YES updaterDelegate:nil userDriverDelegate:nil];
    [NSApp activateIgnoringOtherApps:YES];
    [updaterController checkForUpdates:sender];
}

-(void)setAutomaticallyChecksForUpdates:(BOOL)val {
    updaterController.updater.automaticallyChecksForUpdates = val;
}

-(void)setGrayIcon:(BOOL)val {
    [self fillData];
}

-(void)showIconOnDock:(BOOL)val {
    [NSApp setActivationPolicy: val ? NSApplicationActivationPolicyRegular : NSApplicationActivationPolicyAccessory];
}

#pragma mark -StatusBar menu data

- (void)setInputTypeMenu:(NSMenuItem*) parent {
    //sub for Kieu Go
    NSMenu *sub = [[NSMenu alloc] initWithTitle:@""];
    [sub setAutoenablesItems:NO];
    mnuTelex = [sub addItemWithTitle:@"Telex" action:@selector(onInputTypeSelected:) keyEquivalent:@""];
    mnuTelex.tag = 0;
    mnuSimpleTelex1 = [sub addItemWithTitle:@"Simple Telex 1" action:@selector(onInputTypeSelected:) keyEquivalent:@""];
    mnuSimpleTelex1.tag = 2;
    mnuSimpleTelex2 = [sub addItemWithTitle:@"Simple Telex 2" action:@selector(onInputTypeSelected:) keyEquivalent:@""];
    mnuSimpleTelex2.tag = 3;
    [theMenu setSubmenu:sub forItem:parent];
}

- (void) fillData {
    //fill data
    NSInteger intInputMethod = [[NSUserDefaults standardUserDefaults] integerForKey:@"InputMethod"];
    if (intInputMethod == 1) {
        [menuInputMethod setState:NSControlStateValueOn];
    } else {
        [menuInputMethod setState:NSControlStateValueOff];
    }
    // Vi / En template icons (assets/app-icon/Assets.xcassets), tinted by the system on 15/26/27
    NSImage *icon = [NSImage imageNamed:(intInputMethod == 1 ? @"MenuBarVi" : @"MenuBarEn")];
    [icon setTemplate:YES];
    statusItem.button.image = icon;
    statusItem.button.alternateImage = nil;
    vLanguage = (int)intInputMethod;
    
    NSInteger intInputType = [[NSUserDefaults standardUserDefaults] integerForKey:@"InputType"];
    if (intInputType < 0 || intInputType == 1 || intInputType > 3) { // VNI dropped -> Simple Telex 1
        intInputType = 2;
        [[NSUserDefaults standardUserDefaults] setInteger:intInputType forKey:@"InputType"];
    }
    [mnuTelex setState:NSControlStateValueOff];
    [mnuSimpleTelex1 setState:NSControlStateValueOff];
    [mnuSimpleTelex2 setState:NSControlStateValueOff];
    if (intInputType == 0) {
        [mnuTelex setState:NSControlStateValueOn];
    } else if (intInputType == 2) {
        [mnuSimpleTelex1 setState:NSControlStateValueOn];
    } else if (intInputType == 3) {
        [mnuSimpleTelex2 setState:NSControlStateValueOn];
    }
    vInputType = (int)intInputType;
    
    NSInteger intSwitchKeyStatus = [[NSUserDefaults standardUserDefaults] integerForKey:@"SwitchKeyStatus"];
    vSwitchKeyStatus = (int)intSwitchKeyStatus;
    if (vSwitchKeyStatus == 0)
        vSwitchKeyStatus = DEFAULT_SWITCH_STATUS;
    
    // added after the first release: on until turned off (same as OpenKeyInit)
    id autoCorrect = [[NSUserDefaults standardUserDefaults] objectForKey:@"AutoCorrect"];
    vAutoCorrect = autoCorrect ? (int)[autoCorrect integerValue] : 1;
    id keepEnglish = [[NSUserDefaults standardUserDefaults] objectForKey:@"KeepEnglish"];
    vKeepEnglish = keepEnglish ? (int)[keepEnglish integerValue] : 1;
    [mnuAutoCorrect setState:vAutoCorrect ? NSControlStateValueOn : NSControlStateValueOff];
    [mnuKeepEnglish setState:vKeepEnglish ? NSControlStateValueOn : NSControlStateValueOff];
    id learn = [[NSUserDefaults standardUserDefaults] objectForKey:@"Learn"];
    vLearn = learn ? (int)[learn integerValue] : 1;
    [mnuLearn setState:vLearn ? NSControlStateValueOn : NSControlStateValueOff];

    //
    NSInteger intRunOnStartup = [[NSUserDefaults standardUserDefaults] integerForKey:@"RunOnStartup"];
    [self setRunOnStartup:intRunOnStartup ? YES : NO];

}

-(void)onAutoCorrectSelected {
    vAutoCorrect = !vAutoCorrect;
    [[NSUserDefaults standardUserDefaults] setInteger:vAutoCorrect forKey:@"AutoCorrect"];
    [mnuAutoCorrect setState:vAutoCorrect ? NSControlStateValueOn : NSControlStateValueOff];
}

-(void)onLearnSelected {
    vLearn = !vLearn;
    [[NSUserDefaults standardUserDefaults] setInteger:vLearn forKey:@"Learn"];
    [mnuLearn setState:vLearn ? NSControlStateValueOn : NSControlStateValueOff];
}

/** The "Đã học" submenu, filled each time it opens: one row per habit in use; a click forgets it. */
-(void)menuNeedsUpdate:(NSMenu *)menu {
    if (menu != menuLearned) return;
    [menu removeAllItems];
    NSUInteger shown = 0;
    for (NSArray<NSString *> *e in LearnedEntries()) {
        if (e[3].integerValue < 3) continue; // still learning
        NSString *title = [e[1] isEqualToString:@"f"]
            ? [NSString stringWithFormat:@"%@ → %@", e[0], e[2]]
            : [e[1] isEqualToString:@"k"]
            ? [NSString stringWithFormat:@"%@ — giữ đúng phím gõ", e[0]]
            : [NSString stringWithFormat:@"%@ — không tự sửa", e[0]];
        NSMenuItem *item = [menu addItemWithTitle:title action:@selector(onForgetLearned:) keyEquivalent:@""];
        item.target = self;
        item.representedObject = e[0];
        item.toolTip = @"Bấm để quên";
        if (++shown == 40) break;
    }
    if (shown == 0) {
        [menu addItemWithTitle:@"Chưa học được gì" action:nil keyEquivalent:@""].enabled = NO;
        return;
    }
    [menu addItem:[NSMenuItem separatorItem]];
    NSMenuItem *all = [menu addItemWithTitle:@"Quên tất cả" action:@selector(onForgetLearned:) keyEquivalent:@""];
    all.target = self;
}

-(void)onForgetLearned:(NSMenuItem *)sender {
    ForgetLearned(sender.representedObject); // nil: everything
}

-(void)onKeepEnglishSelected {
    vKeepEnglish = !vKeepEnglish;
    [[NSUserDefaults standardUserDefaults] setInteger:vKeepEnglish forKey:@"KeepEnglish"];
    [mnuKeepEnglish setState:vKeepEnglish ? NSControlStateValueOn : NSControlStateValueOff];
}

-(void)onImputMethodChanged:(BOOL)willNotify {
    NSInteger intInputMethod = [[NSUserDefaults standardUserDefaults] integerForKey:@"InputMethod"];
    if (intInputMethod == 0)
        intInputMethod = 1;
    else
        intInputMethod = 0;
    vLanguage = (int)intInputMethod;
    [[NSUserDefaults standardUserDefaults] setInteger:intInputMethod forKey:@"InputMethod"];

    [self fillData];
    [viewController fillData];
    
    if (willNotify)
        OnInputMethodChanged();
}

#pragma mark -StatusBar menu action
- (void)onInputMethodSelected {
    [self onImputMethodChanged:YES];
}

- (void)onInputTypeSelected:(id)sender {
    NSMenuItem *menuItem = (NSMenuItem*) sender;
    [self onInputTypeSelectedIndex:(int)menuItem.tag];
}

- (void)onInputTypeSelectedIndex:(int)index {
    if (index < 0 || index == 1 || index > 3) index = 2; // VNI dropped
    [[NSUserDefaults standardUserDefaults] setInteger:index forKey:@"InputType"];
    vInputType = index;
    [self fillData];
    [viewController fillData];
}

-(void) onControlPanelSelected {
    if (_mainWC == nil) {
        _mainWC = [[NSStoryboard storyboardWithName:@"Main" bundle:nil] instantiateControllerWithIdentifier:@"OpenKey"];
    }
    //[OpenKeyManager showDockIcon:YES];
    if ([_mainWC.window isVisible]) {
        return;
    }
    [_mainWC.window makeKeyAndOrderFront:nil];
    [_mainWC.window setLevel:NSFloatingWindowLevel];
}

-(void) onAboutSelected {
    if (_aboutWC == nil) {
        _aboutWC = [[NSStoryboard storyboardWithName:@"Main" bundle:nil] instantiateControllerWithIdentifier:@"AboutWindow"];
    }
    //[OpenKeyManager showDockIcon:YES];
    if ([_aboutWC.window isVisible])
        return;

    [_aboutWC.window makeKeyAndOrderFront:nil];
    [_aboutWC.window setLevel:NSFloatingWindowLevel];
}

#pragma mark -Short key event
-(void)onSwitchLanguage {
    [self onInputMethodSelected];
    [viewController fillData];
}

#pragma mark Reset OpenKey after mac computer awake
-(void)receiveWakeNote: (NSNotification*)note {
    [OpenKeyManager initEventTap];
}

-(void)receiveSleepNote: (NSNotification*)note {
    [OpenKeyManager stopEventTap];
}

-(void)receiveActiveSpaceChanged: (NSNotification*)note {
    RequestNewSession();
}

-(void)activeAppChanged: (NSNotification*)note {
    if (vUseSmartSwitchKey && [OpenKeyManager isInited]) {
        OnActiveAppChanged();
    }
}

-(void)registerSupportedNotification {
    [[[NSWorkspace sharedWorkspace] notificationCenter] addObserver: self
                                                           selector: @selector(receiveWakeNote:)
                                                               name: NSWorkspaceDidWakeNotification object: NULL];
    
    [[[NSWorkspace sharedWorkspace] notificationCenter] addObserver: self
                                                           selector: @selector(receiveSleepNote:)
                                                               name: NSWorkspaceWillSleepNotification object: NULL];
    
    [[[NSWorkspace sharedWorkspace] notificationCenter] addObserver: self
                                                           selector: @selector(receiveActiveSpaceChanged:)
                                                               name: NSWorkspaceActiveSpaceDidChangeNotification object: NULL];
    
    [[[NSWorkspace sharedWorkspace] notificationCenter] addObserver: self
                                                           selector: @selector(activeAppChanged:)
                                                               name: NSWorkspaceDidActivateApplicationNotification object: NULL];
}
@end
