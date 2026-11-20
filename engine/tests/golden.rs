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
