//! Types benchmark units (tests/bench/prep.py) into the engine, one message per line out.
//! usage: bench [options] < units.tsv   options: comma list as in tests/golden.rs, e.g. "restore"
use opentelex_engine::{type_keys, Engine, Method, Options};
use std::io::{self, BufRead, Write};

fn main() {
    let mut o = Options::default();
    if let Some(spec) = std::env::args().nth(1) {
        for f in spec.split(',').filter(|f| !f.is_empty() && *f != "-") {
            match f {
                "simple1" => o.method = Method::SimpleTelex1,
                "simple2" => o.method = Method::SimpleTelex2,
                "telex" => o.method = Method::Telex,
                "restore" => o.restore_invalid = true,
                "norestore" => o.restore_invalid = false,
                "noautocorrect" => o.autocorrect = false,
                "autocorrect" => o.autocorrect = true,
                "noenglish" => o.keep_english = false,
                "nolearn" => o.learn = false,
                "regional" => o.regional = true,
                "noupper" => o.upper_first = false,
                p if p.starts_with('p') && p.contains('=') => {
                    let (i, v) = p[1..].split_once('=').unwrap();
                    opentelex_engine::correct::set_param(i.parse().unwrap(), v.parse().unwrap());
                }
                _ => panic!("unknown option {f}"),
            }
        }
    }
    let mut e = Engine::new(o);
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut msg = String::new();
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let mut f = line.split('\t');
        match f.next() {
            Some("W") => msg.push_str(f.next().unwrap_or("")),
            Some("S") => msg.push_str(f.next().unwrap_or(" ")),
            Some("N") => {
                // Enter sends what is on screen: the typist ends the last word with a space first
                if !msg.ends_with(' ') {
                    msg.push(' ');
                }
                msg.push('\n');
                let text = type_keys(&mut e, &msg);
                writeln!(out, "{}", text.trim_end()).unwrap();
                msg.clear();
            }
            _ => {}
        }
    }
}
