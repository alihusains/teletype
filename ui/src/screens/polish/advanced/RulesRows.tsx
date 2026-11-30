// Spec rows 55 and 56: the "What Polish fixes" rules and the list format.
// Moved here from the Cleanup tab (spec B1). Both are read only by models that
// follow the assembled prompt, so the Advanced tab hides them on the others.
// A rule toggle reaches dictation through the stored Polish instruction the
// screen writes after the setting saves (review finding F3).

import { useId, useState } from "react";

import { Segmented, Toggle } from "../../../settings/primitives";
import { CORE_RULES_PREVIEW, LIST_STYLE_OPTIONS, POLISH_RULES } from "../types";

import { AdvancedRow } from "./AdvancedRow";
import type { PolishSettingsModel } from "./usePolishSettings";

export const RULES_WRITE = "polishRules";
export const LIST_STYLE_WRITE = "listStyle";

export interface WhatPolishFixesRowProps {
  polish: PolishSettingsModel;
  /**
   * Saves the new rule selection and stores the Polish prompt built from it.
   * Without it the row only saves the setting, which nothing in the engine
   * reads, so the Polish screen always passes it.
   */
  persistRules?: (next: Record<string, boolean>) => void;
}

export function WhatPolishFixesRow({ polish, persistRules }: WhatPolishFixesRowProps) {
  const rules = polish.values.polishRules;
  const [coreOpen, setCoreOpen] = useState(false);
  const coreId = useId();
  const baseId = useId();

  const toggle = (id: string) => {
    const next = { ...rules, [id]: !rules[id] };
    if (persistRules) persistRules(next);
    else void polish.write(RULES_WRITE, { polishRules: next });
  };

  return (
    <AdvancedRow
      title="What Polish fixes"
      setting="polishRules"
      hint="The edits Polish is allowed to make. It never invents facts, names or numbers."
      error={polish.error(RULES_WRITE)}
      onDismissError={() => polish.clearError(RULES_WRITE)}
    >
      <ul className="tt-adv-rules">
        {POLISH_RULES.map((r) => {
          const id = `${baseId}-${r.id}`;
          return (
            <li key={r.id} className="tt-adv-rule">
              <label htmlFor={id} className="tt-adv-rule-text">
                <span className="tt-adv-rule-label">{r.label}</span>
                <span className="tt-adv-rule-hint">{r.hint}</span>
              </label>
              <Toggle id={id} label={r.label} checked={!!rules[r.id]} onChange={() => toggle(r.id)} />
            </li>
          );
        })}
      </ul>
      <button
        type="button"
        className="tt-adv-link"
        aria-expanded={coreOpen}
        aria-controls={coreId}
        onClick={() => setCoreOpen((v) => !v)}
      >
        {coreOpen ? "Hide what the model always does" : "Show what the model always does"}
      </button>
      {coreOpen ? (
        <pre id={coreId} className="tt-adv-pre">
          {CORE_RULES_PREVIEW}
        </pre>
      ) : null}
    </AdvancedRow>
  );
}

export function ListFormatRow({ polish }: { polish: PolishSettingsModel }) {
  return (
    <AdvancedRow
      title="List format"
      setting="listStyle"
      hint="How Polish writes a list you dictate."
      control={
        <Segmented
          label="List format"
          value={polish.values.listStyle}
          options={LIST_STYLE_OPTIONS}
          onChange={(v) => void polish.write(LIST_STYLE_WRITE, { listStyle: v })}
        />
      }
      error={polish.error(LIST_STYLE_WRITE)}
      onDismissError={() => polish.clearError(LIST_STYLE_WRITE)}
    />
  );
}
