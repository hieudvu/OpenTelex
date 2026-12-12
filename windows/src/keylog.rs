//! DevTools builds only (cargo feature `devtools`; build.ps1 without -Version): every key the
//! hook sees, what the engine answered and what was sent to the app, one line each, in
//! %APPDATA%\OpenTelex\Logs\keys-<date>.log, kept 7 days, so a typing bug can be read back
//! afterwards. The Windows side of macos/OpenTelex/KeyLog.m. Lines are written on their own
//! thread: the hook never waits for the disk. Nothing is written while the focus is in a
//! Win32 password box (browsers' password fields are not seen as such) or when switched off in
//! the tray menu. keys-latest.log is today's file. A release has none of it.

use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{mpsc, OnceLock};
use std::time::{Duration, SystemTime};

use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::settings;

static LINES: OnceLock<mpsc::Sender<(SYSTEMTIME, String)>> = OnceLock::new();
/// 0 not read yet, 1 on, 2 off (the tray menu switch; on by default)
static ENABLED: AtomicU8 = AtomicU8::new(0);

pub fn folder() -> Option<PathBuf> {
    Some(settings::folder()?.join("Logs"))
}

/// Switched off in the tray menu: a file `keylog-off` next to settings.ini says so.
fn switch_file() -> Option<PathBuf> {
    Some(settings::folder()?.join("keylog-off"))
}

pub fn enabled() -> bool {
    match ENABLED.load(Ordering::Relaxed) {
        0 => {
            let on = !switch_file().is_some_and(|f| f.exists());
            ENABLED.store(if on { 1 } else { 2 }, Ordering::Relaxed);
            on
        }
        state => state == 1,
    }
}

pub fn set_enabled(on: bool) {
    ENABLED.store(if on { 1 } else { 2 }, Ordering::Relaxed);
    if let Some(file) = switch_file() {
        let _ = if on { std::fs::remove_file(file) } else { std::fs::write(file, b"") };
    }
}

/// One line: the time, the app, the message.
pub fn line(app: &str, message: std::fmt::Arguments) {
    if !enabled() || password_focus() {
        return;
    }
    let mut now: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut now) };
    let app = if app.is_empty() { "?" } else { app };
    let sender = LINES.get_or_init(|| {
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || write_lines(lines));
        sender
    });
    let _ = sender.send((now, format!("{app:<24}  {message}")));
}

/// Text made readable on one line: ⏎ for a new line, ⇥ for a tab, \u{…} for invisible characters.
pub fn text(chars: &[char]) -> String {
    let mut out = String::new();
    for &c in chars {
        match c {
            '\n' | '\r' => out.push('⏎'),
            '\t' => out.push('⇥'),
            c if c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202F}' | '\u{FEFF}') => {
                let _ = write!(out, "\\u{{{:04X}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

fn write_lines(lines: mpsc::Receiver<(SYSTEMTIME, String)>) {
    let mut file: Option<(u32, File)> = None;
    for (time, message) in lines {
        let day = time.wYear as u32 * 10_000 + time.wMonth as u32 * 100 + time.wDay as u32;
        if file.as_ref().is_none_or(|(open, _)| *open != day) {
            file = open(day).map(|f| (day, f));
        }
        let Some((_, f)) = file.as_mut() else { continue };
        let _ = writeln!(
            f,
            "{:02}:{:02}:{:02}.{:03}  {message}",
            time.wHour, time.wMinute, time.wSecond, time.wMilliseconds
        );
    }
}

/// The day's file, opened for appending; files older than a week are removed.
fn open(day: u32) -> Option<File> {
    let dir = folder()?;
    std::fs::create_dir_all(&dir).ok()?;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let week = Duration::from_secs(7 * 86_400);
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let old = entry
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|m| SystemTime::now().duration_since(m).is_ok_and(|age| age > week));
            if name.starts_with("keys-2") && name.ends_with(".log") && old {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    let path = dir.join(format!("keys-{day}.log"));
    let new = !path.exists();
    let mut file = OpenOptions::new().create(true).append(true).open(&path).ok()?;
    // keys-latest.log is today's file too: a hard link (a symbolic one needs admin rights)
    let latest = dir.join("keys-latest.log");
    let _ = std::fs::remove_file(&latest);
    let _ = std::fs::hard_link(&path, &latest);
    if new {
        let version = option_env!("OPENTELEX_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
        let _ = write!(
            file,
            "# OpenTelex {version} (Windows) DevTools key log. Columns: time  app  event\n\
             # key = a key typed (+shift +caps +cmd: Ctrl, Alt or Win held); engine = the engine's answer\n\
             # (pass, or bs=<n> \"text\" [+key]); sent = what was sent to the app; other lines say why the word was reset\n"
        );
    }
    Some(file)
}

/// The focus is in a Win32 password box (an Edit with ES_PASSWORD).
fn password_focus() -> bool {
    unsafe {
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = size_of::<GUITHREADINFO>() as u32;
        if GetGUIThreadInfo(0, &mut info) == 0 || info.hwndFocus.is_null() {
            return false;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(info.hwndFocus, class.as_mut_ptr(), class.len() as i32);
        let class = String::from_utf16_lossy(&class[..n.max(0) as usize]).to_lowercase();
        class.contains("edit") && GetWindowLongW(info.hwndFocus, GWL_STYLE) as u32 & ES_PASSWORD as u32 != 0
    }
}
