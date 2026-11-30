// claim: ui-behavior
/**
 * Review findings F2, F3 and F6 on the Polish screen:
 *  - F2: a preview ("Show me") or a preset selection never writes the stored
 *    builtin-polish instruction; the Rust-owned default is what runs.
 *  - F3: the "What Polish fixes" toggles are real: a toggle writes the rule
 *    setting and then the user-edited builtin-polish instruction built from
 *    the saved rules, and the displayed prompt follows the saved rules.
 *  - F6: at Cleanup Off the header says so and names no model.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import TransformsScreen from "../screens/TransformsScreen";
import { builtinPolishInstruction } from "../screens/polish/promptCompose";
import { DEFAULT_RULES, POLISH_NEVER_INVENT_LINE, POLISH_RULES, POLISH_VERB_TENSE_LINE } from "../screens/polish/types";
import { emitTauriEvent, invokeCalls, mockListenCapture, resetTauriMocks } from "./tauriMock";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(), emit: vi.fn(() => Promise.resolve()) }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ confirm: vi.fn(), open: vi.fn(), save: vi.fn(), message: vi.fn() }));
vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => ({
    onFocusChanged: () => Promise.resolve(() => {}),
    onDragDropEvent: () => Promise.resolve(() => {}),
  }),
}));

// A fresh install: the stored instruction is the Rust default.
const POLISH = {
  id: "builtin-polish",
  name: "Polish",
  description: "Clean up grammar",
  instruction: builtinPolishInstruction(DEFAULT_RULES),
  shortcut: "",
  enabled: true,
  builtIn: true,
  autoApply: true,
};

const SETTINGS = {
  autoApplyTransform: true,
  fillerWords: [],
  polishMaxChangePercent: 40,
  polishAppProfiles: {},
  polishRules: {},
  listStyle: "bullets",
  polishCustomInstructions: [],
  polishPromptOverride: null,
  polishProfile: "natural",
};

type Handler = (args: unknown) => unknown;

function backend(over: Record<string, Handler> = {}) {
  mockListenCapture();
  const table: Record<string, Handler> = {
    list_transforms: () => [POLISH],
    get_settings: () => SETTINGS,
    update_settings_patch: () => null,
    update_transform: () => null,
    get_hidden_settings_diff: () => [],
    get_cleanup_level: () => "standard",
    get_polish_prompt_info: () => ({ modelId: "lfm3-omni", editable: true, defaultPrompt: "", note: "" }),
    get_runtime_status: () => ({
      speech: { state: "ready", label: "Speech", modelId: "s", detail: "", blocking: false },
      llm: { state: "loaded", label: "LFM3 Omni", modelId: "lfm3-omni", detail: "", blocking: false },
    }),
    test_transform: () => ({ text: "Polished.", transformed: true, skipMessage: null }),
    ...over,
  };
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    const h = table[cmd];
    if (!h) throw new Error(`[test] unexpected invoke: ${cmd}`);
    return h(args);
  });
}

const flush = () =>
  act(async () => {
    for (let i = 0; i < 8; i++) await Promise.resolve();
  });
const calls = (cmd: string) => invokeCalls().filter((c) => c.cmd === cmd);
const sentInstruction = (i = 0) =>
  (calls("update_transform")[i].args as { transform: { id: string; instruction: string } }).transform;

afterEach(() => {
  cleanup();
  resetTauriMocks();
});

describe("F2: a preview never writes the built-in Polish prompt", () => {
  it("fresh state + Show me runs test_transform with no update_transform", async () => {
    backend();
    render(<TransformsScreen defaultTab="try" />);
    await flush();
    fireEvent.click(await screen.findByRole("button", { name: "Show me" }));
    await waitFor(() => expect(calls("test_transform")).toHaveLength(1));
    await flush();
    expect(calls("update_transform")).toHaveLength(0);
    expect((calls("test_transform")[0].args as { transformId: string }).transformId).toBe("builtin-polish");
  });

  it("opening the Advanced tab and its prompt writes nothing either", async () => {
    backend();
    render(<TransformsScreen defaultTab="advanced" />);
    await flush();
    fireEvent.click(screen.getByRole("button", { name: "Advanced settings" }));
    await flush();
    expect(calls("update_transform")).toHaveLength(0);
  });
});

describe("F3: What Polish fixes changes the prompt Polish runs", () => {
  async function openAdvanced(over: Record<string, Handler> = {}) {
    backend(over);
    render(<TransformsScreen defaultTab="advanced" />);
    await flush();
    fireEvent.click(screen.getByRole("button", { name: "Advanced settings" }));
    await flush();
  }

  it("a toggle saves the rule, then stores the instruction built from the saved rules", async () => {
    await openAdvanced();
    fireEvent.click(screen.getByRole("switch", { name: "Make more concise" }));
    await waitFor(() => expect(calls("update_transform")).toHaveLength(1));
    const cmds = invokeCalls().map((c) => c.cmd);
    expect(cmds.indexOf("update_settings_patch")).toBeLessThan(cmds.indexOf("update_transform"));
    const t = sentInstruction();
    expect(t.id).toBe("builtin-polish");
    expect(t.instruction).toBe(builtinPolishInstruction({ ...DEFAULT_RULES, concise: false }));
    expect(t.instruction).not.toContain(POLISH_RULES[0].fragment);
    expect(t.instruction).toContain(POLISH_VERB_TENSE_LINE);
    expect(t.instruction).toContain(POLISH_NEVER_INVENT_LINE);
  });

  it("does not touch the preset when the rule setting was refused", async () => {
    await openAdvanced({ update_settings_patch: () => { throw new Error("locked"); } });
    fireEvent.click(screen.getByRole("switch", { name: "Make more concise" }));
    expect(await screen.findByText(/What Polish fixes did not save: locked/)).toBeTruthy();
    expect(calls("update_transform")).toHaveLength(0);
  });

  it("the displayed Polish prompt follows the saved rules and carries both new lines", async () => {
    await openAdvanced({ get_settings: () => ({ ...SETTINGS, polishRules: { concise: false } }) });
    const shown = document.querySelector(".tt-adv-instruction-text")?.textContent ?? "";
    expect(shown).not.toContain(POLISH_RULES[0].fragment);
    expect(shown).toContain(POLISH_RULES[1].fragment);
    expect(shown).toContain(POLISH_VERB_TENSE_LINE);
    expect(shown).toContain(POLISH_NEVER_INVENT_LINE);
  });
});

describe("F6: the header follows the Cleanup level", () => {
  it("at Off says cleanup is off and names no model", async () => {
    backend({ get_cleanup_level: () => "off" });
    render(<TransformsScreen defaultTab="try" />);
    const status = await screen.findByTestId("polish-status");
    await waitFor(() => expect(status.textContent).toContain("Cleanup is off. Teletype types what you say."));
    expect(status.textContent).not.toContain("Polish is on.");
    expect(status.textContent).not.toContain("LFM3 Omni");
    expect(status.getAttribute("data-state")).toBe("off");
  });

  it("re-reads the level on settings-changed", async () => {
    let level = "off";
    backend({ get_cleanup_level: () => level });
    render(<TransformsScreen defaultTab="try" />);
    const status = await screen.findByTestId("polish-status");
    await waitFor(() => expect(status.textContent).toContain("Cleanup is off."));
    level = "standard";
    await act(async () => {
      await emitTauriEvent("settings-changed", undefined);
    });
    await waitFor(() => expect(status.textContent).toContain("Polish is on."));
    expect(status.textContent).toContain("LFM3 Omni");
  });
});
