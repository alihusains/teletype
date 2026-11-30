// "Different for one app" (spec B1, secondary, collapsed): a list of per-app
// styles with a style choice and Remove per row, and "Add an app", which picks
// from apps the user has dictated into. Never a bundle-id text box.

import { useId, useState } from "react";

import { Icon } from "../../../components/Icon";
import { LoadFailed, LoadingRow, WriteFailed } from "../../../components/StateRows";

import { ADD_KEY, appKeyOf } from "./useAppOverrides";
import type { AppOverridesModel } from "./useAppOverrides";
import { AUTO_LABEL, labelForTone } from "./types";
import type { AppStyleOverride, StyleTone } from "./types";

export interface AppOverridesProps {
  model: AppOverridesModel;
  /** Excited shows only when the current model can honour it. */
  excitedAvailable: boolean;
}

function toneChoices(excitedAvailable: boolean): StyleTone[] {
  const base: StyleTone[] = ["auto", "formal", "casual", "veryCasual"];
  return excitedAvailable ? [...base, "excited"] : base;
}

const CUSTOM = "__custom__";

function OverrideRow({
  o,
  displayName,
  choices,
  model,
}: {
  o: AppStyleOverride;
  displayName: string;
  choices: StyleTone[];
  model: AppOverridesModel;
}) {
  const key = appKeyOf(o.appKey);
  const busy = model.busy(key);
  const err = model.error(key);
  const value = o.tone && choices.includes(o.tone) ? o.tone : CUSTOM;
  return (
    <li className="tt-style-app" data-testid={`style-app-${o.appKey}`} data-busy={busy || undefined}>
      <div className="tt-style-app-main">
        <span className="tt-style-app-name" title={o.appKey}>
          {displayName}
        </span>
        <select
          className="tt-style-select"
          aria-label={`Style for ${displayName}`}
          value={value}
          disabled={busy}
          onChange={(e) => model.setStyle(o.appKey, e.target.value as StyleTone)}
        >
          {value === CUSTOM ? (
            <option value={CUSTOM} disabled>
              {o.styleName}
            </option>
          ) : null}
          {choices.map((t) => (
            <option key={t} value={t}>
              {labelForTone(t)}
            </option>
          ))}
        </select>
        <button
          type="button"
          className="tt-style-btn tt-style-btn-quiet"
          aria-label={`Remove the style for ${displayName}`}
          disabled={busy}
          onClick={() => model.remove(o.appKey)}
        >
          Remove
        </button>
      </div>
      {err ? (
        <WriteFailed label={`The style for ${displayName}`} message={err} onDismiss={() => model.dismiss(key)} />
      ) : null}
    </li>
  );
}

