// Prints the words on stdin (one per line, "word count" is fine) that the macOS English spell
// checker accepts as they are or with a capital first letter (names: paris, london). Used by
// gen_autocorrect_data.py to keep real English words only.
// usage: swift tests/en_spell_ok.swift < en_50k.txt > en_spell_ok.txt
import AppKit

let checker = NSSpellChecker.shared
checker.automaticallyIdentifiesLanguages = false
_ = checker.setLanguage("en")
while let line = readLine() {
    guard let word = line.split(separator: " ").first.map(String.init), !word.isEmpty else { continue }
    let ok = { (w: String) in
        checker.checkSpelling(of: w, startingAt: 0, language: "en", wrap: false, inSpellDocumentWithTag: 0, wordCount: nil).location == NSNotFound
    }
    if ok(word) || ok(word.prefix(1).uppercased() + word.dropFirst()) { print(word) }
}
