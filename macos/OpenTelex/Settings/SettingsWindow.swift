//
//  SettingsWindow.swift
//  The settings window, opened from the menu bar (StatusMenu) or by opening OpenTelex again.
//

import AppKit
import SwiftUI

@MainActor
final class SettingsWindow: NSObject, NSWindowDelegate {
    private static var shared: SettingsWindow?

    private let window: NSWindow
    private let state = PaneState()

    private final class PaneState: ObservableObject {
        @Published var pane: Pane = .general
    }

    private struct Root: View {
        @ObservedObject var state: PaneState
        var body: some View {
            SettingsView(model: .shared, pane: $state.pane)
        }
    }

    private override init() {
        window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 780, height: 580),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered, defer: false)
        super.init()
        let host = NSHostingController(rootView: Root(state: state))
        host.sizingOptions = [] // the window owns its size, not SwiftUI
        window.contentViewController = host
        window.setContentSize(NSSize(width: 780, height: 580))
        window.contentMinSize = NSSize(width: 700, height: 480)
        // chromeless, like Continuo: transparent titlebar, no title, an empty unified
        // toolbar so the traffic lights sit inset on the sidebar like System Settings
        window.titlebarAppearsTransparent = true
        window.titleVisibility = .hidden
        window.titlebarSeparatorStyle = .none
        let toolbar = NSToolbar()
        window.toolbar = toolbar
        window.toolbarStyle = .unified
        window.title = "Cài đặt OpenTelex"
        window.isReleasedWhenClosed = false
        window.setFrameAutosaveName("OpenTelexSettings")
        window.delegate = self
        if !window.setFrameUsingName("OpenTelexSettings") {
            window.center()
        }
    }

    /// Show the window on a pane ("general", "typing", "autocorrect", "apps", "compat", "about"; nil keeps the last one).
    static func show(pane: String?) {
        let w = shared ?? SettingsWindow()
        shared = w
        if let p = pane.flatMap(Pane.init(rawValue:)) {
            w.state.pane = p
        }
        AppInfo.forget()
        SettingsModel.shared.load()
        // in the Dock (and ⌘Tab) while the window is open, like any app with a window
        NSApp.setActivationPolicy(.regular)
        NSApp.activate()
        w.window.makeKeyAndOrderFront(nil)
    }

    /// Back to a menu bar app once the window closes.
    func windowWillClose(_ notification: Notification) {
        NSApp.setActivationPolicy(.accessory)
    }

    static var isVisible: Bool { shared?.window.isVisible ?? false }
}
