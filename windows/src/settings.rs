//! `%APPDATA%\OpenTelex\settings.ini`, shared with the settings window
//! (settings/Settings.cs): one `key=value` per line, unknown lines ignored.

use std::path::{Path, PathBuf};

use opentelex_engine::telex::Method;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchKey {
    AltZ,
    CtrlShift,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub vietnamese: bool,
    pub method: Method,
    pub modern_tone: bool,
    pub spell_check: bool,
    pub restore_invalid: bool,
    pub allow_zfwj: bool,
    pub upper_first: bool,
    pub autocorrect: bool,
    pub regional: bool,
    pub keep_english: bool,
    pub learn: bool,
    pub switch_key: SwitchKey,
}

/// The macOS app's defaults (Defaults.swift).
impl Default for Settings {
    fn default() -> Settings {
        Settings {
            vietnamese: true,
            method: Method::SimpleTelex1,
            modern_tone: false,
            spell_check: true,
            restore_invalid: true,
            allow_zfwj: true,
            upper_first: true,
            autocorrect: true,
            regional: true,
            keep_english: true,
            learn: true,
            switch_key: SwitchKey::AltZ,
        }
    }
}

impl Settings {
    pub fn parse(text: &str) -> Settings {
        let mut s = Settings::default();
        for line in text.trim_start_matches('\u{FEFF}').lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            let value = value.trim();
            let on = value == "1";
            match key.trim() {
                "vietnamese" => s.vietnamese = on,
                "method" => {
                    s.method = match value {
                        "telex" => Method::Telex,
                        "simple2" => Method::SimpleTelex2,
                        _ => Method::SimpleTelex1,
                    }
                }
                "modern_tone" => s.modern_tone = on,
                "spell_check" => s.spell_check = on,
                "restore_invalid" => s.restore_invalid = on,
                "allow_zfwj" => s.allow_zfwj = on,
                "upper_first" => s.upper_first = on,
                "autocorrect" => s.autocorrect = on,
                "regional" => s.regional = on,
                "keep_english" => s.keep_english = on,
                "learn" => s.learn = on,
                "switch_key" => {
                    s.switch_key = match value {
                        "ctrl_shift" => SwitchKey::CtrlShift,
                        "off" => SwitchKey::Off,
                        _ => SwitchKey::AltZ,
                    }
                }
                _ => {}
            }
        }
        s
    }

    pub fn encode(&self) -> String {
        let method = match self.method {
            Method::Telex => "telex",
            Method::SimpleTelex1 => "simple1",
            Method::SimpleTelex2 => "simple2",
        };
        let switch_key = match self.switch_key {
            SwitchKey::AltZ => "alt_z",
            SwitchKey::CtrlShift => "ctrl_shift",
            SwitchKey::Off => "off",
        };
        let flags = [
            ("vietnamese", self.vietnamese),
            ("modern_tone", self.modern_tone),
            ("spell_check", self.spell_check),
            ("restore_invalid", self.restore_invalid),
            ("allow_zfwj", self.allow_zfwj),
            ("upper_first", self.upper_first),
            ("autocorrect", self.autocorrect),
            ("regional", self.regional),
            ("keep_english", self.keep_english),
            ("learn", self.learn),
        ];
        let mut text = format!("method={method}\nswitch_key={switch_key}\n");
        for (key, on) in flags {
            text.push_str(&format!("{key}={}\n", u8::from(on)));
        }
        text
    }
}

/// `%APPDATA%\OpenTelex`
pub fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("OpenTelex"))
}

pub fn load() -> Settings {
    folder()
        .and_then(|f| std::fs::read_to_string(f.join("settings.ini")).ok())
        .map_or_else(Settings::default, |text| Settings::parse(&text))
}

/// Write the whole file at once: a reader never sees half of it.
pub fn write(path: &Path, data: &[u8]) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let temp = path.with_extension("tmp");
    if std::fs::write(&temp, data).is_ok() {
        let _ = std::fs::rename(&temp, path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let s = Settings {
            vietnamese: false,
            method: Method::Telex,
            modern_tone: true,
            learn: false,
            switch_key: SwitchKey::CtrlShift,
            ..Settings::default()
        };
        assert_eq!(Settings::parse(&s.encode()), s);
    }

    #[test]
    fn missing_and_unknown_lines_keep_defaults() {
        assert_eq!(Settings::parse(""), Settings::default());
        assert_eq!(Settings::parse("\u{FEFF}future=1\r\nnonsense\r\n"), Settings::default());
        assert!(!Settings::parse("\u{FEFF}autocorrect=0\r\n").autocorrect);
    }
}
