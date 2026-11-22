//! Shows every autocorrect fix for each key sequence on stdin, best first, and what the
//! gates say of the keys (English word, how Vietnamese the keys look).
use opentelex_engine::{correct, Options};
use std::io::BufRead;
fn main() {
    for l in std::io::stdin().lock().lines() {
        let l = l.unwrap();
        let k = l.trim();
        let (k, before) = k.split_once(' ').map_or((k, ""), |(b, k)| (k, b));
        let (r, floor) = correct::ranked(k, before, &Options::default());
        let top: Vec<String> = r.iter().take(6).map(|(t, s)| format!("{t} {s:.1}")).collect();
        println!("{k}\ten={}\tlm={:.1}\tfloor={floor:.1}\t{}", correct::is_english(k) as u8, correct::vietnamese_keys_score(k), top.join("  "));
    }
}
