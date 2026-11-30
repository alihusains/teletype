// Settings, General tab (spec B2): the four things everyone sets once, plus
// "Run setup again". Advanced holds the pause, per-app language, secondary
// shortcuts and microphone troubleshooting switches.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTauriEvent } from "../../lib/useTauriEvent";
import { useSpeechLanguages } from "../../lib/useSpeechLanguages";
import { ShortcutsSection } from "../../screens/KeybindsScreen";
import type { Settings } from "../../screens/SettingsScreen";
import { Explainer, Row, SecondaryButton, Section, Segmented, Select, Slider, Toggle } from "../primitives";
import { ShortcutField } from "../ShortcutField";
import { PerAppLanguage } from "../PerAppOverrides";
import type { InputDevice } from "../MicrophoneSoundsSections";
import { diffSettings } from "../useSettingsWriter";
import { ActionRow, Disclosure, TabLead, type TabProps } from "./shared";
import { HiddenSettingsLine } from "../../screens/polish/advanced/HiddenSettingsLine";

export interface GeneralTabProps extends TabProps {
  /** The shortcut editor's error lane, so a rejected hotkey is not silent. */
  shortcutError: string | null;
  onShortcutError: (message: string | null) => void;
  hotkeySaving: boolean;
}

function useInputDevices(): InputDevice[] {
  const [devices, setDevices] = useState<InputDevice[]>([]);
  useEffect(() => {
    invoke<InputDevice[]>("list_input_devices")
      .then((d) => setDevices(d ?? []))
      .catch((e) => console.error("[teletype] list_input_devices failed:", e));
  }, []);
  return devices;
}

function secondsLabel(ms: number): string {
  return `${(ms / 1000).toFixed(1)} s`;
}

export function GeneralTab(props: GeneralTabProps) {
  const { settings, write, advancedOpen, onAdvancedChange } = props;
  const languages = useSpeechLanguages();
  const devices = useInputDevices();
  // Run setup again is disabled mid-take so the reset cannot interrupt it.
  const [dictating, setDictating] = useState(false);
  useTauriEvent<{ phase: string }>("dictation-state", ({ payload }) => {
    setDictating(payload.phase !== "idle");
  });

  const saveHotkey = (next: string) => {
    const trimmed = next.trim();
    if (!trimmed) {
      props.onShortcutError("The dictation shortcut cannot be empty. Teletype needs one to start listening.");
      return;
    }
    props.onShortcutError(null);
    write({ hotkey: trimmed });
  };

  return (
    <>
      <TabLead>The basics: how you start talking, what language you speak, and which microphone listens.</TabLead>

      <Section title="Dictation">
        <Row label="Dictation shortcut" hint="Press it in any app to start talking." first>
          <ShortcutField value={settings.hotkey} onSave={saveHotkey} saving={props.hotkeySaving} />
        </Row>
        {props.shortcutError ? (
          <div role="alert" className="tt-settings-action-hint" style={{ padding: "0 14px 10px", color: "var(--danger)" }}>
            {props.shortcutError}
          </div>
        ) : null}
        <Row label="Hold or tap to talk">
          <Explainer text="Hold: keep the shortcut pressed while you talk, let go to type it. Tap: press once to start and again to finish." />
          <Segmented
            label="Hold or tap to talk"
            value={settings.recordingMode === "toggle" ? "toggle" : "hold"}
            options={[
              { value: "hold", label: "Hold" },
              { value: "toggle", label: "Tap" },
            ]}
            onChange={(v) => write({ recordingMode: v })}
          />
        </Row>
        <Row label="Language" hint="Auto works out the language you are speaking.">
          <Select
            label="Language"
            value={settings.language}
            onChange={(v) => write({ language: v })}
            options={[
              { value: "auto", label: "Auto" },
              ...languages.map((l) => ({ value: l.code, label: l.name })),
            ]}
          />
        </Row>
        <Row label="Microphone" hint="A change applies from your next dictation.">
          <Select
            label="Microphone"
            value={settings.inputDevice}
            onChange={(v) => write({ inputDevice: v })}
            options={[
              { value: "", label: "System default" },
              ...devices.map((d) => ({ value: d.id, label: d.name + (d.is_default ? " (default)" : "") })),
            ]}
          />
        </Row>
      </Section>

      <Section title="Setup">
        <ActionRow title="Run setup again" hint="Opens the first-run setup again. Your settings are kept.">
          <SecondaryButton onClick={() => write({ hasCompletedOnboarding: false })} disabled={dictating}>
            Run setup again
          </SecondaryButton>
        </ActionRow>
      </Section>

      <Disclosure
        title="Advanced"
        summary="Pauses, language per app, more shortcuts, background noise"
        open={advancedOpen}
        onOpenChange={onAdvancedChange}
      >
        <GeneralAdvanced {...props} />
      </Disclosure>

    </>
  );
}

