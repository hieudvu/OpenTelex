//! Golden tests: every real syllable, and the behaviour cases in golden/rules.tsv.
use opentelex_engine::{type_keys, Engine, Method, Options};

fn opts(spec: &str) -> Options {
    let mut o = Options::default();
    for f in spec.split(',').filter(|f| *f != "-") {
        match f {
            "telex" => o.method = Method::Telex,
            "simple1" => o.method = Method::SimpleTelex1,
            "simple2" => o.method = Method::SimpleTelex2,
            "nospell" => o.spell_check = false,
            "oldtone" => o.modern_tone = false,
            "restore" => o.restore_invalid = true,
            "quicktelex" => o.quick_telex = true,
            "quickstart" => o.quick_start = true,
            "quickend" => o.quick_end = true,
            "upper" => o.upper_first = true,
            "zfwj" => o.allow_zfwj = true,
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
        let got = type_keys(&mut Engine::new(Options::default()), &format!("{keys} "));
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
        let (o, keys, want) = (&r[0], &r[1], &r[2]);
        let got = type_keys(&mut Engine::new(opts(o)), keys);
        if &got != want {
            bad.push(format!("[{o}] {keys:?} -> {got:?}, want {want:?}"));
        }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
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
    for spec in ["telex", "simple2", "restore", "telex,restore", "quickstart,quickend", "quicktelex", "zfwj", "upper"] {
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
