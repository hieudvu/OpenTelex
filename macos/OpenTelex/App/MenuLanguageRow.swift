//
//  MenuLanguageRow.swift
//  The top row of the menu bar menu: "Tiếng Việt" and a switch (docs/redesign/index.html).
//

import AppKit
import SwiftUI

private struct LanguageRow: View {
    @ObservedObject var model: SettingsModel
    var body: some View {
        HStack {
            Text("Tiếng Việt").font(.system(size: 13, weight: .bold))
            Spacer()
            Toggle("Tiếng Việt", isOn: $model.vietnamese)
                .toggleStyle(MenuSwitchStyle())
                .labelsHidden()
        }
        .padding(.horizontal, 16)
        .frame(width: 240, height: 32)
    }
}

/// The system switch, drawn in the accent colour. A status menu never becomes the key window, so
/// the real NSSwitch always shows its grey inactive look there; Control Center's switches do not.
private struct MenuSwitchStyle: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        let on = configuration.isOn
        ZStack(alignment: on ? .trailing : .leading) {
            Capsule()
                .fill(on ? Color.accentColor : Color(nsColor: .tertiaryLabelColor))
            Circle()
                .fill(.white)
                .shadow(color: .black.opacity(0.25), radius: 0.5, y: 0.5)
                .padding(1.5)
        }
        .frame(width: 32, height: 19)
        .animation(.easeOut(duration: 0.15), value: on)
        .contentShape(Capsule())
        .onTapGesture { configuration.isOn.toggle() }
        .accessibilityAddTraits(.isButton)
        .accessibilityValue(on ? "Bật" : "Tắt")
    }
}

@MainActor
enum MenuLanguageRow {
    static func makeView() -> NSView {
        let view = NSHostingView(rootView: LanguageRow(model: .shared))
        view.frame = NSRect(x: 0, y: 0, width: 240, height: 32)
        return view
    }
}
