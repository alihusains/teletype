// Settings, System tab (spec B2): how Teletype shows up on your computer. The
// pill, the theme, the menu bar icon and sounds. Advanced holds clipboard
// behaviour, the app icon, live words, the sound choice and the coach card.
// Updates and License sit at the foot as an About block; they are not settings.

import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage } from "../../lib/errors";
import { Row, SecondaryButton, Section, Segmented, Select, Toggle } from "../primitives";
import { LicenseSection, UpdatesSection } from "../PermissionsUpdatesLicenseSections";
import { ProSection } from "../ProSection";
import { PILL_POSITIONS, PillStylePicker, type PreviewTheme } from "../PillStylePicker";
import { Disclosure, TabLead, type TabProps } from "./shared";
import { HiddenSettingsLine } from "../../screens/polish/advanced/HiddenSettingsLine";

export interface SystemTabProps extends TabProps {
  /** True while the System tab is on screen, so the pill previews animate. */
  active: boolean;
  setLocal: (patch: Record<string, unknown>) => void;
  reportError: (message: string) => void;
}

const APP_ICON_CHOICES: { id: string; label: string; src: string }[] = [
  { id: "white", label: "Light", src: "/teletype-app-icon-white.png" },
  { id: "purple", label: "Purple", src: "/teletype-app-icon-purple.png" },
];

const RECORDING_SOUNDS = ["Submarine", "Tink", "Pop", "Ping", "Glass", "Hero", "Funk", "Blow"];

function soundOptions(current: string): { value: string; label: string }[] {
  const names = RECORDING_SOUNDS.includes(current) || !current ? RECORDING_SOUNDS : [...RECORDING_SOUNDS, current];
  return names.map((n) => ({ value: n, label: n }));
}

export function SystemTab(props: SystemTabProps) {
  const { settings, write, setLocal, reportError } = props;
  const [previewTheme, setPreviewTheme] = useState<PreviewTheme>("app");

  // Theme and app icon persist through their own commands, which also apply
  // the change to the window. Move the control at once and roll back on
  // failure, the same way a patched write does.
  const viaCommand = (key: "theme" | "appIcon", value: string, cmd: string, args: Record<string, unknown>) => {
    const prev = settings[key];
    setLocal({ [key]: value });
    invoke(cmd, args).catch((e) => {
      setLocal({ [key]: prev });
      reportError(errorMessage(e));
    });
  };

  return (
    <>
      <TabLead>How Teletype looks and sounds on your computer.</TabLead>

      <Section title="Recording pill">
        <div data-settings-label="Pill style" style={{ padding: "12px 14px 4px", display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ fontSize: "var(--text-sm)" }}>Pill style</div>
            <div className="tt-settings-action-hint">The small window that shows while you talk.</div>
          </div>
          <Segmented
            label="Preview theme"
            value={previewTheme}
            options={[
              { value: "app", label: "App" },
              { value: "light", label: "Light" },
              { value: "dark", label: "Dark" },
            ]}
            onChange={setPreviewTheme}
          />
        </div>
        <PillStylePicker
          value={settings.pillStyle || "classic"}
          onSelect={(v) => write({ pillStyle: v })}
          active={props.active}
          previewTheme={previewTheme}
        />
        <Row label="Pill position">
          <Select
            label="Pill position"
            value={settings.pillPosition}
            onChange={(v) => write({ pillPosition: v })}
            options={PILL_POSITIONS}
          />
        </Row>
        <Row label="Keep the pill on screen" hint="Shows the pill even when you are not dictating.">
          <Toggle
            label="Keep the pill on screen"
            checked={settings.alwaysShowPill}
            onChange={(v) => write({ alwaysShowPill: v })}
          />
        </Row>
      </Section>

      <Section title="Look and sound">
        <Row label="Appearance" first>
          <Select
            label="Appearance"
            value={settings.theme || "system"}
            onChange={(v) => viaCommand("theme", v, "set_theme", { theme: v })}
            options={[
              { value: "system", label: "Match system" },
              { value: "light", label: "Light" },
              { value: "dark", label: "Dark" },
            ]}
          />
        </Row>
        <Row label="Show in menu bar" hint="On Windows this is the icon in the system tray.">
          <Toggle label="Show in menu bar" checked={settings.showTrayIcon} onChange={(v) => write({ showTrayIcon: v })} />
        </Row>
        <Row label="Start and stop sounds" hint="A short sound when dictation starts and when it ends.">
          <Toggle
            label="Start and stop sounds"
            checked={settings.playRecordingSounds}
            onChange={(v) => write({ playRecordingSounds: v })}
          />
        </Row>
      </Section>

      <Disclosure
        title="Advanced"
        summary="Clipboard, app icon, words while you talk, which sound, coach card"
        open={props.advancedOpen}
        onOpenChange={props.onAdvancedChange}
      >
        <SystemAdvanced {...props} viaCommand={viaCommand} />
      </Disclosure>

      {/* Plan, prices and subscription state. Above About because a user who
          is looking for it looks here first, and a user who is not can scroll
          past one section. */}
      <ProSection />

      <h2 className="tt-eyebrow" style={{ margin: "8px 0 10px" }}>About</h2>
      <UpdatesSection />
      <LicenseSection />
    </>
  );
}

