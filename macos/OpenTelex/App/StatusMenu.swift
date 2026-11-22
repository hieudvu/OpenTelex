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

    override init() {
        super.init()
        menu.autoenablesItems = false
        menu.delegate = self

        let language = NSMenuItem()
        language.view = MenuLanguageRow.makeView()
        menu.addItem(language)
        menu.addItem(.separator())

        menu.addItem(siteHeader)
        siteRemember.view = siteView
        menu.addItem(siteRemember)
        menu.addItem(siteSeparator)

        // the Telex kind is set once and left alone: tucked in a submenu, tick on the right
        let types = NSMenu()
        types.autoenablesItems = false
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
        let icon = NSImage(named: vietnamese ? "MenuBarVi" : "MenuBarEn")
        icon?.isTemplate = true // tinted by the system
        icon?.size = NSSize(width: 26, height: 22) // its own size: the bar would shrink it to 18 pt
        item.button?.imageScaling = .scaleNone
        item.button?.image = icon
        let mode = UserDefaults.standard.integer(forKey: "MenuBarIcon")
        item.isVisible = !(mode == 2 || (mode == 1 && !vietnamese))
        for (type, view) in typeViews {
            view.isChosen = type.rawValue == vInputType
        }
        updateSite()
    }

    @objc func menuNeedsUpdate(_ menu: NSMenu) {
        guard menu === self.menu else { return }
        CheckFrontSite() // the status menu does not take focus: the browser is still in front
        updateSite()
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
        }
    }

    private func rememberSite() {
        SetCurrentSiteRemembered(!siteView.isChosen)
        Settings.changed()
    }
}
