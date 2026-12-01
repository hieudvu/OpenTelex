//! Golden tests: every real syllable, and the behaviour cases in golden/rules.tsv.
use opentelex_engine::{type_keys, Engine, Method, Options};

/// Options from a comma list. Restore, autocorrect, keep-English, learning, regional spelling,
/// z/f/w/j and capitals after a full stop are off unless named ("restore", "ac",
/// "en", "learn", "regional", "zfwj", "upper") or "defaults" (the app's defaults)
/// is given, so the other tests check Telex itself.
fn opts(spec: &str) -> Options {
    let mut o = Options {
        autocorrect: false,
        keep_english: false,
        learn: false,
        restore_invalid: false,
        allow_zfwj: false,
        upper_first: false,
        ..Options::default()
    };
    for f in spec.split(',').filter(|f| *f != "-") {
        match f {
            "telex" => o.method = Method::Telex,
            "simple1" => o.method = Method::SimpleTelex1,
            "simple2" => o.method = Method::SimpleTelex2,
            "nospell" => o.spell_check = false,
            "oldtone" => o.modern_tone = false,
            "restore" => o.restore_invalid = true,
            "upper" => o.upper_first = true,
            "zfwj" => o.allow_zfwj = true,
            "ac" => o.autocorrect = true,
            "en" => o.keep_english = true,
            "learn" => o.learn = true,
            "regional" => o.regional = true,
            "enmode" => o = Options { english_mode: true, upper_first: false, ..Options::default() },
            "defaults" => o = Options::default(),
            _ => panic!("unknown option {f}"),
        }
    }
    o
}

fn rows(file: &str) -> Vec<Vec<String>> {
    let path = format!("{}/tests/golden/{file}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.split('\t').map(String::from).collect())
        .collect()
}

#[test]
fn every_real_syllable() {
    let mut bad = Vec::new();
    let rows = rows("syllables.tsv");
    assert!(rows.len() > 8000, "golden list too short: {}", rows.len());
    for r in &rows {
        let (keys, want) = (&r[0], &r[1]);
        // followed by a space so word-end rules ("thuở") apply
        let got = type_keys(&mut Engine::new(opts("-")), &format!("{keys} "));
        if got.trim_end() != want {
            bad.push(format!("{keys} -> {got:?}, want {want:?}"));
        }
    }
    assert!(bad.is_empty(), "{} of {} wrong:\n{}", bad.len(), rows.len(), bad[..bad.len().min(40)].join("\n"));
}

#[test]
fn rules() {
    let mut bad = Vec::new();
    for r in rows("rules.tsv") {
        // "\n" in the keys and the expected text is Enter
        let (o, keys, want) = (&r[0], &r[1].replace("\\n", "\n"), &r[2].replace("\\n", "\n"));
        let got = type_keys(&mut Engine::new(opts(o)), keys);
        if &got != want {
            bad.push(format!("[{o}] {keys:?} -> {got:?}, want {want:?}"));
        }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

/// With the app's defaults (autocorrect, keep English) every common syllable still comes out
/// as typed after a Vietnamese word. Exceptions, with reasons: tests/golden/english-wins.tsv.
#[test]
fn common_syllables_with_defaults() {
    let freq: std::collections::HashMap<String, f32> = std::fs::read_to_string(format!("{}/src/data/vi_syllables.tsv", env!("CARGO_MANIFEST_DIR")))
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('\t').map(|(w, c)| (w.to_string(), c.parse().unwrap())))
        .collect();
    let allowed: Vec<String> = rows("english-wins.tsv").into_iter().map(|r| r[0].clone()).collect();
    let mut bad = Vec::new();
    let mut checked = 0;
    for r in rows("syllables.tsv") {
        let (keys, want) = (&r[0], &r[1]);
        // common: one in a million words or more (either tone placement)
        let common = freq.get(want.as_str()).copied().unwrap_or(0.0) >= 1.0;
        if !common || allowed.contains(keys) {
            continue;
        }
        checked += 1;
        let got = type_keys(&mut Engine::new(opts("defaults")), &format!("tooi {keys} "));
        if got != format!("tôi {want} ") {
            bad.push(format!("{keys} -> {got:?}, want {want:?}"));
        }
    }
    assert!(checked > 4000, "only {checked} common syllables");
    assert!(bad.is_empty(), "{} of {checked} wrong:\n{}", bad.len(), bad.join("\n"));
}

/// The real syllables must also survive the other methods and every word-end rule
/// ("restore if not Vietnamese" must never undo a real word).
#[test]
fn every_real_syllable_under_other_options() {
    let rows = rows("syllables.tsv");
    // deliberate differences, with their reasons: tests/allowed-regressions.tsv
    let path = format!("{}/tests/allowed-regressions.tsv", env!("CARGO_MANIFEST_DIR"));
    let allowed: Vec<(String, String)> = std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let mut f = l.split('\t');
            (f.next().unwrap().to_string(), f.next().unwrap_or("").to_string())
        })
        .collect();
    for spec in ["telex", "simple2", "restore", "telex,restore", "zfwj", "upper"] {
        let mut bad = Vec::new();
        for r in &rows {
            let (keys, want) = (&r[0], &r[1]);
            // "upper": capital letter at the start of a sentence (after ". ")
            let (typed, want) = if spec == "upper" {
                let mut c = want.chars();
                let cap: String = c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default();
                (format!(". {keys} "), format!(". {cap}"))
            } else {
                (format!("{keys} "), want.clone())
            };
            let got = type_keys(&mut Engine::new(opts(spec)), &typed);
            let ok = allowed.iter().any(|(set, k)| k == keys && (set == "*" || spec.split(',').any(|p| p == set)));
            if got.trim_end() != want && !ok {
                bad.push(format!("{keys} -> {got:?}, want {want:?}"));
            }
        }
        assert!(bad.is_empty(), "[{spec}] {} wrong:\n{}", bad.len(), bad[..bad.len().min(30)].join("\n"));
    }
}

