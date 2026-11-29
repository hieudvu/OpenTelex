//! Next-word resolution ("tooid nay " -> "tối nay "): a slip of two or more words about as
//! likely is left as typed, and the word after it chooses. This changes a word the cursor has
//! already left, so every way that can go wrong is pinned down here: what is sent to the app,
//! when it must not fire, undo, and that a real word is never touched.
use opentelex_engine::{type_keys, Action, Engine, Key, Modifiers, Options, Output};

fn engine() -> Engine {
    Engine::new(Options::default())
}

fn typed(keys: &str) -> String {
    type_keys(&mut engine(), keys)
}

/// Type `keys` (letters, spaces, punctuation) and give the output of the last key.
fn last_output(e: &mut Engine, keys: &str) -> Output {
    let mut out = Output::pass();
    for c in keys.chars() {
        out = e.key(Key::Char(c.to_ascii_lowercase()), Modifiers { shift: c.is_ascii_uppercase(), ..Default::default() });
    }
    out
}

fn line(e: &Engine) -> String {
    e.line().iter().collect()
}

/// The app deletes and types: both words are replaced in one go, counted in characters on
/// screen, the word being finished included, and the key that ended it is sent after.
#[test]
fn what_the_app_is_told() {
    let mut e = engine();
    let out = last_output(&mut e, "tooid nay ");
    // on screen "tooid nay": the first "t" stays, "ooid nay" (8) goes, "ối nay" comes, then the space
    assert_eq!(out, Output { action: Action::ReplaceThenKey, backspaces: 8, text: "ối nay".chars().collect() });
    assert_eq!(line(&e), "tối nay ");

    // the second word fixed in the same go: its keys as on screen ("nayy") are deleted too
    let mut e = engine();
    let out = last_output(&mut e, "tooid nayy ");
    assert_eq!(out, Output { action: Action::ReplaceThenKey, backspaces: 9, text: "ối nay".chars().collect() });
    assert_eq!(line(&e), "tối nay ");

    // a second word Telex has already changed on screen ("nafy" shows "này"): 3 characters, not 4 keys
    let mut e = engine();
    last_output(&mut e, "banj nafy");
    assert_eq!(line(&e), "bạn này");

    // a capital at the start of a sentence is kept; nothing is shared, so all 9 go
    let mut e = engine();
    let out = last_output(&mut e, "tooid nay, ");
    assert_eq!(out, Output::pass());
    assert_eq!(line(&e), "tối nay, ");
    assert_eq!(typed("Tooid nay "), "Tối nay ");
}

/// Backspace twice puts both words back as they were, in one replacement; the pair is then
/// left alone, and learned after it was undone twice.
#[test]
fn undo() {
    let mut e = engine();
    last_output(&mut e, "tooid nay ");
    assert_eq!(e.key(Key::Backspace, Modifiers::default()), Output::pass());
    let out = e.key(Key::Backspace, Modifiers::default());
    // on screen "tối nay": "t" stays, "ối nay" (6) goes, "ooid nay" comes back
    assert_eq!(out, Output { action: Action::Replace, backspaces: 6, text: "ooid nay".chars().collect() });
    assert_eq!(line(&e), "tooid nay");
    // going on: it stays as put back
    assert_eq!(last_output(&mut e, " "), Output::pass());
    assert_eq!(line(&e), "tooid nay ");

    assert_eq!(typed("tooid nay <<"), "tooid nay");
    assert_eq!(typed("tooid nay,<<"), "tooid nay");
    assert_eq!(typed("tooid nayy <<"), "tooid nayy");
    // one Backspace only takes the space; typing on changes the second word, the fix stays
    assert_eq!(typed("tooid nay <x "), "tối nãy ");
    // undone twice: this person's word, never fixed again
    assert_eq!(typed("tooid nay << tooid nay << tooid nay tooid nay "), "tooid nay tooid nay tooid nay tooid nay ");
}

/// Only a space or , ? ! after the second word resolves, as for autocorrect itself: Enter and
/// Tab (the message is sent, the field left: no undo), an arrow key, Esc or an unknown key
/// (the cursor moves), a full stop, and / : ; ) of a URL, a path or code never change the text.
#[test]
fn only_at_a_space_or_comma() {
    for key in [Key::Enter, Key::Tab, Key::Esc, Key::Navigation, Key::Other] {
        let mut e = engine();
        last_output(&mut e, "tooid nay");
        assert_eq!(e.key(key, Modifiers::default()), Output::pass(), "{key:?}");
    }
    for end in ['.', '/', ':', ';', ')', '-', '_', '@', '=', '\'', '"', '1'] {
        let mut e = engine();
        assert_eq!(last_output(&mut e, &format!("tooid nay{end}")), Output::pass(), "{end:?}");
        assert_eq!(line(&e), format!("tooid nay{end}"));
    }
    assert_eq!(typed("tooid nay.com "), "tooid nay.com ");
    assert_eq!(typed("tooid nay. "), "tooid nay. ");
    assert_eq!(typed("tooid nay\n"), "tooid nay\n");
    assert_eq!(typed("tooid nay\t"), "tooid nay\t");
    assert_eq!(typed("tooid nay, "), "tối nay, ");
    assert_eq!(typed("tooid nay? "), "tối nay? ");
    assert_eq!(typed("tooid nay! "), "tối nay! ");
}

