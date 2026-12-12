//! The keyboard and mouse hooks: every key-down goes to the engine, and its answer is applied
//! by sending Backspaces and Unicode text. The Windows side of macos/OpenTelex/EventTap.m.
//!
//! Low-level hooks are called on the thread that set them, so the state is thread local.
//! `SendInput` can call the hook again before it returns: no borrow is held across it, and our
//! own events are let through before the state is touched.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

use opentelex_engine::learn::Learned;
use opentelex_engine::{Action, Engine, Key, Modifiers, Output};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, OpenProcess, QueryFullProcessImageNameW, SetThreadPriority,
    PROCESS_QUERY_LIMITED_INFORMATION, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::keys::{self, AppKind, Chord};
use crate::settings::{self, Settings, SwitchKey};

/// Marks the events this app sends.
const OURS: usize = 0x4F54_4C58;
/// An unassigned key: tapped so that releasing Alt after Alt+Z does not open the app's menu.
const VK_NOTHING: u16 = 0xE8;

struct State {
    engine: Engine,
    settings: Settings,
    chord: Chord,
    /// files to write, away from the thread the keys wait for
    writer: mpsc::Sender<(PathBuf, String)>,
    window: HWND,
    exe: String,
    kind: AppKind,
    /// Alt+Z is held down
    switching: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static CHANGED: std::cell::Cell<Option<fn(bool)>> = const { std::cell::Cell::new(None) };
}

/// Set the hooks. `changed` is told the language now and whenever it switches.
pub fn start(changed: fn(bool)) -> bool {
    std::thread::spawn(opentelex_engine::correct::warm_up);
    let (writer, files) = mpsc::channel::<(PathBuf, String)>();
    std::thread::spawn(move || {
        for (path, data) in files {
            settings::write(&path, data.as_bytes());
        }
    });
    let settings = settings::load();
    let mut engine = Engine::new(keys::options(&settings, AppKind::Normal));
    if let Some(data) = learned_path().and_then(|p| std::fs::read(p).ok()) {
        engine.learned = Learned::decode(&data);
    }
    engine.learned.set_day(today());
    STATE.with_borrow_mut(|s| {
        *s = Some(State {
            engine,
            settings,
            chord: Chord::default(),
            writer,
            window: std::ptr::null_mut(),
            exe: String::new(),
            kind: AppKind::Normal,
            switching: false,
        })
    });
    CHANGED.set(Some(changed));
    changed(settings.vietnamese);
    unsafe {
        // every key in every app waits for this thread
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let module = GetModuleHandleW(std::ptr::null());
        !SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0).is_null()
            && !SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0).is_null()
    }
}

pub fn vietnamese() -> bool {
    STATE.with_borrow(|s| s.as_ref().is_none_or(|s| s.settings.vietnamese))
}

pub fn switch_language() {
    let now = STATE.with_borrow_mut(|s| {
        let s = s.as_mut()?;
        s.settings.vietnamese = !s.settings.vietnamese;
        s.engine.reset();
        klog!(&s.exe, "switch      {}", if s.settings.vietnamese { "Vietnamese" } else { "English" });
        if let Some(folder) = settings::folder() {
            let _ = s.writer.send((folder.join("settings.ini"), s.settings.encode()));
        }
        Some(s.settings.vietnamese)
    });
    if let (Some(vietnamese), Some(changed)) = (now, CHANGED.get()) {
        changed(vietnamese);
    }
}

/// The settings window saved its changes.
pub fn reload_settings() {
    let settings = settings::load();
    STATE.with_borrow_mut(|s| {
        if let Some(s) = s {
            s.settings = settings;
            s.engine.reset();
        }
    });
    if let Some(changed) = CHANGED.get() {
        changed(settings.vietnamese);
    }
}

/// Write what was learned, if it changed since the last write.
pub fn save_learned() {
    STATE.with_borrow_mut(|s| {
        let Some(s) = s else { return };
        s.engine.learned.set_day(today());
        if s.engine.learned.take_dirty() {
            if let Some(path) = learned_path() {
                let _ = s.writer.send((path, s.engine.learned.encode()));
            }
        }
    });
}

/// The last write before quitting: done here, the writer thread ends with the process.
pub fn save_learned_now() {
    let data = STATE.with_borrow(|s| s.as_ref().map(|s| s.engine.learned.encode()));
    if let (Some(data), Some(path)) = (data, learned_path()) {
        settings::write(&path, data.as_bytes());
    }
}