function SystemAdvanced({
  settings,
  write,
  active,
  viaCommand,
}: SystemTabProps & { viaCommand: (key: "theme" | "appIcon", value: string, cmd: string, args: Record<string, unknown>) => void }) {
  const [soundError, setSoundError] = useState<string | null>(null);
  const preview = () => {
    setSoundError(null);
    invoke("preview_recording_sound", { name: settings.recordingSound }).catch((e) => setSoundError(errorMessage(e)));
  };

  return (
    <>
      <Section title="Clipboard">
        <Row label="Put my clipboard back after pasting" hint="Whatever you had copied is restored once the text is in." first>
          <Toggle
            label="Put my clipboard back after pasting"
            checked={settings.restoreClipboard}
            onChange={(v) => write({ restoreClipboard: v })}
          />
        </Row>
        <Row label="Keep dictations in clipboard history" hint="So a dictation that landed in the wrong place can still be pasted.">
          <Toggle
            label="Keep dictations in clipboard history"
            checked={settings.keepTextOnClipboard}
            onChange={(v) => write({ keepTextOnClipboard: v })}
          />
        </Row>
      </Section>

      <Section title="Display">
        <Row label="App icon" first>
          <div role="radiogroup" aria-label="App icon" style={{ display: "flex", gap: 8 }}>
            {APP_ICON_CHOICES.map((choice) => (
              <button
                key={choice.id}
                type="button"
                role="radio"
                aria-checked={settings.appIcon === choice.id}
                className="tt-icon-choice"
                onClick={() => viaCommand("appIcon", choice.id, "set_app_icon", { id: choice.id })}
              >
                <img src={choice.src} alt="" width={24} height={24} />
                {choice.label}
              </button>
            ))}
          </div>
        </Row>
        <Row label="Show words while I talk" hint="Live text under the pill. Off saves a little battery.">
          <Toggle
            label="Show words while I talk"
            checked={settings.livePreviewEnabled}
            onChange={(v) => write({ livePreviewEnabled: v })}
          />
        </Row>
        <Row label="Language coach card" hint="The card on Insights that points out strong language.">
          <Toggle
            label="Language coach card"
            checked={settings.showLanguageCoach ?? true}
            onChange={(v) => write({ showLanguageCoach: v })}
          />
        </Row>
      </Section>

      <Section title="Sounds">
        <Row label="Which sound" disabled={!settings.playRecordingSounds} first>
          <Select
            label="Which sound"
            value={settings.recordingSound}
            onChange={(v) => write({ recordingSound: v })}
            options={soundOptions(settings.recordingSound)}
            disabled={!settings.playRecordingSounds}
          />
          <SecondaryButton onClick={preview} disabled={!settings.playRecordingSounds}>
            Play
          </SecondaryButton>
        </Row>
        {soundError ? (
          <div role="alert" style={{ padding: "0 14px 10px", fontSize: "var(--text-xs)", color: "var(--danger)" }}>
            The sound did not play: {soundError}
          </div>
        ) : null}
      </Section>

      <HiddenSettingsLine scope="settings" active={active} />
    </>
  );
}
