// Pure prompt-composition functions for the Polish screen.
//
// The stored builtin-polish instruction is owned by Rust: a fresh install
// carries `${CORE_RULES}\n${POLISH_INSTRUCTION}` from
// crates/teletype-core/src/transforms/mod.rs. The UI rebuilds that exact text
// from the verbatim constants in ./types, so with every rule on and no extra
// instructions `builtinPolishInstruction(DEFAULT_RULES)` is byte-for-byte the
// Rust default (src/__tests__/polish-prompt-drift.test.ts proves it). The UI
// writes the stored instruction only when the user edits it (a rule toggle or
// an extra instruction), never on a preview or a selection.

import {
  CORE_RULES,
  DEFAULT_RULES,
  POLISH_LEAD_LINE,
  POLISH_NEVER_INVENT_LINE,
  POLISH_RULES,
  POLISH_VERB_TENSE_LINE,
} from "./types";
import type { PolishInstruction, Transform } from "./types";

export const BUILTIN_POLISH_ID = "builtin-polish";

/** What separates a preset's own prompt from the user's extra instructions. */
export const EXTRAS_SEPARATOR = "\n\nAdditional instructions from the user:\n";

/** The Polish instruction body for a rule selection, shaped like Rust's POLISH_INSTRUCTION. */
export function polishInstructionFor(rules: Record<string, boolean>): string {
  const bullets: string[] = [];
  for (const r of POLISH_RULES) {
    if (rules[r.id]) bullets.push(`- ${r.fragment}`);
    // Verb tense is always on and sits right after the clarity rule.
    if (r.id === "clarity") bullets.push(`- ${POLISH_VERB_TENSE_LINE}`);
  }
  return `\n${[POLISH_LEAD_LINE, ...bullets, POLISH_NEVER_INVENT_LINE].join("\n")}\n`;
}

/** The full stored instruction for the Polish preset with no extra instructions. */
export function builtinPolishInstruction(rules: Record<string, boolean>): string {
  return `${CORE_RULES}\n${polishInstructionFor(rules)}`;
}

/** A stored instruction without the extra-instructions block a previous save appended. */
export function stripExtras(instruction: string): string {
  const at = instruction.indexOf(EXTRAS_SEPARATOR);
  return at === -1 ? instruction : instruction.slice(0, at);
}

/** The extra-instructions block of a stored instruction, or "" when there is none. */
export function extrasBlockOf(instruction: string): string {
  const at = instruction.indexOf(EXTRAS_SEPARATOR);
  return at === -1 ? "" : instruction.slice(at);
}

function enabledExtras(instructions: PolishInstruction[]): string[] {
  return instructions.filter((i) => i.enabled && i.text.trim()).map((i) => i.text.trim());
}

function appendExtras(base: string, extras: string[]): string {
  if (extras.length === 0) return base;
  return `${base.trimEnd()}${EXTRAS_SEPARATOR}${extras.join("\n")}`;
}

// The base (locked) prompt shown as the first list item, per preset. For the
// Polish preset it is the rule-driven body (the core rules are shown on their
// own); for any other preset it is the preset's own stored instruction.
export function basePromptFor(t: Transform, rules: Record<string, boolean> = DEFAULT_RULES): string {
  if (t.id === BUILTIN_POLISH_ID) return polishInstructionFor(rules).trim();
  return stripExtras(t.instruction || "");
}

// The full instruction the engine would send for a preset: the base prompt
// plus the user's enabled instructions. For the Polish preset that is the
// Rust-shaped default built from the saved rules.
export function composeInstruction(
  t: Transform,
  instructions: PolishInstruction[],
  rules: Record<string, boolean> = DEFAULT_RULES,
): string {
  const base = t.id === BUILTIN_POLISH_ID ? builtinPolishInstruction(rules) : stripExtras(t.instruction || "");
  return appendExtras(base, enabledExtras(instructions));
}

// The instruction to store on the Polish preset after a rule toggle: the new
// rules, keeping whatever extra instructions were already saved on it.
export function polishInstructionAfterRuleChange(current: Transform, rules: Record<string, boolean>): string {
  const block = extrasBlockOf(current.instruction || "");
  const base = builtinPolishInstruction(rules);
  return block ? `${base.trimEnd()}${block}` : base;
}