function GeneralAdvanced({ settings, write }: GeneralTabProps) {
  return (
    <>
      <Section title="Pauses">
        <Row label="Stop when I pause" first>
          <Explainer text="Ends a hands-free take on its own once you stop talking. Hands-free means Hold mode started with a double tap. In plain Hold or Tap mode the key already ends the take." />
          <Toggle label="Stop when I pause" checked={settings.vadAutoStop} onChange={(v) => write({ vadAutoStop: v })} />
        </Row>
        <Row label="Pause length" hint="How long a silence counts as done." disabled={!settings.vadAutoStop}>
          <span className="tt-settings-value">{secondsLabel(settings.vadSilenceMs)}</span>
          <Slider
            label="Pause length"
            value={settings.vadSilenceMs}
            min={300}
            max={2000}
            step={100}
            disabled={!settings.vadAutoStop}
            onChange={(ms) => write({ vadSilenceMs: ms })}
          />
        </Row>
      </Section>

      <Section title="Language per app" hint="Dictate in another language in specific apps. Apps are named by their id.">
        <PerAppLanguage />
      </Section>

      <Section title="Microphone">
        <Row label="Reduce background noise" first>
          <Explainer text="Filters out fans, keyboards and room hum before Teletype listens. Turn it off only if your voice sounds clipped." />
          <Toggle
            label="Reduce background noise"
            checked={settings.noiseReductionEnabled}
            onChange={(v) => write({ noiseReductionEnabled: v })}
          />
        </Row>
        <Row label="Lower other audio while I talk" hint="Turns music and videos down while you dictate, then back up.">
          <Toggle
            label="Lower other audio while I talk"
            checked={settings.duckOtherAudio}
            onChange={(v) => write({ duckOtherAudio: v })}
          />
        </Row>
        <Row label="Pause music while I talk" hint="Presses play and pause for you. Mac only.">
          <Toggle
            label="Pause music while I talk"
            checked={settings.pauseMediaWhileDictating}
            onChange={(v) => write({ pauseMediaWhileDictating: v })}
          />
        </Row>
      </Section>

      <AllShortcuts settings={settings} write={write} />

      <HiddenSettingsLine scope="settings" active />
    </>
  );
}

/** The canonical shortcut editor: cancel, paste last, Quick Add, Command Mode
 *  and preset shortcuts, with conflict warnings. `settings:shortcuts` deep
 *  links land here. The editor reports a whole object, so it is diffed back
 *  into a patch before writing. */
function AllShortcuts({ settings, write }: Pick<TabProps, "settings" | "write">) {
  return (
    <div id="shortcuts-section" data-settings-label="All shortcuts" style={{ marginBottom: 24 }}>
      <h2 className="tt-settings-disclosure-title" style={{ marginBottom: 4 }}>
        All shortcuts
      </h2>
      <p className="tt-settings-disclosure-note">
        Cancel shortcut, Paste last dictation shortcut, and the shortcuts other features use.
      </p>
      <ShortcutsSection settings={settings} onChange={(next) => write(diffSettings(settings, next as Settings))} />
    </div>
  );
}
