# A prompt can be wrong without being broken

- **ID:** L-2026-12-25-rewriter-tone
- **Date:** 2026-12-25
- **Agent:** Buffy (Freebuff)
- **Area:** `teletype-core/src/transforms` (Rewriter prompt)
- **Status:** verified (code + unit tests; no eval run of the new text yet)

## Problem

The Rewriter transform asked for "well-structured, **formal**, simple yet
easy-to-understand English" on every run, whatever the user asked for.

## Symptoms

The same dictated paragraph came out in a different voice depending on which
button was pressed. A user instruction such as "make it casual" was fought by
the instruction itself, and the shared `CORE_RULES` ("keep the speaker's level
of formality unless USER PREFERENCES set a tone") contradicted the task text two
lines below it.

## Why it survived review

Nothing failed. The prompt compiled, the model answered, the transform passed
its validators, and no test asserted *tone*. A prompt bug looks like a style
preference until someone compares two transforms on one paragraph.

## Second defect, same function

`ctx.user_instruction.as_deref().unwrap_or("improve clarity")` only treats
`None` as missing. A blank or whitespace box produced
`Additional instruction from the user:` with nothing after it, and the model
invented a task. The value was also interpolated raw, so a newline or a `<<<`
in it could reach the same block as the transcript fence.

## Fix

- Task text keeps the speaker's voice and lets the instruction set the tone.
- `one_line_instruction` collapses the value to one quoted line, strips `<>` and
  quotes, drops control characters, and caps it at 400 characters. Blank becomes
  `DEFAULT_REWRITER_INSTRUCTION`.
- `rewriter_instruction_legacy()` + `migrate_rewriter()` move a stale stored row
  onto the new text and leave a row the user edited alone.

## Reusable lesson

When two prompts disagree about tone, register or length, the model obeys the
nearer one and the app looks inconsistent rather than broken. Check a transform
prompt against `CORE_RULES`, against the other transforms, and against the
user's own instruction field - then assert the property in a test. Also: any
free-text field that lands above the data fence is an injection surface, not
just a UX detail.