function AddApp({ model, choices, onDone }: { model: AppOverridesModel; choices: StyleTone[]; onDone: () => void }) {
  const [app, setApp] = useState("");
  const [tone, setTone] = useState<StyleTone>("formal");
  const ids = useId();
  const taken = new Set(model.overrides.map((o) => o.appKey));
  const apps = model.dictated.apps.filter((a) => !taken.has(a.key));
  const d = model.dictated;

  if (d.status === "loading" || d.status === "idle") return <LoadingRow label="Finding the apps you dictate into…" />;
  if (d.status === "error") {
    return <LoadFailed what="The apps you dictate into" detail={d.error ?? undefined} onRetry={model.loadDictated} />;
  }
  if (apps.length === 0) {
    return (
      <div className="tt-style-add" data-testid="style-add-empty">
        <p className="tt-style-hint">
          {d.apps.length === 0
            ? "No apps yet. Dictate into an app once and it shows up here."
            : "Every app you dictate into already has its own style."}
        </p>
        <button type="button" className="tt-style-btn tt-style-btn-quiet" onClick={onDone}>
          Close
        </button>
      </div>
    );
  }

  const chosen = apps.some((a) => a.key === app) ? app : apps[0].key;
  return (
    <div className="tt-style-add" data-testid="style-add">
      <label className="tt-style-field" htmlFor={`${ids}-app`}>
        <span className="tt-style-field-label">App</span>
        <select id={`${ids}-app`} className="tt-style-select" value={chosen} onChange={(e) => setApp(e.target.value)}>
          {apps.map((a) => (
            <option key={a.key} value={a.key}>
              {a.name}
            </option>
          ))}
        </select>
      </label>
      <label className="tt-style-field" htmlFor={`${ids}-tone`}>
        <span className="tt-style-field-label">Style</span>
        <select
          id={`${ids}-tone`}
          className="tt-style-select"
          value={tone}
          onChange={(e) => setTone(e.target.value as StyleTone)}
        >
          {choices.map((t) => (
            <option key={t} value={t}>
              {labelForTone(t)}
            </option>
          ))}
        </select>
      </label>
      <div className="tt-style-add-actions">
        <button
          type="button"
          className="tt-style-btn tt-style-btn-primary"
          disabled={model.busy(ADD_KEY)}
          onClick={() => {
            model.add(chosen, tone);
            onDone();
          }}
        >
          Add
        </button>
        <button type="button" className="tt-style-btn tt-style-btn-quiet" onClick={onDone}>
          Cancel
        </button>
      </div>
    </div>
  );
}

export function AppOverrides({ model, excitedAvailable }: AppOverridesProps) {
  const [open, setOpen] = useState(false);
  const [adding, setAdding] = useState(false);
  const bodyId = useId();
  const choices = toneChoices(excitedAvailable);
  const nameOf = (key: string) => model.dictated.apps.find((a) => a.key === key)?.name ?? key;
  const count = model.overrides.length;
  const addError = model.error(ADD_KEY);

  const startAdding = () => {
    setAdding(true);
    if (model.dictated.status !== "ready") model.loadDictated();
  };

  return (
    <section className="tt-style-card tt-style-apps" data-open={open || undefined}>
      <button
        type="button"
        className="tt-style-disclosure"
        aria-expanded={open}
        aria-controls={bodyId}
        onClick={() => setOpen((v) => !v)}
      >
        <Icon name="arrow" size={13} className="tt-style-disclosure-icon" />
        <span className="tt-style-disclosure-title">Different for one app</span>
        {model.status === "ready" && count > 0 ? (
          <span className="tt-style-count" aria-label={`${count} ${count === 1 ? "app" : "apps"}`}>
            {count}
          </span>
        ) : null}
      </button>
      <p className="tt-style-hint">One app can use its own style, whatever its category says.</p>

      {open ? (
        <div id={bodyId} className="tt-style-apps-body">
          {model.status === "error" ? (
            <LoadFailed what="Your per-app styles" detail={model.loadError ?? undefined} onRetry={model.reload} />
          ) : model.status === "loading" ? (
            <LoadingRow label="Reading your per-app styles…" />
          ) : (
            <>
              {count === 0 ? (
                <p className="tt-style-hint" data-testid="style-apps-empty">
                  Every app follows its category. {AUTO_LABEL} is the default.
                </p>
              ) : (
                <ul className="tt-style-app-list">
                  {model.overrides.map((o) => (
                    <OverrideRow key={o.appKey} o={o} displayName={nameOf(o.appKey)} choices={choices} model={model} />
                  ))}
                </ul>
              )}
              {addError ? (
                <WriteFailed label="The new app style" message={addError} onDismiss={() => model.dismiss(ADD_KEY)} />
              ) : null}
              {adding ? (
                <AddApp model={model} choices={choices} onDone={() => setAdding(false)} />
              ) : (
                <button type="button" className="tt-style-btn tt-style-add-btn" onClick={startAdding}>
                  Add an app
                </button>
              )}
            </>
          )}
        </div>
      ) : null}
    </section>
  );
}
