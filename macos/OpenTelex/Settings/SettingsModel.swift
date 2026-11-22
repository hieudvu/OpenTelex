//
//  SettingsModel.swift
//  The settings the window shows. Each one is a global the event tap reads (Settings.h) and a
//  key in UserDefaults; the engine picks changes up before the next key (EventTap.m).
//

import AppKit
import Combine
import ServiceManagement
import UniformTypeIdentifiers

enum InputType: Int32, CaseIterable, Identifiable {
    case simpleTelex1 = 2, telex = 0, simpleTelex2 = 3
    var id: Int32 { rawValue }
    var title: String {
        switch self {
        case .simpleTelex1: "Simple Telex"
        case .telex: "Telex"
        case .simpleTelex2: "Simple Telex 2"
        }
    }
    var detail: String {
        switch self {
        case .simpleTelex1: "w chỉ thêm móc khi đứng sau a, o, u. Gõ “www”, “wifi” không bị đổi."
        case .telex: "Đầy đủ: w đứng riêng thành ư, [ và ] thành ơ và ư."
        case .simpleTelex2: "Như Telex nhưng [ và ] giữ nguyên."
        }
    }
}

/// One learned habit (engine/src/learn.rs), as the list shows it.
struct LearnedEntry: Identifiable, Hashable {
    let keys: String
    let kind: String
    let word: String
    var id: String { keys }
    var title: String {
        switch kind {
        case "f": "\(keys) → \(word)"
        case "k": keys
        default: keys
        }
    }
    var detail: String {
        switch kind {
        case "f": "Tự sửa lỗi gõ quen tay"
        case "k": "Giữ đúng phím đã gõ"
        default: "Không tự sửa"
        }
    }
}

/// One app or site whose Vietnamese / English is remembered (EventTap.m, engine/src/app_memory.rs).
struct RememberedEntry: Identifiable, Hashable {
    let key: String          // "bundle id" or "bundle id|host"
    let vietnamese: Bool
    var id: String { key }
    var bundleId: String { String(key.split(separator: "|", maxSplits: 1).first ?? "") }
    var host: String? { key.contains("|") ? String(key.split(separator: "|", maxSplits: 1)[1]) : nil }
    var appName: String { OpenTelex.appName(bundleId) }
    var title: String { host ?? appName }
}

@MainActor
final class SettingsModel: ObservableObject {
    static let shared = SettingsModel()

    private let defaults = UserDefaults.standard
    private var loading = false
    private var observer: NSObjectProtocol?

    // General
    @Published var vietnamese = true { didSet { if !loading && vietnamese != (vLanguage == 1) { OTSetLanguage(vietnamese ? 1 : 0) } } }
    @Published var switchKey: Int32 = 0 { didSet { if !loading { setSwitchKey(switchKey) } } }
    @Published var beep = false { didSet { if !loading { setSwitchKey(beep ? switchKey | 0x8000 : switchKey & ~0x8000) } } }
    @Published var openAtLogin = true {
        didSet {
            guard !loading else { return }
            Settings.setOpenAtLogin(openAtLogin)
        }
    }
    @Published var checkUpdates = true {
        didSet {
            guard !loading else { return }
            defaults.set(checkUpdates ? 0 : 1, forKey: "DontCheckUpdate")
            AppDelegate.shared?.updater.updater.automaticallyChecksForUpdates = checkUpdates
        }
    }
    @Published var accessibility = AXIsProcessTrusted()
    /// 0 Vi / En, 1 only while typing Vietnamese, 2 hidden
    @Published var menuBarIcon = 0 {
        didSet {
            guard !loading else { return }
            defaults.set(menuBarIcon, forKey: "MenuBarIcon")
            Settings.changed()
        }
    }

    // Typing
    @Published var inputType: InputType = .simpleTelex1 { didSet { if !loading { Settings.setInputType(inputType.rawValue) } } }
    @Published var modernTone = false { didSet { store(modernTone, "ModernOrthography") { vUseModernOrthography = $0 } } }
    @Published var spellCheck = true { didSet { store(spellCheck, "Spelling") { vCheckSpelling = $0; OnSpellCheckingChanged() } } }
    @Published var restoreInvalid = true { didSet { store(restoreInvalid, "RestoreIfInvalidWord") { vRestoreIfWrongSpelling = $0 } } }
    @Published var allowZFWJ = true { didSet { store(allowZFWJ, "vAllowConsonantZFWJ") { vAllowConsonantZFWJ = $0 } } }
    @Published var quickTelex = true { didSet { store(quickTelex, "QuickTelex") { vQuickTelex = $0 } } }
    @Published var upperFirst = true { didSet { store(upperFirst, "UpperCaseFirstChar") { vUpperCaseFirstChar = $0 } } }
    @Published var tempOffSpelling = false { didSet { store(tempOffSpelling, "vTempOffSpelling") { vTempOffSpelling = $0 } } }
    @Published var tempOffEngine = false { didSet { store(tempOffEngine, "vTempOffOpenKey") { vTempOffOpenKey = $0 } } }

