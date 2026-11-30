# Flow-parity eval corpus (scaffold)

This directory holds the deterministic case files for the G-series parity checks
in `docs/polish-settings-spec.md` section G. It is a scaffold: the case files are
written now, but no output has been scored yet. A later task wires a scorer to
these files.

## What this measures, and what it does not

This corpus measures Teletype against Flow's DOCUMENTED behaviour. It does not
measure Flow. Every expected value here is derived from the documented behaviour
named in section G and the owner decisions, not from observing Flow's live
output. Until the manual 60-utterance comparison in section G is run, the actual
gap to Flow is UNMEASURED, and the words "Flow parity" must not appear in product
copy.

## How to run

```bash
python3 scripts/eval/flow_parity_gate.py
```

The gate loads every `*.jsonl` in this directory, validates the schema
(required fields, unique ids, non-empty strings, no em dash), and prints a
per-file case count against its target. It exits 0 when the corpus is valid and
2 when it is not. It does not call a model and does not score any output. It is
not wired into CI.

## Files and what each measures

| File | Check | What it measures | Target |
|---|---|---|---|
| `g02_formal.jsonl` | G2 | Formal: sentence-start capitals and a final period | 30 |
| `g03_casual.jsonl` | G3 | Casual: capitals kept; final period dropped in messaging categories | 30 |
| `g04_very_casual.jsonl` | G4 | Very casual: no sentence-start capitals, no final period; proper nouns, acronyms and "I" keep their capitals (see `case_policy`) | 30 |
| `g05_excited.jsonl` | G5 | Excited: at least one exclamation mark, no added words | 30 |
| `g07_cleanup_off.jsonl` | G7 | Cleanup Off: fillers and repairs left exactly as dictated; only dictionary correction applies | 50 |
| `g08_cleanup_light.jsonl` | G8 | Cleanup Light: filler recall, content words preserved, change share | 100 |
| `g10_backtrack_positive.jsonl` | G10 | Backtrack positive: exact-match resolution, including "Let's do coffee at 2 actually 3" to "Let's do coffee at 3" | 40 |
| `g11_backtrack_negative.jsonl` | G11 | Backtrack negative: no retraction on emphasis, including "I actually enjoyed the movie" unchanged | 20 |
| `g12_spoken_punctuation.jsonl` | G12 | Spoken punctuation and breaks: 2 cases per command (period, full stop, comma, question mark, exclamation point, colon, semicolon, new line, new paragraph) | 18 |
| `g13_spoken_lists.jsonl` | G13 | Spoken lists: "one, two" and "first, second" become a list, markers removed | 20 |

The Target column is the spec's "Corpus needed" count. The current count is below
the target for most files; the gate prints the gap so it is visible.

## Case schema

Each line is one JSON object with:

- `id`: unique within the file
- `input`: the dictated text, as spoken
- `expected`: the exact expected output (for exact-match checks), OR
- `expected_properties`: an object of properties the output must satisfy (for
  property checks)
- `notes`: what the case pins

Some files add a field: `category` (g03), `case_policy` (g04), `command` (g12).

## Out of scope for this scaffold

G1, G6, G9, and G14 to G17 need engine or model access and are not scaffolded
here. No output has been scored. Nothing in this directory is a parity claim.

## UNMEASURED (from section G)

- The quality of Flow's cloud model on free text, and its published zero-edit
  and latency figures.
- Anything on human speech at scale. The repo corpus is synthesised audio, which
  validates the harness only.
- Non-English behaviour. Styles and backtrack are English only on both sides.
- Flow's iOS and Android behaviour.
- Whether learning improves accuracy.
- Exact Flow rules for "less punctuation" and "more exclamations".
- The measured gap against Flow itself (the manual 60-utterance set). Until it is
  done, the gap is UNMEASURED.
