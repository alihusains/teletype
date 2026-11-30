// Which Advanced rows the current polish model actually reads (spec B1: "Each
// row that the current model ignores is hidden, not greyed").
//
// - "full" models follow the assembled prompt: every row applies.
// - "override" models follow a fixed editor prompt: rules, list format and
//   extra instructions never reach them. Only a custom prompt can steer them.
// - "none" (cleanup-only) models follow a fixed cleanup prompt: no prompt row
//   reaches them at all.
// The filler list, change limit, per-app cleanup and shortcut-only switch act
// outside the model prompt, so they apply to every model.

import type { PolishCustomization } from "../../../lib/profileLabels";

export type PromptRow = "rules" | "listFormat" | "extraInstructions" | "customPrompt";

export const PROMPT_ROW_LABELS: Record<PromptRow, string> = {
  rules: "What Polish fixes",
  listFormat: "List format",
  extraInstructions: "Extra instructions",
  customPrompt: "Custom prompt",
};

export type RowVisibility = Record<PromptRow, boolean>;

/**
 * `promptEditable` is the backend's word on whether this model takes a prompt
 * override (`get_polish_prompt_info.editable`); null while it is unknown, in
 * which case the customization class decides.
 */
export function advancedRowVisibility(
  customization: PolishCustomization,
  promptEditable: boolean | null,
): RowVisibility {
  const full = customization === "full";
  const customPrompt = customization === "none" ? false : promptEditable ?? true;
  return { rules: full, listFormat: full, extraInstructions: full, customPrompt };
}

/** Labels of the rows hidden for this model, in screen order. */
export function hiddenRowLabels(visibility: RowVisibility): string[] {
  return (Object.keys(PROMPT_ROW_LABELS) as PromptRow[])
    .filter((row) => !visibility[row])
    .map((row) => PROMPT_ROW_LABELS[row]);
}
