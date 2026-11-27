//! C ABI. Kept deliberately small; see `include/opentelex_engine.h`.

use std::ffi::{c_char, CStr};

use crate::app_memory::AppMemory;
use crate::session::{Action, Engine, Key, Modifiers};
use crate::telex::{Method, Options};

pub const OT_MAX_TEXT: usize = 64;

pub const OT_KEY_BACKSPACE: u32 = 0x08;
pub const OT_KEY_TAB: u32 = 0x09;
pub const OT_KEY_ENTER: u32 = 0x0D;
pub const OT_KEY_ESC: u32 = 0x1B;
pub const OT_KEY_NAVIGATION: u32 = 0x110000;
pub const OT_KEY_OTHER: u32 = 0x110001;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct OTOptions {
    /// 0 Telex, 1 Simple Telex 1, 2 Simple Telex 2
    pub method: u8,
    pub spell_check: u8,
    pub modern_tone: u8,
    pub restore_invalid: u8,
    pub allow_zfwj: u8,
    pub upper_first: u8,
    /// fix a word one slip away from Vietnamese at a space
    pub autocorrect: u8,
    /// put back the keys of an English word at word end ("test", not "tét")
    pub keep_english: u8,
    /// learn typos the person repairs, and fixes they undo
    pub learn: u8,
    /// fix regional spelling slips (n/l, s/x, tr/ch, d/gi/r) by the word next to them
    pub regional: u8,
    /// English typing mode: no Telex composition, only English autocorrect
    pub english_mode: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct OTResult {
    /// 0 pass the key through, 1 replace, 2 replace then send the key
    pub action: u8,
    pub backspaces: u16,
    pub len: u16,
    /// UTF-32 code points, `len` of them.
    pub text: [u32; OT_MAX_TEXT],
}

impl Default for OTResult {
    fn default() -> Self {
        OTResult { action: 0, backspaces: 0, len: 0, text: [0; OT_MAX_TEXT] }
    }
}

impl From<OTOptions> for Options {
    fn from(o: OTOptions) -> Options {
        Options {
            method: match o.method {
                0 => Method::Telex,
                2 => Method::SimpleTelex2,
                _ => Method::SimpleTelex1,
            },
            spell_check: o.spell_check != 0,
            modern_tone: o.modern_tone != 0,
            restore_invalid: o.restore_invalid != 0,
            allow_zfwj: o.allow_zfwj != 0,
            upper_first: o.upper_first != 0,
            autocorrect: o.autocorrect != 0,
            keep_english: o.keep_english != 0,
            learn: o.learn != 0,
            regional: o.regional != 0,
            english_mode: o.english_mode != 0,
        }
    }
}

/// Create an engine. Free it with `ot_engine_free`.
#[no_mangle]
pub extern "C" fn ot_engine_new() -> *mut Engine {
    // the word lists load on another thread, so the first word typed does not wait for them
    static WARM: std::sync::Once = std::sync::Once::new();
    WARM.call_once(|| {
        let _ = std::thread::Builder::new().name("opentelex-lists".into()).spawn(crate::correct::warm_up);
    });
    Box::into_raw(Box::new(Engine::new(Options::default())))
}

/// # Safety
/// `engine` must come from `ot_engine_new` and not be used afterwards.
#[no_mangle]
pub unsafe extern "C" fn ot_engine_free(engine: *mut Engine) {
    if !engine.is_null() {
        drop(Box::from_raw(engine));
    }
}

/// # Safety
/// `engine` from `ot_engine_new`; `opts` a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn ot_engine_set_options(engine: *mut Engine, opts: *const OTOptions) {
    if let (Some(e), Some(o)) = (engine.as_mut(), opts.as_ref()) {
        e.opts = (*o).into();
    }
}

/// Start over (mouse click, app switch, cursor moved by something else).
/// # Safety
/// `engine` from `ot_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn ot_engine_reset(engine: *mut Engine) {
    if let Some(e) = engine.as_mut() {
        e.reset();
    }
}

/// The cursor was put right after `before` (UTF-8 text already on screen): the next keys
/// carry on the word that ends it, so a tone key adds the tone to that word.
/// # Safety
/// `engine` from `ot_engine_new`; `before` a NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn ot_engine_resume(engine: *mut Engine, before: *const c_char) {
    if let (Some(e), Some(b)) = (engine.as_mut(), cstr(before)) {
        e.resume(b);
    }
}

/// # Safety
/// `engine` from `ot_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn ot_engine_temp_off_spelling(engine: *mut Engine) {
    if let Some(e) = engine.as_mut() {
        e.temp_off_spelling();
    }
}

