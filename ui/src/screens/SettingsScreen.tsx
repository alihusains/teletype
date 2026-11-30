// Settings: four tabs (General, System, Privacy, Experimental) per
// docs/polish-settings-spec.md section B2. This file is the thin shell: it
// loads the settings, owns which tab and which Advanced areas are open, and
// routes search results and the `settings:shortcuts` deep link. Each tab lives
// in ui/src/settings/tabs/. Every write goes through `update_settings_patch`
// (see ui/src/settings/useSettingsWriter.ts).

import { useCallback, useEffect, useState } from "react";
import { LoadFailed, WriteFailed } from "../components/StateRows";
import { SettingsSearchBox } from "../settings/SettingsSearchBox";
import { isPolishEntry, polishRoute, type SettingsIndexEntry } from "../settings/settingsIndex";
import { navigateTo } from "../lib/useTauriEvent";
import { useSettingsWriter } from "../settings/useSettingsWriter";
import { ExperimentalTab } from "../settings/tabs/ExperimentalTab";
import { GeneralTab } from "../settings/tabs/GeneralTab";
import { PrivacyTab } from "../settings/tabs/PrivacyTab";
import { SystemTab } from "../settings/tabs/SystemTab";
import {
  SETTINGS_TABS,
  SettingsTabList,
  isSettingsTab,
  panelId,
  tabId,
  type SettingsTabId,
} from "../settings/tabs/shared";

// The single source of truth for the settings shape on this side of the IPC
// boundary. It lives here rather than in ui/src/settings/types.ts because
// crates/teletype-core/tests/ipc_contract.rs parses THIS file to assert that
// every persisted Rust field has a control somewhere. Move it and that guard
// silently stops guarding. Every settings section imports this type.
export interface Settings {
  hotkey: string;
  recordingMode: string;
  selectedSpeechModel: string;
  language: string;
  inputDevice: string;
  restoreClipboard: boolean;
  keepTextOnClipboard: boolean;
  autoApplyTransform: boolean;
  showTrayIcon: boolean;
  hasCompletedOnboarding: boolean;
  selectedLlmModel: string;
  typingAutotextEnabled: boolean;
  autotextTiming: string;
  dateFormat?: string;
  removeFillerWords: boolean;
  fillerWords: string[];
  fillerStrength: string;
  pillPosition: string;
  alwaysShowPill: boolean;
  livePreviewEnabled: boolean;
  cancelHotkey: string;
  smartInsertion: boolean;
  playRecordingSounds: boolean;
  recordingSound: string;
  warmEnginePolicy: string;
  matchStrictness: string;
  dictionaryEnabled: boolean;
  polishPromptOverride?: string | null;
  /// "default" | "classic" | "levelRail" | "well" | "dotGrid" | "glow". The
  /// backend sends an id it does not know back as "default".
  pillStyle: string;
  appIcon: string;
  transcriptsDir: string;
  saveRecordings: boolean;
  vadAutoStop: boolean;
  vadSilenceMs: number;
  noiseReductionEnabled: boolean;
  enableDeveloperTab: boolean;
  /// Send crash, hang and error reports to the developer's Sentry project.
  /// On by default; the reports carry no dictated text. See PrivacySection.
  sendCrashReports: boolean;
  polishGateEnabled: boolean;
  polishGateThresholdWords: number;
  /// Ceiling on how much of a polished take the model may replace, as a
  /// percentage of words. 100 disables the ceiling.
  polishMaxChangePercent: number;
  restoreEmoji: boolean;
  spokenEmoji: boolean;
  spokenPunctuation: boolean;
  activeStyleProfile: string;
  appLanguageOverrides: Record<string, string>;
  enabledPacks: string[];
  selectedLlmProvider: string;
  theme: string;
  reduceMotion: boolean;
  polishRules: Record<string, boolean>;
  listStyle: string;
  quickAddHotkey: string;
  commandHotkey: string;
  pasteLastHotkey?: string;
  commandWakePhrase: boolean;
  pendingNotice: string | null;
  polishWholeTextAtEnd: boolean;
  polishSkipWhenClean: boolean;
  instantStart: string;
  preferBuiltinMicWithBt: boolean;
  audioConditioning: boolean;
  learnFromEdits: boolean;
  /** How long a learned-word Undo offer stays live, in seconds (3..300). */
  learnUndoSecs?: number;
  learnNamesFromScreen: boolean;
  keepAudioForSelfTests: boolean;
  duckOtherAudio: boolean;
  duckLevel: number;
  pauseMediaWhileDictating: boolean;
  /// Kept under its original name: the backend field is still
  /// `scratchpad_enabled` after the Notetaker rename.
  scratchpadEnabled: boolean;
  speechEngine: string;
  openaiBaseUrl: string;
  openaiModel: string;
  commandModeEnabled: boolean;
  /** "neudecide-q4" (default) or "qwen3-asr+llm". Picked on the Command Mode
      screen; the backend falls back to NeuDecide when the chosen model's
      files are not installed. */
  commandDeciderModel?: string;
  /** T20: show the strong-language coach card on the Insights screen.
      On by default; the card is hidden entirely when off. */
  showLanguageCoach?: boolean;
}

type OpenAreas = Record<SettingsTabId, boolean>;
const ALL_CLOSED: OpenAreas = { general: false, system: false, privacy: false, experimental: false };
const HIT_MS = 1800;

