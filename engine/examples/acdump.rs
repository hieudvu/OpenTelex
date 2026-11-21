//! For tuning: each word of benchmark units typed alone, with and without autocorrect and
//! keep-English. Prints "kind<TAB>keys<TAB>meant<TAB>plain<TAB>with" where the two differ.
use opentelex_engine::{type_keys, Engine, Options};
use std::io::BufRead;
fn main() {
    let mut on = Options::default();
    on.restore_invalid = true;
    for a in std::env::args().skip(1) {
        let (i, v) = a[1..].split_once('=').unwrap();
        opentelex_engine::correct::set_param(i.parse().unwrap(), v.parse().unwrap());
    }
    let mut off = on;
    off.autocorrect = false;
    off.keep_english = false;
    for l in std::io::stdin().lock().lines() {
        let l = l.unwrap();
        let f: Vec<&str> = l.split('\t').collect();
        if f[0] != "W" {
            continue;
        }
        let keys = format!("{} ", f[1]);
        let a = type_keys(&mut Engine::new(off), &keys);
        let b = type_keys(&mut Engine::new(on), &keys);
        if a != b {
            let kind = if f[4] == "1" { "slip" } else if f[2] == "1" { "vi" } else { "en" };
            println!("{kind}\t{}\t{}\t{}\t{}", f[1], f[3], a.trim_end(), b.trim_end());
        }
    }
}