/// A full stop then Enter or Tab ends a sentence too (not in rules.tsv: no newline there), and
/// a fix undone after a full stop is learned as any other.
#[test]
fn full_stop_then_enter() {
    let cases = [
        ("giawx.\n", "giữa.\n"),
        ("giawx.\t", "giữa.\t"),
        ("giawx...\n", "giữa...\n"),
        ("giawx.\nddi", "giữa.\nĐi"),
    ];
    let mut bad = Vec::new();
    for (keys, want) in cases {
        let got = type_keys(&mut Engine::new(opts("defaults")), keys);
        if got != want {
            bad.push(format!("{keys:?} -> {got:?}, want {want:?}"));
        }
    }
    // learned as Backspace twice after a space is ("nguwowf << ,")
    let learned = |keys: &str, word: &str| {
        let mut e = Engine::new(opts("defaults"));
        type_keys(&mut e, keys);
        e.learned.list().into_iter().find(|(k, _)| *k == word).map(|(_, e)| format!("{e:?}"))
    };
    let want = learned("nguwowf << ,", "nguwowf");
    assert!(want.is_some());
    for keys in ["giawx. << ", "giawx. <<\n", "giawx. <<, "] {
        let got = learned(keys, "giawx");
        if got != want {
            bad.push(format!("{keys:?} learned {got:?}, want {want:?}"));
        }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

/// Full Telex with Caps Lock on: the ơ and ư of [ and ] are capitals too (not in rules.tsv: no
/// Caps Lock there).
#[test]
fn caps_lock_brackets() {
    use opentelex_engine::{Action, Key, Modifiers};
    let mut bad = Vec::new();
    for (keys, want) in [("t]", "TƯ"), ("nh] ", "NHƯ "), ("m[i", "MƠI")] {
        let mut e = Engine::new(opts("telex"));
        let mut text: Vec<char> = Vec::new();
        for c in keys.chars() {
            let out = e.key(Key::Char(c), Modifiers { caps_lock: true, ..Default::default() });
            let typed = if c.is_ascii_lowercase() { c.to_ascii_uppercase() } else { c };
            match out.action {
                Action::Pass => text.push(typed),
                a => {
                    text.truncate(text.len() - out.backspaces);
                    text.extend_from_slice(&out.text);
                    if a == Action::ReplaceThenKey {
                        text.push(typed);
                    }
                }
            }
        }
        let got: String = text.into_iter().collect();
        if got != want {
            bad.push(format!("{keys:?} -> {got:?}, want {want:?}"));
        }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

/// ⌘Z right after a fix is that fix undone (the app takes it back): learned as Backspace twice
/// is ("cho agy" came out gay, ⌘Z, and again: those keys are left alone).
#[test]
fn command_z_undoes_a_fix() {
    use opentelex_engine::{Key, Modifiers};
    let cmd_z = |e: &mut Engine| {
        e.key(Key::Char('z'), Modifiers { command: true, ..Default::default() });
    };
    // a Vietnamese fix: "nguwowf" is ngườ fixed to người
    let mut e = Engine::new(opts("defaults"));
    assert_eq!(type_keys(&mut e, "nguwowf "), "người ");
    cmd_z(&mut e);
    type_keys(&mut e, "|nguwowf ");
    cmd_z(&mut e);
    assert_eq!(type_keys(&mut e, "|nguwowf "), "ngườ ", "two ⌘Z after the fix: the keys left alone");
    // an English fix: the keys are a word of this person's
    let mut e = Engine::new(opts("defaults"));
    for _ in 0..2 {
        assert_eq!(type_keys(&mut e, "|reutrn "), "return ");
        cmd_z(&mut e);
    }
    assert_eq!(type_keys(&mut e, "|reutrn "), "reutrn ");
    // not after a word that was not fixed, and not long after
    let mut e = Engine::new(opts("defaults"));
    for _ in 0..3 {
        type_keys(&mut e, "nguwowf cos ");
        cmd_z(&mut e);
    }
    assert_eq!(type_keys(&mut e, "|nguwowf "), "người ");
}
