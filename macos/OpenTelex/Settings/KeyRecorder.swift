//
//  KeyRecorder.swift
//  The switch key field: click, then press a combination (⌥Z) or only modifiers (⌃⇧).
//

import AppKit
import SwiftUI

struct KeyRecorder: View {
    let status: Int32
    let onRecord: (Int32) -> Void

    @State private var recording = false
    @State private var monitor: Any?
    @State private var resign: NSObjectProtocol?
    @State private var peak: NSEvent.ModifierFlags = []
    @State private var held: NSEvent.ModifierFlags = []

    var body: some View {
        Button {
            recording ? stop() : start()
        } label: {
            Text(recording ? prompt : switchKeyTitle(status))
                .font(.system(.body, design: .rounded))
                .monospacedDigit()
                .frame(minWidth: 72)
        }
        .buttonStyle(.bordered)
        .tint(recording ? .accentColor : nil)
        .help("Bấm rồi nhấn tổ hợp phím mới, ví dụ ⌥Z hoặc chỉ ⌃⇧. Esc để huỷ.")
        .onDisappear { stop() }
    }

    private static let used: NSEvent.ModifierFlags = [.control, .option, .shift, .command]

    private func bits(_ f: NSEvent.ModifierFlags) -> Int32 {
        (f.contains(.control) ? 0x100 : 0) | (f.contains(.option) ? 0x200 : 0) | (f.contains(.command) ? 0x400 : 0) | (f.contains(.shift) ? 0x800 : 0)
    }

    /// What is held so far, while recording.
    private var prompt: String {
        bits(held) == 0 ? "Bấm phím…" : switchKeyTitle(bits(held) | 0xFE) + "…"
    }

    private func start() {
        recording = true
        peak = []
        held = []
        // key downs come from the event tap, before any shortcut takes them; from here too
        // without it (no Accessibility yet)
        OTRecordKeys { event in MainActor.assumeIsolated { keyDown(event) } }
        monitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .flagsChanged]) { event in
            if event.type == .keyDown { keyDown(event) } else { modifiers(event) }
            return nil
        }
        // a click elsewhere, another app or window: give the keys back
        resign = NotificationCenter.default.addObserver(forName: NSWindow.didResignKeyNotification, object: nil, queue: .main) { _ in
            MainActor.assumeIsolated { stop() }
        }
    }

    private func keyDown(_ event: NSEvent) {
        guard recording, !event.isARepeat else { return }
        let mods = event.modifierFlags.intersection(Self.used)
        if event.keyCode == 53 { // Esc
            stop()
            return
        }
        // a key needs at least one modifier, or every key typed would switch
        guard !mods.isEmpty else { NSSound.beep(); return }
        let ch = event.charactersIgnoringModifiers?.lowercased().unicodeScalars.first.map { Int32($0.value & 0xFF) } ?? 0
        onRecord(bits(mods) | Int32(event.keyCode) | (ch << 24))
        stop()
    }

    private func modifiers(_ event: NSEvent) {
        guard recording else { return }
        held = event.modifierFlags.intersection(Self.used)
        // modifiers only: recorded when all are let go, if two or more were held
        if held.isEmpty {
            if bits(peak).nonzeroBitCount >= 2 {
                onRecord(bits(peak) | 0xFE)
                stop()
            }
            peak = []
        } else if bits(held).nonzeroBitCount > bits(peak).nonzeroBitCount {
            peak = held
        }
    }

    private func stop() {
        guard recording else { return }
        recording = false
        held = []
        OTRecordKeys(nil)
        if let m = monitor {
            NSEvent.removeMonitor(m)
            monitor = nil
        }
        if let r = resign {
            NotificationCenter.default.removeObserver(r)
            resign = nil
        }
    }
}
