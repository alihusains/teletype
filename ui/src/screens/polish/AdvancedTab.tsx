// Polish > Advanced (spec B1, P2-6). Collapsed by default. Holds the eight
// Advanced rows, the "Presets and shortcuts" section, and, outside the
// collapsed area so it is never missed, the hidden-settings line.
//
// A row the current model ignores is hidden, not greyed (spec B1); a note
// names what is hidden and why.

import type { PolishCustomization, ModelCapability } from "../../lib/profileLabels";
import type { PolishInstruction } from "./types";

import { AdvancedDisclosure, AdvancedGroup } from "./advanced/AdvancedRow";
import { AppProfilesRow } from "./advanced/AppProfilesRow";
import { ChangeLimitRow, FillerWordsRow, ShortcutOnlyRow } from "./advanced/BasicRows";
import { HiddenSettingsLine } from "./advanced/HiddenSettingsLine";
import { CustomPromptRow, ExtraInstructionsRow } from "./advanced/InstructionRows";
import { advancedRowVisibility, hiddenRowLabels } from "./advanced/modelVisibility";
import { PresetsSection } from "./advanced/PresetsSection";
import type { PresetsSectionProps } from "./advanced/PresetsSection";
import { ListFormatRow, WhatPolishFixesRow } from "./advanced/RulesRows";
import type { PolishSettingsModel } from "./advanced/usePolishSettings";
import type { PolishPromptInfo } from "./advanced/usePromptInfo";

export interface AdvancedTabProps {
  /** True only while this tab is shown on a shown screen. */
  active: boolean;
  polish: PolishSettingsModel;
  customization: PolishCustomization;
  capability: ModelCapability;
  modelName: string;
  promptInfo: PolishPromptInfo | null;
  /** The shortcut of the preset that runs on demand, for the shortcut-only hint. */
  shortcut: string;
  presetName: string | null;
  basePrompt: string;
  persistInstructions: (next: PolishInstruction[]) => void;
  /** Saves a "What Polish fixes" selection and the Polish prompt built from it. */
  persistRules?: (next: Record<string, boolean>) => void;
  presets: Omit<PresetsSectionProps, "promptInfo" | "autoApplyEnabled">;
}

export function listHidden(labels: string[]): string {
  if (labels.length <= 1) return labels[0] ?? "";
  return `${labels.slice(0, -1).join(", ")} and ${labels[labels.length - 1]}`;
}

export function AdvancedTab(props: AdvancedTabProps) {
  const { polish } = props;
  const visible = advancedRowVisibility(props.customization, props.promptInfo ? props.promptInfo.editable : null);
  const hidden = hiddenRowLabels(visible);

  return (
    <div className="tt-polish-tab-body">
      <AdvancedDisclosure
        title="Advanced settings"
        summary="Shortcut-only polish, words to remove, how much may change, cleanup per app, the rules and prompt Polish follows, and presets. Most people never need these."
      >
        {polish.status === "error" ? (
          <p role="alert" className="tt-adv-load-error">
            Your Polish settings could not be read: {polish.loadError}{" "}
            <button type="button" className="tt-adv-btn" data-size="sm" onClick={polish.reload}>
              Try again
            </button>
          </p>
        ) : null}
        {hidden.length > 0 ? (
          <p role="note" className="tt-adv-model-note" data-testid="advanced-hidden-note">
            {props.modelName} does not read {listHidden(hidden)}, so {hidden.length === 1 ? "that row is" : "those rows are"}{" "}
            hidden. Pick another model in Models to use them.
          </p>
        ) : null}

        <AdvancedGroup title="When Polish runs">
          <ShortcutOnlyRow polish={polish} shortcut={props.shortcut} />
        </AdvancedGroup>

        <AdvancedGroup title="What gets changed">
          <FillerWordsRow polish={polish} />
          <ChangeLimitRow polish={polish} />
          <AppProfilesRow polish={polish} capability={props.capability} />
        </AdvancedGroup>

        {visible.rules || visible.listFormat ? (
          <AdvancedGroup title="How Polish edits">
            {visible.rules ? <WhatPolishFixesRow polish={polish} persistRules={props.persistRules} /> : null}
            {visible.listFormat ? <ListFormatRow polish={polish} /> : null}
          </AdvancedGroup>
        ) : null}

        {visible.extraInstructions || visible.customPrompt ? (
          <AdvancedGroup title="Your instructions">
            {visible.extraInstructions ? (
              <ExtraInstructionsRow
                polish={polish}
                presetName={props.presetName}
                basePrompt={props.basePrompt}
                persist={props.persistInstructions}
              />
            ) : null}
            {visible.customPrompt ? (
              <CustomPromptRow
                polish={polish}
                defaultPrompt={props.promptInfo?.defaultPrompt ?? ""}
                modelName={props.modelName}
              />
            ) : null}
          </AdvancedGroup>
        ) : null}

        <PresetsSection
          {...props.presets}
          promptInfo={props.promptInfo}
          autoApplyEnabled={polish.values.autoApplyTransform}
        />
      </AdvancedDisclosure>

      <HiddenSettingsLine scope="polish" active={props.active} onReset={polish.reload} />
    </div>
  );
}
