// claim: ui-behavior
/**
 * The Polish shell (spec P2-1): header status line, an accessible tab bar with
 * arrow-key navigation, tab bodies that keep their state, and the active gate
 * (a hidden Polish screen polls nothing and mounts no tab body).
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import TransformsScreen from "../screens/TransformsScreen";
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

const POLISH = {
  id: "builtin-polish",
  name: "Polish",
  description: "Fixes grammar and tone",
  instruction: "Polish the text",
  shortcut: "",
  enabled: true,
  builtIn: true,
  autoApply: true,
};

function backend(llm: { state: string; label: string; modelId: string } = { state: "loaded", label: "Qwen3.5 2B", modelId: "qwen3.5-2b" }) {
  mockListenCapture();
  mockInvokeResponses({
    list_transforms: [POLISH],
    get_settings: { autoApplyTransform: true, listStyle: "bullets", polishRules: {}, polishCustomInstructions: [], activeStyleProfile: "" },
    get_runtime_status: {
      speech: { state: "ready", label: "Speech", modelId: "p", detail: "ready", blocking: false },
      llm: { ...llm, detail: "", blocking: false },
    },
    list_style_profiles: [],
    get_profile: { s1Control: { styling: "casual", structure: "prose", context: "general" }, preferences: [] },
    get_app_style_overrides: {},
    style_resolution: { frontmostApp: "", layers: [], effectivePhrases: [], capability: null },
    list_learned_terms: [],
    get_speech_languages: [],
    list_speech_languages: [],
    get_hidden_settings_diff: [],
    get_polish_prompt_info: { modelId: "qwen3.5-2b", editable: true, defaultPrompt: "Default prompt", note: "" },
  });
}

const count = (cmd: string) => invokeCalls().filter((c) => c.cmd === cmd).length;
const flush = () => act(async () => {
  await Promise.resolve();
  await Promise.resolve();
});

afterEach(() => {
  cleanup();
  resetTauriMocks();
  vi.useRealTimers();
});

describe("Polish shell: header", () => {
  it("names the screen Polish and states the status and model, with a link to Models", async () => {
    backend();
    const onNavigate = vi.fn();
    render(<TransformsScreen onNavigate={onNavigate} defaultTab="cleanup" />);
    await flush();
    expect(screen.getByRole("heading", { level: 2, name: "Polish" })).toBeTruthy();
    const status = await screen.findByTestId("polish-status");
    await vi.waitFor(() => expect(status.textContent).toContain("Polish is on."));
    expect(status.textContent).toContain("Using: Qwen3.5 2B");
    fireEvent.click(within(status).getByRole("button", { name: /Open Models/ }));
    expect(onNavigate).toHaveBeenCalledWith("models");
    // No settings in the header: the only control there is the Models link.
    expect(within(status).getAllByRole("button")).toHaveLength(1);
    expect(within(status).queryByRole("switch")).toBeNull();
  });

  it("says so when there is no polish model yet", async () => {
    backend({ state: "none", label: "LLM", modelId: "" });
    render(<TransformsScreen defaultTab="cleanup" />);
    const status = await screen.findByTestId("polish-status");
    await vi.waitFor(() => expect(status.textContent).toContain("no polish model yet"));
  });
});

describe("Polish shell: tabs", () => {
  it("renders a tablist with five linked tabs and one tab stop", async () => {
    backend();
    render(<TransformsScreen defaultTab="cleanup" />);
    await flush();
    const list = screen.getByRole("tablist", { name: "Polish sections" });
    const tabs = within(list).getAllByRole("tab");
    expect(tabs.map((t) => t.textContent)).toEqual(["Style", "Cleanup", "Try it", "Learning", "Advanced"]);
    for (const t of tabs) {
      const panel = document.getElementById(t.getAttribute("aria-controls") ?? "");
      expect(panel?.getAttribute("role")).toBe("tabpanel");
      expect(panel?.getAttribute("aria-labelledby")).toBe(t.id);
    }
    expect(tabs.filter((t) => t.tabIndex === 0)).toHaveLength(1);
    expect(screen.getByRole("tab", { name: "Cleanup" }).getAttribute("aria-selected")).toBe("true");
    // Only the selected panel is visible.
    expect(screen.getAllByRole("tabpanel")).toHaveLength(1);
    expect(screen.getByRole("tabpanel").id).toBe("polish-panel-cleanup");
  });

  it("moves and selects with the arrow keys, wraps, and jumps with Home and End", async () => {
    backend();
    render(<TransformsScreen defaultTab="cleanup" />);
    await flush();
    const list = screen.getByRole("tablist");
    const selected = () => screen.getAllByRole("tab").find((t) => t.getAttribute("aria-selected") === "true");

    fireEvent.keyDown(list, { key: "ArrowRight" });
    expect(selected()?.textContent).toBe("Try it");
    expect(document.activeElement).toBe(selected());
    expect(selected()?.tabIndex).toBe(0);

    fireEvent.keyDown(list, { key: "End" });
    expect(selected()?.textContent).toBe("Advanced");
    fireEvent.keyDown(list, { key: "ArrowRight" });
    expect(selected()?.textContent).toBe("Style");
    fireEvent.keyDown(list, { key: "ArrowLeft" });
    expect(selected()?.textContent).toBe("Advanced");
    fireEvent.keyDown(list, { key: "Home" });
    expect(selected()?.textContent).toBe("Style");
    expect(document.activeElement).toBe(selected());
    await flush();
  });

  it("puts each existing band in its tab", async () => {
    backend();
    render(<TransformsScreen defaultTab="cleanup" />);
    await flush();
    // The rules moved from Cleanup to Advanced (spec B1, P2-6).
    expect(screen.queryByRole("heading", { name: "What Polish fixes" })).toBeNull();

    fireEvent.click(screen.getByRole("tab", { name: "Try it" }));
    expect(await screen.findByRole("heading", { name: /on your own words/ })).toBeTruthy();

    fireEvent.click(screen.getByRole("tab", { name: "Advanced" }));
    const disclosure = screen.getByRole("button", { name: "Advanced settings" });
    // Advanced is collapsed until asked for.
    expect(disclosure.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByRole("heading", { name: "Choose a polish" })).toBeNull();
    fireEvent.click(disclosure);
    expect(screen.getByRole("heading", { name: "Choose a polish" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Presets and shortcuts" })).toBeTruthy();
    // Qwen3.5 2B follows a fixed editor prompt: the rules row is hidden, not greyed.
    expect(screen.queryByRole("heading", { name: "What Polish fixes" })).toBeNull();
    expect(screen.getByTestId("advanced-hidden-note").textContent).toContain("What Polish fixes");
    await flush();
  });

  it("keeps a tab body's state across tab switches", async () => {
    backend();
    render(<TransformsScreen defaultTab="advanced" />);
    await flush();
    fireEvent.click(screen.getByRole("button", { name: "Advanced settings" }));
    fireEvent.click(screen.getByRole("tab", { name: "Cleanup" }));
    fireEvent.click(screen.getByRole("tab", { name: "Advanced" }));
    expect(screen.getByRole("button", { name: "Advanced settings" }).getAttribute("aria-expanded")).toBe("true");
    await flush();
  });

  it("follows a controlled tab, so the app shell can route to it", async () => {
    backend();
    const onTabChange = vi.fn();
    const { rerender } = render(<TransformsScreen tab="cleanup" onTabChange={onTabChange} />);
    await flush();
    fireEvent.click(screen.getByRole("tab", { name: "Learning" }));
    expect(onTabChange).toHaveBeenCalledWith("learning");
    rerender(<TransformsScreen tab="try" onTabChange={onTabChange} />);
    expect(screen.getByRole("tab", { name: "Try it" }).getAttribute("aria-selected")).toBe("true");
    await flush();
  });
});

describe("Polish shell: active gate", () => {
  it("polls nothing and mounts no tab body while hidden, and resumes when shown", async () => {
    vi.useFakeTimers();
    backend();
    const { rerender } = render(<TransformsScreen active={false} />);
    await flush();
    vi.advanceTimersByTime(30_000);
    expect(count("get_runtime_status")).toBe(0);
    // The default Style tab body (the embedded Style screen) has not mounted.
    expect(count("list_style_profiles")).toBe(0);
    expect(count("style_resolution")).toBe(0);

    // A tab switch while hidden still mounts nothing.
    rerender(<TransformsScreen active={false} tab="learning" />);
    await flush();
    expect(count("list_learned_terms")).toBe(0);

    rerender(<TransformsScreen active={true} tab="learning" />);
    await flush();
    expect(count("get_runtime_status")).toBe(1);
    expect(count("list_learned_terms")).toBe(1);
    expect(count("list_style_profiles")).toBe(0);

    // Hidden again: the poll stops.
    rerender(<TransformsScreen active={false} tab="learning" />);
    await flush();
    const before = count("get_runtime_status");
    vi.advanceTimersByTime(60_000);
    expect(count("get_runtime_status")).toBe(before);
  });
});
