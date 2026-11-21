//! Shows every autocorrect fix for each key sequence on stdin, best first.
use opentelex_engine::{correct, Options};
use std::io::BufRead;
fn main() {
    for l in std::io::stdin().lock().lines() {
        let l = l.unwrap();
        let r = correct::ranked(l.trim(), &Options::default());
        let top: Vec<String> = r.iter().take(6).map(|(t, s)| format!("{t} {s:.1}")).collect();
        println!("{}\t{}", l.trim(), top.join("  "));
    }
}
