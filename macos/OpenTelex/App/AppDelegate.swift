//
//  AppDelegate.swift
//  Starts OpenTelex: settings, the event tap (once Accessibility is allowed), the menu bar
//  item, updates, and the notifications that tell the tap which app is in front.
//

import AppKit
import ServiceManagement
import Sparkle

extension Notification.Name {
    /// The settings globals changed (menu, hot key, the front app or site, the settings window).
    static let openTelexSettingsChanged = Notification.Name("OTSettingsChanged")
}

/// Changes to the settings globals that more than the settings window cares about.
@MainActor
enum Settings {
    static func changed() {
        NotificationCenter.default.post(name: .openTelexSettingsChanged, object: nil)
    }

    static func setInputType(_ type: Int32) {
        vInputType = InputType(rawValue: type)?.rawValue ?? InputType.simpleTelex1.rawValue
        UserDefaults.standard.set(Int(vInputType), forKey: "InputType")
        changed()
    }

    static func setOpenAtLogin(_ on: Bool) {
        UserDefaults.standard.set(on ? 1 : 0, forKey: "RunOnStartup")
        let service = SMAppService.mainApp
        do {
            if on, service.status != .enabled { try service.register() }
            if !on, service.status == .enabled { try service.unregister() }
        } catch {
            NSLog("OpenTelex: login item: \(error)")
        }
    }

    static func resetToDefaults() {
        Defaults.reset()
        OTLoadSettings()
        RequestNewSession()
        setOpenAtLogin(UserDefaults.standard.integer(forKey: "RunOnStartup") != 0)
        AppDelegate.shared?.updater.updater.automaticallyChecksForUpdates = true
        changed()
    }
}

/// vLanguage changed in the event tap (hot key, the front app or site, OTSetLanguage).
@_cdecl("OTLanguageDidChange")
func languageDidChange() {
    MainActor.assumeIsolated {
        UserDefaults.standard.set(Int(vLanguage), forKey: "InputMethod")
        Settings.changed()
    }
}

@main
@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    static private(set) weak var shared: AppDelegate?

    private(set) var updater: SPUStandardUpdaterController!
    private var statusMenu: StatusMenu?
    private var permissionTimer: Timer?
    private var siteTimer: Timer?

    static func main() {
        let app = NSApplication.shared
        let delegate = AppDelegate()
        app.delegate = delegate
        withExtendedLifetime(delegate) { app.run() }
    }

    func applicationWillFinishLaunching(_ notification: Notification) {
        AppDelegate.shared = self
        NSApp.mainMenu = MainMenu.make(target: self)
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        // one OpenTelex per person
        let me = NSRunningApplication.current
        if NSRunningApplication.runningApplications(withBundleIdentifier: Bundle.main.bundleIdentifier ?? "")
            .contains(where: { $0.processIdentifier != me.processIdentifier }) {
            NSApp.terminate(nil)
            return
        }

        Defaults.register()
        OTLoadSettings()

        updater = SPUStandardUpdaterController(startingUpdater: true, updaterDelegate: nil, userDriverDelegate: nil)
        updater.updater.automaticallyChecksForUpdates = UserDefaults.standard.integer(forKey: "DontCheckUpdate") == 0
        Settings.setOpenAtLogin(UserDefaults.standard.integer(forKey: "RunOnStartup") != 0)

        statusMenu = StatusMenu()
        watchWorkspace()
        startTyping()
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        showSettings()
        return true
    }

    // MARK: Accessibility and the event tap

    /// Start the tap; without Accessibility, ask once and start as soon as it is allowed.
    private func startTyping() {
        if AXIsProcessTrusted() {
            if !OTEventTapStart() { showSettings() }
            startSiteChecks()
            return
        }
        let alert = NSAlert()
        alert.messageText = "OpenTelex cần quyền Trợ năng để gõ được tiếng Việt."
        alert.informativeText = "Bật OpenTelex trong Cài đặt hệ thống › Quyền riêng tư & Bảo mật › Trợ năng. OpenTelex sẽ bắt đầu ngay khi được cấp quyền."
        alert.addButton(withTitle: "Mở Cài đặt hệ thống")
        alert.addButton(withTitle: "Để sau")
        NSApp.activate()
        if alert.runModal() == .alertFirstButtonReturn {
            let prompt = kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String
            _ = AXIsProcessTrustedWithOptions([prompt: true] as CFDictionary)
        }
        permissionTimer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] timer in
            MainActor.assumeIsolated {
                guard AXIsProcessTrusted() else { return }
                timer.invalidate()
                self?.permissionTimer = nil
                self?.startTyping()
            }
        }
    }

    /// A browser can change tabs without any key reaching the tap: look once a second while
    /// one is in front (EventTap.m does nothing for other apps).
    private func startSiteChecks() {
        guard siteTimer == nil else { return }
        siteTimer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { _ in
            MainActor.assumeIsolated { if OTEventTapRunning() { CheckFrontSite() } }
        }
        siteTimer?.tolerance = 0.3
    }

    private func watchWorkspace() {
        let center = NSWorkspace.shared.notificationCenter
        center.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { if AXIsProcessTrusted() { _ = OTEventTapStart() } }
        }
        center.addObserver(forName: NSWorkspace.willSleepNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { OTEventTapStop() }
        }
        center.addObserver(forName: NSWorkspace.activeSpaceDidChangeNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { RequestNewSession() }
        }
        center.addObserver(forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated {
                guard OTEventTapRunning() else { return }
                if vUseSmartSwitchKey != 0 { OnActiveAppChanged() } else { RefreshFrontApp() } // excluded apps
            }
        }
    }

    // MARK: Menu actions

    @objc func showSettings() { SettingsWindow.show(pane: nil) }
    @objc func showAbout() { SettingsWindow.show(pane: "about") }

    @objc func checkForUpdates() {
        NSApp.activate()
        updater.checkForUpdates(nil)
    }
}
