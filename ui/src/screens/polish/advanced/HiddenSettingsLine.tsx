// "N hidden settings differ from the defaults" with a reset button (spec
// section A: hiding a control must not strand someone on an old choice). Shown
// only when N > 0, at the foot of Polish > Advanced (scope "polish") and of the
// Settings General and System Advanced areas (scope "settings"). The backend
// diff and reset cover INTERNAL rows only (tuning values with no control in
// the app), and the copy says exactly that (review finding F4).

import { useId, useState } from "react";

import { WriteFailed } from "../../../components/StateRows";
import { confirmDialog } from "../../../lib/dialogs";

import { hiddenCountLabel, humanizeField, useHiddenSettings } from "./useHiddenSettings";
import type { HiddenScope } from "./useHiddenSettings";
import "./advanced.css";

export interface HiddenSettingsLineProps {
  scope: HiddenScope;
  /** False while the owner is hidden: no read, no event subscription. */
  active: boolean;
  /** Called after a reset succeeds, so the owner can re-read its own values. */
  onReset?: () => void;
}

const SCOPE_NOTE: Record<HiddenScope, string> = {
  polish: "Advanced Polish tuning values that have no control anywhere in the app.",
  settings: "Advanced tuning values that have no control anywhere in the app.",
};

export function HiddenSettingsLine({ scope, active, onReset }: HiddenSettingsLineProps) {
  const model = useHiddenSettings(scope, active, onReset);
  const [listOpen, setListOpen] = useState(false);
  const listId = useId();
  const n = model.rows.length;

  const reset = async () => {
    if (model.pending) return;
    const ok = await confirmDialog(
      `Put ${n === 1 ? "this setting" : `these ${n} settings`} back to the default? This cannot be undone. It resets only advanced tuning values you cannot see anywhere in the app.`,
      { title: "Reset hidden settings", kind: "warning" },
    );
    if (!ok) return;
    await model.reset();
  };

  if (model.status === "error") {
    return (
      <p className="tt-hidden-line" data-state="error" role="status" data-testid={`hidden-settings-${scope}`}>
        <span className="tt-hidden-line-text">Could not check for hidden settings: {model.loadError}</span>
        <button type="button" className="tt-adv-btn" data-size="sm" onClick={model.reload}>
          Try again
        </button>
      </p>
    );
  }

  return (
    <div className="tt-hidden-wrap" data-testid={`hidden-settings-${scope}`}>
      {n > 0 ? (
        <div className="tt-hidden-line" role="group" aria-label="Hidden settings">
          <div className="tt-hidden-line-text">
            <span className="tt-hidden-line-count">{hiddenCountLabel(n)}</span>
            <span className="tt-hidden-line-note">{SCOPE_NOTE[scope]}</span>
            <button
              type="button"
              className="tt-adv-link"
              aria-expanded={listOpen}
              aria-controls={listId}
              onClick={() => setListOpen((v) => !v)}
            >
              {listOpen ? "Hide which" : "Show which"}
            </button>
            {listOpen ? (
              <ul id={listId} className="tt-hidden-list">
                {model.rows.map((r) => (
                  <li key={r.field}>{humanizeField(r.field)}</li>
                ))}
              </ul>
            ) : null}
          </div>
          <button
            type="button"
            className="tt-adv-btn"
            data-tone="danger"
            onClick={() => void reset()}
            disabled={model.pending}
          >
            {model.pending ? "Resetting…" : "Reset hidden settings"}
          </button>
        </div>
      ) : null}
      {model.resetError ? (
        <WriteFailed label="Reset hidden settings" message={model.resetError} onDismiss={model.dismissResetError} />
      ) : null}
    </div>
  );
}
