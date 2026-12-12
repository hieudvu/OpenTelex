//
//  StatusMenu.swift
//  The menu bar item and its menu (docs/redesign/index.html): "Tiếng Việt" with a switch,
//  the site in the front browser tab, Kiểu gõ ▸ (a submenu: rarely changed), Cài đặt…,
//  Kiểm tra cập nhật…, Thoát.
//

import AppKit

@MainActor
final class StatusMenu: NSObject, NSMenuDelegate {
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private let menu = NSMenu()
    private var typeViews: [InputType: MenuChoiceView] = [:]
    private let siteSeparator = NSMenuItem.separator()
    private let siteHeader = NSMenuItem.sectionHeader(title: "")
    private let siteRemember = NSMenuItem()
    private lazy var siteView = MenuChoiceView(title: "") { [weak self] in self?.rememberSite() }
    private var observer: NSObjectProtocol?
    private let appOff = NSMenuItem()
    private var appOffId: String?
    private lazy var appOffView = MenuChoiceView(title: "") { [weak self] in self?.toggleAppOff() }
    #if OPENTELEX_DEVTOOLS
    private lazy var keyLogView = MenuChoiceView(title: "Ghi log phím (DevTools)") { KeyLogSetEnabled(!KeyLogEnabled()) }
    #endif

