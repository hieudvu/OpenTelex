# Review: AUTOCORRECT.md (independent, skeptical)

Scope read: `docs/AUTOCORRECT.md`, `docs/PLAN.md` §7, `engine/Engine.cpp`, `macOS/ModernKey/OpenKey.mm`. Numbers marked *(measured)* come from a quick script over Viet74K syllables x the Google top-10k English list with a simplified Telex model; treat them as order-of-magnitude, and redo them against the real engine.

## 1. Verdict

The direction is right: rules + keystroke-level noisy channel, no seq2seq, no MLX at runtime. But the doc designs the wrong half first. It puts everything in a **retroactive word-boundary replacement** with an LM, a trained scorer and online weight updates, while most of the owner's examples (`tiengs`, `nguwoif`) are deterministic and belong **live in the per-keystroke parser**. Biggest risk: false positives from boundary replacement on the English/Vietnamese collision set, delivered through the flakiest part of the app (backspace + retype injection). One mangled English word a day loses to Unikey/EVKey's zero-surprise baseline.

## 2. Correctness and feasibility

| # | Problem | Why it matters / fix |
|---|---|---|
| 1 | **No baseline.** The doc never says what the legacy engine already does. | `checkSpelling` sets `tempDisableKey`; `checkRestoreIfWrongSpelling` (Engine.cpp:1204, called at :1339/:1396) already restores raw keys at word break when the syllable is invalid. That already fixes `user`, `review`, `deploy`. The real English problem is only words that are **valid Telex in both languages**. Measure the legacy engine first; every target should be a delta against it. |
| 2 | **Collision set is enumerable; the doc treats it as an LM problem.** | *(measured)* about 214 of the top-10k English words produce a different valid Vietnamese syllable, 15 of them in the top 100: `of→ò, is→í, if→ì, this→thí, has→há, now→nơ, how→hơ, her→hẻ, list→lít, most→mót, car→cả, max→mã, mix→mĩ, tax→tã`. About 353 more (`the, can, to, do, me`) give identical output, so there is no decision to make. "Context LM decides" is weak here: a Vietnamese syllable trigram has no English model, and the neighbours are often English too. Unigram prior + per-user memory does nearly all the work. Ship this as a precomputed table. |
| 3 | **Default for collisions is unstated.** | `max→mã` and `car→cả` must stay Vietnamese (the Telex contract). Only a tiny curated set (`of, if, is, this`) can default to English. The rest should be learned per user. |
| 4 | **Each lenient rule creates new English collisions.** | *(measured)* an "implicit hat" rule has a unique completion for about 1,400 key patterns and is ambiguous for about 160 (`tuongf→tuồng/tường`, `lons→lốn/lớn`, `duois→duối/dưới`). It also newly damages `use→uế`, `says→sấy`, `sue→suê`, which are restored correctly today. Required resolver order: valid Vietnamese as typed > raw is an English word > repaired Vietnamese > restore raw. |
| 5 | **"Self-generated 6-7k syllables, trust it over lists" is half right.** | Use two sets. A permissive rule-generated set for "valid as typed, never touch" and a strict attested + frequency set for correction targets. Example: `them` is rule-valid but unattested; an attested-only validity check would "repair" it to `thêm`. Rule generation also over-produces targets (my dictionary extraction contained junk like `pốt`, `plây`). |
| 6 | **Word boundary is undefined.** | The tap cannot see the caret. Mouse already resets the session (`isWordBreak`, OpenKey.mm:688), but arrows, Cmd+A, focus change, app switch and Tab must too. Correct only when the full word was typed contiguously in this session. Define "raw keys" after in-word backspaces and after `_typingStates` resurrects the previous word (Engine.cpp:435). |
| 7 | **Punctuation as a trigger.** | `.` `/` `@` `:` `_` `-` appear in `file.txt`, URLs, emails and identifiers. MVP: space only, perhaps `, ; ? !`. The Enter exemption is correct; add Tab. |
| 8 | **Injection layer is ignored.** | Boundary replacement = swallow space, N backspaces, retype, space. This is the same path as `vRestore` and `handleMacro`, which already need `SendEmptyCharacter`, step-by-step sending and the Chromium compound-Unicode fix. Backspace count depends on NFC vs compound per app. It races with browser autocomplete, IDE auto-pairing, macOS inline prediction and Google Docs. It needs a per-app pass matrix, not a footnote. |
| 9 | **Undo is unspecified.** | Cmd+Z undoes app-specific chunks and can leave half states. You need your own undo, and after a revert the word must be **pinned**, otherwise the next space corrects it again. |
| 10 | **Latency claims target the wrong thing.** | Compute under 1 ms is believable. The cost is injection (tens of ms in Electron) and anything blocking the tap callback: SQLite fsync and `NSSpellChecker` (XPC, unbounded) must never run there, or the tap gets disabled by timeout. Drop `NSSpellChecker`; use a static frequency list. |
| 11 | **Missing never-touch classes.** | Words with no Telex modifier key at all (`bank`, `deploy`); 3 keys or fewer; teencode and abbreviations (`ko, dc, ntn, vs, ok`); ALL-CAPS; mid-sentence Capitalised names (`Nguyen`, `Hieu`); tokens with digits or symbols; loan and place-name syllables (`Đắk Lắk`, `Pleiku`). |
| 12 | **Regional errors (d/gi, s/x, n/l) are borrowed from spell-check papers.** | These are spelling beliefs, not keystroke slips. Remove them from the generator and from scope. |
| 13 | **Logistic scorer trained on synthetic errors, then SGD-updated per user.** | The weights just invert the generator. Updating shared feature weights from a few events changes behaviour for unrelated words. Personalise per exact key sequence only. |
| 14 | **Evidence quality.** | I could not confirm the "19% on Telex" figure on the nrl-ai base card; search results point to a `telex_real_25` slice (25 sentences, about 17-18%) on the *small* card. The conclusion stands on first principles; do not hang it on that number. The Gboard/SwiftKey sentence is unsourced. |
| 15 | **Doc inconsistencies.** | PLAN §6.8 says "off by default"; AUTOCORRECT §5 says default "Chỉ khi chắc chắn". PLAN says small file; AUTOCORRECT says SQLite. |

