//
//  MenuChoiceView.swift
//  A menu row whose tick sits on the right ("Simple Telex   ✓"), like Continuo's menu. NSMenu
//  only draws state marks on the left, so these rows draw themselves, highlight included.
//

import AppKit

final class MenuChoiceView: NSView {
    var title: String { didSet { fitWidth(); needsDisplay = true } }
    var isChosen = false { didSet { needsDisplay = true } }
    private let onChoose: () -> Void

    init(title: String, onChoose: @escaping () -> Void) {
        self.title = title
        self.onChoose = onChoose
        super.init(frame: NSRect(x: 0, y: 0, width: 240, height: 24))
        autoresizingMask = [.width]
        setAccessibilityRole(.menuItem)
        fitWidth()
    }

    /// Wide enough for the title, a gap and the tick: the menu takes its width from its widest
    /// row, and a long title ("OpenTelex luôn tắt trong Continuo") ran under the tick.
    private func fitWidth() {
        let text = title.size(withAttributes: [.font: NSFont.menuFont(ofSize: 0)]).width
        let width = max(240, ceil(16.5 + text + 20 + 12 + 16.5))
        if frame.width != width { setFrameSize(NSSize(width: width, height: frame.height)) }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    private var highlighted: Bool { enclosingMenuItem?.isHighlighted ?? false }

    override func draw(_ dirtyRect: NSRect) {
        let lit = highlighted
        if lit {
            NSColor.selectedContentBackgroundColor.setFill()
            NSBezierPath(roundedRect: bounds.insetBy(dx: 5, dy: 0), xRadius: 6, yRadius: 6).fill()
        }
        let color: NSColor = lit ? .selectedMenuItemTextColor : .labelColor
        let font = NSFont.menuFont(ofSize: 0)
        let attrs: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: color]
        let size = title.size(withAttributes: attrs)
        title.draw(at: NSPoint(x: 16.5, y: (bounds.height - size.height) / 2), withAttributes: attrs)

        if isChosen, let tick = NSImage(systemSymbolName: "checkmark", accessibilityDescription: "Đang chọn")?
            .withSymbolConfiguration(.init(pointSize: 12, weight: .semibold)) {
            let tinted = NSImage(size: tick.size, flipped: false) { r in
                tick.draw(in: r)
                color.set()
                r.fill(using: .sourceAtop)
                return true
            }
            tinted.draw(at: NSPoint(x: bounds.width - 16.5 - tick.size.width, y: (bounds.height - tick.size.height) / 2),
                        from: .zero, operation: .sourceOver, fraction: 1)
        }
    }

    /// Close the whole menu, the status menu too when this row sits in a submenu.
    private func closeMenu() {
        var menu = enclosingMenuItem?.menu
        while let parent = menu?.supermenu { menu = parent }
        menu?.cancelTracking()
    }

    override func mouseUp(with event: NSEvent) {
        closeMenu()
        onChoose()
    }

    override func accessibilityLabel() -> String? { title }
    override func accessibilityValue() -> Any? { isChosen ? "Đang chọn" : nil }
    override func accessibilityPerformPress() -> Bool {
        closeMenu()
        onChoose()
        return true
    }
}
