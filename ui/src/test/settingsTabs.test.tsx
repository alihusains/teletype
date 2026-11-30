// claim: ui-behavior
/**
 * P2-5: the Settings screen as four tabs (spec B2). Proves the tab rail is a
 * real keyboard-operable tablist, each tab shows exactly its visible controls
 * with Advanced closed by default, INTERNAL settings have no control, search
 * reaches rows on other tabs and inside closed Advanced areas, and writes go
 * through the non-clobbering patch command.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import SettingsScreen from "../screens/SettingsScreen";
import { SETTINGS_INDEX, isPolishEntry } from "../settings/settingsIndex";
import { emitTauriEvent, invokeCalls, mockListenCapture, resetTauriMocks } from "./tauriMock";
import { openAdvanced, openTab, patches, waitForPatch } from "./settingsTabsHarness";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(), emit: vi.fn(() => Promise.resolve()) }));
vi.mock("../pill", async () => {
  const noop = () => null;
  return { default: noop, RainbowLips: noop, RainbowMeter: noop, rainbowColor: () => "#000" };
});
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({
    onFocusChanged: () => Promise.resolve(() => {}),
    onDragDropEvent: () => Promise.resolve(() => {}),
  }),
}));

const SETTINGS: Record<string, unknown> = {
  hotkey: "Cmd+Shift+Space",
  recordingMode: "hold",
  selectedSpeechModel: "test-model",
  language: "auto",
  inputDevice: "",
  restoreClipboard: true,
  keepTextOnClipboard: true,
  autoApplyTransform: true,
  showTrayIcon: true,
  hasCompletedOnboarding: true,
  selectedLlmModel: "other-model",
  typingAutotextEnabled: true,
  autotextTiming: "delimiter",
  removeFillerWords: true,
  fillerWords: [],
  fillerStrength: "standard",
  pillPosition: "bottomCenter",
  alwaysShowPill: false,
  livePreviewEnabled: true,
  cancelHotkey: "Escape",
  smartInsertion: true,
  playRecordingSounds: true,
  recordingSound: "Tink",
  warmEnginePolicy: "always",
  matchStrictness: "standard",
  dictionaryEnabled: true,
  pillStyle: "classic",
  appIcon: "white",
  transcriptsDir: "",
  saveRecordings: true,
  vadAutoStop: false,
  vadSilenceMs: 800,
  noiseReductionEnabled: true,
  enableDeveloperTab: false,
  sendCrashReports: true,
  polishGateEnabled: true,
  polishGateThresholdWords: 12,
  polishMaxChangePercent: 40,
  restoreEmoji: true,
  spokenEmoji: true,
  spokenPunctuation: true,
  activeStyleProfile: "style-concise",
  appLanguageOverrides: {},
  enabledPacks: [],
  selectedLlmProvider: "local-server",
  theme: "system",
  reduceMotion: false,
  polishRules: {},
  listStyle: "bullets",
  quickAddHotkey: "",
  commandHotkey: "Ctrl+Option+Space",
  pasteLastHotkey: "Cmd+Ctrl+V",
  commandWakePhrase: true,
  pendingNotice: null,
  polishWholeTextAtEnd: false,
  polishSkipWhenClean: false,
  instantStart: "off",
  preferBuiltinMicWithBt: true,
  audioConditioning: false,
  learnFromEdits: true,
  learnNamesFromScreen: true,
  keepAudioForSelfTests: false,
  duckOtherAudio: true,
  duckLevel: 0.2,
  pauseMediaWhileDictating: false,
  scratchpadEnabled: false,
  speechEngine: "whisper",
  openaiBaseUrl: "",
  openaiModel: "",
  commandModeEnabled: false,
  showLanguageCoach: true,
};

const RESPONSES: Record<string, unknown> = {
  get_settings: SETTINGS,
  update_settings_patch: SETTINGS,
  save_settings: SETTINGS,
  list_input_devices: [{ id: "mic-1", name: "Studio Mic", is_default: true }],
  list_speech_languages: [{ code: "en", name: "English" }],
  list_style_profiles: [],
  get_app_language_overrides: {},
  get_app_style_overrides: {},
  get_transcripts_dir: "/Users/me/Teletype",
  get_recordings_usage: { count: 2, bytes: 1024 },
  get_permissions: [],
  hotkey_status: { active: true, reason: null },
  list_transforms: [],
  get_profile: { learnFromEdits: true },
  get_polish_prompt_info: {},
  get_hidden_settings_diff: [],
  get_runtime_status: {
    speech: { state: "ready", label: "Speech", modelId: "m", detail: "", blocking: false },
    llm: { state: "none", label: "LLM", modelId: "m", detail: "", blocking: false },
  },
};

function mockBackend(overrides: Record<string, unknown> = {}) {
  const table = { ...RESPONSES, ...overrides };
  vi.mocked(invoke).mockImplementation(async (cmd: string) => {
    if (!(cmd in table)) throw new Error(`[test] unexpected invoke: ${cmd}`);
    const v = table[cmd];
    if (v instanceof Error) throw v;
    return v;
  });
}

async function renderSettings(props: { focusShortcuts?: boolean; active?: boolean } = {}) {
  mockListenCapture();
  render(<SettingsScreen active={props.active ?? false} focusShortcuts={props.focusShortcuts} />);
  await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
}

const panel = () => screen.getByRole("tabpanel");
const labelsIn = (root: HTMLElement) =>
  Array.from(root.querySelectorAll<HTMLElement>("[data-settings-label]")).map((n) => n.dataset.settingsLabel);

beforeEach(() => {
  resetTauriMocks();
  mockBackend();
});
afterEach(() => cleanup());

describe("Settings tab rail", () => {
  it("shows four tabs with General selected and only it in the Tab order", async () => {
    await renderSettings();
    const tabs = screen.getAllByRole("tab");
    expect(tabs.map((t) => t.textContent)).toEqual([
      expect.stringContaining("General"),
      expect.stringContaining("System"),
      expect.stringContaining("Privacy"),
      expect.stringContaining("Experimental"),
    ]);
    expect(tabs[0].getAttribute("aria-selected")).toBe("true");
    expect(tabs.map((t) => t.tabIndex)).toEqual([0, -1, -1, -1]);
    expect(panel().getAttribute("aria-labelledby")).toBe(tabs[0].id);
    expect(tabs[0].getAttribute("aria-controls")).toBe(panel().id);
  });

  it("moves selection and focus with the arrow keys, Home and End", async () => {
    await renderSettings();
    const tab = (name: string) => screen.getByRole("tab", { name: new RegExp(`^${name}`) });
    tab("General").focus();
    fireEvent.keyDown(tab("General"), { key: "ArrowRight" });
    expect(tab("System").getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(tab("System"));
    fireEvent.keyDown(tab("System"), { key: "End" });
    expect(tab("Experimental").getAttribute("aria-selected")).toBe("true");
    fireEvent.keyDown(tab("Experimental"), { key: "ArrowRight" });
    expect(tab("General").getAttribute("aria-selected")).toBe("true");
    fireEvent.keyDown(tab("General"), { key: "ArrowLeft" });
    expect(tab("Experimental").getAttribute("aria-selected")).toBe("true");
    fireEvent.keyDown(tab("Experimental"), { key: "Home" });
    expect(tab("General").getAttribute("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(tab("General"));
  });
});

describe("Visible controls per tab (spec B2)", () => {
  const visible: Record<string, string[]> = {
    General: ["Dictation shortcut", "Hold or tap to talk", "Language", "Microphone"],
    System: ["Pill style", "Pill position", "Keep the pill on screen", "Appearance", "Show in menu bar", "Start and stop sounds"],
    Privacy: ["Keep recordings of my dictations", "Transcripts folder", "Send crash reports"],
    Experimental: ["Command Mode", "Start recording early", "Developer tab"],
  };

  it("adds up to 16 visible controls across the four tabs", () => {
    expect(Object.values(visible).flat()).toHaveLength(16);
  });

  for (const [tab, labels] of Object.entries(visible)) {
    it(`${tab} shows its visible controls`, async () => {
      await renderSettings();
      openTab(tab);
      const shown = labelsIn(panel());
      for (const label of labels) expect(shown).toContain(label);
    });
  }

  it("Privacy and Experimental have no Advanced area", async () => {
    await renderSettings();
    for (const tab of ["Privacy", "Experimental"]) {
      openTab(tab);
      expect(within(panel()).queryByRole("button", { name: /^Advanced/ })).toBeNull();
    }
  });
});

describe("Advanced disclosure", () => {
  it("is closed by default and hides its controls until opened", async () => {
    await renderSettings();
    for (const tab of ["General", "System"]) {
      openTab(tab);
      const toggle = within(panel()).getByRole("button", { name: /^Advanced/ });
      expect(toggle.getAttribute("aria-expanded")).toBe("false");
      const advanced = SETTINGS_INDEX.filter((e) => e.tab === tab.toLowerCase() && e.area === "advanced");
      expect(advanced.length).toBeGreaterThan(0);
      for (const e of advanced) expect(labelsIn(panel())).not.toContain(e.label);
      fireEvent.click(toggle);
      expect(toggle.getAttribute("aria-expanded")).toBe("true");
      expect(within(panel()).getByRole("region", { name: "Advanced" })).toBeTruthy();
    }
  });

  it("stays open per tab when you switch away and back", async () => {
    await renderSettings();
    openTab("System");
    openAdvanced();
    openTab("General");
    expect(within(panel()).getByRole("button", { name: /^Advanced/ }).getAttribute("aria-expanded")).toBe("false");
    openTab("System");
    expect(within(panel()).getByRole("button", { name: /^Advanced/ }).getAttribute("aria-expanded")).toBe("true");
  });

  it("puts every indexed control on screen once its tab and area are open", async () => {
    await renderSettings();
    for (const tab of ["general", "system", "privacy", "experimental"] as const) {
      openTab(tab[0].toUpperCase() + tab.slice(1));
      if (tab === "general" || tab === "system") openAdvanced();
      const shown = labelsIn(panel());
      for (const e of SETTINGS_INDEX.filter((x) => !isPolishEntry(x) && x.tab === tab)) {
        expect(shown, `${e.label} on ${tab}`).toContain(e.anchor ?? e.label);
      }
    }
  });

  it("shows no control for an INTERNAL or AUTO setting anywhere", async () => {
    await renderSettings();
    const hidden = [
      "Smart insertion",
      "Pre-warm the engine",
      "Spoken emoji",
      "Restore emoji",
      "Spoken punctuation",
      "Skip polish for short takes",
      "Skip polish when text already looks clean",
      "Polish whole text at the end",
      "Undo window for learned words",
      "Speech model",
    ];
    for (const tab of ["General", "System", "Privacy", "Experimental"]) {
      openTab(tab);
      if (tab === "General" || tab === "System") openAdvanced();
      for (const label of hidden) expect(labelsIn(panel())).not.toContain(label);
      expect(within(panel()).queryByRole("switch", { name: /Reduce Motion/i })).toBeNull();
    }
  });
});

describe("Writes", () => {
  it("Command Mode writes the same commandModeEnabled field through a patch", async () => {
    await renderSettings();
    openTab("Experimental");
    fireEvent.click(screen.getByRole("switch", { name: "Command Mode" }));
    await waitForPatch({ commandModeEnabled: true });
    expect(patches()).toEqual([{ commandModeEnabled: true }]);
    expect(screen.getByRole("switch", { name: "Command Mode" }).getAttribute("aria-checked")).toBe("true");
  });

  it("a key the old patch could not carry now goes through the patch, never a whole-document save", async () => {
    await renderSettings();
    openTab("Experimental");
    fireEvent.change(screen.getByRole("combobox", { name: "Start recording early" }), { target: { value: "always" } });
    await waitForPatch({ instantStart: "always" });
    expect(patches()).toEqual([{ instantStart: "always" }]);
    expect(invokeCalls().some((c) => c.cmd === "save_settings")).toBe(false);
  });

  it("rolls a rejected patch back and shows the failure", async () => {
    await renderSettings();
    const base = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "update_settings_patch") throw new Error("E_REQUEST: unknown field");
      return base(cmd, args as never);
    });
    openTab("Experimental");
    const box = screen.getByRole("combobox", { name: "Start recording early" }) as HTMLSelectElement;
    const before = box.value;
    fireEvent.change(box, { target: { value: "always" } });
    expect(await screen.findByText(/E_REQUEST: unknown field/)).toBeTruthy();
    await waitFor(() => expect((screen.getByRole("combobox", { name: "Start recording early" }) as HTMLSelectElement).value).toBe(before));
    expect(invokeCalls().some((c) => c.cmd === "save_settings")).toBe(false);
  });

  it("a General tab toggle writes only its own key", async () => {
    await renderSettings();
    openAdvanced();
    fireEvent.click(screen.getByRole("switch", { name: "Stop when I pause" }));
    await waitForPatch({ vadAutoStop: true });
    expect(patches()).toEqual([{ vadAutoStop: true }]);
  });
});

describe("Search", () => {
  it("finds a row on another tab and switches to it", async () => {
    await renderSettings();
    const box = screen.getByRole("combobox", { name: "Search settings" });
    fireEvent.focus(box);
    fireEvent.change(box, { target: { value: "theme" } });
    const option = screen.getByRole("option", { name: /Appearance/ });
    expect(option.textContent).toContain("System");
    fireEvent.keyDown(box, { key: "Enter" });
    expect(screen.getByRole("tab", { name: /^System/ }).getAttribute("aria-selected")).toBe("true");
    expect(labelsIn(panel())).toContain("Appearance");
  });

  it("opens a closed Advanced area to reach the row, using an old label", async () => {
    await renderSettings();
    const box = screen.getByRole("combobox", { name: "Search settings" });
    fireEvent.focus(box);
    fireEvent.change(box, { target: { value: "noise reduction" } });
    fireEvent.mouseDown(screen.getByRole("option", { name: /Reduce background noise/ }));
    expect(within(panel()).getByRole("button", { name: /^Advanced/ }).getAttribute("aria-expanded")).toBe("true");
    await waitFor(() =>
      expect(panel().querySelector('[data-settings-label="Reduce background noise"]')?.classList.contains("tt-settings-hit")).toBe(true),
    );
  });

  it("finds a Polish control and opens Polish on its tab", async () => {
    await renderSettings();
    vi.mocked(emit).mockClear();
    const box = screen.getByRole("combobox", { name: "Search settings" });
    fireEvent.focus(box);
    fireEvent.change(box, { target: { value: "filler" } });
    const option = screen.getByRole("option", { name: /How much to tidy up/ });
    expect(option.textContent).toContain("Polish, Cleanup");
    fireEvent.mouseDown(option);
    expect(vi.mocked(emit)).toHaveBeenCalledWith("navigate", "transforms:cleanup");
    // The Settings tab did not change under the user.
    expect(screen.getByRole("tab", { name: /^General/ }).getAttribute("aria-selected")).toBe("true");
  });

  it("Escape clears the query and closes the list", async () => {
    await renderSettings();
    const box = screen.getByRole("combobox", { name: "Search settings" }) as HTMLInputElement;
    fireEvent.focus(box);
    fireEvent.change(box, { target: { value: "pill" } });
    expect(screen.getByRole("listbox")).toBeTruthy();
    fireEvent.keyDown(box, { key: "Escape" });
    expect(box.value).toBe("");
    expect(screen.queryByRole("listbox")).toBeNull();
  });
});

describe("Deep link", () => {
  it("settings:shortcuts opens General, Advanced and lands on the shortcut editor", async () => {
    await renderSettings({ focusShortcuts: true, active: true });
    await waitFor(() => expect(document.getElementById("shortcuts-section")).toBeTruthy());
    expect(screen.getByRole("tab", { name: /^General/ }).getAttribute("aria-selected")).toBe("true");
    expect(within(panel()).getByRole("button", { name: /^Advanced/ }).getAttribute("aria-expanded")).toBe("true");
  });
});

describe("Hidden settings line (scope settings)", () => {
  const ROW = { field: "smartInsertion", visibility: "internal", scope: "settings", current: false, default: true };
  const POLISH_ROW = { field: "polishGateEnabled", visibility: "internal", scope: "polish", current: false, default: true };

  it("shows nothing while every hidden setting is at its default", async () => {
    mockBackend({ get_hidden_settings_diff: [POLISH_ROW] });
    await renderSettings();
    openAdvanced();
    // Only polish-scope rows differ, and those belong to Polish > Advanced.
    await waitFor(() => expect(invokeCalls().some((c) => c.cmd === "get_hidden_settings_diff")).toBe(true));
    expect(within(panel()).queryByText(/hidden settings? differs? from the defaults/)).toBeNull();
    expect(within(panel()).queryByRole("button", { name: "Reset hidden settings" })).toBeNull();
  });

  it("is read only once the Advanced area is open", async () => {
    mockBackend({ get_hidden_settings_diff: [ROW] });
    await renderSettings();
    expect(invokeCalls().some((c) => c.cmd === "get_hidden_settings_diff")).toBe(false);
    openAdvanced();
    expect(await within(panel()).findByText("1 hidden setting differs from the defaults")).toBeTruthy();
  });

  it("resets scope settings on General after a confirm, and re-reads the settings", async () => {
    let rows: unknown[] = [ROW];
    const table = { ...RESPONSES };
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd === "get_hidden_settings_diff") return rows;
      if (cmd === "reset_hidden_settings") {
        expect(args).toEqual({ scope: "settings" });
        rows = [];
        return rows;
      }
      if (!(cmd in table)) throw new Error(`[test] unexpected invoke: ${cmd}`);
      return table[cmd];
    });
    const confirmSpy = vi.spyOn(window, "confirm").mockReturnValue(true);
    await renderSettings();
    openAdvanced();
    fireEvent.click(await within(panel()).findByRole("button", { name: "Reset hidden settings" }));
    await waitFor(() => expect(invokeCalls().some((c) => c.cmd === "reset_hidden_settings")).toBe(true));
    expect(confirmSpy).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(within(panel()).queryByText(/differs from the defaults/)).toBeNull());
    confirmSpy.mockRestore();
  });

  it("shows the line on System too, and keeps it with the failure when the reset is refused", async () => {
    mockBackend({ get_hidden_settings_diff: [ROW], reset_hidden_settings: new Error("settings file is locked") });
    const confirmSpy = vi.spyOn(window, "confirm").mockReturnValue(true);
    // System passes the screen's active flag on: a hidden Settings screen reads nothing there.
    await renderSettings({ active: true });
    openTab("System");
    openAdvanced();
    fireEvent.click(await within(panel()).findByRole("button", { name: "Reset hidden settings" }));
    expect(await within(panel()).findByText(/did not save: settings file is locked/)).toBeTruthy();
    // Rollback: the count is back on screen.
    expect(within(panel()).getByText("1 hidden setting differs from the defaults")).toBeTruthy();
    confirmSpy.mockRestore();
  });
});

describe("Settings follows settings-changed", () => {
  it("re-reads after a change saved elsewhere, such as a hidden-settings reset", async () => {
    await renderSettings();
    openTab("Experimental");
    expect((screen.getByRole("switch", { name: "Command Mode" })).getAttribute("aria-checked")).toBe("false");
    mockBackend({ get_settings: { ...SETTINGS, commandModeEnabled: true } });
    await act(async () => {
      await emitTauriEvent("settings-changed", undefined);
    });
    await waitFor(() =>
      expect(screen.getByRole("switch", { name: "Command Mode" }).getAttribute("aria-checked")).toBe("true"),
    );
  });
});
