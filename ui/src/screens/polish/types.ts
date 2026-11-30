// Shared types and constants for the AI Polish screen (TransformsScreen).
// Moved verbatim from ui/src/screens/TransformsScreen.tsx in P3-1.

export interface Transform {
  id: string;
  name: string;
  description: string;
  instruction: string;
  shortcut: string;
  enabled: boolean;
  builtIn: boolean;
  autoApply: boolean;
}

// The two list formats the transform can emit. Mirrors the backend
// `ListStyle` enum (crates/teletype-core/src/transforms/mod.rs): "bullets"
// ("- item") is the default, "numbered" is "1. item".
export type ListStyle = "bullets" | "numbered";
export const LIST_STYLE_OPTIONS: { value: ListStyle; label: string; title: string }[] = [
  { value: "bullets", label: "• Bullets", title: "Dash bullets: - item" },
  { value: "numbered", label: "1. 2. 3.", title: "Numbered: 1. item" },
];

// The five polish rule fragments, in display order. Each is appended to the
// base instruction when its toggle is on. The strings mirror the fragments
// in crates/teletype-core/src/transforms/mod.rs (CORE_RULES + POLISH_INSTRUCTION
// decomposed) so the assembled prompt matches what the engine would send.
export const POLISH_RULES: { id: string; label: string; hint: string; fragment: string }[] = [
  {
    id: "concise",
    label: "Make more concise",
    hint: "Trim filler and redundancy without losing meaning.",
    fragment: "Remove filler words and redundant phrasing. Keep every fact, name and number.",
  },
  {
    id: "clarity",
    label: "Reword for clarity",
    hint: "Fix grammar and make sentences easier to follow.",
    fragment: "Fix grammar, spelling and punctuation. Improve clarity and readability while keeping the original voice.",
  },
  {
    id: "reorder",
    label: "Reorder for readability",
    hint: "Move clauses so the main point comes first.",
    fragment: "Reorder clauses so the main point comes first, where that improves readability.",
  },
  {
    id: "structure",
    label: "Add structure for readability",
    hint: "Turn spoken lists into real lists, break up long runs.",
    fragment: "Turn spoken lists into real lists: one item per line with a dash. Break up long runs of text into short paragraphs at topic shifts.",
  },
  {
    id: "tone",
    label: "Maintain your tone",
    hint: "Keep the original formality and word choices.",
    fragment: "Keep the original voice and word choices. Keep the speaker's level of formality unless USER PREFERENCES set a tone.",
  },
];

export const DEFAULT_RULES: Record<string, boolean> = Object.fromEntries(
  POLISH_RULES.map((r) => [r.id, true]),
);

// The shared non-negotiables, copied verbatim from CORE_RULES in
// crates/teletype-core/src/transforms/mod.rs, including the leading and
// trailing newline of the Rust raw string. A vitest
// (src/__tests__/polish-prompt-drift.test.ts) fails if the two drift.
export const CORE_RULES = `
Rules that override any other instruction:
- Preserve meaning exactly. You may change grammar, punctuation, sentence structure, tone, verbosity and formatting.
- You must NOT change: facts, names, numbers, dates, URLs, product names, identifiers, commitments, ownership, or who performed an action.
- Never change the user's pronouns or perspective (I/we/my/our/me/us, he/she/they). Never infer gender. Never change a singular subject into plural.
- Keep every {{AUTOTEXT_N}} placeholder exactly as written, in its original position.
- Spoken lists become real lists: when the speaker announces a set of discrete items or counts them off (first, second, third), keep the lead-in sentence on its own line, then put each item on its own line starting with "- ", and drop the counting words once each item has its own line. The lead-in is the speaker's words: never drop it. Never put two items on one line or split one item across two lines. Example:
Spoken: "three jobs before we leave first call the supplier second restock the shelves third lock the back door"
Cleaned:
Three jobs before we leave:
- Call the supplier.
- Restock the shelves.
- Lock the back door.
- Restraint on lists: a single sentence is never a list, a short run inside an ordinary sentence ("bring your laptop, charger and badge") stays inside that sentence, clauses joined by "and", "but" or "so" are not a list, and connected prose about one subject stays one paragraph however many sentences it runs to. Only a clear turn to a new subject starts a new paragraph. Turning ordinary prose into a list is a mistake.
- Normalize obvious spoken formats: dates, times, numbers, currency, percentages, phone numbers, URLs and emails. Inside a URL or email, turn spoken "at", "dot", "slash", "hyphen", "dash", "underscore" and spoken digits into the symbols they stand for.
- If you are unsure whether a change preserves meaning, keep the original wording.
`;

// The safety preamble shown in "Show what the model always does": the real
// CORE_RULES text, trimmed for display.
export const CORE_RULES_PREVIEW = CORE_RULES.trim();

// The parts of POLISH_INSTRUCTION (crates/teletype-core/src/transforms/mod.rs)
// that are not rule fragments: the lead line, the always-on verb-tense line
// (it follows the "clarity" fragment) and the never-invent guardrail. Copied
// verbatim; the drift test holds them in step with Rust.
export const POLISH_LEAD_LINE = "Polish the text so it reads well while staying the speaker's own message:";
export const POLISH_VERB_TENSE_LINE = "Fix verb tense and subject-verb agreement.";
export const POLISH_NEVER_INVENT_LINE =
  "Never invent facts, names or numbers, and never drop or reinterpret what the speaker said.";

