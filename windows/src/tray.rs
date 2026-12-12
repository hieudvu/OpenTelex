//! The notification area icon (V / E), its menu, and the message loop.

use std::cell::Cell;
use std::os::windows::ffi::OsStrExt;

use windows_sys::core::w;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::hook;

const WM_TRAY: u32 = WM_APP + 1;
// sent by the settings window (settings/Engine.cs)
const WM_RELOAD_SETTINGS: u32 = WM_APP + 2;
const WM_FORGET_LEARNED: u32 = WM_APP + 3;
const MENU_VIETNAMESE: usize = 1;
const MENU_QUIT: usize = 2;
const MENU_SETTINGS: usize = 3;
const MENU_KEY_LOG_FOLDER: usize = 4;
#[cfg(feature = "devtools")]
const MENU_KEY_LOG: usize = 5;
const SAVE_TIMER: usize = 1;

thread_local! {
    static WINDOW: Cell<HWND> = const { Cell::new(std::ptr::null_mut()) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

/// Show the icon, set the hooks, and run until Quit.
pub fn run(show_settings: bool) {
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.lpfnWndProc = Some(window_proc);
        class.hInstance = module;
        class.lpszClassName = w!("OpenTelexTray");
        RegisterClassW(&class);
        // a hidden top-level window (not message-only), so it hears "TaskbarCreated"
        let window = CreateWindowExW(
            0, class.lpszClassName, w!("OpenTelex"), 0, 0, 0, 0, 0,
            std::ptr::null_mut(), std::ptr::null_mut(), module, std::ptr::null(),
        );
        WINDOW.set(window);
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        show_icon(NIM_ADD, true);
        if !hook::start(language_changed) {
            MessageBoxW(window, w!("Không đặt được keyboard hook."), w!("OpenTelex"), MB_ICONERROR);
            show_icon(NIM_DELETE, true);
            return;
        }
        SetTimer(window, SAVE_TIMER, 5000, None);
        if show_settings {
            open_settings(window);
        }
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        hook::save_learned_now();
        show_icon(NIM_DELETE, true);
    }
}

/// The settings window is its own program (WinUI), next to this one.
pub unsafe fn open_settings(window: HWND) {
    let path = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("settings").join("OpenTelex.Settings.exe")))
        .filter(|path| path.exists());
    let Some(path) = path else {
        MessageBoxW(window, w!("Không tìm thấy cửa sổ cài đặt (thư mục settings)."), w!("OpenTelex"), MB_ICONWARNING);
        return;
    };
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    ShellExecuteW(window, w!("open"), path.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
}

fn language_changed(vietnamese: bool) {
    show_icon(NIM_MODIFY, vietnamese);
}

fn show_icon(action: NOTIFY_ICON_MESSAGE, vietnamese: bool) {
    unsafe {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = WINDOW.get();
        data.uID = 1;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = letter_icon(vietnamese);
        let tip = if vietnamese { "OpenTelex: tiếng Việt" } else { "OpenTelex: English" };
        for (to, from) in data.szTip.iter_mut().zip(tip.encode_utf16()) {
            *to = from;
        }
        Shell_NotifyIconW(action, &data);
        // the taskbar keeps its own copy
        DestroyIcon(data.hIcon);
    }
}

/// A white V on red, or E on gray.
unsafe fn letter_icon(vietnamese: bool) -> HICON {
    let size = GetSystemMetrics(SM_CXSMICON).max(16);
    let screen = GetDC(std::ptr::null_mut());
    let dc = CreateCompatibleDC(screen);
    let color = CreateCompatibleBitmap(screen, size, size);
    // all zero: opaque everywhere
    let zeros = vec![0u8; (((size + 15) / 16 * 2) * size) as usize];
    let mask = CreateBitmap(size, size, 1, 1, zeros.as_ptr().cast());
    ReleaseDC(std::ptr::null_mut(), screen);

    let old_bitmap = SelectObject(dc, color);
    let rect = RECT { left: 0, top: 0, right: size, bottom: size };
    // 0x00BBGGRR
    let brush = CreateSolidBrush(if vietnamese { 0x0030_30C8 } else { 0x0060_6060 });
    FillRect(dc, &rect, brush);
    DeleteObject(brush);
    let font = CreateFontW(
        -(size * 4 / 5), 0, 0, 0, FW_BOLD as i32, 0, 0, 0, DEFAULT_CHARSET as u32,
        0, 0, ANTIALIASED_QUALITY as u32, 0, w!("Segoe UI"),
    );
    let old_font = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, 0x00FF_FFFF);
    let letter = [if vietnamese { b'V' } else { b'E' } as u16];
    let mut rect = rect;
    DrawTextW(dc, letter.as_ptr(), 1, &mut rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    SelectObject(dc, old_font);
    SelectObject(dc, old_bitmap);
    DeleteObject(font);
    DeleteDC(dc);

    let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
    let icon = CreateIconIndirect(&info);
    DeleteObject(color);
    DeleteObject(mask);
    icon
}

unsafe fn show_menu(window: HWND) {
    let menu = CreatePopupMenu();
    let checked = if hook::vietnamese() { MF_CHECKED } else { MF_UNCHECKED };
    AppendMenuW(menu, MF_STRING | checked, MENU_VIETNAMESE, w!("Gõ tiếng Việt"));
    AppendMenuW(menu, MF_STRING, MENU_SETTINGS, w!("Cài đặt…"));
    #[cfg(feature = "devtools")]
    {
        // as in the macOS menu
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        let logging = if crate::keylog::enabled() { MF_CHECKED } else { MF_UNCHECKED };
        AppendMenuW(menu, MF_STRING | logging, MENU_KEY_LOG, w!("Ghi log phím (DevTools)"));
        AppendMenuW(menu, MF_STRING, MENU_KEY_LOG_FOLDER, w!("Mở thư mục log phím"));
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("Thoát OpenTelex"));
    let mut at = POINT { x: 0, y: 0 };
    GetCursorPos(&mut at);
    // without this the menu stays open after a click elsewhere
    SetForegroundWindow(window);
    let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY, at.x, at.y, 0, window, std::ptr::null());
    DestroyMenu(menu);
    match chosen as usize {
        MENU_VIETNAMESE => hook::switch_language(),
        MENU_SETTINGS => open_settings(window),
        #[cfg(feature = "devtools")]
        MENU_KEY_LOG => crate::keylog::set_enabled(!crate::keylog::enabled()),
        MENU_KEY_LOG_FOLDER => open_key_log(window),
        MENU_QUIT => PostQuitMessage(0),
        _ => {}
    }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_TRAY => match lparam as u32 {
            WM_LBUTTONUP => hook::switch_language(),
            WM_RBUTTONUP => show_menu(window),
            _ => {}
        },
        WM_TIMER => hook::save_learned(),
        WM_ENDSESSION => hook::save_learned_now(),
        WM_RELOAD_SETTINGS => hook::reload_settings(),
        WM_FORGET_LEARNED => hook::forget_learned(),
        // Explorer restarted: the icon is gone
        m if m != 0 && m == TASKBAR_CREATED.get() => show_icon(NIM_ADD, hook::vietnamese()),
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    0
}

/// Explorer at the key log folder (src/keylog.rs).
unsafe fn open_key_log(window: HWND) {
    #[cfg(feature = "devtools")]
    if let Some(folder) = crate::keylog::folder() {
        let _ = std::fs::create_dir_all(&folder);
        let folder: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
        ShellExecuteW(window, w!("open"), folder.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
    }
    #[cfg(not(feature = "devtools"))]
    let _ = window;
}
