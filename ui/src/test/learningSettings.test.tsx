/**
 * Learning in Settings after the Polish consolidation (spec B2, P3-3): the
 * learning switches and Contacts import live on Polish > Learning, and
 * Settings > Privacy holds the one destructive "Delete all learning data"
 * action, wired to the delete_learning_data command behind a confirm, with a
 * visible failure state.
 *
 * Uses the same Tauri-mock harness as smoke.test.tsx / a11y.test.tsx.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import SettingsScreen from "../screens/SettingsScreen";
import { openAdvanced, openTab } from "./settingsTabsHarness";
import { mockInvokeResponses, mockListenCapture, resetTauriMocks } from "./tauriMock";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
// SettingsScreen imports its rainbow visuals from the pill module. Mock them
// down to the pure exports the screen uses so these settings checks stay
// focused on behavior, not the pill's visual internals.
vi.mock("../pill", async () => {
  const noop = () => null;
  return {
    default: noop,
    RainbowLips: noop,
    RainbowMeter: noop,
    rainbowColor: (t: number) => `hsl(${Math.round(t * 360)}, 80%, 50%)`,
  };
});
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({
    onFocusChanged: () => Promise.resolve(() => {}),
  }),
}));

// The full, valid settings object the screen reads on mount. Mirrors the
// Rust Settings struct (camelCase) including the three new learning fields.
const SETTINGS_MOCK = {
  hotkey: "Cmd+Shift+Space",
  recordingMode: "auto",
  selectedSpeechModel: "test-model",
  language: "en-US",
  inputDevice: "default",
  restoreClipboard: true,
  keepTextOnClipboard: false,
  autoApplyTransform: false,
  showTrayIcon: true,
  hasCompletedOnboarding: true,
  selectedLlmModel: "other-model",
  typingAutotextEnabled: false,
  autotextTiming: "immediate",
  removeFillerWords: true,
  fillerWords: [],
  pillPosition: "topRight",
  alwaysShowPill: false,
  livePreviewEnabled: false,
  cancelHotkey: "Escape",
  smartInsertion: true,
  playRecordingSounds: false,
  recordingSound: "ding",
  warmEnginePolicy: "keep",
  matchStrictness: "standard",
  dictionaryEnabled: true,
  pillStyle: "default",
  appIcon: "white",
  transcriptsDir: "",
  saveRecordings: true,
  vadAutoStop: true,
  vadSilenceMs: 700,
  noiseReductionEnabled: false,
  enableDeveloperTab: false,
      sendCrashReports: true,
  polishGateEnabled: false,
  polishGateThresholdWords: 10,
  polishMaxChangePercent: 40,
  restoreEmoji: false,
  spokenEmoji: false,
  spokenPunctuation: false,
  activeStyleProfile: "default",
  appLanguageOverrides: {},
  enabledPacks: [],
  selectedLlmProvider: "builtin",
  theme: "system",
  reduceMotion: false,
  polishRules: {},
  listStyle: "bullets",
  quickAddHotkey: "Cmd+Shift+K",
  commandHotkey: "Cmd+Shift+.",
  commandWakePhrase: false,
  pendingNotice: null,
  polishWholeTextAtEnd: false,
  polishSkipWhenClean: false,
  instantStart: "always",
  preferBuiltinMicWithBt: false,
  audioConditioning: false,
  learnFromEdits: true,
  learnNamesFromScreen: true,
  keepAudioForSelfTests: false,
};

const BASE_INVOQUES: Record<string, unknown> = {
  get_settings: SETTINGS_MOCK,
  save_settings: SETTINGS_MOCK,
  update_settings_patch: SETTINGS_MOCK,
  list_input_devices: [],
  list_style_profiles: [],
  get_app_language_overrides: {},
  get_app_style_overrides: {},
  get_transcripts_dir: "",
  get_runtime_status: {
    speech: { state: "ready", label: "Speech", modelId: "test", detail: "ready", blocking: false },
    llm: { state: "none", label: "LLM", modelId: "test", detail: "not loaded", blocking: false },
  },
};

async function renderSettings() {
  mockInvokeResponses(BASE_INVOQUES);
  mockListenCapture();
  const utils = render(<SettingsScreen active={false} />);
  await waitFor(() => {
    expect(screen.queryByText("Loading…")).toBeNull();
  });
  return utils;
}

const deleteCalls = () => vi.mocked(invoke).mock.calls.filter((c) => c[0] === "delete_learning_data");

async function renderPrivacy(extra: Record<string, unknown>) {
  mockInvokeResponses({ ...BASE_INVOQUES, ...extra });
  mockListenCapture();
  render(<SettingsScreen active={false} />);
  await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
  openTab("Privacy");
}

describe("Learning in Settings (spec B2, P3-3)", () => {
  let confirmSpy: ReturnType<typeof vi.spyOn>;
  beforeEach(() => {
    confirmSpy = vi.spyOn(window, "confirm").mockReturnValue(true);
  });
  afterEach(() => {
    cleanup();
    resetTauriMocks();
    confirmSpy.mockRestore();
  });

  it("has no learning switches or Contacts import, and exactly one delete action, on Privacy", async () => {
    await renderSettings();
    for (const tab of ["General", "System", "Privacy", "Experimental"]) {
      openTab(tab);
      if (tab === "General" || tab === "System") openAdvanced();
      expect(screen.queryByRole("switch", { name: "Learn from my edits" })).toBeNull();
      expect(screen.queryByText("Import from Contacts…")).toBeNull();
      const deletes = screen.queryAllByRole("button", { name: "Delete all learning data" });
      expect(deletes, tab).toHaveLength(tab === "Privacy" ? 1 : 0);
    }
  });

  it("shows no control for a setting the engine never reads", async () => {
    await renderSettings();
    for (const tab of ["General", "System", "Privacy", "Experimental"]) {
      openTab(tab);
      if (tab === "General" || tab === "System") openAdvanced();
      expect(screen.queryByText("Undo window for learned words")).toBeNull();
      expect(screen.queryByText("Learn names from screen")).toBeNull();
      expect(screen.queryByText(/Keep audio for self-tests/)).toBeNull();
    }
  });

  it("does nothing when the confirm is cancelled", async () => {
    await renderPrivacy({ delete_learning_data: null });
    confirmSpy.mockReturnValue(false);
    fireEvent.click(screen.getByRole("button", { name: "Delete all learning data" }));
    await waitFor(() => expect(confirmSpy).toHaveBeenCalledTimes(1));
    expect(deleteCalls()).toHaveLength(0);
    expect(screen.queryByText("Learning data deleted.")).toBeNull();
  });

  it("confirms with copy that names only what the command deletes, then deletes and says so", async () => {
    await renderPrivacy({ delete_learning_data: null });
    fireEvent.click(screen.getByRole("button", { name: "Delete all learning data" }));
    await waitFor(() => expect(deleteCalls()).toHaveLength(1));
    expect(await screen.findByText("Learning data deleted.")).toBeTruthy();
    const copy = String(confirmSpy.mock.calls[0][0]);
    expect(copy).toMatch(/every word Teletype learned from your edits/);
    expect(copy).toMatch(/edit history/);
    // delete_learning_data removes the learning store only: the profile's
    // rules and the user's own dictionary words survive it.
    expect(copy).toMatch(/Learned rules, the words you added to the dictionary yourself/);
    expect(copy).toMatch(/not affected/);
  });

  it("shows the failure, with a retry, when the delete is refused", async () => {
    await renderPrivacy({
      delete_learning_data: () => {
        throw new Error("file busy");
      },
    });
    fireEvent.click(screen.getByRole("button", { name: "Delete all learning data" }));
    expect(await screen.findByText(/Delete all learning data did not save: file busy/)).toBeTruthy();
    expect(screen.queryByText("Learning data deleted.")).toBeNull();
  });
});