/** A row to bring into view once the tab and disclosures it needs are open. */
type Jump = { tab: SettingsTabId; label: string } | { tab: SettingsTabId; id: string };

function findTarget(jump: Jump): HTMLElement | null {
  const panel = document.getElementById(panelId(jump.tab));
  if (!panel) return null;
  if ("id" in jump) return document.getElementById(jump.id);
  return panel.querySelector<HTMLElement>(`[data-settings-label="${CSS.escape(jump.label)}"]`);
}

export default function SettingsScreen({
  active,
  focusShortcuts = false,
  tab: requestedTab,
}: {
  active: boolean;
  focusShortcuts?: boolean;
  /** Deep-link target (`settings:system` and friends, wired by P2-1). */
  tab?: string;
}) {
  const writer = useSettingsWriter();
  const { settings } = writer;
  const [tab, setTab] = useState<SettingsTabId>(isSettingsTab(requestedTab) ? requestedTab : "general");
  const [advanced, setAdvanced] = useState<OpenAreas>(ALL_CLOSED);
  const [shortcutError, setShortcutError] = useState<string | null>(null);
  const [jump, setJump] = useState<Jump | null>(null);

  useEffect(() => {
    if (isSettingsTab(requestedTab)) setTab(requestedTab);
  }, [requestedTab]);

  // Bring the jump target into view after the render that mounted it, mark it
  // briefly, and move keyboard focus to its first control.
  useEffect(() => {
    if (!jump || !settings) return;
    const node = findTarget(jump);
    setJump(null);
    if (!node) return;
    node.scrollIntoView?.({ block: "center" });
    node.classList.add("tt-settings-hit");
    const focusable = node.querySelector<HTMLElement>("button, input, select, [tabindex='0']");
    focusable?.focus({ preventScroll: true });
    window.setTimeout(() => node.classList.remove("tt-settings-hit"), HIT_MS);
  }, [jump, settings]);

  // Cross-screen links (Dictionary Quick Add, Command Mode, Polish presets)
  // land on the one shortcut editor, inside General, Advanced.
  useEffect(() => {
    if (!focusShortcuts || !active || !settings) return;
    setTab("general");
    setAdvanced((a) => ({ ...a, general: true }));
    setJump({ tab: "general", id: "shortcuts-section" });
  }, [focusShortcuts, active, settings]);

  const goTo = useCallback((entry: SettingsIndexEntry) => {
    // A Polish control: hand the jump to App's navigate handler, which opens
    // the Polish screen on the right tab (`transforms:<tab>`).
    if (isPolishEntry(entry)) {
      navigateTo(polishRoute(entry));
      return;
    }
    setTab(entry.tab);
    if (entry.area === "advanced") setAdvanced((a) => ({ ...a, [entry.tab]: true }));
    setJump({ tab: entry.tab, label: entry.anchor ?? entry.label });
  }, []);

  if (writer.loadError && !settings) {
    return (
      <div className="tt-page">
        <LoadFailed what="Your settings" detail={writer.loadError} onRetry={writer.reload} />
      </div>
    );
  }
  if (!settings) return <p>Loading…</p>;

  const advancedFor = (id: SettingsTabId) => ({
    advancedOpen: advanced[id],
    onAdvancedChange: (open: boolean) => setAdvanced((a) => ({ ...a, [id]: open })),
  });
  const common = { settings, write: writer.write };

  return (
    <div className="tt-page" style={{ paddingBottom: 24 }}>
      <div className="tt-settings-head">
        <div>
          <h2 className="tt-screen-title">Settings</h2>
          <p className="tt-page-sub" style={{ fontSize: "var(--text-sm)", color: "var(--text-secondary)", margin: "4px 0 0" }}>
            How Teletype listens, looks, and keeps your data.
          </p>
        </div>
        <SettingsSearchBox onSelect={goTo} />
      </div>

      {writer.saveError ? (
        <div style={{ marginBottom: 18 }}>
          <WriteFailed label="That setting" message={writer.saveError} onDismiss={writer.dismissError} />
        </div>
      ) : null}

      <SettingsTabList value={tab} onChange={setTab} />

      {SETTINGS_TABS.map(({ id }) => (
        <div
          key={id}
          role="tabpanel"
          id={panelId(id)}
          aria-labelledby={tabId(id)}
          hidden={id !== tab}
          tabIndex={0}
          className="tt-settings-panel"
        >
          {id === tab ? (
            <div className="tt-settings-panel-inner">
              {id === "general" ? (
                <GeneralTab
                  {...common}
                  {...advancedFor("general")}
                  shortcutError={shortcutError}
                  onShortcutError={setShortcutError}
                  hotkeySaving={writer.busy("hotkey")}
                />
              ) : id === "system" ? (
                <SystemTab
                  {...common}
                  {...advancedFor("system")}
                  active={active}
                  setLocal={writer.setLocal}
                  reportError={writer.reportError}
                />
              ) : id === "privacy" ? (
                <PrivacyTab {...common} {...advancedFor("privacy")} />
              ) : (
                <ExperimentalTab {...common} {...advancedFor("experimental")} />
              )}
            </div>
          ) : null}
        </div>
      ))}
    </div>
  );
}
