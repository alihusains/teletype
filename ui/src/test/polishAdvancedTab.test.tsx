// claim: ui-behavior
/**
 * Polish > Advanced (spec B1, P2-6): collapsed by default, the eight rows each
 * writing only its own key through update_settings_patch with rollback, rows
 * the current model ignores hidden (not greyed), the hidden-settings line with
 * its confirmed reset, and the active gate.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { displayHotkey } from "../components/HotkeyRecorder";
import TransformsScreen from "../screens/TransformsScreen";
import { advancedRowVisibility, hiddenRowLabels } from "../screens/polish/advanced/modelVisibility";
import { hiddenCountLabel, humanizeField } from "../screens/polish/advanced/useHiddenSettings";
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

const POLISH = {
  id: "builtin-polish",
  name: "Polish",
  description: "Fixes grammar and tone",
  instruction: "Polish the text",
  shortcut: "Option+P",
  enabled: true,
  builtIn: true,
  autoApply: true,
};

const SETTINGS = {
  autoApplyTransform: true,
  fillerWords: ["basically"],
  polishMaxChangePercent: 40,
  polishAppProfiles: {},
  polishRules: { concise: true },
  listStyle: "bullets",
  polishCustomInstructions: [],
  polishPromptOverride: null,
  polishProfile: "natural",
};

const MODELS = {
  full: { label: "LFM3 Omni", modelId: "lfm3-omni" },
  override: { label: "Qwen3.5 2B", modelId: "qwen3.5-2b" },
  none: { label: "S1-mini", modelId: "s1-mini" },
} as const;

type Handler = (args: unknown) => unknown;

interface Backend {
  model?: keyof typeof MODELS;
  settings?: Record<string, unknown>;
  editable?: boolean;
  hidden?: unknown[];
  over?: Record<string, Handler>;
}

function backend({ model = "full", settings = {}, editable = true, hidden = [], over = {} }: Backend = {}) {
  mockListenCapture();
  const m = MODELS[model];
  const table: Record<string, Handler> = {
    list_transforms: () => [POLISH],
    get_settings: () => ({ ...SETTINGS, ...settings }),
    update_settings_patch: () => null,
    update_transform: () => null,
    get_hidden_settings_diff: () => hidden,
    get_polish_prompt_info: () => ({ modelId: m.modelId, editable, defaultPrompt: "The model's own prompt", note: "" }),
    get_runtime_status: () => ({
      speech: { state: "ready", label: "Speech", modelId: "s", detail: "", blocking: false },
      llm: { state: "loaded", label: m.label, modelId: m.modelId, detail: "", blocking: false },
    }),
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
    for (let i = 0; i < 6; i++) await Promise.resolve();
  });

async function openAdvanced(b: Backend = {}) {
  backend(b);
  render(<TransformsScreen defaultTab="advanced" />);
  await flush();
  fireEvent.click(screen.getByRole("button", { name: "Advanced settings" }));
  await flush();
}

const patches = () =>
  invokeCalls()
    .filter((c) => c.cmd === "update_settings_patch")
    .map((c) => (c.args as { patch: Record<string, unknown> }).patch);
const rowFor = (key: string) => document.querySelector<HTMLElement>(`[data-setting="${key}"]`);
const count = (cmd: string) => invokeCalls().filter((c) => c.cmd === cmd).length;

let confirmSpy: ReturnType<typeof vi.spyOn>;
beforeEach(() => {
  confirmSpy = vi.spyOn(window, "confirm").mockReturnValue(true);
});
afterEach(() => {
  cleanup();
  resetTauriMocks();
  confirmSpy.mockRestore();
});

const ALL_ROWS = [
  "autoApplyTransform",
  "fillerWords",
  "polishMaxChangePercent",
  "polishAppProfiles",
  "polishRules",
  "listStyle",
  "polishCustomInstructions",
  "polishPromptOverride",
];

describe("Advanced: collapsed area and rows", () => {
  it("is collapsed by default and shows no row until opened", async () => {
    backend();
    render(<TransformsScreen defaultTab="advanced" />);
    await flush();
    const toggle = screen.getByRole("button", { name: "Advanced settings" });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    for (const key of ALL_ROWS) expect(rowFor(key)).toBeNull();
    fireEvent.click(toggle);
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
  });

  it("shows all eight rows, labelled, on a model that reads them all", async () => {
    await openAdvanced();
    const titles: Record<string, string> = {
      autoApplyTransform: "Only polish when I press a shortcut",
      fillerWords: "Words to always remove",
      polishMaxChangePercent: "How much Polish may change",
      polishAppProfiles: "Cleanup per app",
      polishRules: "What Polish fixes",
      listStyle: "List format",
      polishCustomInstructions: "Extra instructions",
      polishPromptOverride: "Custom prompt",
    };
    for (const key of ALL_ROWS) {
      const row = rowFor(key);
      expect(row, key).not.toBeNull();
      expect(within(row!).getByRole("heading", { level: 4 }).textContent).toBe(titles[key]);
    }
    expect(screen.queryByTestId("advanced-hidden-note")).toBeNull();
    // Presets and shortcuts stay inside Advanced.
    expect(screen.getByRole("heading", { name: "Presets and shortcuts" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Reset presets to defaults" })).toBeTruthy();
  });

  it("hides the prompt rows on a fixed-prompt model and keeps only Custom prompt", async () => {
    await openAdvanced({ model: "override" });
    for (const key of ["polishRules", "listStyle", "polishCustomInstructions"]) expect(rowFor(key), key).toBeNull();
    expect(rowFor("polishPromptOverride")).not.toBeNull();
    // Hidden, not greyed: nothing in the tab is dimmed or disabled for this reason.
    const note = screen.getByTestId("advanced-hidden-note").textContent ?? "";
    expect(note).toContain("Qwen3.5 2B does not read What Polish fixes, List format and Extra instructions");
  });

  it("hides every prompt row on a cleanup-only model, and keeps the rows that act outside the prompt", async () => {
    await openAdvanced({ model: "none" });
    for (const key of ["polishRules", "listStyle", "polishCustomInstructions", "polishPromptOverride"]) {
      expect(rowFor(key), key).toBeNull();
    }
    for (const key of ["autoApplyTransform", "fillerWords", "polishMaxChangePercent", "polishAppProfiles"]) {
      expect(rowFor(key), key).not.toBeNull();
    }
    expect(screen.getByTestId("advanced-hidden-note").textContent).toContain("Custom prompt");
  });

  it("hides Custom prompt when the backend says this model takes no override", async () => {
    await openAdvanced({ editable: false });
    expect(rowFor("polishPromptOverride")).toBeNull();
    expect(rowFor("polishRules")).not.toBeNull();
  });
});

describe("Advanced: each row writes only its own key", () => {
  it("Only polish when I press a shortcut flips autoApplyTransform the other way round", async () => {
    await openAdvanced();
    const sw = screen.getByRole("switch", { name: "Only polish when I press a shortcut" });
    expect(sw.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(sw);
    await waitFor(() => expect(patches()).toEqual([{ autoApplyTransform: false }]));
    expect(sw.getAttribute("aria-checked")).toBe("true");
    expect(rowFor("autoApplyTransform")?.textContent).toContain(`Press ${displayHotkey("Option+P")}`);
  });

  it("Words to always remove adds lower-case, refuses a duplicate, and removes", async () => {
    await openAdvanced();
    const input = screen.getByRole("textbox", { name: "Add a word to always remove" });
    fireEvent.change(input, { target: { value: "Basically" } });
    expect(screen.getByText(/already on the list/)).toBeTruthy();
    expect((screen.getByRole("button", { name: "Add" }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(input, { target: { value: "  Literally " } });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    await waitFor(() => expect(patches()).toEqual([{ fillerWords: ["basically", "literally"] }]));
    fireEvent.click(screen.getByRole("button", { name: "Remove basically" }));
    await waitFor(() => expect(patches()[1]).toEqual({ fillerWords: ["literally"] }));
  });

  it("Cleanup per app shows what runs on this model and writes the table", async () => {
    await openAdvanced({ model: "none", settings: { polishAppProfiles: { chat: "clean" } } });
    const email = screen.getByRole("combobox", { name: "Cleanup for Email" }) as HTMLSelectElement;
    // Email defaults to Structured, which a cleanup-only model runs as Clean.
    expect(rowFor("polishAppProfiles")?.querySelector('[data-effective-profile="email"]')?.textContent).toBe(
      "Runs Clean (Structured is not available on this model)",
    );
    // The model cannot do Natural, Structured or Transform, so they are not offered.
    expect(Array.from(email.options).map((o) => o.value)).toEqual(["", "clean", "off"]);
    fireEvent.change(email, { target: { value: "off" } });
    await waitFor(() => expect(patches()).toEqual([{ polishAppProfiles: { chat: "clean", email: "off" } }]));
  });

  it("What Polish fixes toggles one rule and List format writes listStyle", async () => {
    await openAdvanced();
    const rule = screen.getByRole("switch", { name: "Make more concise" });
    fireEvent.click(rule);
    await waitFor(() => expect(patches()[0]).toMatchObject({ polishRules: { concise: false } }));
    expect(Object.keys(patches()[0])).toEqual(["polishRules"]);
    fireEvent.click(within(rowFor("listStyle")!).getByRole("radio", { name: /1\. 2\./ }));
    await waitFor(() => expect(patches()[1]).toEqual({ listStyle: "numbered" }));
  });

  it("Extra instructions saves the list, then stores the composed prompt on the preset", async () => {
    await openAdvanced();
    fireEvent.change(screen.getByRole("textbox", { name: "New instruction" }), { target: { value: "Keep British spelling" } });
    fireEvent.click(screen.getByRole("button", { name: "Add instruction" }));
    await waitFor(() => expect(count("update_transform")).toBe(1));
    const list = patches()[0].polishCustomInstructions as { text: string; enabled: boolean }[];
    expect(list).toHaveLength(1);
    expect(list[0]).toMatchObject({ text: "Keep British spelling", enabled: true });
    const cmds = invokeCalls().map((c) => c.cmd);
    expect(cmds.indexOf("update_settings_patch")).toBeLessThan(cmds.indexOf("update_transform"));
    const sent = (invokeCalls().find((c) => c.cmd === "update_transform")?.args as { transform: { instruction: string } })
      .transform.instruction;
    expect(sent).toContain("Keep British spelling");
  });

  it("Custom prompt saves the text and clears with an empty string (null means absent to the patch)", async () => {
    await openAdvanced();
    const box = screen.getByRole("textbox", { name: "Custom prompt" }) as HTMLTextAreaElement;
    expect(box.placeholder).toBe("The model's own prompt");
    fireEvent.change(box, { target: { value: "Be terse." } });
    fireEvent.click(screen.getByRole("button", { name: "Save prompt" }));
    await waitFor(() => expect(patches()).toEqual([{ polishPromptOverride: "Be terse." }]));
    fireEvent.click(screen.getByRole("button", { name: "Use the built-in prompt" }));
    await waitFor(() => expect(patches()[1]).toEqual({ polishPromptOverride: "" }));
    expect(box.value).toBe("");
  });

  it("never falls back to a whole-document save", async () => {
    await openAdvanced();
    fireEvent.click(screen.getByRole("switch", { name: "Only polish when I press a shortcut" }));
    fireEvent.change(screen.getByLabelText("Polish change limit"), { target: { value: "55" } });
    await waitFor(() => expect(patches()).toHaveLength(2));
    expect(count("save_settings")).toBe(0);
  });
});

describe("Advanced: rollback and visible failure", () => {
  it("puts a rejected rule back and names the failure on that row", async () => {
    await openAdvanced({ over: { update_settings_patch: () => { throw new Error("E_REQUEST: disk full"); } } });
    const rule = screen.getByRole("switch", { name: "Make more concise" });
    fireEvent.click(rule);
    const row = rowFor("polishRules")!;
    expect(await within(row).findByText(/What Polish fixes did not save: E_REQUEST: disk full/)).toBeTruthy();
    expect(rule.getAttribute("aria-checked")).toBe("true");
  });

  it("does not touch the preset when the instruction list was refused", async () => {
    await openAdvanced({ over: { update_settings_patch: () => { throw new Error("locked"); } } });
    fireEvent.change(screen.getByRole("textbox", { name: "New instruction" }), { target: { value: "Short lines" } });
    fireEvent.click(screen.getByRole("button", { name: "Add instruction" }));
    expect(await screen.findByText(/Extra instructions did not save: locked/)).toBeTruthy();
    expect(count("update_transform")).toBe(0);
    expect(screen.queryByText("Short lines")).toBeNull();
  });

  it("re-reads its fields on settings-changed", async () => {
    let percent = 40;
    await openAdvanced({ over: { get_settings: () => ({ ...SETTINGS, polishMaxChangePercent: percent }) } });
    percent = 65;
    await act(async () => {
      await emitTauriEvent("settings-changed", undefined);
    });
    await waitFor(() => expect((screen.getByLabelText("Polish change limit") as HTMLInputElement).value).toBe("65"));
  });
});

describe("Advanced: hidden-settings line", () => {
  const ROWS = [
    { field: "polishGateEnabled", visibility: "internal", scope: "polish", current: false, default: true },
    { field: "polishSkipWhenClean", visibility: "internal", scope: "polish", current: true, default: false },
    { field: "smartInsertion", visibility: "internal", scope: "settings", current: false, default: true },
  ];

  it("shows the polish count outside the collapsed area, and lists which", async () => {
    backend({ hidden: ROWS });
    render(<TransformsScreen defaultTab="advanced" />);
    await flush();
    // Still collapsed: the line is not hidden behind the disclosure.
    expect(screen.getByRole("button", { name: "Advanced settings" }).getAttribute("aria-expanded")).toBe("false");
    expect(await screen.findByText("2 hidden settings differ from the defaults")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Show which" }));
    const items = within(screen.getByTestId("hidden-settings-polish")).getAllByRole("listitem").map((li) => li.textContent);
    expect(items).toEqual(["Polish gate enabled", "Polish skip when clean"]);
  });

  it("shows nothing when no polish setting differs", async () => {
    backend({ hidden: [ROWS[2]] });
    render(<TransformsScreen defaultTab="advanced" />);
    await flush();
    expect(screen.queryByText(/differs? from the defaults/)).toBeNull();
    expect(screen.queryByRole("button", { name: "Reset hidden settings" })).toBeNull();
  });

  it("asks first, and does nothing when the confirm is cancelled", async () => {
    confirmSpy.mockReturnValue(false);
    backend({ hidden: ROWS, over: { reset_hidden_settings: () => [] } });
    render(<TransformsScreen defaultTab="advanced" />);
    fireEvent.click(await screen.findByRole("button", { name: "Reset hidden settings" }));
    await flush();
    expect(confirmSpy).toHaveBeenCalledTimes(1);
    expect(String(confirmSpy.mock.calls[0][0])).toContain("these 2 settings");
    // F4: the reset covers INTERNAL rows only, and the copy says so.
    const asked = String(confirmSpy.mock.calls[0][0]);
    expect(asked).toContain("It resets only advanced tuning values you cannot see anywhere in the app.");
    expect(asked).not.toContain("elsewhere");
    expect(screen.getByText("Advanced Polish tuning values that have no control anywhere in the app.")).toBeTruthy();
    expect(count("reset_hidden_settings")).toBe(0);
    expect(screen.getByText("2 hidden settings differ from the defaults")).toBeTruthy();
  });

  it("resets scope polish after a confirm, takes the new diff, and re-reads the rows", async () => {
    const reset = vi.fn(() => [ROWS[2]]);
    backend({ hidden: ROWS, over: { reset_hidden_settings: reset } });
    render(<TransformsScreen defaultTab="advanced" />);
    fireEvent.click(await screen.findByRole("button", { name: "Reset hidden settings" }));
    await waitFor(() => expect(reset).toHaveBeenCalledWith({ scope: "polish" }));
    await waitFor(() => expect(screen.queryByText(/differ from the defaults/)).toBeNull());
    const reads = invokeCalls().filter((c) => c.cmd === "get_settings").length;
    expect(reads).toBeGreaterThanOrEqual(2);
  });

  it("rolls back and says so when the reset is refused", async () => {
    backend({ hidden: ROWS, over: { reset_hidden_settings: () => { throw new Error("settings file is locked"); } } });
    render(<TransformsScreen defaultTab="advanced" />);
    fireEvent.click(await screen.findByRole("button", { name: "Reset hidden settings" }));
    expect(await screen.findByText(/Reset hidden settings did not save: settings file is locked/)).toBeTruthy();
    expect(screen.getByText("2 hidden settings differ from the defaults")).toBeTruthy();
  });

  it("follows settings-changed", async () => {
    let rows: unknown[] = [];
    backend({ over: { get_hidden_settings_diff: () => rows } });
    render(<TransformsScreen defaultTab="advanced" />);
    await flush();
    expect(screen.queryByText(/differs? from the defaults/)).toBeNull();
    rows = [ROWS[0]];
    await act(async () => {
      await emitTauriEvent("settings-changed", undefined);
    });
    expect(await screen.findByText("1 hidden setting differs from the defaults")).toBeTruthy();
  });

  it("says so, with a retry, when the list cannot be read", async () => {
    backend({ over: { get_hidden_settings_diff: () => { throw new Error("no registry"); } } });
    render(<TransformsScreen defaultTab="advanced" />);
    expect(await screen.findByText(/Could not check for hidden settings: no registry/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
  });
});

describe("Advanced: active gate", () => {
  it("reads nothing while the screen is hidden or another tab is shown", async () => {
    backend({ hidden: [] });
    const { rerender } = render(<TransformsScreen active={false} tab="advanced" />);
    await flush();
    expect(count("get_hidden_settings_diff")).toBe(0);
    expect(count("get_settings")).toBe(0);
    expect(count("get_polish_prompt_info")).toBe(0);

    rerender(<TransformsScreen active tab="advanced" />);
    await flush();
    expect(count("get_hidden_settings_diff")).toBe(1);
    expect(count("get_polish_prompt_info")).toBe(1);

    rerender(<TransformsScreen active tab="cleanup" />);
    await flush();
    const before = count("get_hidden_settings_diff");
    await act(async () => {
      await emitTauriEvent("settings-changed", undefined);
    });
    // The hidden Advanced tab does not re-read on the event.
    expect(count("get_hidden_settings_diff")).toBe(before);
  });
});

describe("Advanced helpers", () => {
  it("maps each customization class to the rows it reads", () => {
    expect(advancedRowVisibility("full", null)).toEqual({ rules: true, listFormat: true, extraInstructions: true, customPrompt: true });
    expect(advancedRowVisibility("full", false).customPrompt).toBe(false);
    expect(advancedRowVisibility("override", true)).toEqual({ rules: false, listFormat: false, extraInstructions: false, customPrompt: true });
    expect(advancedRowVisibility("none", true).customPrompt).toBe(false);
    expect(hiddenRowLabels(advancedRowVisibility("none", null))).toEqual([
      "What Polish fixes",
      "List format",
      "Extra instructions",
      "Custom prompt",
    ]);
  });

  it("words the count and the field names", () => {
    expect(hiddenCountLabel(1)).toBe("1 hidden setting differs from the defaults");
    expect(hiddenCountLabel(3)).toBe("3 hidden settings differ from the defaults");
    expect(humanizeField("polishMaxChangePercent")).toBe("Polish max change percent");
  });
});
