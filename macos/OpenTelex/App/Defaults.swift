//
//  Defaults.swift
//  Every setting's UserDefaults key and its default. The event tap reads them into the
//  Settings.h globals (OTLoadSettings); the key names are kept so existing settings carry over.
//

import Foundation

enum Defaults {
    static let values: [String: Any] = [
        "InputMethod": 1,               // Vietnamese
        "InputType": 2,                 // Simple Telex
        "SwitchKeyStatus": Int(OT_DEFAULT_SWITCH_KEY),
        "ModernOrthography": 0,
        "Spelling": 1,
        "RestoreIfInvalidWord": 1,
        "vAllowConsonantZFWJ": 1,
        "QuickTelex": 1,
        "UpperCaseFirstChar": 1,
        "vTempOffSpelling": 0,
        "vTempOffOpenKey": 0,
        "AutoCorrect": 1,
        "KeepEnglish": 1,
        "Learn": 1,
        "RegionalSpelling": 1,          // only by a neighbouring word, or a slip no one writes (nàm việc → làm việc)
        "UseSmartSwitchKey": 1,
        "RememberPerSite": 1,
        "FixRecommendBrowser": 1,
        "vFixChromiumBrowser": 0,
        "vPerformLayoutCompat": 0,
        "vOtherLanguage": 1,
        "SendKeyStepByStep": 0,
        "RunOnStartup": 1,
        "DontCheckUpdate": 0,
        "MenuBarIcon": 0,               // 0 Vi / En, 1 only while Vietnamese, 2 hidden
    ]

    /// Keys OpenKey (or an earlier OpenTelex) used that mean nothing now.
    private static let gone = ["NonFirstTime", "GrayIcon", "ShowUIOnStartup", "vShowIconOnDock",
                               "FreeMark", "CodeTable", "NSInitialToolTipDelay", "UpdateChannel",
                               "vQuickStartConsonant", "vQuickEndConsonant"]

    static func register() {
        let d = UserDefaults.standard
        d.register(defaults: values)
        gone.forEach(d.removeObject(forKey:))
    }

    /// Back to the defaults. What was learned, the remembered apps and sites, and the excluded
    /// apps stay: they have their own "Quên" buttons.
    static func reset() {
        values.keys.forEach(UserDefaults.standard.removeObject(forKey:))
    }
}
