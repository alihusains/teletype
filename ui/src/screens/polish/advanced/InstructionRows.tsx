// Spec rows 57 and 58: "Extra instructions" (added on top of the preset's
// prompt) and "Custom prompt" (replaces the model's polish prompt). The
// Advanced tab hides each one on a model that ignores it.

import { useEffect, useState } from "react";

import { Toggle } from "../../../settings/primitives";
import type { PolishInstruction } from "../types";

import { AdvancedRow } from "./AdvancedRow";
import type { PolishSettingsModel } from "./usePolishSettings";

export const INSTRUCTIONS_WRITE = "polishCustomInstructions";
export const PROMPT_OVERRIDE_WRITE = "polishPromptOverride";

export function ExtraInstructionsRow({
  polish,
  presetName,
  basePrompt,
  persist,
}: {
  polish: PolishSettingsModel;
  /** The preset the instructions are composed into, or null before the list loads. */
  presetName: string | null;
  basePrompt: string;
  persist: (next: PolishInstruction[]) => void;
}) {
  const [draft, setDraft] = useState("");
  const list = polish.values.polishCustomInstructions;
  const busy = polish.busy(INSTRUCTIONS_WRITE);

  const add = () => {
    const text = draft.trim();
    if (!text) return;
    persist([...list, { id: crypto.randomUUID(), text, enabled: true }]);
    setDraft("");
  };

  return (
    <AdvancedRow
      title="Extra instructions"
      setting="polishCustomInstructions"
      hint={`Added after ${presetName ? `the ${presetName} prompt` : "the preset prompt"}. Turn one off to keep it for later.`}
      error={polish.error(INSTRUCTIONS_WRITE)}
      onDismissError={() => polish.clearError(INSTRUCTIONS_WRITE)}
    >
      <ol className="tt-adv-instructions">
        <li className="tt-adv-instruction" data-locked="true">
          <span className="tt-adv-instruction-tag">Base prompt</span>
          <p className="tt-adv-instruction-text">{basePrompt || "No preset is selected yet. Pick one under Presets and shortcuts."}</p>
        </li>
        {list.map((ins) => (
          <li key={ins.id} className="tt-adv-instruction" data-off={ins.enabled ? undefined : "true"}>
            <p className="tt-adv-instruction-text">{ins.text}</p>
            <div className="tt-adv-instruction-actions">
              <button
                type="button"
                className="tt-adv-btn"
                data-size="sm"
                data-tone="danger"
                disabled={busy}
                aria-label={`Remove instruction: ${ins.text}`}
                onClick={() => persist(list.filter((x) => x.id !== ins.id))}
              >
                Remove
              </button>
              <Toggle
                label={`Use instruction: ${ins.text}`}
                checked={ins.enabled}
                disabled={busy}
                onChange={() => persist(list.map((x) => (x.id === ins.id ? { ...x, enabled: !x.enabled } : x)))}
              />
            </div>
          </li>
        ))}
      </ol>
      <div className="tt-adv-composer">
        <textarea
          className="tt-adv-textarea"
          rows={2}
          aria-label="New instruction"
          placeholder="For example: keep British spelling"
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
              e.preventDefault();
              add();
            }
          }}
        />
        <button type="button" className="tt-adv-btn" data-tone="primary" onClick={add} disabled={!draft.trim() || busy}>
          Add instruction
        </button>
      </div>
    </AdvancedRow>
  );
}

export function CustomPromptRow({
  polish,
  defaultPrompt,
  modelName,
}: {
  polish: PolishSettingsModel;
  /** The model's own prompt, shown as the placeholder. */
  defaultPrompt: string;
  modelName: string;
}) {
  const stored = polish.values.polishPromptOverride ?? "";
  const [draft, setDraft] = useState(stored);
  const [dirty, setDirty] = useState(false);
  const busy = polish.busy(PROMPT_OVERRIDE_WRITE);

  // Follow the saved value until the user starts typing.
  useEffect(() => {
    if (!dirty) setDraft(stored);
  }, [stored, dirty]);

  const save = async (next: string) => {
    // A JSON null is read as "absent" by the patch, so an empty string is the
    // clear: every reader treats a blank override as no override.
    const result = await polish.write(PROMPT_OVERRIDE_WRITE, { polishPromptOverride: next.trim() ? next : "" });
    if (result.ok) {
      setDraft(next.trim() ? next : "");
      setDirty(false);
    }
  };

  return (
    <AdvancedRow
      title="Custom prompt"
      setting="polishPromptOverride"
      hint={`Replaces the prompt ${modelName} follows on every dictation. Leave it empty to use the built-in one.`}
      error={polish.error(PROMPT_OVERRIDE_WRITE)}
      onDismissError={() => polish.clearError(PROMPT_OVERRIDE_WRITE)}
    >
      <textarea
        className="tt-adv-textarea"
        data-mono="true"
        rows={7}
        aria-label="Custom prompt"
        placeholder={defaultPrompt}
        value={draft}
        onChange={(e) => {
          setDraft(e.target.value);
          setDirty(true);
        }}
      />
      <div className="tt-adv-actions">
        <button
          type="button"
          className="tt-adv-btn"
          onClick={() => {
            setDraft(stored);
            setDirty(false);
          }}
          disabled={!dirty || busy}
        >
          Cancel
        </button>
        <button type="button" className="tt-adv-btn" onClick={() => void save("")} disabled={busy || (!stored && !draft)}>
          Use the built-in prompt
        </button>
        <button
          type="button"
          className="tt-adv-btn"
          data-tone="primary"
          onClick={() => void save(draft)}
          disabled={!dirty || busy}
        >
          {busy ? "Saving…" : "Save prompt"}
        </button>
      </div>
    </AdvancedRow>
  );
}