/// # Safety
/// `engine` from `ot_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn ot_engine_temp_off(engine: *mut Engine) {
    if let Some(e) = engine.as_mut() {
        e.temp_off_engine();
    }
}

/// Process one key-down.
///
/// `key`: a printable ASCII character (lowercase for letters) or one of the
/// `OT_KEY_*` codes. `shift`, `caps_lock`, `command` (Command/Control/Option held).
///
/// # Safety
/// `engine` from `ot_engine_new`; `out` a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn ot_engine_key(
    engine: *mut Engine,
    key: u32,
    shift: bool,
    caps_lock: bool,
    command: bool,
    out: *mut OTResult,
) {
    let (Some(e), Some(out)) = (engine.as_mut(), out.as_mut()) else { return };
    *out = OTResult::default();
    let k = match key {
        OT_KEY_BACKSPACE => Key::Backspace,
        OT_KEY_TAB => Key::Tab,
        OT_KEY_ENTER => Key::Enter,
        OT_KEY_ESC => Key::Esc,
        OT_KEY_NAVIGATION => Key::Navigation,
        c if (0x20..0x7F).contains(&c) => Key::Char(char::from_u32(c).unwrap()),
        _ => Key::Other,
    };
    let r = e.key(k, Modifiers { shift, caps_lock, command });
    if r.text.len() > OT_MAX_TEXT {
        // never happens with real words; give up on this word rather than send half of it
        e.reset();
        return;
    }
    out.action = match r.action {
        Action::Pass => 0,
        Action::Replace => 1,
        Action::ReplaceThenKey => 2,
    };
    out.backspaces = r.backspaces as u16;
    out.len = r.text.len() as u16;
    for (i, ch) in r.text.iter().enumerate() {
        out.text[i] = *ch as u32;
    }
}

/// The text is about to be left (a click, ⌘↩): make a fix still waiting for the end of the
/// sentence now. `out` is a Replace, or Pass when there is none.
/// # Safety
/// `engine` from `ot_engine_new`; `out` a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn ot_engine_flush(engine: *mut Engine, out: *mut OTResult) {
    let (Some(e), Some(out)) = (engine.as_mut(), out.as_mut()) else { return };
    *out = OTResult::default();
    let r = e.flush();
    if r.text.len() > OT_MAX_TEXT {
        return;
    }
    out.action = match r.action {
        Action::Pass => 0,
        Action::Replace => 1,
        Action::ReplaceThenKey => 2,
    };
    out.backspaces = r.backspaces as u16;
    out.len = r.text.len() as u16;
    for (i, ch) in r.text.iter().enumerate() {
        out.text[i] = *ch as u32;
    }
}

/// The engine key for a macOS virtual key code (`kVK_*`, US positions).
#[no_mangle]
pub extern "C" fn ot_mac_key(keycode: u16) -> u32 {
    crate::mac::key_from_keycode(keycode)
}

/// Per-app Vietnamese / English memory, loaded from the saved blob (may be NULL / 0).
/// # Safety
/// `data` points to `len` readable bytes, or is NULL.
#[no_mangle]
pub unsafe extern "C" fn ot_app_memory_new(data: *const u8, len: usize) -> *mut AppMemory {
    let m = if data.is_null() { AppMemory::default() } else { AppMemory::decode(std::slice::from_raw_parts(data, len)) };
    Box::into_raw(Box::new(m))
}

/// # Safety
/// `mem` from `ot_app_memory_new`, not used afterwards.
#[no_mangle]
pub unsafe extern "C" fn ot_app_memory_free(mem: *mut AppMemory) {
    if !mem.is_null() {
        drop(Box::from_raw(mem));
    }
}

/// The value saved for `app` (bit 0: Vietnamese), or -1 if the app is new.
/// # Safety
/// `mem` from `ot_app_memory_new`; `app` a NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn ot_app_memory_get(mem: *const AppMemory, app: *const c_char) -> i32 {
    match (mem.as_ref(), cstr(app)) {
        (Some(m), Some(a)) => m.get(a).map(i32::from).unwrap_or(-1),
        _ => -1,
    }
}

/// # Safety
/// `mem` from `ot_app_memory_new`; `app` a NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn ot_app_memory_set(mem: *mut AppMemory, app: *const c_char, value: u8) {
    if let (Some(m), Some(a)) = (mem.as_mut(), cstr(app)) {
        m.set(a, value);
    }
}