**Live vs boundary.** Split errors into three classes:

| Class | Example | Where | Risk |
|---|---|---|---|
| A. Deterministic, unique completion, order variants | `tiengs`, `nguwoif`, `uow/uwo`, tone before coda | Live, per keystroke | Low, once the collision atlas is clean |
| B. Ambiguous completion | `truongf`, `muons` | Boundary, needs LM | Medium |
| C. Adjacent-key slips, edit distance on letters | `nguoo` for `nguoi` | Suggestion only | High |

Class A done live has no flicker, no retroactive surprise and no undo problem. It reads as "Telex being lenient", not autocorrect.

## 3. UX

- A CGEventTap IME has no marked text, so it cannot underline in the host app. Feedback must be out of band: a menu-bar pulse and "Last: tiéng → tiếng [Undo]" in the menu. Caret-anchored HUDs via AX are unreliable in Electron.
- Undo: Backspace immediately after a boundary correction reverts to what was typed and keeps the space; add a hotkey. This costs one extra Backspace when the user only wanted to delete the space, so say so.
- Determinism is a UX property. The same keys should give the same output. LM-dependent decisions and drifting weights break muscle memory. Learned changes should be discrete and listed ("`of` stays English"), not continuous.
- Defaults: A on; B opt-in Beta; C never automatic; all correction and learning off in terminals and IDEs. Replace the confidence slider with two toggles; a slider cannot be verified.

## 4. Learning loop

| Design | Problem | Change |
|---|---|---|
| Backspace within 2 s → "never correct" | One ambiguous event becomes permanent. Backspace also means "delete the space" or "retype differently". Timing is not intent. | Strong reject = revert **then retype the same raw keys**. Require 2 events. Entries decay and are visible. |
| "Kept through next word" = accept | People do not proofread. Survivorship bias makes the model more aggressive over time. | Implicit accepts never lower the shipped threshold. Only rejects move behaviour. |
| Missing best signal | Tone-key doubling (`off→of`, `iss→is`) is an explicit label for "raw intended", free from the keystroke layer. | Make it the primary signal for the collision set; after k uses keep English for that key. Provide an escape back to Vietnamese. |
| Hashing with per-machine salt | About 7k syllables + 100k English words reverse in milliseconds, and the salt sits beside the DB. It protects nothing and blocks debugging, edit-distance lookup and the "what did you learn" UI. | Plaintext, mode 0600, excluded from backups and iCloud, hard row cap with LRU. |
| `ngram(w1, w2)` user table | Bigram chains reconstruct phrases and names. This is the real privacy leak. | Cut it. |
| Open-vocabulary whitelist | Terminals do not always enable Secure Input (ssh passwords, tokens), so secrets land in the store. | Closed vocabulary: store a key only if the choice is in the Vietnamese or English lexicon. No learning in terminals; skip tokens with digits or symbols. |
| SQLite | Heavy for under 5k rows, and it adds a dependency to a core meant to be shared with Windows. | In-memory map + atomic flat file, written off the tap thread. |
| Cold start | Not addressed. | Ship the collision table with defaults, an IT term list, per-app priors. |