/// The same holds for the other fix of the word before (a Vietnamese reading made English by
/// the next word): never at an arrow key, Esc or an unknown key.
#[test]
fn no_change_of_the_word_before_at_an_arrow_key() {
    assert_eq!(typed("been "), "bên ");
    assert_eq!(typed("been to "), "been to ");
    assert_eq!(typed("been to\n"), "been to\n");
    for key in [Key::Esc, Key::Navigation, Key::Other] {
        let mut e = engine();
        last_output(&mut e, "been to");
        assert_eq!(line(&e), "bên to");
        assert_eq!(e.key(key, Modifiers::default()), Output::pass(), "{key:?}");
    }
}

/// The cursor left the place, or the first word was touched: nothing is resolved.
#[test]
fn cursor_moved_or_word_edited() {
    // a click or app switch between the words (the app resets the engine)
    assert_eq!(typed("tooid |nay "), "tooid nay ");
    assert_eq!(typed("tooid nay| "), "tooid nay ");
    // an arrow key between the words, and in the second word
    for at in [6, 8] {
        let mut e = engine();
        let keys = "tooid nay";
        last_output(&mut e, &keys[..at]);
        e.key(Key::Navigation, Modifiers::default());
        assert_eq!(last_output(&mut e, &format!("{} ", &keys[at..])), Output::pass(), "arrow after {at} keys");
    }
    // Command, Control or Option held (a shortcut)
    let mut e = engine();
    last_output(&mut e, "tooid ");
    e.key(Key::Char('a'), Modifiers { command: true, ..Default::default() });
    assert_eq!(last_output(&mut e, "nay "), Output::pass());
    // Backspace into the first word and out again
    assert_eq!(typed("tooid < nay "), "tooid nay ");
    assert_eq!(typed("tooid <<d nay "), "tooid nay ");
    // Backspace in the second word: it was not typed in one go
    assert_eq!(typed("tooid nay<y "), "tooid nay ");
    assert_eq!(typed("tooid nat<y "), "tooid nay ");
    // two spaces, punctuation or a number between them
    assert_eq!(typed("tooid  nay "), "tooid  nay ");
    assert_eq!(typed("tooid , nay "), "tooid , nay ");
    assert_eq!(typed("tooid 5 nay "), "tooid 5 nay ");
    assert_eq!(typed("tooid 2 "), "tooid 2 ");
    // Telex turned off for the second word (Command tapped)
    let mut e = engine();
    last_output(&mut e, "tooid n");
    e.temp_off_engine();
    assert_eq!(last_output(&mut e, "ay "), Output::pass());
    assert_eq!(line(&e), "tooid nay ");
}

/// What follows must be a Vietnamese word, in lowercase, that goes with one of the fixes:
/// English, shorthand, a name, a word that goes with none or with two of them about as well
/// leave the first word as typed.
#[test]
fn only_a_word_that_tells() {
    for keys in [
        "tooid test ",
        "tooid ok ",
        "tooid ko ",
        "tooid dc ",
        "tooid j ",
        "tooid ddi ",
        "tooid Nay ",
        "tooid NAY ",
        "tooid Nam ",
        // mid-sentence capital on the first word: a name, no slip at all
        "anh Tooid nay ",
    ] {
        let want = typed(&keys.replace("tooid ", "tooid |").replace("Tooid ", "Tooid |"));
        assert_eq!(typed(keys), want, "{keys:?}");
        assert!(typed(keys).to_lowercase().contains("tooid"), "{keys:?}");
    }
    // "vào chỗ" and "vài chỗ" are both said: "chỗ" does not tell
    assert_eq!(typed("vaoif choox "), "vaoif chỗ ");
}

