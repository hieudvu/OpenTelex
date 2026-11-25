//
//  LaunchAgent.swift
//  launchd opens OpenTelex at login and again after a crash (LaunchAgents/*.plist in the app).
//  A clean exit (Quit, SIGTERM) leaves it closed.
//

import AppKit
import ServiceManagement

@MainActor
enum LaunchAgent {
    private static let label = "dev.hieuvd.opentelex.agent"
    private static let service = SMAppService.agent(plistName: label + ".plist")
    private static let defaults = UserDefaults.standard
    private static var termSource: DispatchSourceSignal?

    /// This process was started by launchd, so launchd sees how it ends.
    static let managed = ProcessInfo.processInfo.environment["XPC_SERVICE_NAME"] == label

    /// Debug builds, and an app run from its disk image, never register themselves.
    private static var available: Bool {
        #if DEBUG
        return false
        #else
        let path = Bundle.main.bundlePath
        return !path.hasPrefix("/Volumes/") && !path.contains("/AppTranslocation/")
        #endif
    }

    private static var wanted: Bool { defaults.integer(forKey: "RunOnStartup") != 0 }
    static var isOn: Bool { wanted && (!available || service.status == .enabled) }

    /// Follow "RunOnStartup". Unregistering kills a copy launchd runs, so that one
    /// unregisters when it quits (willTerminate).
    static func apply() {
        guard available else { return }
        do {
            if wanted {
                if service.status != .enabled { try service.register() }
                // the login item used to be the app itself: it would be opened twice
                if SMAppService.mainApp.status == .enabled { try SMAppService.mainApp.unregister() }
            } else {
                if SMAppService.mainApp.status == .enabled { try SMAppService.mainApp.unregister() }
                if service.status == .enabled, !managed { try service.unregister() }
            }
        } catch {
            NSLog("OpenTelex: login item: \(error)")
        }
    }

    // MARK: One copy

    private static func others() -> [pid_t] {
        NSRunningApplication.runningApplications(withBundleIdentifier: Bundle.main.bundleIdentifier ?? "")
            .map(\.processIdentifier).filter { $0 != getpid() && $0 > 0 && kill($0, 0) == 0 }
    }

    private static func wait(_ seconds: TimeInterval, until done: () -> Bool) -> Bool {
        let end = Date(timeIntervalSinceNow: seconds)
        while !done() {
            if Date() >= end { return false }
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.1))
        }
        return true
    }

    /// False: another copy is, or will be, the one that runs; this one must exit.
    static func claim() -> Bool {
        if managed {
            // the copy that asked launchd for this one is leaving
            return wait(5) { others().isEmpty }
        }
        if !others().isEmpty { return false }
        return !handOver()
    }

    /// Opened by hand: have launchd run it instead. Failing that, this copy stays.
    private static func handOver() -> Bool {
        guard available, wanted else { return false }
        defaults.removeObject(forKey: "CrashTimes")
        defaults.set(false, forKey: "Running")
        let started = { wait(4) { !others().isEmpty } }
        apply() // registering starts it
        guard service.status == .enabled else { return false }
        kickstart()
        if started() { return true }
        // the registration may be of an older build
        try? service.unregister()
        _ = wait(1) { service.status != .enabled }
        apply()
        return service.status == .enabled && started()
    }

    private static func kickstart() {
        let task = Process()
        task.executableURL = URL(fileURLWithPath: "/bin/launchctl")
        task.arguments = ["kickstart", "gui/\(getuid())/\(label)"]
        task.standardOutput = FileHandle.nullDevice
        task.standardError = FileHandle.nullDevice
        do { try task.run(); task.waitUntilExit() } catch { NSLog("OpenTelex: launchctl: \(error)") }
    }

    // MARK: Crashes and clean exits

    /// Ask before starting again after five crashes in five minutes. False: exit.
    static func started() -> Bool {
        catchTerm()
        if managed, defaults.bool(forKey: "Running") {
            let now = Date().timeIntervalSince1970
            let times = (defaults.array(forKey: "CrashTimes") as? [Double] ?? []).filter { now - $0 < 300 && $0 <= now } + [now]
            defaults.set(times, forKey: "CrashTimes")
            NSLog("OpenTelex: reopened after an unclean exit (\(times.count))")
            if times.count >= 5 {
                defaults.removeObject(forKey: "CrashTimes")
                let alert = NSAlert()
                alert.messageText = "OpenTelex gặp lỗi và bị tắt nhiều lần liên tiếp."
                alert.informativeText = "OpenTelex đã ngừng tự mở lại. Bạn có thể mở lại ngay hoặc để sau."
                alert.addButton(withTitle: "Mở lại")
                alert.addButton(withTitle: "Thoát")
                NSApp.activate()
                if alert.runModal() != .alertFirstButtonReturn { return false }
            }
        }
        defaults.set(true, forKey: "Running")
        return true
    }

    static func willTerminate() {
        defaults.set(false, forKey: "Running")
        if managed, available, !wanted, service.status == .enabled { try? service.unregister() }
    }

    /// SIGTERM (make install, Activity Monitor) is a request to quit, not a crash.
    private static func catchTerm() {
        signal(SIGTERM, SIG_IGN)
        let source = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .global())
        source.setEventHandler(handler: termHandler())
        source.resume()
        termSource = source
    }

    nonisolated private static func termHandler() -> @Sendable () -> Void {
        {
            DispatchQueue.main.async { NSApp.terminate(nil) }
            // the main thread may be stuck
            DispatchQueue.global().asyncAfter(deadline: .now() + 2) {
                UserDefaults.standard.set(false, forKey: "Running")
                _exit(0)
            }
        }
    }
}