pub fn forget_learned() {
    STATE.with_borrow_mut(|s| {
        if let Some(s) = s {
            s.engine.learned.clear();
            s.engine.reset();
        }
    });
    save_learned();
}

fn learned_path() -> Option<PathBuf> {
    Some(settings::folder()?.join("learned.txt"))
}

/// Days since 2000-01-01.
fn today() -> u16 {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    (secs.saturating_sub(946_684_800) / 86_400) as u16
}

fn held(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

unsafe extern "system" fn mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && matches!(wparam as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN)
    {
        // the cursor may move anywhere
        STATE.with_borrow_mut(|s| {
            if let Some(s) = s {
                s.engine.reset();
                s.chord.spoil(); // Ctrl+Shift+click selects, it does not switch
                klog!(&s.exe, "click       word reset");
            }
        });
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

unsafe extern "system" fn keyboard(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let event = &*(lparam as *const KBDLLHOOKSTRUCT);
        let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if event.dwExtraInfo != OURS && on_key(event, down) {
            return 1;
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

/// True when the event is swallowed.
fn on_key(event: &KBDLLHOOKSTRUCT, down: bool) -> bool {
    let vk = event.vkCode as u16;
    let alt = held(VK_MENU);
    let ctrl = held(VK_CONTROL);
    let win = held(VK_LWIN) || held(VK_RWIN);
    let shift = held(VK_SHIFT);

    let (switch_key, chord) = STATE.with_borrow_mut(|s| {
        s.as_mut().map_or((SwitchKey::Off, false), |s| (s.settings.switch_key, s.chord.key(vk, down)))
    });
    if switch_key == SwitchKey::CtrlShift && chord && !alt && !win {
        switch_language();
        return false; // the apps still see the modifier come up
    }

    // Alt+Z switches Vietnamese / English
    if vk == b'Z' as u16 {
        let was = STATE.with_borrow(|s| s.as_ref().is_some_and(|s| s.switching));
        // its release is swallowed too, whatever the setting says by now
        if !down && was {
            set_switching(false);
            return true;
        }
        if switch_key == SwitchKey::AltZ && down && alt && !ctrl && !win && !shift {
            if !was {
                set_switching(true);
                send(&[key(VK_NOTHING, false), key(VK_NOTHING, true)]);
                switch_language();
            }
            return true;
        }
    }
    if !down {
        return false;
    }
    // text another tool types: not keys the engine can follow
    if vk == VK_PACKET {
        STATE.with_borrow_mut(|s| {
            if let Some(s) = s {
                s.engine.reset();
                klog!(&s.exe, "packet      text from another tool, word reset");
            }
        });
        return false;
    }
    let Some(engine_key) = keys::engine_key(vk) else { return false };

    let window = unsafe { GetForegroundWindow() };
    let answer = STATE.with_borrow_mut(|s| {
        let s = s.as_mut()?;
        if window != s.window {
            s.window = window;
            s.exe = exe_name(window);
            s.kind = keys::app_kind(&s.exe);
            s.engine.reset();
            klog!(&s.exe, "focus       new window ({:?}), word reset", s.kind);
        }
        if s.kind == AppKind::Remote {
            klog!(&s.exe, "key         {engine_key:?}: left alone (remote desktop or VM)");
            return None;
        }
        if other_language(window) {
            s.engine.reset();
            klog!(&s.exe, "key         {engine_key:?}: left alone (Chinese, Japanese or Korean input)");
            return None;
        }
        s.engine.opts = keys::options(&s.settings, s.kind);
        let mods = Modifiers {
            shift,
            caps_lock: unsafe { GetKeyState(VK_CAPITAL as i32) } & 1 != 0,
            command: ctrl || alt || win,
        };
        let out = s.engine.key(engine_key, mods);
        klog!(&s.exe, "key         {engine_key:?}{}  engine {}", mods_text(mods), answer_text(&out));
        (out.action != Action::Pass).then(|| (out, keys::autocompletes(&s.exe)))
    });
    let Some((out, autocompletes)) = answer else { return false };
    apply(&out, autocompletes, event, engine_key);
    true
}

fn set_switching(on: bool) {
    STATE.with_borrow_mut(|s| {
        if let Some(s) = s {
            s.switching = on;
        }
    });
}

/// Delete `out.backspaces` characters, type `out.text`, then (ReplaceThenKey) the pressed key.
fn apply(out: &Output, autocompletes: bool, event: &KBDLLHOOKSTRUCT, engine_key: Key) {
    let mut backspaces = out.backspaces;
    let mut inputs = Vec::with_capacity(2 * (backspaces + out.text.len() + 4));
    // autocomplete selects the suggested rest of the word: type an empty character first, so
    // that the first Backspace removes it and not only the selection
    if backspaces > 0 && autocompletes {
        type_text(&mut inputs, &['\u{202F}']);
        backspaces += 1;
    }
    for _ in 0..backspaces {
        inputs.push(key(VK_BACK, false));
        inputs.push(key(VK_BACK, true));
    }
    type_text(&mut inputs, &out.text);
    if out.action == Action::ReplaceThenKey {
        match typed_char(event).filter(|_| matches!(engine_key, Key::Char(_))) {
            Some(c) => type_text(&mut inputs, &[c]),
            // Enter, Tab, arrows: the key itself
            None => {
                let vk = event.vkCode as u16;
                inputs.push(key(vk, false));
                inputs.push(key(vk, true));
            }
        }
    }
    send(&inputs);
    klog!(
        &STATE.with_borrow(|s| s.as_ref().map(|s| s.exe.clone()).unwrap_or_default()),
        "sent        {}bs={backspaces} \"{}\"{}",
        if backspaces > out.backspaces { "[autocomplete: U+202F first] " } else { "" },
        crate::keylog::text(&out.text),
        if out.action == Action::ReplaceThenKey { " +key" } else { "" }
    );
}

/// The character this key types in the front app's layout.
fn typed_char(event: &KBDLLHOOKSTRUCT) -> Option<char> {
    let mut state = [0u8; 256];
    if held(VK_SHIFT) {
        state[VK_SHIFT as usize] = 0x80;
    }
    let mut buffer = [0u16; 4];
    let n = unsafe {
        state[VK_CAPITAL as usize] = (GetKeyState(VK_CAPITAL as i32) & 1) as u8;
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut()));
        // 4: leave the keyboard state (a pending dead key) as it is
        ToUnicodeEx(event.vkCode, event.scanCode, state.as_ptr(), buffer.as_mut_ptr(), 4, 4, layout)
    };
    if n != 1 {
        return None;
    }
    char::from_u32(buffer[0] as u32).filter(|c| !c.is_control())
}

fn type_text(inputs: &mut Vec<INPUT>, text: &[char]) {
    let mut units = [0u16; 2];
    for c in text {
        for &unit in c.encode_utf16(&mut units).iter() {
            inputs.push(input(0, unit, KEYEVENTF_UNICODE));
            inputs.push(input(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
    }
}

fn key(vk: u16, up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    // the arrows and their neighbours are not the keypad's
    let extended = if (VK_PRIOR..=VK_DOWN).contains(&vk) { KEYEVENTF_EXTENDEDKEY } else { 0 };
    input(vk, scan, extended | if up { KEYEVENTF_KEYUP } else { 0 })
}

fn input(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: OURS },
        },
    }
}

fn send(inputs: &[INPUT]) {
    unsafe {
        SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32);
    }
}

/// A Chinese, Japanese or Korean input method is active: stay out of the way.
fn other_language(window: HWND) -> bool {
    let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(window, std::ptr::null_mut())) };
    // the primary language: LANG_CHINESE, LANG_JAPANESE, LANG_KOREAN
    matches!(layout as usize & 0x3FF, 0x04 | 0x11 | 0x12)
}

/// The lowercase file name of the window's process, or "" (an elevated or gone process).
fn exe_name(window: HWND) -> String {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    let ok = unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return String::new();
        }
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        ok != 0
    };
    if !ok {
        return String::new();
    }
    let path = String::from_utf16_lossy(&path[..len as usize]);
    path.rsplit('\\').next().unwrap_or("").to_lowercase()
}

#[cfg(feature = "devtools")]
fn mods_text(mods: Modifiers) -> String {
    let mut out = String::new();
    for (on, name) in [(mods.shift, " +shift"), (mods.caps_lock, " +caps"), (mods.command, " +cmd")] {
        if on {
            out.push_str(name);
        }
    }
    out
}

#[cfg(feature = "devtools")]
fn answer_text(out: &Output) -> String {
    let text = crate::keylog::text(&out.text);
    match out.action {
        Action::Pass => "pass".to_string(),
        Action::Replace => format!("bs={} \"{text}\"", out.backspaces),
        Action::ReplaceThenKey => format!("bs={} \"{text}\" +key", out.backspaces),
    }
}
