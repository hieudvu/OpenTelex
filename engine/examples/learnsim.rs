//! Learning benchmark: one simulated person types a long text and repairs what comes out wrong,
//! the way people do; what the engine learns from that should make later words come out right
//! the first time more often.
//!
//! usage: learnsim [nolearn] < person.units   (tests/bench/prep.py --person: W lines have the
//! keys without slips as a sixth field)
//!
//! After each word and its space the person looks at it. If it is wrong they press Backspace
//! twice (which undoes a fix or gives back the keys when the engine offers that); if that doesn't
//! give the word they meant, they delete the rest of it and type it again without the slip.
//! Prints, for each quarter of the text, the words that came out wrong the first time.
use opentelex_engine::{Engine, Key, Modifiers, Options};
use std::io::{self, BufRead};

fn press(e: &mut Engine, c: char) {
    let key = match c {
        '\u{8}' => Key::Backspace,
        '\n' => Key::Enter,
        c => Key::Char(c.to_ascii_lowercase()),
    };
    e.key(key, Modifiers { shift: c.is_ascii_uppercase(), ..Default::default() });
}

/// The same for both tone placements (hóa / hoá) and case.
fn canon(w: &str) -> String {
    use std::collections::BTreeSet;
    let lower = w.to_lowercase();
    // compare the letters without tone, then the tone, as the benchmark scorer does
    let mut bare = String::new();
    let mut tone = BTreeSet::new();
    for ch in lower.chars() {
        match opentelex_engine::syllable::split_tone(ch) {
            Some((b, t)) => {
                bare.push(b);
                if t != opentelex_engine::syllable::Tone::None {
                    tone.insert(format!("{t:?}"));
                }
            }
            None => bare.push(ch),
        }
    }
    bare + &tone.into_iter().collect::<String>()
}

struct Word {
    keys: String,
    meant: String,
    vietnamese: bool,
    clean: String,
    sep: String,
}

fn main() {
    let learn = std::env::args().nth(1).as_deref() != Some("nolearn");
    let mut words: Vec<Vec<Word>> = vec![Vec::new()];
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "W" => words.last_mut().unwrap().push(Word {
                keys: f[1].into(),
                meant: f[3].into(),
                vietnamese: f[2] == "1",
                clean: f.get(5).unwrap_or(&f[1]).to_string(),
                sep: String::new(),
            }),
            "S" => {
                if let Some(w) = words.last_mut().unwrap().last_mut() {
                    w.sep.push_str(f.get(1).unwrap_or(&" "));
                }
            }
            _ => words.push(Vec::new()),
        }
    }
    let total: usize = words.iter().map(|m| m.len()).sum();
    let mut e = Engine::new(Options { learn, ..Options::default() });
    // wrong the first time, per quarter: [Vietnamese with a habitual slip, other Vietnamese, English]
    let mut wrong = [[0usize; 3]; 4];
    let mut seen = [[0usize; 3]; 4];
    let mut n = 0;
    for msg in &words {
        for w in msg {
            let q = (n * 4 / total.max(1)).min(3);
            n += 1;
            let cat = if !w.vietnamese { 2 } else if w.keys != w.clean { 0 } else { 1 };
            let start = e.line().len();
            // a word ends with a space (or what followed it in the text), as the scorer assumes
            let sep: String = if w.sep.starts_with(' ') || w.sep.is_empty() { " ".into() } else { w.sep.clone() };
            let end_char = sep.chars().next().unwrap();
            for c in w.keys.chars() {
                press(&mut e, c);
            }
            press(&mut e, end_char);
            let on_screen = |e: &Engine| -> String {
                let l = e.line();
                l[start.min(l.len())..].iter().collect::<String>().trim_end_matches(end_char).to_string()
            };
            seen[q][cat] += 1;
            if canon(&on_screen(&e)) != canon(&w.meant) {
                wrong[q][cat] += 1;
                if std::env::var("SHOW").is_ok() && (wrong[q][cat] <= 8 || std::env::var("SHOW").as_deref() == Ok("all")) {
                    eprintln!("cat {cat}: keys {:?} meant {:?} screen {:?} habit {:?} lm {:.1} line {:?}", w.keys, w.meant, on_screen(&e), e.learned.get(&w.keys.to_lowercase()), opentelex_engine::correct::vietnamese_keys_score(&w.keys), e.line().iter().collect::<String>());
                }
                // repair: Backspace twice, then if needed delete the word and type it cleanly
                press(&mut e, '\u{8}');
                press(&mut e, '\u{8}');
                if canon(&on_screen(&e)) != canon(&w.meant) {
                    while e.line().len() > start {
                        press(&mut e, '\u{8}');
                    }
                    for c in w.clean.chars() {
                        press(&mut e, c);
                    }
                }
                press(&mut e, end_char);
            }
            for c in sep.chars().skip(1) {
                press(&mut e, c);
            }
        }
        press(&mut e, '\n');
    }
    println!("learning {}: words wrong the first time, by quarter of the text", if learn { "on " } else { "off" });
    for (q, (wr, se)) in wrong.iter().zip(&seen).enumerate() {
        let pct = |i: usize| 100.0 * wr[i] as f64 / se[i].max(1) as f64;
        println!(
            "  Q{}  habitual slips {:5}/{:<5} ({:5.1}%)   other Vietnamese {:4}/{:<5} ({:4.2}%)   English {:4}/{:<5} ({:4.2}%)",
            q + 1,
            wr[0], se[0], pct(0), wr[1], se[1], pct(1), wr[2], se[2], pct(2)
        );
    }
    let learned = e.learned.list();
    println!("  learned: {} habits, {} contexts, style {:?}", learned.len(), e.learned.context_count(), e.learned.style);
    if std::env::var("SHOW").is_ok() {
        for (k, en) in learned.iter().take(60) {
            eprint!("{k}={:?}/{} ", en.habit, en.points);
        }
        eprintln!();
    }
}
