---
id: L101
title: A contract-test row can go silently vacuous when the UI file it names moves
status: verified
type: testing
area: "tests / ipc_contract.rs contract_03 and contract_10"
agent: "Claude (P3-3 of docs/polish-settings-spec.md)"
tool: "Claude Code"
date: 2026-11-29
---

# A contract-test row can go silently vacuous when the UI file it names moves

## Problem

P3-3 deleted `StylesScreen.tsx` and `PersonalizationScreen.tsx`. Four rows in
`crates/teletype-core/tests/ipc_contract.rs` (`WIRE_TYPES` and
`WIRE_TYPES_NESTED`) named those files as the TypeScript side of a wire type.

## Symptoms

With the files gone, `read(ts_file)` panics, so the failure is loud. The quiet
failure is the obvious "fix": point the row at a file that exists but does not
declare the interface. `contract_03` then hits
`let Ok(declared) = ts_interface_fields_opt(..) else { continue; }` and skips the
row. The test stays green and checks nothing for that type.

## Initial hypotheses

1. Repoint every row to the new home and the guard keeps its strength.
2. Some rows have no new home, because no UI code declares that type any more.

## Investigation

1. Grepped for each interface in `ui/src`. `Preference` and `Profile` had moved
   to `ui/src/screens/polish/learning/types.ts`. `StyleProfile` was declared
   nowhere: the Style tab reads `style_categories.rs` payloads instead.
2. Repointed the two learning rows. Replaced the dead `StyleProfile` row with
   the Style tab's live wire types (`StyleCategoriesView`, `CategoryRow`,
   `AppStyleOverride` in `ui/src/screens/polish/style/types.ts`).
3. Proved the new rows are live by mutation: added a bogus snake_case field to
   the TS `AppStyleOverride`. The test failed with two NEW MISMATCH lines.
   Reverted the mutation and the test was green again.

## Evidence

`cargo test -p teletype-core --test ipc_contract contract_03` failed on the
mutation and passed after the revert. Run on 2026-11-29.

## Root cause

The parser treats "interface not found" as "this file uses a shared type",
which is a legitimate case. So a stale path that still exists makes the row a
no-op, and nothing reports it.

## Fix

Point every row at a file that declares the interface. If no UI code declares
a type any more, replace the row with the wire types the new UI really reads.
Then prove each row with one mutation.

## Verification

The mutation test above. Then the full `ipc_contract` run: 11 passed.

## Reusable lesson

When you move or delete a file that a guard test names, a green run does not
prove the guard still works. For each row you touch, break the UI side once
and watch the test fail. If a type has no UI consumer left, do not leave the
row pointing at nothing. Retire it with a comment, or replace it with the type
that took over that job.
