//
//  MainMenu.swift
//  The app's own menu, shown while the settings window is in front; it also gives the
//  text fields there undo, copy and paste.
//

import AppKit

enum MainMenu {
    @MainActor
    static func make(target: AppDelegate) -> NSMenu {
        let main = NSMenu()

        let app = NSMenu(title: "OpenTelex")
        app.addItem(item("Giới thiệu OpenTelex", #selector(AppDelegate.showAbout), target: target))
        app.addItem(.separator())
        app.addItem(item("Cài đặt…", #selector(AppDelegate.showSettings), ",", target: target))
        app.addItem(.separator())
        app.addItem(item("Ẩn OpenTelex", #selector(NSApplication.hide(_:)), "h"))
        // ⌘Q by habit only closes the window: typing must go on. Quitting takes a click here or
        // in the menu bar menu
        app.addItem(item("Đóng cửa sổ", #selector(NSWindow.performClose(_:)), "q"))
        app.addItem(.separator())
        app.addItem(item("Thoát OpenTelex", #selector(NSApplication.terminate(_:))))
        main.addItem(submenu(app))

        let edit = NSMenu(title: "Sửa")
        edit.addItem(item("Hoàn tác", Selector(("undo:")), "z"))
        edit.addItem(item("Làm lại", Selector(("redo:")), "Z"))
        edit.addItem(.separator())
        edit.addItem(item("Cắt", #selector(NSText.cut(_:)), "x"))
        edit.addItem(item("Sao chép", #selector(NSText.copy(_:)), "c"))
        edit.addItem(item("Dán", #selector(NSText.paste(_:)), "v"))
        edit.addItem(item("Chọn tất cả", #selector(NSText.selectAll(_:)), "a"))
        main.addItem(submenu(edit))

        let window = NSMenu(title: "Cửa sổ")
        window.addItem(item("Đóng", #selector(NSWindow.performClose(_:)), "w"))
        window.addItem(item("Thu nhỏ", #selector(NSWindow.performMiniaturize(_:)), "m"))
        main.addItem(submenu(window))
        return main
    }

    private static func item(_ title: String, _ action: Selector, _ key: String = "", target: AnyObject? = nil) -> NSMenuItem {
        let i = NSMenuItem(title: title, action: action, keyEquivalent: key)
        i.target = target
        return i
    }

    private static func submenu(_ menu: NSMenu) -> NSMenuItem {
        let i = NSMenuItem(title: menu.title, action: nil, keyEquivalent: "")
        i.submenu = menu
        return i
    }
}
