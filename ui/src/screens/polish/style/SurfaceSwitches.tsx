// Browsers and AI chat apps: the user decides (owner decision Q4). On, they
// follow "Everything else". Off, they get no style.

import { WriteFailed } from "../../../components/StateRows";
import { Toggle } from "../../../settings/primitives";

import type { CategoryFlag } from "./types";

interface SwitchDef {
  flag: CategoryFlag;
  label: string;
  on: string;
  off: string;
}

const SWITCHES: readonly SwitchDef[] = [
  {
    flag: "applyInBrowsers",
    label: "Use a style in browsers",
    on: "Websites you type into, like web mail, use your Everything else style.",
    off: "Websites you type into get no style. Polish still cleans up the text.",
  },
  {
    flag: "applyInAiChat",
    label: "Use a style in AI chat apps",
    on: "Prompts to AI chat apps use your Everything else style.",
    off: "Prompts to AI chat apps get no style. Polish still cleans up the text.",
  },
];

export interface SurfaceSwitchesProps {
  values: Record<CategoryFlag, boolean>;
  busy: (flag: CategoryFlag) => boolean;
  error: (flag: CategoryFlag) => string | null;
  onChange: (flag: CategoryFlag, value: boolean) => void;
  onDismiss: (flag: CategoryFlag) => void;
}

export function SurfaceSwitches({ values, busy, error, onChange, onDismiss }: SurfaceSwitchesProps) {
  return (
    <section className="tt-style-card" aria-labelledby="tt-style-surfaces-title">
      <h3 id="tt-style-surfaces-title" className="tt-style-eyebrow">
        Browsers and AI chat
      </h3>
      {SWITCHES.map((s) => {
        const on = values[s.flag];
        const saving = busy(s.flag);
        const err = error(s.flag);
        const id = `tt-style-switch-${s.flag}`;
        return (
          <div key={s.flag} className="tt-style-switch-block">
            <div
              className="tt-style-switch-row"
              data-disabled={saving ? "true" : undefined}
              onClick={() => {
                if (!saving) onChange(s.flag, !on);
              }}
            >
              <div className="tt-style-switch-text">
                <span className="tt-style-switch-label">{s.label}</span>
                <span className="tt-style-switch-hint">{on ? s.on : s.off}</span>
              </div>
              <Toggle id={id} label={s.label} checked={on} disabled={saving} onChange={(v) => onChange(s.flag, v)} />
            </div>
            {err ? (
              <WriteFailed
                label={s.label}
                message={err}
                onRetry={() => onChange(s.flag, !on)}
                onDismiss={() => onDismiss(s.flag)}
              />
            ) : null}
          </div>
        );
      })}
    </section>
  );
}
