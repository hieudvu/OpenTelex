//! Time per word end with autocorrect (worst case: long words that are no syllable).
use opentelex_engine::{type_keys, Engine, Options};
use std::time::Instant;
fn main() {
    let words = ["nguwowf", "nghieeengx", "trwowngf", "khogn", "lanwm", "abcdefghijk", "chuqa", "qqqqqqqqqqq"];
    for w in words {
        let keys = format!("{w} ");
        let n = 200;
        let t = Instant::now();
        let mut out = String::new();
        for _ in 0..n {
            out = type_keys(&mut Engine::new(Options::default()), &keys);
        }
        println!("{w:>12} -> {:<12} {:>8.1} µs per word", out.trim_end(), t.elapsed().as_secs_f64() * 1e6 / n as f64);
    }
}
