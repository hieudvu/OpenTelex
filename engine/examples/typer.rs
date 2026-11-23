//! Same interface as engine/tests/oracle.cpp: one key sequence per line on stdin,
//! prints "<input>\t<text>". Flags mirror the oracle's. Autocorrect and keep-English are off
//! (the legacy engine has neither) unless --autocorrect 1 / --keep-english 1 / --learn 1.
use opentelex_engine::{type_keys, Engine, Method, Options};
use std::io::{self, BufRead, Write};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut o = Options { autocorrect: false, keep_english: false, learn: false, restore_invalid: false, allow_zfwj: false, upper_first: false, ..Options::default() };
    for kv in args.chunks(2) {
        let (k, v) = (kv[0].as_str(), kv.get(1).map(|s| s.as_str()).unwrap_or(""));
        let b = v == "1";
        match k {
            "--type" => o.method = match v { "telex" => Method::Telex, "simple2" => Method::SimpleTelex2, _ => Method::SimpleTelex1 },
            "--spelling" => o.spell_check = b,
            "--modern" => o.modern_tone = b,
            "--restore" => o.restore_invalid = b,
            "--zfwj" => o.allow_zfwj = b,
            // (the legacy oracle's quick start / end consonants are gone from the engine)
            "--quick-start" | "--quick-end" => {}
            "--upper-first" => o.upper_first = b,
            "--autocorrect" => o.autocorrect = b,
            "--keep-english" => o.keep_english = b,
            "--learn" => o.learn = b,
            "--regional" => o.regional = b,
            _ => panic!("unknown flag {k}"),
        }
    }
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        if line.is_empty() || line.starts_with('#') { continue; }
        let mut e = Engine::new(o);
        // "\n" in a line is Enter (the result shows it the same way)
        let got = type_keys(&mut e, &line.replace("\\n", "\n")).replace('\n', "\\n");
        writeln!(out, "{}\t{}", line, got).unwrap();
    }
}