    override init() {
        super.init()
        menu.autoenablesItems = false
        menu.showsStateColumn = false // ticks are on the right (MenuChoiceView)
        menu.delegate = self

        let language = NSMenuItem()
        language.view = MenuLanguageRow.makeView()
        menu.addItem(language)
        menu.addItem(.separator())

        menu.addItem(siteHeader)
        siteRemember.view = siteView
        menu.addItem(siteRemember)
        menu.addItem(siteSeparator)

        // the app in front: OpenTelex off there altogether (Cài đặt › "Tắt OpenTelex trong")
        appOff.view = appOffView
        menu.addItem(appOff)
        menu.addItem(.separator())

        // the Telex kind is set once and left alone: tucked in a submenu, tick on the right
        let types = NSMenu()
        types.autoenablesItems = false
        types.showsStateColumn = false
        types.delegate = self
        for type in InputType.allCases {
            let view = MenuChoiceView(title: type.title) { Settings.setInputType(type.rawValue) }
            let i = NSMenuItem()
            i.view = view
            types.addItem(i)
            typeViews[type] = view
        }
        let typeItem = NSMenuItem(title: "Kiểu gõ", action: nil, keyEquivalent: "")
        typeItem.submenu = types
        menu.addItem(typeItem)
        let settings = NSMenuItem(title: "Cài đặt…", action: #selector(AppDelegate.showSettings), keyEquivalent: ",")
        settings.target = NSApp.delegate
        menu.addItem(settings)
        let update = NSMenuItem(title: "Kiểm tra cập nhật…", action: #selector(AppDelegate.checkForUpdates), keyEquivalent: "")
        update.target = NSApp.delegate
        menu.addItem(update)
        #if OPENTELEX_DEVTOOLS
        // DevTools build (make b): the key log, for reading a typing bug back afterwards
        menu.addItem(.separator())
        let keyLogItem = NSMenuItem()
        keyLogItem.view = keyLogView
        menu.addItem(keyLogItem)
        let open = NSMenuItem(title: "Mở thư mục log phím", action: #selector(openKeyLog), keyEquivalent: "")
        open.target = self
        menu.addItem(open)
        #endif
        menu.addItem(.separator())
        menu.addItem(NSMenuItem(title: "Thoát OpenTelex", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q"))

        item.menu = menu
        refresh()
        observer = NotificationCenter.default.addObserver(forName: .openTelexSettingsChanged, object: nil, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.refresh() }
        }
    }

    /// Icon, visibility and the ticked Telex kind, from the globals.
    func refresh() {
        let vietnamese = vLanguage == 1
        item.button?.imageScaling = .scaleNone
        item.button?.image = Self.icon(vietnamese ? "V" : "E", filled: vietnamese)
        item.button?.setAccessibilityLabel(vietnamese ? "OpenTelex: Tiếng Việt" : "OpenTelex: English")
        let mode = UserDefaults.standard.integer(forKey: "MenuBarIcon")
        item.isVisible = !(mode == 2 || (mode == 1 && !vietnamese))
        for (type, view) in typeViews {
            view.isChosen = type.rawValue == vInputType
        }
        updateSite()
    }

    /// Like the system's input-source badge: a small rounded square with one letter in SF Pro,
    /// filled with "V" knocked out for Vietnamese, outlined with "E" for English. A template:
    /// the bar tints it.
    private static func icon(_ text: String, filled: Bool) -> NSImage {
        // capitals 9 pt high: the edges fall on whole pixels on a Retina screen
        let base = NSFont.systemFont(ofSize: 12, weight: .semibold)
        let font = NSFont.systemFont(ofSize: 12 * 9 / base.capHeight, weight: .semibold)
        let image = NSImage(size: NSSize(width: 16, height: 16), flipped: false) { rect in
            guard let cg = NSGraphicsContext.current?.cgContext else { return false }
            let line: CGFloat = 1
            let box = NSBezierPath(roundedRect: filled ? rect : rect.insetBy(dx: line / 2, dy: line / 2), xRadius: 4, yRadius: 4)
            NSColor.black.set()
            if filled { box.fill() } else { box.lineWidth = line; box.stroke() }
            // the letter's outline itself is centred, not its line box (side bearings, rounding)
            var chars = Array(text.utf16)
            var glyphs = [CGGlyph](repeating: 0, count: chars.count)
            CTFontGetGlyphsForCharacters(font, &chars, &glyphs, chars.count)
            guard let glyph = glyphs.first, let path = CTFontCreatePathForGlyph(font, glyph, nil) else { return true }
            let b = path.boundingBoxOfPath
            cg.saveGState()
            if filled { cg.setBlendMode(.destinationOut) } // the letter cut out of the box
            cg.translateBy(x: rect.midX - b.midX, y: rect.midY - b.midY)
            cg.addPath(path)
            cg.fillPath()
            cg.restoreGState()
            return true
        }
        image.isTemplate = true
        return image
    }

    @objc func menuNeedsUpdate(_ menu: NSMenu) {
        guard menu === self.menu else { return }
        #if OPENTELEX_DEVTOOLS
        keyLogView.isChosen = KeyLogEnabled()
        #endif
        CheckFrontSite() // the status menu does not take focus: the browser is still in front
        updateSite()
        updateAppOff()
    }

    /// "Tắt OpenTelex trong <app in front>", ticked when it is in the list.
    private func updateAppOff() {
        let front = NSWorkspace.shared.frontmostApplication
        guard let front, let id = front.bundleIdentifier, id != Bundle.main.bundleIdentifier else {
            appOffId = nil
            appOff.isHidden = true
            return
        }
        appOffId = id
        appOff.isHidden = false
        let name = front.localizedName ?? id
        if OTIsRemoteApp(id) { // always off: the keys go to another computer
            appOffView.title = "OpenTelex luôn tắt trong \(name)"
            appOffView.isChosen = true
        } else {
            appOffView.title = "Tắt OpenTelex trong \(name)"
            appOffView.isChosen = (UserDefaults.standard.stringArray(forKey: "ExcludedApps") ?? []).contains(id)
        }
    }

    private func toggleAppOff() {
        guard let id = appOffId, !OTIsRemoteApp(id) else { return }
        var list = UserDefaults.standard.stringArray(forKey: "ExcludedApps") ?? []
        if list.contains(id) { list.removeAll { $0 == id } } else { list.append(id) }
        UserDefaults.standard.set(list, forKey: "ExcludedApps")
        RefreshFrontApp()
        Settings.changed()
        updateAppOff()
    }

    /// The site rows; also while the menu is open, as the switch above changes the language.
    private func updateSite() {
        let host = CurrentSiteHost()
        for i in [siteSeparator, siteHeader, siteRemember] { i.isHidden = host == nil }
        guard let host else { return }
        let saved = CurrentSiteRemembered()
        let vietnamese = saved >= 0 ? saved & 1 == 1 : vLanguage == 1
        siteHeader.title = host
        siteView.title = "Nhớ \(vietnamese ? "Tiếng Việt" : "English") cho trang này"
        siteView.isChosen = saved >= 0
    }

    /// Custom rows draw their own highlight: redraw them as it moves.
    @objc func menu(_ menu: NSMenu, willHighlight item: NSMenuItem?) {
        DispatchQueue.main.async {
            self.typeViews.values.forEach { $0.needsDisplay = true }
            self.siteView.needsDisplay = true
            self.appOffView.needsDisplay = true
            #if OPENTELEX_DEVTOOLS
            self.keyLogView.needsDisplay = true
            #endif
        }
    }

    #if OPENTELEX_DEVTOOLS
    @objc private func openKeyLog() {
        let folder = KeyLogFolder()
        try? FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
        NSWorkspace.shared.open(URL(fileURLWithPath: folder))
    }
    #endif

    private func rememberSite() {
        SetCurrentSiteRemembered(!siteView.isChosen)
        Settings.changed()
    }
}