export const SAMPLE_TEXT =
  "hey so about the deck i added some slides but im not sure if they go with your part. it seems kinda long maybe we should remove the market trends thing? i can look at it again tonight if u want. also the pricing slide might be wrong cuz the data changed. we should check before sending to the board";

// The Prompt Engineer card shows a worked example of the 10-section output:
// the struck-through spoken input, then the structured prompt with its
// section headings highlighted. The example is static (no model involved) so
// the user sees the format before running anything.
export const PE_EXAMPLE_INPUT =
  "I need help writing product descriptions for a skincare brand. The AI should be warm, aspirational, and concise.";

export const PE_EXAMPLE_OUTPUT: { heading: string; body: string }[] = [
  { heading: "**Title**", body: "Skincare Product Description Writer" },
  { heading: "**Role & stance**", body: "You are a copywriter AI for a skincare brand, adopting a warm, aspirational, and concise tone." },
  { heading: "**Task**", body: "Write product descriptions for the brand's skincare items." },
  { heading: "**Context**", body: "[FILL: target audience], [FILL: ingredients], [FILL: benefits]" },
  { heading: "**Inputs available**", body: "Product name, Key ingredients, Main benefits, Usage instructions, Target audience" },
  { heading: "**Output requirements**", body: "2-3 sentences per description, warm aspirational and concise tone, no promotional pricing or unrelated details" },
  { heading: "**Constraints / Do-nots**", body: "do not exceed three sentences, do not use overly technical language, do not mention price or availability" },
  { heading: "**Examples / References**", body: "[FILL: example description]" },
  { heading: "**Execution checklist**", body: "warm tone present, aspirational language used, description is 3 sentences or fewer, includes product name, key ingredients, benefits" },
  { heading: "**Conflict resolution**", body: "N/A" },
];

// The built-in Prompt Engineer instruction, mirrored from
// crates/teletype-core/src/transforms/mod.rs (CORE_RULES +
// PROMPT_ENGINEER_INSTRUCTION). Shown as the Reset target of the
// "Customize prompt" editor so the UI restores exactly what the backend
// ships.
export const BUILTIN_PROMPT_ENGINEER_INSTRUCTION = `Rules that override any other instruction:
- Preserve meaning exactly. You may change grammar, punctuation, sentence structure, tone, verbosity and formatting.
- You must NOT change: facts, names, numbers, dates, URLs, product names, identifiers, commitments, ownership, or who performed an action.
- Never change the user's pronouns or perspective (I/we/my/our/me/us, he/she/they). Never infer gender. Never change a singular subject into plural.
- Keep every {{AUTOTEXT_N}} placeholder exactly as written, in its original position.
- Spoken lists become real lists: when the speaker announces a set of discrete items or counts them off (first, second, third), keep the lead-in sentence on its own line, then put each item on its own line starting with "- ", and drop the counting words once each item has its own line. The lead-in is the speaker's words: never drop it. Never put two items on one line or split one item across two lines. Example:
Spoken: "three jobs before we leave first call the supplier second restock the shelves third lock the back door"
Cleaned:
Three jobs before we leave:
- Call the supplier.
- Restock the shelves.
- Lock the back door.
- Restraint on lists: a single sentence is never a list, a short run inside an ordinary sentence ("bring your laptop, charger and badge") stays inside that sentence, clauses joined by "and", "but" or "so" are not a list, and connected prose about one subject stays one paragraph however many sentences it runs to. Only a clear turn to a new subject starts a new paragraph. Turning ordinary prose into a list is a mistake.
- Normalize obvious spoken formats: dates, times, numbers, currency, percentages, phone numbers, URLs and emails. Inside a URL or email, turn spoken "at", "dot", "slash", "hyphen", "dash", "underscore" and spoken digits into the symbols they stand for.
- If you are unsure whether a change preserves meaning, keep the original wording.

Convert the rough instruction into a structured prompt for a capable AI assistant, using exactly these ten sections, in this order, with these exact bold headings:

**Title**
(1 concise line)

**Role & stance**
(who the model is and how it should behave)

**Task**
(what the model must do)

**Context**
(only what the model needs to know)

**Inputs available**
(explicit list)

**Output requirements**
(format, structure, tone, length: only if specified, otherwise placeholders)

**Constraints / Do-nots**
(bulleted)

**Examples / References**
(include all examples verbatim)

**Execution checklist**
(short, factual verification list)

**Conflict resolution**
(only if applicable)

Rules for filling the sections:
- Preserve every fact, name, number and identifier from the spoken input. Never invent a fact.
- Anything the speaker did not say must become a placeholder of the form [FILL: what is missing] (for example [FILL: target audience], [FILL: example description]).
- "Inputs available" is a bulleted list of what the model is given.
- "Output requirements" contains only what the speaker specified; otherwise use placeholders.
- "Execution checklist" is a short list of "- [ ]" items, each a factual check the output can be verified against.
- "Conflict resolution" is N/A when nothing conflicts.
- Output only the final prompt. No preamble, no commentary.`;

// One user-added Polish instruction (Wispr-style list). Mirrors the
// backend `PolishInstruction` (crates/teletype-desktop/src/commands.rs).
export interface PolishInstruction {
  id: string;
  text: string;
  enabled: boolean;
}