/// A real word is never changed by the word after it: every common syllable, typed right and
/// followed by every very common one, comes out as it does alone.
#[test]
fn a_real_word_is_never_changed_by_the_next() {
    let read = |file: &str| std::fs::read_to_string(format!("{}/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let freq: std::collections::HashMap<String, f32> = read("src/data/vi_syllables.tsv")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('\t').map(|(w, c)| (w.to_string(), c.split('\t').next().unwrap().parse().unwrap())))
        .collect();
    let mut words: Vec<(String, String, f32)> = read("tests/golden/syllables.tsv")
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut f = l.split('\t');
            let (keys, word) = (f.next()?, f.next()?);
            Some((keys.to_string(), word.to_string(), *freq.get(word)?))
        })
        .collect();
    words.sort_by(|a, b| b.2.total_cmp(&a.2));
    words.dedup_by(|a, b| a.1 == b.1);
    let (firsts, nexts) = (&words[..words.len().min(1500)], &words[..120]);
    let mut checked = 0;
    let mut bad = Vec::new();
    for (keys, word, _) in firsts {
        let alone = typed(&format!("{keys} "));
        if alone.trim_end() != word {
            continue; // an English word wins alone ("the"): not this test's business
        }
        for (next, _, _) in nexts {
            if opentelex_engine::correct::english_pair(keys, next) > 0.0 {
                continue; // an English pair ("its own", "this car"): revisable on purpose
            }
            let got = typed(&format!("{keys} {next} "));
            checked += 1;
            if got.split(' ').next() != Some(word.as_str()) {
                bad.push(format!("{keys} {next} -> {got:?}"));
            }
        }
    }
    assert!(checked > 150_000, "only {checked} pairs");
    assert!(bad.is_empty(), "{} of {checked}:\n{}", bad.len(), bad[..bad.len().min(40)].join("\n"));
}

/// Random typing over slips, the words that resolve them, edits and breaks: the engine's idea
/// of the screen stays what the app has put there, and it never deletes more than it typed.
#[test]
fn engine_and_screen_stay_in_step() {
    const PIECES: &[&str] = &[
        "tooid nay", "tooid nay", "Tooid nay", "tooid nayy", "maas rooif", "been to", "nay", "nayy", "vaoif", "choox", "maas", "rooif", "banj", "tooi", "ddi", "test", "ko", "Tooid", "Nay", " ", " ", " ", " ", ",", ".", "?",
        "<", "<", "|", "\n", "\t", "→", "1", "/",
    ];
    let mut seed = 0x2545F4914F6CDD1Du64;
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let mut resolved = 0;
    for _ in 0..20_000 {
        let mut e = Engine::new(Options { regional: below(2) == 0, learn: below(2) == 0, ..Options::default() });
        let mut text: Vec<char> = Vec::new();
        let mut mark = 0;
        let mut keys = String::new();
        for _ in 0..(2 + below(12)) {
            let piece = PIECES[below(PIECES.len())];
            keys.push_str(piece);
            for ch in piece.chars() {
                let (key, shift) = match ch {
                    '<' => (Key::Backspace, false),
                    '|' => {
                        e.reset();
                        mark = text.len();
                        continue;
                    }
                    '\n' => (Key::Enter, false),
                    '\t' => (Key::Tab, false),
                    '→' => (Key::Navigation, false),
                    c if c.is_ascii_uppercase() => (Key::Char(c.to_ascii_lowercase()), true),
                    c => (Key::Char(c), false),
                };
                let out = e.key(key, Modifiers { shift, ..Default::default() });
                let typed = match key {
                    Key::Char(c) => Some(if shift { c.to_ascii_uppercase() } else { c }),
                    _ => None,
                };
                match out.action {
                    Action::Pass => match key {
                        Key::Backspace => {
                            text.pop();
                            mark = mark.min(text.len());
                        }
                        Key::Char(_) => text.extend(typed),
                        _ => mark = text.len(),
                    },
                    Action::Replace | Action::ReplaceThenKey => {
                        assert!(out.backspaces <= text.len() - mark, "{keys:?}: deletes past what it typed");
                        // two words changed: never at an arrow key (Enter may still make the word
                        // before English, "been to"; a slip is resolved only at a space or , ? !)
                        let two_words = out.text.contains(&' ') || text[text.len() - out.backspaces..].contains(&' ');
                        if two_words {
                            assert!(key != Key::Navigation, "{keys:?}: the word before changed at {key:?}");
                            resolved += 1;
                        }
                        text.truncate(text.len() - out.backspaces);
                        text.extend_from_slice(&out.text);
                        if out.action == Action::ReplaceThenKey {
                            match key {
                                Key::Char(_) => text.extend(typed),
                                _ => mark = text.len(),
                            }
                        }
                    }
                }
                assert_eq!(e.line(), &text[mark..], "keys {keys:?}");
            }
        }
    }
    assert!(resolved > 200, "only {resolved} two-word replacements: the test no longer reaches them");
}
