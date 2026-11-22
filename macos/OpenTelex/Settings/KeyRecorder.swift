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
    @State private var peak: NSEvent.ModifierFlags = []

    var body: some View {
        Button {
            recording ? stop() : start()
        } label: {
            Text(recording ? "Bấm phím…" : switchKeyTitle(status))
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

    private func start() {
        recording = true
        peak = []
        monitor = NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .flagsChanged]) { event in
            let mods = event.modifierFlags.intersection(Self.used)
            if event.type == .keyDown {
                if event.keyCode == 53 { // Esc
                    stop()
                    return nil
                }
                // a key needs at least one modifier, or every key typed would switch
                guard !mods.isEmpty else { NSSound.beep(); return nil }
                let ch = event.charactersIgnoringModifiers?.lowercased().unicodeScalars.first.map { Int32($0.value & 0xFF) } ?? 0
                onRecord(bits(mods) | Int32(event.keyCode) | (ch << 24))
                stop()
                return nil
            }
            // modifiers only: recorded when all are let go, if two or more were held
            if mods.isEmpty {
                if bits(peak).nonzeroBitCount >= 2 {
                    onRecord(bits(peak) | 0xFE)
                    stop()
                }
                peak = []
            } else if bits(mods).nonzeroBitCount > bits(peak).nonzeroBitCount {
                peak = mods
            }
            return nil
        }
    }

    private func stop() {
        recording = false
        if let m = monitor {
            NSEvent.removeMonitor(m)
            monitor = nil
        }
    }
}