## 5. Evaluation

- Synthetic errors alone are circular: the model inverts its own generator. They test the plumbing, not accuracy.
- The input space is finite, so **test exhaustively**: every English word (100k + IT terms + an identifier corpus) through the engine; every Vietnamese syllable x every order variant; every 1-edit neighbour of every syllable key sequence (about 2M). The output is a confusion atlas checked into `core/tests`.
- Real data: (a) an opt-in dev-build key log on the owner's machine for 2-4 weeks, mining "typed X, backspaced, typed Y, kept" pairs; (b) a transcription task on the existing try-box page with 15-20 people typing Vi-lish sentences; (c) pain words from OpenKey/Unikey/EVKey issues. I am not aware of a public Telex keystroke dataset.
- VSEC and ViLexNorm are displayed-text errors and largely irrelevant. Using ViT5/BARTpho to check labels contradicts §1's own numbers; drop it.
- "< 0.1% false correction" has no denominator. Proposed gates:

| Metric | Gate |
|---|---|
| English/code words damaged that the legacy engine leaves intact (exhaustive) | 0 |
| Precision of automatic corrections on real logs | ≥ 99.5% |
| False corrections per 10k typed words | ≤ 1 |
| Recall | Report only; 30-40% is already a win |
| Dogfood undo rate | < 2% of corrections |
| Injection success per app (10-app matrix) | 100% on class A; documented exclusions for B |
| Poison test: 3 random bad signals | No decision changes outside those keys |

## 6. Neural / MLX

Skipping seq2seq and runtime MLX is correct. Go further:

- Tier 2 as written (BiGRU/Transformer, 1-5M params, `tract`/`candle`, ONNX) is unjustified. It would be 1-5 MB int8 and roughly 0.2-1 ms per candidate, which is feasible, but it adds a runtime dependency to solve class B, where a pruned syllable **bigram** (1-3 MB, not 5-30 MB) is enough.
- If the lexicon ever proves too coarse for "garbled Vietnamese or foreign word?", the first step is a hashed char 1-4-gram logistic score: about 50-100k int8 weights, about 100 KB, tens of microseconds, hand-rolled in Rust with no inference runtime. Try that before any GRU.
- MLX buys nothing for models under 1M parameters; they train in minutes on CPU. Make it a non-goal rather than an option.

## 7. Changes to the doc, in priority order

1. Add a "what the legacy engine already does" section with measured baseline numbers; make every target a delta.
2. Restructure around classes A/B/C. Move A into the live parser (Tier 0); demote edit-distance to suggestion only.
3. Add the collision atlas: resolver order, curated defaults, exhaustive tests, and a per-rule collision report.
4. Add the never-touch list (#11), the boundary definition (#6-7), undo + pinning, and the injection matrix.
5. Rewrite §3: explicit signals only (key doubling, revert + retype), per-key memory, closed vocabulary, plaintext, no user n-grams, no SGD on shared weights, no SQLite.
6. Rewrite §4: exhaustive tests + real key logs, the gates above; remove ViT5 label checking and regional errors.
7. Shrink Tier 2 to one paragraph (char-n-gram scorer if needed); remove runtime MLX, LoRA and `NSSpellChecker`.
8. Reconcile defaults and storage with PLAN.md.

**MVP (fastest value, lowest false-positive risk)**

| Step | Content | Ships as |
|---|---|---|
| M0 | Differential test + collision atlas on the legacy engine | Tests only |
| M1 | Lenient live Telex parser (class A) + resolver order + never-touch list. No LM, no learning. | On by default |
| M2 | Per-key memory from key doubling and revert; visible list in Settings | On by default |
| M3 | Class B at boundary with bigram LM, Backspace undo, menu-bar feedback | Opt-in Beta |
| Later | Class C suggestions; char-n-gram scorer | Only if data asks |
