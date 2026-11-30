// Pieces shared by the four Settings tabs: the tab ids, the keyboard
// accessible tab rail, the collapsed Advanced disclosure, and a plain action
// row for buttons that are not settings (Run setup again, Delete recordings).

import "./settingsTabs.css";
import { useId, useRef, type KeyboardEvent, type ReactNode } from "react";
import { Icon } from "../../components/Icon";
import type { Settings } from "../../screens/SettingsScreen";
import type { SettingsPatch } from "../useSettingsWriter";

export type SettingsTabId = "general" | "system" | "privacy" | "experimental";

export const SETTINGS_TABS: { id: SettingsTabId; label: string; caption: string }[] = [
  { id: "general", label: "General", caption: "Shortcut, language, microphone" },
  { id: "system", label: "System", caption: "Pill, appearance, sounds" },
  { id: "privacy", label: "Privacy", caption: "Recordings, permissions" },
  { id: "experimental", label: "Experimental", caption: "Early features" },
];

export function isSettingsTab(v: unknown): v is SettingsTabId {
  return SETTINGS_TABS.some((t) => t.id === v);
}

export const tabId = (id: SettingsTabId) => `settings-tab-${id}`;
export const panelId = (id: SettingsTabId) => `settings-panel-${id}`;

/** Props every tab receives from the SettingsScreen shell. */
export interface TabProps {
  settings: Settings;
  write: (patch: SettingsPatch) => unknown;
  /** Whether this tab's Advanced disclosure is open. */
  advancedOpen: boolean;
  onAdvancedChange: (open: boolean) => void;
}

/**
 * The tab rail. Follows the WAI-ARIA tabs pattern with automatic activation:
 * Left and Right move between tabs and select them, Home and End jump to the
 * ends, and only the selected tab is in the Tab order.
 */
export function SettingsTabList({
  value,
  onChange,
}: {
  value: SettingsTabId;
  onChange: (id: SettingsTabId) => void;
}) {
  const refs = useRef<Record<string, HTMLButtonElement | null>>({});

  const onKeyDown = (e: KeyboardEvent<HTMLButtonElement>) => {
    // Move from the tab that has focus, which is normally the selected one.
    const focused = SETTINGS_TABS.findIndex((t) => tabId(t.id) === e.currentTarget.id);
    const i = focused >= 0 ? focused : SETTINGS_TABS.findIndex((t) => t.id === value);
    const last = SETTINGS_TABS.length - 1;
    const next =
      e.key === "ArrowRight" ? (i + 1) % SETTINGS_TABS.length
      : e.key === "ArrowLeft" ? (i - 1 + SETTINGS_TABS.length) % SETTINGS_TABS.length
      : e.key === "Home" ? 0
      : e.key === "End" ? last
      : -1;
    if (next < 0) return;
    e.preventDefault();
    const id = SETTINGS_TABS[next].id;
    onChange(id);
    refs.current[id]?.focus();
  };

  return (
    <div role="tablist" aria-label="Settings sections" className="tt-settings-tablist">
      {SETTINGS_TABS.map((t) => {
        const selected = t.id === value;
        return (
          <button
            key={t.id}
            ref={(el) => {
              refs.current[t.id] = el;
            }}
            type="button"
            role="tab"
            id={tabId(t.id)}
            aria-selected={selected}
            aria-controls={panelId(t.id)}
            tabIndex={selected ? 0 : -1}
            className="tt-settings-tab"
            onClick={() => onChange(t.id)}
            onKeyDown={onKeyDown}
          >
            <span className="tt-settings-tab-label">{t.label}</span>
            <span className="tt-settings-tab-caption" aria-hidden="true">
              {t.caption}
            </span>
          </button>
        );
      })}
    </div>
  );
}

/**
 * A collapsed area, closed by default. Used for each tab's Advanced settings.
 * A button with aria-expanded
 * rather than <details>, so search can open it and tests can read its state.
 */
export function Disclosure({
  title,
  summary,
  open,
  onOpenChange,
  note,
  children,
}: {
  title: string;
  /** One line listing what is inside, shown while closed. */
  summary: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  note?: ReactNode;
  children: ReactNode;
}) {
  const bodyId = useId();
  return (
    <div className="tt-settings-disclosure">
      <button
        type="button"
        className="tt-settings-disclosure-toggle"
        aria-expanded={open}
        aria-controls={bodyId}
        onClick={() => onOpenChange(!open)}
      >
        <Icon name="chevron-right" size={16} className="tt-settings-chevron" aria-hidden="true" />
        <span className="tt-settings-disclosure-title">{title}</span>
        <span className="tt-settings-disclosure-summary">{open ? "" : summary}</span>
      </button>
      {open ? (
        <div id={bodyId} role="region" aria-label={title} className="tt-settings-disclosure-body">
          {note ? <p className="tt-settings-disclosure-note">{note}</p> : null}
          {children}
        </div>
      ) : null}
    </div>
  );
}

/** A row that holds one action button. Not a setting, so no toggle. */
export function ActionRow({
  title,
  hint,
  children,
}: {
  title: string;
  hint?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="tt-settings-action" data-settings-label={title}>
      <div className="tt-settings-action-text">
        <div className="tt-settings-action-title">{title}</div>
        {hint ? <div className="tt-settings-action-hint">{hint}</div> : null}
      </div>
      {children}
    </div>
  );
}

export function TabLead({ children }: { children: ReactNode }) {
  return <p className="tt-settings-lead">{children}</p>;
}