    // Autocorrect and learning
    @Published var autoCorrect = true { didSet { store(autoCorrect, "AutoCorrect") { vAutoCorrect = $0 } } }
    @Published var keepEnglish = true { didSet { store(keepEnglish, "KeepEnglish") { vKeepEnglish = $0 } } }
    @Published var learn = true { didSet { store(learn, "Learn") { vLearn = $0 } } }
    @Published var regionalSpelling = false { didSet { store(regionalSpelling, "RegionalSpelling") { vRegionalSpelling = $0 } } }
    @Published var learned: [LearnedEntry] = []

    // Apps
    @Published var rememberPerApp = true { didSet { store(rememberPerApp, "UseSmartSwitchKey") { vUseSmartSwitchKey = $0 } } }
    @Published var rememberPerSite = true { didSet { store(rememberPerSite, "RememberPerSite") { vRememberPerSite = $0 } } }
    @Published var remembered: [RememberedEntry] = []
    @Published var excludedApps: [String] = []

    // Compatibility
    @Published var fixSuggestions = true { didSet { store(fixSuggestions, "FixRecommendBrowser") { vFixRecommendBrowser = $0 } } }
    @Published var fixChromium = false { didSet { store(fixChromium, "vFixChromiumBrowser") { vFixChromiumBrowser = $0 } } }
    @Published var layoutCompat = false { didSet { store(layoutCompat, "vPerformLayoutCompat") { vPerformLayoutCompat = $0 } } }
    @Published var offWithOtherInputSource = true { didSet { store(offWithOtherInputSource, "vOtherLanguage") { vOtherLanguage = $0 } } }
    @Published var stepByStep = false { didSet { store(stepByStep, "SendKeyStepByStep") { vSendKeyStepByStep = $0 } } }


