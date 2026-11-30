// The Polish screen shell (spec P2-1, section B1): one status line in the
// header, a tab bar, and one panel per tab. It owns no settings. Each tab body
// is a slot that later tasks (P2-2, P2-3, P2-4, P2-6) replace.

import { useRef, useState } from "react";
import type { KeyboardEvent, ReactNode } from "react";

import { POLISH_TABS } from "./polishRoutes";
import type { PolishTab } from "./polishRoutes";
import "./polishShell.css";

/** What the header says. "on": every dictation is polished. */
export type PolishRunState = "on" | "shortcut" | "off";

export interface PolishStatus {
  state: PolishRunState;
  /** The full first sentence, for example "Polish is on." */
  sentence: string;
  /** The polish model's display name, or null when none is usable yet. */
  modelLabel: string | null;
  /** False hides the "Using:" model link (Cleanup Off runs no model). Default true. */
  showModel?: boolean;
}

export interface PolishShellProps {
  /** False while the screen is hidden. Hidden tabs never mount a body. */
  active: boolean;
  tab: PolishTab;
  onTabChange: (tab: PolishTab) => void;
  status: PolishStatus;
  onOpenModels: () => void;
  /** One render function per tab; `tabActive` is true only for the shown tab on a shown screen. */
  panels: Record<PolishTab, (tabActive: boolean) => ReactNode>;
}

const tabId = (id: PolishTab) => `polish-tab-${id}`;
const panelId = (id: PolishTab) => `polish-panel-${id}`;

export function PolishShell({ active, tab, onTabChange, status, onOpenModels, panels }: PolishShellProps) {
  const tabRefs = useRef<Partial<Record<PolishTab, HTMLButtonElement | null>>>({});
  // A tab body mounts the first time it is shown on a visible screen, then
  // stays mounted (hidden) so its state survives a tab switch. A screen that
  // was never opened mounts no tab body, so nothing embedded fetches or polls.
  const [visited, setVisited] = useState<ReadonlySet<PolishTab>>(() => new Set(active ? [tab] : []));
  // The entrance fade plays only after the user switches tabs, not on first paint.
  const [switched, setSwitched] = useState(false);
  if (active && !visited.has(tab)) {
    setVisited(new Set([...visited, tab]));
  }

  const select = (next: PolishTab, focus: boolean) => {
    if (next !== tab) setSwitched(true);
    onTabChange(next);
    if (focus) tabRefs.current[next]?.focus();
  };

  // WAI-ARIA tabs with automatic activation: arrows move and select, Home and
  // End jump to the ends, and focus wraps around.
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const index = POLISH_TABS.findIndex((t) => t.id === tab);
    const last = POLISH_TABS.length - 1;
    let nextIndex: number | null = null;
    if (e.key === "ArrowRight") nextIndex = index === last ? 0 : index + 1;
    else if (e.key === "ArrowLeft") nextIndex = index === 0 ? last : index - 1;
    else if (e.key === "Home") nextIndex = 0;
    else if (e.key === "End") nextIndex = last;
    if (nextIndex === null) return;
    e.preventDefault();
    select(POLISH_TABS[nextIndex].id, true);
  };

  return (
    <div className="tt-polish-shell">
      <header className="tt-polish-header">
        <h2 className="tt-screen-title">Polish</h2>
        <p className="tt-polish-status" data-state={status.state} data-testid="polish-status">
          <span className="tt-polish-status-dot" aria-hidden />
          <span>{status.sentence}</span>
          {status.showModel === false ? null : (
            <span>
              Using:{" "}
              <button
                type="button"
                className="tt-polish-model-link"
                data-missing={status.modelLabel ? undefined : "true"}
                onClick={onOpenModels}
                aria-label={
                  status.modelLabel
                    ? `Using ${status.modelLabel}. Open Models`
                    : "No polish model yet. Open Models"
                }
              >
                {status.modelLabel ?? "no polish model yet"}
              </button>
            </span>
          )}
        </p>
      </header>

      <div role="tablist" aria-label="Polish sections" className="tt-polish-tablist" onKeyDown={onKeyDown}>
        {POLISH_TABS.map((t) => {
          const selected = t.id === tab;
          return (
            <button
              key={t.id}
              ref={(el) => {
                tabRefs.current[t.id] = el;
              }}
              type="button"
              role="tab"
              id={tabId(t.id)}
              className="tt-polish-tab"
              aria-selected={selected}
              aria-controls={panelId(t.id)}
              tabIndex={selected ? 0 : -1}
              onClick={() => select(t.id, false)}
            >
              {t.label}
            </button>
          );
        })}
      </div>

      {POLISH_TABS.map((t) => {
        const selected = t.id === tab;
        return (
          <div
            key={t.id}
            role="tabpanel"
            id={panelId(t.id)}
            aria-labelledby={tabId(t.id)}
            className="tt-polish-panel"
            hidden={!selected}
            tabIndex={selected ? 0 : -1}
            data-entered={selected && switched ? "true" : undefined}
          >
            {visited.has(t.id) ? panels[t.id](active && selected) : null}
          </div>
        );
      })}
    </div>
  );
}
