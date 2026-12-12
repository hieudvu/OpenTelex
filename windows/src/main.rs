//! OpenTelex for Windows: a tray app around the Rust Telex engine.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod hook;
#[cfg(windows)]
mod keys;
#[cfg(windows)]
mod settings;
#[cfg(windows)]
mod tray;

#[cfg(windows)]
fn main() {
    use windows_sys::core::w;
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    // At sign-in and from the settings window the app starts quietly in the tray.
    // Opened by hand, it shows the settings window: the tray icon alone is easy to
    // miss, since Windows 11 hides new icons behind the ^ button.
    let quiet = std::env::args().skip(1).any(|arg| arg == "--background");
    // one OpenTelex: two would each rewrite the other's words
    unsafe {
        CreateMutexW(std::ptr::null(), 0, w!("Local\\dev.hieuvd.opentelex"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if !quiet {
                tray::open_settings(std::ptr::null_mut());
            }
            return;
        }
    }
    tray::run(!quiet);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("This crate is the Windows app; the macOS app is in macos/.");
}
