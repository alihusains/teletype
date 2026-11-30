import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { displayHotkey } from "../components/HotkeyRecorder";
import { confirmDialog, messageDialog } from "../lib/dialogs";
import { errorMessage } from "../lib/errors";
import { modelCapabilityFor, polishCustomizationFor } from "../lib/profileLabels";
import { useRuntimeStatus } from "../lib/runtimeStatus";
import { navigateTo, useTauriEvent } from "../lib/useTauriEvent";

import { AdvancedTab } from "./polish/AdvancedTab";
import { INSTRUCTIONS_WRITE } from "./polish/advanced/InstructionRows";
import { usePolishSettings } from "./polish/advanced/usePolishSettings";
import { usePromptInfo } from "./polish/advanced/usePromptInfo";
import { RULES_WRITE } from "./polish/advanced/RulesRows";
import { CleanupTab } from "./polish/CleanupTab";
import { CreatePresetModal } from "./polish/CreatePresetModal";
import { LearningTab } from "./polish/LearningTab";
import { PolishShell } from "./polish/PolishShell";
import type { PolishStatus } from "./polish/PolishShell";
import { DEFAULT_POLISH_TAB } from "./polish/polishRoutes";
import type { PolishTab } from "./polish/polishRoutes";
import { StyleTab } from "./polish/StyleTab";
import { TryTab } from "./polish/TryTab";
import {
  BUILTIN_POLISH_ID,
  basePromptFor,
  composeInstruction,
  polishInstructionAfterRuleChange,
} from "./polish/promptCompose";
import { BUILTIN_PROMPT_ENGINEER_INSTRUCTION, SAMPLE_TEXT } from "./polish/types";
import type { PolishInstruction, Transform } from "./polish/types";

export type { PolishInstruction } from "./polish/types";

export interface TransformsScreenProps {
  onNavigate?: (screen: string) => void;
  active?: boolean;
  /** The shown tab, when the app shell owns it (so `transforms:tab` links work). */
  tab?: PolishTab;
  onTabChange?: (tab: PolishTab) => void;
  /** The first tab when nothing controls `tab` (tests, previews). */
  defaultTab?: PolishTab;
}