    private init() {
        load()
        observer = NotificationCenter.default.addObserver(forName: .openTelexSettingsChanged, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.load() }
        }
    }

    /// Read everything back from the globals (they are the truth while the app runs).
    func load() {
        loading = true
        defer { loading = false }
        vietnamese = vLanguage == 1
        switchKey = vSwitchKeyStatus & ~0x8000
        beep = vSwitchKeyStatus & 0x8000 != 0
        openAtLogin = SMAppService.mainApp.status == .enabled
        checkUpdates = defaults.integer(forKey: "DontCheckUpdate") == 0
        accessibility = AXIsProcessTrusted()
        menuBarIcon = defaults.integer(forKey: "MenuBarIcon")
        inputType = InputType(rawValue: vInputType) ?? .simpleTelex1
        modernTone = vUseModernOrthography != 0
        spellCheck = vCheckSpelling != 0
        restoreInvalid = vRestoreIfWrongSpelling != 0
        allowZFWJ = vAllowConsonantZFWJ != 0
        quickTelex = vQuickTelex != 0
        upperFirst = vUpperCaseFirstChar != 0
        tempOffSpelling = vTempOffSpelling != 0
        tempOffEngine = vTempOffOpenKey != 0
        autoCorrect = vAutoCorrect != 0
        keepEnglish = vKeepEnglish != 0
        learn = vLearn != 0
        regionalSpelling = vRegionalSpelling != 0
        rememberPerApp = vUseSmartSwitchKey != 0
        rememberPerSite = vRememberPerSite != 0
        excludedApps = defaults.stringArray(forKey: "ExcludedApps") ?? []
        reloadRemembered()
        fixSuggestions = vFixRecommendBrowser != 0
        fixChromium = vFixChromiumBrowser != 0
        layoutCompat = vPerformLayoutCompat != 0
        offWithOtherInputSource = vOtherLanguage != 0
        stepByStep = vSendKeyStepByStep != 0
        reloadLearned()
    }

    private func store(_ on: Bool, _ key: String, _ apply: (Int32) -> Void) {
        guard !loading else { return }
        let v: Int32 = on ? 1 : 0
        apply(v)
        defaults.set(Int(v), forKey: key)
    }

    private func setSwitchKey(_ status: Int32) {
        vSwitchKeyStatus = status
        defaults.set(Int(status), forKey: "SwitchKeyStatus")
    }

    /// A new switch key from the recorder (keeps the beep bit).
    func recordSwitchKey(_ status: Int32) {
        switchKey = status & ~0x8000
        setSwitchKey(switchKey | (beep ? 0x8000 : 0))
    }

    func refreshAccessibility() {
        let now = AXIsProcessTrusted()
        if now != accessibility { accessibility = now }
    }

    func reloadLearned() {
        learned = LearnedEntries().compactMap { e in
            guard e.count >= 4, let points = Int(e[3]), points >= 3 else { return nil } // still learning
            return LearnedEntry(keys: e[0], kind: e[1], word: e[2])
        }
    }

    func forget(_ entry: LearnedEntry?) {
        ForgetLearned(entry?.keys)
        reloadLearned()
    }

    static let systemProcesses: Set<String> = [
        "com.apple.loginwindow", "com.apple.UserNotificationCenter", "com.apple.notificationcenterui",
        "com.apple.controlcenter", "com.apple.dock", "com.apple.systemuiserver", "com.apple.Spotlight",
        "com.apple.SecurityAgent", "com.apple.coreservices.uiagent", "com.apple.WindowManager",
    ]

    func reloadRemembered() {
        remembered = RememberedEntries().compactMap { e in
            guard e.count == 2, !e[0].isEmpty else { return nil }
            let entry = RememberedEntry(key: e[0], vietnamese: e[1] == "1")
            // only apps on this Mac (an old "UnknownApp" or a removed app means nothing here),
            // and no system pieces the person never types in as an app (login window, alerts)
            if Self.systemProcesses.contains(entry.bundleId) { return nil }
            return appURL(entry.bundleId) == nil ? nil : entry
        }
        // sites first, then apps; each by name
        .sorted { ($0.host == nil ? 1 : 0, $0.title.lowercased()) < ($1.host == nil ? 1 : 0, $1.title.lowercased()) }
    }

    func setRemembered(_ entry: RememberedEntry, _ vietnamese: Bool) {
        SetRemembered(entry.key, vietnamese)
        reloadRemembered()
    }

    /// Forget one app or site, or everything (nil).
    func forgetRemembered(_ entry: RememberedEntry?) {
        if let entry {
            ForgetRemembered(entry.key)
        } else {
            for e in remembered { ForgetRemembered(e.key) }
        }
        reloadRemembered()
    }

    func setExcluded(_ bundleId: String, _ on: Bool) {
        var list = excludedApps.filter { $0 != bundleId }
        if on { list.append(bundleId) }
        excludedApps = list
        defaults.set(list, forKey: "ExcludedApps")
        RefreshFrontApp()
    }

    func chooseExcludedApp() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.application]
        panel.directoryURL = URL(fileURLWithPath: "/Applications")
        panel.allowsMultipleSelection = true
        panel.prompt = "Thêm"
        guard panel.runModal() == .OK else { return }
        for url in panel.urls {
            if let id = Bundle(url: url)?.bundleIdentifier, id != Bundle.main.bundleIdentifier {
                setExcluded(id, true)
            }
        }
    }

    func resetToDefaults() {
        Settings.resetToDefaults()
        load()
    }

    func checkForUpdatesNow() {
        AppDelegate.shared?.checkForUpdates()
    }

    var lastUpdateCheck: Date? { AppDelegate.shared?.updater.updater.lastUpdateCheckDate }
}

/// "⌥Z", "⌃⇧": how a switch key status (Settings.h) reads.
func switchKeyTitle(_ status: Int32) -> String {
    var s = ""
    if status & 0x100 != 0 { s += "⌃" }
    if status & 0x200 != 0 { s += "⌥" }
    if status & 0x800 != 0 { s += "⇧" }
    if status & 0x400 != 0 { s += "⌘" }
    let code = status & 0xFF
    if code != 0xFE {
        let ch = UInt32(bitPattern: status >> 24) & 0xFF
        switch code {
        case 49: s += "Space"
        case 36: s += "↩"
        case 48: s += "⇥"
        default:
            if ch > 32, let scalar = Unicode.Scalar(ch) {
                s += String(Character(scalar)).uppercased()
            } else {
                s += "#\(code)"
            }
        }
    }
    return s.isEmpty ? "Chưa đặt" : s
}
