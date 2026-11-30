// claim: ui-behavior
/**
 * The Polish change ceiling (spec row 37, "How much Polish may change"). It
 * lives in Polish > Advanced since P2-6 and nowhere else (spec F6: one home).
 * Ported from the Settings screen version of this test.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import TransformsScreen from "../screens/TransformsScreen";
import SettingsScreen from "../screens/SettingsScreen";
import { openAdvanced } from "./settingsTabsHarness";
import { invokeCalls, mockInvokeResponses, mockListenCapture, resetTauriMocks } from "./tauriMock";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(), emit: vi.fn(() => Promise.resolve()) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ confirm: vi.fn(), open: vi.fn(), save: vi.fn(), message: vi.fn() }));
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({
    onFocusChanged: () => Promise.resolve(() => {}),
    onDragDropEvent: () => Promise.resolve(() => {}),
  }),
}));

const SETTINGS = {
  hotkey: "Cmd+Shift+Space",
  autoApplyTransform: true,
  polishMaxChangePercent: 40,
  polishRules: {},
  listStyle: "bullets",
  polishCustomInstructions: [],
  fillerWords: [],
  removeFillerWords: true,
  fillerStrength: "standard",
  learnFromEdits: true,
};

function seed() {
  mockListenCapture();
  mockInvokeResponses({
    get_settings: SETTINGS,
    update_settings_patch: null,
    list_transforms: [],
    get_hidden_settings_diff: [],
    get_polish_prompt_info: { modelId: "lfm", editable: true, defaultPrompt: "p", note: "" },
    get_runtime_status: {
      speech: { state: "ready", label: "Speech", modelId: "s", detail: "", blocking: false },
      llm: { state: "loaded", label: "LFM3 Omni", modelId: "lfm3-omni", detail: "", blocking: false },
    },
    list_input_devices: [],
    list_style_profiles: [],
    get_app_language_overrides: {},
    get_app_style_overrides: {},
    get_transcripts_dir: "",
    get_profile: { learnFromEdits: true },
  });
}

async function renderAdvanced() {
  seed();
  render(<TransformsScreen defaultTab="advanced" />);
  await act(async () => {
    for (let i = 0; i < 5; i++) await Promise.resolve();
  });
  fireEvent.click(screen.getByRole("button", { name: "Advanced settings" }));
  await waitFor(() => expect(invokeCalls().some((c) => c.cmd === "get_settings")).toBe(true));
}

const row = () => screen.getByLabelText("Polish change limit").closest("[data-setting]");

afterEach(() => {
  cleanup();
  resetTauriMocks();
});

describe("Polish change ceiling", () => {
  it("defaults to 40% and names the setting in plain language", async () => {
    await renderAdvanced();
    const slider = screen.getByLabelText("Polish change limit") as HTMLInputElement;
    expect(slider.value).toBe("40");
    expect(row()?.getAttribute("data-setting")).toBe("polishMaxChangePercent");
    expect(row()?.textContent).toContain("How much Polish may change");
    expect(row()?.textContent).toContain("Up to 40% of your words");
  });

  it("saves a raised ceiling through the patch, with only that key", async () => {
    await renderAdvanced();
    fireEvent.change(screen.getByLabelText("Polish change limit"), { target: { value: "70" } });
    await waitFor(() => {
      const saved = invokeCalls().find((c) => c.cmd === "update_settings_patch");
      expect(saved?.args).toEqual({ patch: { polishMaxChangePercent: 70 } });
    });
    expect((screen.getByLabelText("Polish change limit") as HTMLInputElement).value).toBe("70");
    expect(row()?.textContent).toContain("Up to 70% of your words");
    expect(invokeCalls().some((c) => c.cmd === "save_settings")).toBe(false);
  });

  it("turns the ceiling off at 100%", async () => {
    await renderAdvanced();
    fireEvent.change(screen.getByLabelText("Polish change limit"), { target: { value: "100" } });
    expect(row()?.textContent).toContain("No limit");
    await waitFor(() => {
      const saved = invokeCalls().find((c) => c.cmd === "update_settings_patch");
      expect(saved?.args).toEqual({ patch: { polishMaxChangePercent: 100 } });
    });
  });

  it("is no longer a second control in Settings (spec F6)", async () => {
    seed();
    render(<SettingsScreen active={false} />);
    await waitFor(() => expect(screen.queryByText("Loading…")).toBeNull());
    openAdvanced();
    expect(screen.queryByLabelText("Polish change limit")).toBeNull();
    expect(screen.queryByRole("switch", { name: "Polish every dictation automatically" })).toBeNull();
  });
});