export default function TransformsScreen({
  onNavigate,
  active = true,
  tab: controlledTab,
  onTabChange,
  defaultTab = DEFAULT_POLISH_TAB,
}: TransformsScreenProps) {
  const runtime = useRuntimeStatus(active).status;
  const [ownTab, setOwnTab] = useState<PolishTab>(defaultTab);
  const tab = controlledTab ?? ownTab;
  const changeTab = (next: PolishTab) => {
    setOwnTab(next);
    onTabChange?.(next);
  };
  const [transforms, setTransforms] = useState<Transform[]>([]);
  const [selected, setSelected] = useState<Transform | null>(null);
  // Every Settings field this screen owns, read under the active gate and
  // written through update_settings_patch with rollback (spec F7, P2-6).
  const polish = usePolishSettings(active);
  const autoApplyEnabled = polish.values.autoApplyTransform;
  const customInstructions = polish.values.polishCustomInstructions;
  const polishRules = polish.values.polishRules;
  // The Cleanup level, for the header: at Off nothing is polished, whatever
  // the auto-apply flag says. Unknown (not read yet, or the read failed) is
  // treated as "not off" so the header falls back to the transform state.
  const [cleanupLevel, setCleanupLevel] = useState<string | null>(null);
  const [cleanupNonce, setCleanupNonce] = useState(0);
  // "Customize prompt" for the Prompt Engineer preset: a direct editor on the
  // stored instruction, with a Reset back to the shipped built-in text.
  const [peDraft, setPeDraft] = useState("");
  const [peDirty, setPeDirty] = useState(false);
  const [peSaving, setPeSaving] = useState(false);
  const [previewInput, setPreviewInput] = useState(SAMPLE_TEXT);
  const [previewOutput, setPreviewOutput] = useState("");
  const [previewNotice, setPreviewNotice] = useState<string | null>(null);
  // Set whenever a run produced no real polished text (the model fell back
  // to returning the input, or the run errored). Rendered as an empty-state
  // block in the Polished pane so the input is never echoed as output.
  const [previewFailure, setPreviewFailure] = useState<string | null>(null);
  const [previewing, setPreviewing] = useState(false);
  // "Create your own" modal (item 4): a proper dialog with a name field, a
  // keyboard-shortcut recorder, and a custom prompt, plus Create/Cancel.
  const [modalOpen, setModalOpen] = useState(false);
  const [modalName, setModalName] = useState("");
  const [modalShortcut, setModalShortcut] = useState("");
  const [modalPrompt, setModalPrompt] = useState("");
  // The shortcut currently shown in the "Choose a keyboard shortcut" field.
  // Kept in state (not read live from `selected`) so the recorder's value
  // prop is stable while a capture is in flight.
  const [shortcutDraft, setShortcutDraft] = useState<string>("");
  // True while the "Which polish runs" picker is writing per-transform
  // autoApply flags. Blocks a second click from racing the first into a state
  // where two transforms are flagged.
  const [autoApplySaving, setAutoApplySaving] = useState(false);
  // Cleanup-only models (small transcript cleaners) can run the Polish preset
  // and nothing else; every other preset would just return the input. Surface
  // that before the user presses Show me instead of faking a polish.
  const cleanupOnlyModelId = runtime?.llm.modelId ?? "";
  const cleanupOnly = cleanupOnlyModelId === "s1-mini" || cleanupOnlyModelId === "speakoflow-mini";
  // Which polish controls this model honours (none / override / full). Drives
  // the scoping of the rules, prompt, and custom-instruction controls below.
  const polishCustomization = polishCustomizationFor(cleanupOnlyModelId);
  const capability = modelCapabilityFor(cleanupOnlyModelId);
  // Read once the runtime has said which model is in use, so the first answer
  // is for the right model rather than a placeholder.
  const promptInfo = usePromptInfo(active && tab === "advanced" && runtime !== null, cleanupOnlyModelId).info;
  const selectedIsPolish = !!selected && selected.id === "builtin-polish";
  const selectedBlocked = cleanupOnly && !!selected && !selectedIsPolish;

  const refresh = () => {
    invoke<Transform[]>("list_transforms").then(setTransforms).catch(console.error);
  };

  // Store the composed instruction on the preset being edited, so the next
  // run of that preset sends the base prompt plus the enabled instructions.
  // Called only after the user edited the extra instructions: a preview or a
  // selection never writes a stored instruction (review finding F2).
  const syncSelectedInstruction = async (instructions: PolishInstruction[]) => {
    if (!selected) return;
    try {
      await invoke("update_transform", {
        transform: {
          ...selected,
          instruction: composeInstruction(selected, instructions, polishRules),
          updatedAt: Date.now(),
        },
      });
    } catch (e) {
      await messageDialog(`Your instructions were saved, but ${selected.name} could not be updated: ${errorMessage(e)}`, {
        title: "Preset not updated",
        kind: "error",
      });
    }
  };

  // "Extra instructions": patch the list (rollback on failure), then refresh
  // the preset's stored instruction only once the list really saved.
  const persistInstructions = async (next: PolishInstruction[]) => {
    const result = await polish.write(INSTRUCTIONS_WRITE, { polishCustomInstructions: next });
    if (result.ok) await syncSelectedInstruction(next);
  };

  // "What Polish fixes": save the rule selection (rollback on failure), then
  // store the instruction built from it on the Polish preset. Nothing in the
  // engine reads Settings.polishRules, so this user-edited instruction is how
  // a toggle reaches every later dictation. Extra instructions already saved
  // on the preset are kept.
  const persistRules = async (next: Record<string, boolean>) => {
    const result = await polish.write(RULES_WRITE, { polishRules: next });
    if (!result.ok) return;
    const latest = await invoke<Transform[]>("list_transforms").catch(() => transforms);
    const target = latest.find((t) => t.id === BUILTIN_POLISH_ID);
    if (!target) return;
    try {
      await invoke("update_transform", {
        transform: { ...target, instruction: polishInstructionAfterRuleChange(target, next), updatedAt: Date.now() },
      });
    } catch (e) {
      await messageDialog(`Your rules were saved, but ${target.name} could not be updated: ${errorMessage(e)}`, {
        title: "Preset not updated",
        kind: "error",
      });
    }
    refresh();
  };

  useEffect(() => {
    if (!active) return;
    let alive = true;
    invoke<string>("get_cleanup_level").then(
      (level) => {
        if (alive) setCleanupLevel(typeof level === "string" ? level : null);
      },
      () => {
        if (alive) setCleanupLevel(null);
      },
    );
    return () => {
      alive = false;
    };
    // The tab is a dependency so a level changed on the Cleanup tab is re-read
    // when the user moves on.
  }, [active, cleanupNonce, tab]);
  useTauriEvent("settings-changed", () => setCleanupNonce((n) => n + 1), active);

  useEffect(() => {
    refresh();
    // Select the auto-apply preset (Polish) by default.
    invoke<Transform[]>("list_transforms").then((ts) => {
      const def = ts.find((t) => t.autoApply) ?? ts[0];
      if (def) {
        setSelected(def);
        setShortcutDraft(def.shortcut || "");
      }
    }).catch(() => {});
  }, []);

  // Which transform runs after dictation is NOT a Settings value: the backend
  // picks it from the per-transform `auto_apply` flag
  // (crates/teletype-core/src/transforms/mod.rs TransformStore::auto_apply()
  // filters `enabled && auto_apply`, and dictation.rs uses exactly that).
  // Settings.autoApplyTransform is only the on/off switch, so this control must
  // write the flag on the chosen transform and clear it on every other one.
  // It deliberately does NOT call selectPreset: `selected` means "what I am
  // editing", `autoApply` means "what runs after dictation".
  const setAutoApplyTo = async (id: string) => {
    const chosen = transforms.find((t) => t.id === id);
    if (!chosen || autoApplySaving) return;
    setAutoApplySaving(true);
    const failures: string[] = [];
    try {
      // Written one at a time, clear-first: update_transform rewrites the whole
      // stored transform, so firing both at once could lose a write and leave
      // two transforms flagged.
      for (const other of transforms.filter((t) => t.autoApply && t.id !== id)) {
        await invoke("update_transform", {
          transform: { ...other, autoApply: false, updatedAt: Date.now() },
        }).catch((e) => {
          failures.push(errorMessage(e));
        });
      }
      await invoke("update_transform", {
        transform: { ...chosen, autoApply: true, updatedAt: Date.now() },
      }).catch((e) => {
        failures.push(errorMessage(e));
      });
      // Re-read the store instead of trusting the click, so the UI can never
      // show a selection the backend does not have. Exactly one flagged, and it
      // has to be enabled or the engine will silently skip it.
      const latest = await invoke<Transform[]>("list_transforms").catch(() => null);
      const flagged = (latest ?? []).filter((t) => t.autoApply);
      const settled = flagged.length === 1 && flagged[0].enabled;
      if (failures.length > 0) {
        await messageDialog(`Could not save which polish runs: ${failures[0]}`, {
          title: "Auto-apply not set",
          kind: "error",
        });
      } else if (!latest) {
        await messageDialog("Could not confirm which polish will run automatically. Check it again.", {
          title: "Auto-apply not confirmed",
          kind: "error",
        });
      } else if (!settled) {
        await messageDialog(
          flagged.length === 0
            ? `"${chosen.name}" could not be set to run automatically: no polish is flagged to run. Pick it again.`
            : flagged.length > 1
              ? `"${chosen.name}" could not be set to run automatically: more than one polish is still flagged. Pick it again.`
              : `"${flagged[0].name}" is turned off, so it cannot run automatically. Pick another polish.`,
          { title: "Auto-apply not set", kind: "error" },
        );
      }
    } finally {
      setAutoApplySaving(false);
      refresh();
    }
  };

  // Cleanup-only models can only run the Polish preset. If a non-Polish
  // preset is flagged as the auto-apply (e.g. the user set Professional
  // before switching to a cleanup model), correct it back to Polish so
  // dictation actually polishes instead of returning the input unchanged.
  useEffect(() => {
    if (!cleanupOnly) return;
    const autoApplyId = transforms.find((t) => t.autoApply)?.id;
    if (autoApplyId && autoApplyId !== "builtin-polish") {
      void setAutoApplyTo("builtin-polish");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cleanupOnly, transforms]);

  const deleteTransform = async (id: string) => {
    if (!(await confirmDialog("Delete this transform?", { title: "Delete transform" }))) return;
    try {
      await invoke("delete_transform", { id });
    } catch (e) {
      await messageDialog(`Could not delete this transform: ${errorMessage(e)}`, {
        title: "Delete failed",
        kind: "error",
      });
      return;
    }
    if (selected?.id === id) setSelected(null);
    refresh();
  };

  const resetDefaults = async () => {
    try {
      await invoke("reset_transforms");
    } catch (e) {
      await messageDialog(`Could not reset the presets: ${errorMessage(e)}`, {
        title: "Reset failed",
        kind: "error",
      });
      return;
    }
    setShortcutDraft("");
    // The presets are back to their shipped prompts, so the extra
    // instructions composed into them go too.
    await polish.write(INSTRUCTIONS_WRITE, { polishCustomInstructions: [] });
    refresh();
  };

  // "Show me": run the selected preset on the sample text via the existing
  // test_transform IPC. It runs the preset's STORED instruction, the same one
  // dictation runs, and never writes it (review finding F2): a rule toggle or
  // an extra instruction already stored the user's edit when it was made.
  const runPreview = async () => {
    if (!selected || !previewInput.trim()) return;
    setPreviewing(true);
    setPreviewOutput("");
    setPreviewNotice(null);
    setPreviewFailure(null);
    try {
      const result = await invoke<{ text: string; transformed: boolean; skipMessage: string | null }>(
        "test_transform",
        { transformId: selected.id, input: previewInput },
      );
      if (result.transformed) {
        // A returned untransformed text is never presented as polished
        // output; an echoed input is shown with an honest notice instead.
        setPreviewOutput(result.text);
        if (result.text.trim() === previewInput.trim()) {
          setPreviewNotice("No changes - the model returned your text unchanged.");
        }
      } else {
        setPreviewFailure(result.skipMessage ?? "The model returned your words unchanged.");
      }
    } catch (e) {
      setPreviewFailure(`Could not run this polish: ${errorMessage(e)}`);
    }
    setPreviewing(false);
  };

  const selectPreset = (t: Transform) => {
    setSelected(t);
    setPreviewOutput("");
    setPreviewFailure(null);
    setPreviewNotice(null);
    // Load the preset's actual stored instruction so the user sees and can
    // edit THAT preset's prompt (e.g. Prompt Engineer), not a reassembly of
    // the Polish rule toggles. The rule toggles below only apply to the
    // auto-apply Polish preset; for other presets the stored instruction is
    // the source of truth.
    setShortcutDraft(t.shortcut || "");
    if (t.id === "builtin-prompt-engineer") {
      setPeDraft(t.instruction);
      setPeDirty(false);
    }
  };

  // The Prompt Engineer card's "Customize prompt" editor writes the stored
  // instruction directly. The built-in text is what the backend ships, so
  // Reset restores it exactly.
  const savePeInstruction = async () => {
    if (!selected || !peDirty || peSaving) return;
    setPeSaving(true);
    try {
      await invoke("update_transform", {
        transform: { ...selected, instruction: peDraft, updatedAt: Date.now() },
      });
      setPeDirty(false);
      refresh();
    } catch (e) {
      await messageDialog(`Could not save the prompt: ${errorMessage(e)}`, {
        title: "Prompt not saved",
        kind: "error",
      });
    } finally {
      setPeSaving(false);
    }
  };

  const resetPeInstruction = async () => {
    if (!selected || peSaving) return;
    setPeSaving(true);
    try {
      await invoke("update_transform", {
        transform: { ...selected, instruction: BUILTIN_PROMPT_ENGINEER_INSTRUCTION, updatedAt: Date.now() },
      });
      setPeDraft(BUILTIN_PROMPT_ENGINEER_INSTRUCTION);
      setPeDirty(false);
      refresh();
    } catch (e) {
      await messageDialog(`Could not reset the prompt: ${errorMessage(e)}`, {
        title: "Reset failed",
        kind: "error",
      });
    } finally {
      setPeSaving(false);
    }
  };

  // Create a preset from the "Create your own" modal (item 4). The shortcut
  // is registered as a global transform shortcut by the backend at save time,
  // so the user can press it anywhere to polish the current selection.
  const createFromModal = async () => {
    if (!modalName.trim()) return;
    const t: Transform = {
      id: crypto.randomUUID(),
      name: modalName.trim(),
      description: "Custom polish preset",
      instruction: modalPrompt.trim() || "Polish the text: fix grammar, spelling and punctuation.",
      shortcut: modalShortcut,
      enabled: true,
      builtIn: false,
      autoApply: false,
    };
    try {
      await invoke("create_transform", { transform: t });
    } catch (e) {
      // A rejected create must not close the modal: the user would lose the
      // name and prompt they just wrote and assume the preset exists.
      await messageDialog(`Could not create this preset: ${errorMessage(e)}`, {
        title: "Preset not created",
        kind: "error",
      });
      return;
    }
    setModalOpen(false);
    setModalName("");
    setModalShortcut("");
    setModalPrompt("");
    refresh();
  };

  // The full prompt shown in the "Show assembled prompt" preview: the base
  // prompt plus the user's enabled instructions, exactly what the engine
  // sends for the selected preset.
  const shownPrompt = selected ? composeInstruction(selected, customInstructions, polishRules) : "";

  // The at-a-glance truth for the header. The backend only auto-applies a
  // transform that is BOTH flagged and enabled, so a flagged-but-disabled
  // polish must not be announced as running.
  const autoApplyTransformId = transforms.find((t) => t.autoApply)?.id;
  const effectiveAutoTransform = autoApplyEnabled
    ? transforms.find((t) => t.autoApply && t.enabled)
    : undefined;
  const enabledTransforms = transforms.filter((t) => t.enabled);
  // Cleanup-only models can only run the Polish preset, so the auto-apply
  // picker offers just that one option (every other preset would return the
  // input unchanged on those models).
  const autoApplyOptions = cleanupOnly
    ? enabledTransforms.filter((t) => t.id === "builtin-polish")
    : enabledTransforms;
  const llm = runtime?.llm;
  const cleanupOff = cleanupLevel === "off";
  const status: PolishStatus = cleanupOff
    ? { state: "off", sentence: "Cleanup is off. Teletype types what you say.", modelLabel: null, showModel: false }
    : {
        state: effectiveAutoTransform ? "on" : selected?.shortcut ? "shortcut" : "off",
        sentence: effectiveAutoTransform
          ? "Polish is on."
          : selected?.shortcut
            ? `Polish runs when you press ${displayHotkey(selected.shortcut)}.`
            : "Polish is off.",
        modelLabel: !llm ? "Checking…" : llm.state === "none" || llm.state === "missing" ? null : llm.label,
      };
  const openModels = () => (onNavigate ? onNavigate("models") : navigateTo("models"));

  return (
    <div>
      <PolishShell
        active={active}
        tab={tab}
        onTabChange={changeTab}
        status={status}
        onOpenModels={openModels}
        panels={{
          style: (tabActive) => <StyleTab active={tabActive} />,
          cleanup: (tabActive) => <CleanupTab active={tabActive} onOpenModels={openModels} />,
          try: () => (
            <TryTab
              selected={selected}
              selectedBlocked={selectedBlocked}
              runtime={runtime}
              onNavigate={onNavigate}
              previewInput={previewInput}
              setPreviewInput={setPreviewInput}
              runPreview={runPreview}
              previewing={previewing}
              previewOutput={previewOutput}
              previewFailure={previewFailure}
              previewNotice={previewNotice}
            />
          ),
          learning: (tabActive) => <LearningTab active={tabActive} />,
          advanced: (tabActive) => (
            <AdvancedTab
              active={tabActive}
              polish={polish}
              customization={polishCustomization}
              capability={capability}
              modelName={runtime?.llm.label || "This model"}
              promptInfo={promptInfo}
              shortcut={selected?.shortcut ? shortcutDraft || selected.shortcut : ""}
              presetName={selected?.name ?? null}
              basePrompt={selected ? basePromptFor(selected, polishRules) : ""}
              persistInstructions={(next) => void persistInstructions(next)}
              persistRules={(next) => void persistRules(next)}
              presets={{
                choose: { transforms, selected, cleanupOnly, runtime, selectPreset, deleteTransform, setModalOpen },
                autoApplyOptions,
                autoApplyTransformId,
                autoApplySaving,
                setAutoApplyTo: (id) => void setAutoApplyTo(id),
                selected,
                peDraft,
                setPeDraft,
                peDirty,
                setPeDirty,
                peSaving,
                resetPeInstruction,
                savePeInstruction,
                shownPrompt,
                resetDefaults: () => void resetDefaults(),
              }}
            />
          ),
        }}
      />

      <CreatePresetModal
        modalOpen={modalOpen}
        setModalOpen={setModalOpen}
        modalName={modalName}
        setModalName={setModalName}
        modalPrompt={modalPrompt}
        setModalPrompt={setModalPrompt}
        createFromModal={createFromModal}
      />
    </div>
  );
}
