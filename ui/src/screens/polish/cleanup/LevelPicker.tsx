// "How much to tidy up": one native radio group, styled as three tiles.
// Native radios give arrow-key movement and screen-reader semantics for free.

import { LEVELS } from "./levels";
import type { CleanupLevel, CleanupLevelState } from "./levels";

export interface LevelPickerProps {
  shown: CleanupLevelState | null;
  pending: boolean;
  /** The current model gives the same result for Light and Standard. */
  lightEqualsStandard: boolean;
  onChoose: (level: CleanupLevel) => void;
}

export function LevelPicker({ shown, pending, lightEqualsStandard, onChoose }: LevelPickerProps) {
  return (
    <fieldset className="tt-cleanup-levels" aria-busy={pending || undefined} aria-describedby="tt-cleanup-levels-hint">
      <legend className="tt-cleanup-title">How much to tidy up</legend>
      <p id="tt-cleanup-levels-hint" className="tt-cleanup-hint">
        Your dictionary, numbers and spoken punctuation work at every level.
      </p>
      <div className="tt-cleanup-level-row">
        {LEVELS.map((lvl) => {
          const checked = shown === lvl.id;
          const saving = checked && pending;
          return (
            <label key={lvl.id} className="tt-cleanup-level" data-checked={checked || undefined} data-saving={saving || undefined}>
              <input
                type="radio"
                name="tt-cleanup-level"
                value={lvl.id}
                checked={checked}
                onChange={() => onChoose(lvl.id)}
                className="tt-cleanup-radio"
              />
              <span className="tt-cleanup-level-head">
                <span className="tt-cleanup-meter" aria-hidden>
                  {[1, 2, 3].map((bar) => (
                    <span key={bar} data-lit={bar <= lvl.strength || undefined} />
                  ))}
                </span>
                <span className="tt-cleanup-level-name">{lvl.label}</span>
                {lvl.id === "standard" ? <span className="tt-cleanup-tag">Default</span> : null}
              </span>
              <span className="tt-cleanup-level-summary">{lvl.summary}</span>
              {lvl.id === "standard" && lightEqualsStandard ? (
                <span className="tt-cleanup-level-caveat">Same as Light on your current model.</span>
              ) : null}
              {saving ? (
                <span className="tt-cleanup-saving" role="status">
                  Saving…
                </span>
              ) : null}
            </label>
          );
        })}
      </div>
    </fieldset>
  );
}
