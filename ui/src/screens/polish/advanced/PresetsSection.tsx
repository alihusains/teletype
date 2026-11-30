// "Presets and shortcuts" inside Polish > Advanced: the preset picker, which
// preset runs after dictation, its shortcut, the Prompt Engineer editor, the
// prompt the model follows, and "Reset presets to defaults". Presets live in
// the transform store, not in `Settings`, so these writes use the transform
// commands; the screen surfaces their failures in a dialog.

import { useId, useState } from "react";
import type { ComponentProps } from "react";

import { displayHotkey } from "../../../components/HotkeyRecorder";
import { navigateTo } from "../../../lib/useTauriEvent";
import { ChoosePolishBand } from "../ChoosePolishBand";
import type { Transform } from "../types";

import type { PolishPromptInfo } from "./usePromptInfo";

export interface PresetsSectionProps {
  choose: ComponentProps<typeof ChoosePolishBand>;
  /** Presets that can run after dictation on this model. */
  autoApplyOptions: Transform[];
  autoApplyTransformId: string | undefined;
  autoApplySaving: boolean;
  setAutoApplyTo: (id: string) => void;
  /** False when "Only polish when I press a shortcut" is on. */
  autoApplyEnabled: boolean;
  selected: Transform | null;
  peDraft: string;
  setPeDraft: (value: string) => void;
  peDirty: boolean;
  setPeDirty: (value: boolean) => void;
  peSaving: boolean;
  resetPeInstruction: () => void;
  savePeInstruction: () => void;
  /** The full prompt the selected preset sends. */
  shownPrompt: string;
  promptInfo: PolishPromptInfo | null;
  resetDefaults: () => void;
}

export function PresetsSection(props: PresetsSectionProps) {
  const { selected } = props;
  const [showPrompt, setShowPrompt] = useState(false);
  const promptId = useId();
  const isPe = selected?.id === "builtin-prompt-engineer";

  return (
    <section className="tt-adv-group" aria-labelledby={`${promptId}-title`}>
      <h3 id={`${promptId}-title`} className="tt-adv-group-title">
        Presets and shortcuts
      </h3>
      <div className="tt-adv-presets">
        <ChoosePolishBand {...props.choose} />

        <div className="tt-adv-card">
          <div className="tt-adv-row" data-setting="transforms.autoApply">
            <div className="tt-adv-row-text">
              <h4 className="tt-adv-row-title">Which preset runs after dictation</h4>
              <p className="tt-adv-row-hint">
                {props.autoApplyEnabled
                  ? "Runs as soon as you stop talking, before the text is typed."
                  : "Off while “Only polish when I press a shortcut” is on. Your pick is kept for when you turn it off."}
              </p>
            </div>
            {props.autoApplyOptions.length === 0 ? (
              <p className="tt-adv-empty">No preset is turned on, so nothing can run after dictation.</p>
            ) : (
              <div role="radiogroup" aria-label="Which preset runs after dictation" className="tt-adv-radios">
                {props.autoApplyOptions.map((t) => {
                  const on = t.id === props.autoApplyTransformId;
                  return (
                    <button
                      key={t.id}
                      type="button"
                      role="radio"
                      aria-checked={on}
                      className="tt-adv-radio"
                      disabled={props.autoApplySaving}
                      title={t.description}
                      onClick={() => props.setAutoApplyTo(t.id)}
                    >
                      {t.name}
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          <div className="tt-adv-row">
            <div className="tt-adv-row-head">
              <div className="tt-adv-row-text">
                <h4 className="tt-adv-row-title">Keyboard shortcut{selected ? ` for ${selected.name}` : ""}</h4>
                <p className="tt-adv-row-hint">
                  {selected?.shortcut ? displayHotkey(selected.shortcut) : "Not set"}. Select text anywhere and press
                  it to polish.
                </p>
              </div>
              <button type="button" className="tt-adv-btn" onClick={() => navigateTo("settings:shortcuts")}>
                Change in Settings
              </button>
            </div>
          </div>

          {isPe && selected ? (
            <div className="tt-adv-row">
              <div className="tt-adv-row-text">
                <h4 className="tt-adv-row-title">Customize prompt</h4>
                <p className="tt-adv-row-hint">The full prompt {selected.name} follows. Reset puts the shipped one back.</p>
              </div>
              <div className="tt-adv-row-body">
                <textarea
                  className="tt-adv-textarea"
                  data-mono="true"
                  rows={10}
                  aria-label="Customize prompt"
                  value={props.peDraft}
                  onChange={(e) => {
                    props.setPeDraft(e.target.value);
                    props.setPeDirty(true);
                  }}
                />
                <div className="tt-adv-actions">
                  <button
                    type="button"
                    className="tt-adv-btn"
                    disabled={!props.peDirty}
                    onClick={() => {
                      props.setPeDraft(selected.instruction);
                      props.setPeDirty(false);
                    }}
                  >
                    Cancel
                  </button>
                  <button type="button" className="tt-adv-btn" disabled={props.peSaving} onClick={props.resetPeInstruction}>
                    Reset
                  </button>
                  <button
                    type="button"
                    className="tt-adv-btn"
                    data-tone="primary"
                    disabled={!props.peDirty || props.peSaving}
                    onClick={props.savePeInstruction}
                  >
                    {props.peSaving ? "Saving…" : "Save"}
                  </button>
                </div>
              </div>
            </div>
          ) : null}

          <div className="tt-adv-row">
            <div className="tt-adv-row-head">
              <div className="tt-adv-row-text">
                <h4 className="tt-adv-row-title">The prompt the model follows</h4>
                <p className="tt-adv-row-hint">
                  {props.promptInfo?.note ||
                    `What ${selected?.name ?? "the selected preset"} sends, including your extra instructions. Read only.`}
                </p>
              </div>
              <button
                type="button"
                className="tt-adv-btn"
                aria-expanded={showPrompt}
                aria-controls={promptId}
                onClick={() => setShowPrompt((v) => !v)}
              >
                {showPrompt ? "Hide prompt" : "Show prompt"}
              </button>
            </div>
            {showPrompt ? (
              <pre id={promptId} className="tt-adv-pre">
                {props.promptInfo && !props.promptInfo.editable && props.promptInfo.defaultPrompt
                  ? props.promptInfo.defaultPrompt
                  : props.shownPrompt}
              </pre>
            ) : null}
          </div>
        </div>

        <div className="tt-adv-actions">
          <button type="button" className="tt-adv-btn" onClick={props.resetDefaults}>
            Reset presets to defaults
          </button>
        </div>
      </div>
    </section>
  );
}
