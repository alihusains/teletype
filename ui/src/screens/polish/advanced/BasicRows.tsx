// Advanced rows that act outside the model prompt, so every model honours
// them: shortcut-only mode, the filler list, and the change limit.

import { useState } from "react";

import { displayHotkey } from "../../../components/HotkeyRecorder";
import { Slider, Toggle } from "../../../settings/primitives";

import { AdvancedRow } from "./AdvancedRow";
import type { PolishSettingsModel } from "./usePolishSettings";

interface RowProps {
  polish: PolishSettingsModel;
}

export const AUTO_APPLY_WRITE = "autoApplyTransform";
export const FILLER_WRITE = "fillerWords";
export const CHANGE_LIMIT_WRITE = "polishMaxChangePercent";

/** Spec row 9. The switch reads the other way round from the stored flag:
 *  on means "do not polish every dictation". */
export function ShortcutOnlyRow({ polish, shortcut }: RowProps & { shortcut: string }) {
  const shortcutOnly = !polish.values.autoApplyTransform;
  const key = shortcut ? displayHotkey(shortcut) : "";
  return (
    <AdvancedRow
      title="Only polish when I press a shortcut"
      setting="autoApplyTransform"
      hint={
        shortcutOnly
          ? key
            ? `Dictation is typed as you said it. Press ${key} on selected text to polish it.`
            : "Dictation is typed as you said it. Give a preset a shortcut below to polish on demand."
          : "Off: every dictation is polished before it is typed."
      }
      control={
        <Toggle
          label="Only polish when I press a shortcut"
          checked={shortcutOnly}
          disabled={polish.busy(AUTO_APPLY_WRITE)}
          onChange={(v) => void polish.write(AUTO_APPLY_WRITE, { autoApplyTransform: !v })}
        />
      }
      error={polish.error(AUTO_APPLY_WRITE)}
      onDismissError={() => polish.clearError(AUTO_APPLY_WRITE)}
    />
  );
}

/** Spec row 16. Words the filler pass always removes, on top of the built-in
 *  rules. Stored lower-case, no duplicates. */
export function FillerWordsRow({ polish }: RowProps) {
  const [draft, setDraft] = useState("");
  const words = polish.values.fillerWords;
  const candidate = draft.trim().toLowerCase();
  const duplicate = candidate !== "" && words.includes(candidate);

  const add = () => {
    if (!candidate || duplicate) return;
    setDraft("");
    void polish.write(FILLER_WRITE, { fillerWords: [...words, candidate] });
  };
  const remove = (word: string) => void polish.write(FILLER_WRITE, { fillerWords: words.filter((w) => w !== word) });

  return (
    <AdvancedRow
      title="Words to always remove"
      setting="fillerWords"
      hint="Removed wherever you say them, in every Cleanup level except Off."
      error={polish.error(FILLER_WRITE)}
      onDismissError={() => polish.clearError(FILLER_WRITE)}
    >
      {words.length === 0 ? (
        <p className="tt-adv-empty">No extra words yet. Teletype still removes um, uh and similar sounds.</p>
      ) : (
        <ul className="tt-adv-chips" aria-label="Words to always remove">
          {words.map((word) => (
            <li key={word} className="tt-adv-chip">
              <span>{word}</span>
              <button
                type="button"
                className="tt-adv-chip-remove"
                aria-label={`Remove ${word}`}
                onClick={() => remove(word)}
              >
                <svg width="12" height="12" viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M6 6l12 12M18 6 6 18" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
                </svg>
              </button>
            </li>
          ))}
        </ul>
      )}
      <form
        className="tt-adv-inline-form"
        onSubmit={(e) => {
          e.preventDefault();
          add();
        }}
      >
        <input
          className="tt-adv-input"
          aria-label="Add a word to always remove"
          placeholder="Add a word, like basically"
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
        />
        <button type="submit" className="tt-adv-btn" disabled={!candidate || duplicate}>
          Add
        </button>
      </form>
      {duplicate ? <p className="tt-adv-field-note">“{candidate}” is already on the list.</p> : null}
    </AdvancedRow>
  );
}

/** Spec row 37. The ceiling on how much of a take a rewrite may replace. */
export function ChangeLimitRow({ polish }: RowProps) {
  const value = polish.values.polishMaxChangePercent;
  const free = value >= 100;
  return (
    <AdvancedRow
      title="How much Polish may change"
      setting="polishMaxChangePercent"
      hint={
        free
          ? "No limit: a rewrite is only refused when it goes off topic."
          : `Up to ${value}% of your words. If a rewrite changes more, Teletype types what you said.`
      }
      control={
        <div className="tt-adv-slider">
          <Slider
            label="Polish change limit"
            value={value}
            min={10}
            max={100}
            step={5}
            onChange={(v) => void polish.write(CHANGE_LIMIT_WRITE, { polishMaxChangePercent: v })}
          />
          <output className="tt-adv-slider-value" aria-live="polite">
            {free ? "No limit" : `${value}%`}
          </output>
        </div>
      }
      error={polish.error(CHANGE_LIMIT_WRITE)}
      onDismissError={() => polish.clearError(CHANGE_LIMIT_WRITE)}
    />
  );
}
