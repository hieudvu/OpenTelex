//! The autocorrect evaluation of examples/eval.rs, with floors: fails when autocorrect fixes
//! fewer slips, makes more wrong fixes, or touches clean Vietnamese, English, code, names or
//! shorthand more than it did when the floors were set. Raise a floor when a number improves.
//! Run `cargo run --release --example eval` for the table.
#[allow(dead_code)]
#[path = "../examples/eval.rs"]
mod eval;

#[test]
fn autocorrect_evaluation() {
    let r = eval::run(None);
    eval::print(&r);
    let t = r.total();
    let mut bad = Vec::new();
    let mut check = |what: &str, ok: bool| {
        if !ok {
            bad.push(what.to_string());
        }
    };
    // slips that typed no real word: fixed, and never into the wrong word
    check("slips fixed: under 88%", t.recall() >= 88.0);
    check("wrong fixes: over 0.7% of the slips", (t.wrong as f64) <= 0.007 * (t.fixed + t.left + t.wrong) as f64);
    for (kind, floor) in [("extra", 89.0), ("doubled", 97.0), ("missing", 58.0), ("swap", 89.0), ("neighbour", 86.0), ("tone", 90.0), ("mark-missing", 65.0), ("mark-extra", 96.0)] {
        let s = r.slips.iter().find(|(k, _)| *k == kind).unwrap().1;
        check(&format!("{kind}: under {floor}% fixed ({:.1}%)", s.recall()), s.recall() >= floor);
    }
    // (mark-extra: a mark taken back inside a word that left a common English word on screen is
    // kept as the person made it: "beeen" is been, "dddos" ddos, "queeen" queen)
    // a tone key typed early and twice, and slips typed in capitals
    for (kind, floor, wrong) in [("tone-doubled", 95.0, 3), ("caps", 70.0, 6)] {
        let s = r.more.iter().find(|(k, _)| *k == kind).unwrap().1;
        check(&format!("{kind}: under {floor}% fixed ({:.1}%)", s.recall()), s.recall() >= floor);
        // (one other word changed: "its" before a slip of "nhất", see below)
        check(&format!("{kind}: over {wrong} wrong ({})", s.wrong), s.wrong <= wrong && s.real.2 == 0 && s.collateral <= 1);
    }
    // a slip that typed a real word is never turned into a third word
    check("real words changed into another word", t.real.2 <= 3);
    // (4 of these are "its": typed right, "ít nhất" and "ít rau" now come out right (the next
    // word says so), and a slip in that next word leaves "its" as it always was)
    check("other words of the sentence changed", t.collateral <= 7);
    // what was typed right stays
    check("clean Vietnamese words changed", r.clean.0 == 0);
    check("names in sentences changed", r.names.0 <= 3);
    check("English lines changed", r.english.0 == 0);
    check("code lines changed", r.code.0 == 0);
    check("shorthand, names, foreign words changed", r.foreign.0 == 0);
    // regional spelling: swaps fixed, never into a third word; a word typed without its marks
    // and a clean word are never rewritten by it
    check("regional swaps fixed: under 190", r.regional.fixed >= 190);
    check("regional swaps made a third word", r.regional.by_regional == 0 && r.regional.wrong <= 2);
    check("words without marks changed by regional spelling", r.unmarked.by_regional == 0 && r.unmarked.wrong == 0);
    check("clean words changed by regional spelling", r.regional_clean.0 == 0);
    assert!(bad.is_empty(), "worse than before:\n  {}", bad.join("\n  "));
}