/// Forget one entry (`app`), or everything (NULL).
/// # Safety
/// `mem` from `ot_app_memory_new`; `app` NULL or a NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn ot_app_memory_remove(mem: *mut AppMemory, app: *const c_char) {
    if let Some(m) = mem.as_mut() {
        if app.is_null() {
            m.remove(None);
        } else if let Some(a) = cstr(app) {
            m.remove(Some(a));
        }
    }
}

/// How many entries are saved.
/// # Safety
/// `mem` from `ot_app_memory_new`.
#[no_mangle]
pub unsafe extern "C" fn ot_app_memory_count(mem: *const AppMemory) -> usize {
    mem.as_ref().map_or(0, |m| m.len())
}

/// The `index`-th entry (key order): writes its key, NUL-terminated, into `out` (capacity `cap`,
/// cut short if it does not fit) and returns its value, or -1 past the end.
/// # Safety
/// `mem` from `ot_app_memory_new`; `out` NULL or `cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn ot_app_memory_entry(mem: *const AppMemory, index: usize, out: *mut c_char, cap: usize) -> i32 {
    let Some((key, value)) = mem.as_ref().and_then(|m| m.entry(index)) else { return -1 };
    if !out.is_null() && cap > 0 {
        let mut n = key.len().min(cap - 1);
        while !key.is_char_boundary(n) {
            n -= 1;
        }
        std::ptr::copy_nonoverlapping(key.as_ptr(), out as *mut u8, n);
        *out.add(n) = 0;
    }
    i32::from(value)
}

/// Write the blob to save into `out` (capacity `cap`); returns its full size.
/// Call with `out` NULL to get the size first.
/// # Safety
/// `mem` from `ot_app_memory_new`; `out` NULL or `cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn ot_app_memory_encode(mem: *const AppMemory, out: *mut u8, cap: usize) -> usize {
    let Some(m) = mem.as_ref() else { return 0 };
    let blob = m.encode();
    if !out.is_null() && cap >= blob.len() {
        std::ptr::copy_nonoverlapping(blob.as_ptr(), out, blob.len());
    }
    blob.len()
}

unsafe fn cstr<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    CStr::from_ptr(p).to_str().ok()
}

/// Load what the engine learned (the blob `ot_engine_learned_encode` wrote); replaces it all.
///
/// # Safety
/// `engine` from `ot_engine_new`; `data` points to `len` bytes (or is null).
#[no_mangle]
pub unsafe extern "C" fn ot_engine_learned_load(engine: *mut Engine, data: *const u8, len: usize) {
    if let Some(e) = engine.as_mut() {
        e.learned = if data.is_null() { Default::default() } else { crate::learn::Learned::decode(std::slice::from_raw_parts(data, len)) };
    }
}

/// Write what the engine learned into `out` if `cap` is large enough; returns the size. The blob
/// is UTF-8 text: a header line, then one line per entry, `keys TAB p|f TAB word TAB points TAB day`
/// (p: left as typed, f: fixed to word; active from 3 points).
///
/// # Safety
/// `engine` from `ot_engine_new`; `out` has room for `cap` bytes (or is null).
#[no_mangle]
pub unsafe extern "C" fn ot_engine_learned_encode(engine: *const Engine, out: *mut u8, cap: usize) -> usize {
    let Some(e) = engine.as_ref() else { return 0 };
    let blob = e.learned.encode();
    if !out.is_null() && cap >= blob.len() {
        std::ptr::copy_nonoverlapping(blob.as_ptr(), out, blob.len());
    }
    blob.len()
}

/// Whether anything was learned or forgotten since the last call (time to save).
///
/// # Safety
/// `engine` from `ot_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn ot_engine_learned_take_dirty(engine: *mut Engine) -> bool {
    engine.as_mut().is_some_and(|e| e.learned.take_dirty())
}

/// Today as a day number (e.g. days since 2000-01-01); entries not used for weeks fade.
///
/// # Safety
/// `engine` from `ot_engine_new`.
#[no_mangle]
pub unsafe extern "C" fn ot_engine_learned_set_day(engine: *mut Engine, day: u16) {
    if let Some(e) = engine.as_mut() {
        e.learned.set_day(day);
    }
}

/// Forget the entry for these keys (NULL: forget everything).
///
/// # Safety
/// `engine` from `ot_engine_new`; `keys` a C string or null.
#[no_mangle]
pub unsafe extern "C" fn ot_engine_learned_remove(engine: *mut Engine, keys: *const c_char) {
    if let Some(e) = engine.as_mut() {
        match cstr(keys) {
            Some(k) => e.learned.remove(k),
            None => e.learned.clear(),
        }
    }
}
