// claim: ui-behavior
/**
 * App shell routing for Polish (spec P2-1): the sidebar says "Polish" and no
 * longer lists Style or Personalization (owner decision Q5), `navigate` events
 * pick a Polish tab with `transforms:<tab>`, the old ids are aliased, and the
 * tab survives leaving Polish and coming back.
 *
 * Every screen is stubbed so this proves App's routing only. The Polish probe
 * prints the `active` and `tab` props App hands to TransformsScreen.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import App from "../App";
import { emitTauriEvent, mockInvokeResponses, mockListenCapture, resetTauriMocks } from "./tauriMock";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(), emit: vi.fn(() => Promise.resolve()) }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: () => Promise.resolve("0.3.0") }));

const { stub } = vi.hoisted(() => ({
  stub: (name: string) => ({ default: () => <div data-testid={`screen-${name}`} /> }),
}));
vi.mock("../screens/HomeScreen", () => stub("home"));
vi.mock("../screens/DictationScreen", () => stub("dictation"));
vi.mock("../screens/InsightsScreen", () => stub("insights"));
vi.mock("../screens/DictionaryScreen", () => stub("dictionary"));
vi.mock("../screens/CommandModeScreen", () => stub("command-mode"));
vi.mock("../screens/NotetakerScreen", () => stub("notetaker"));
vi.mock("../screens/AutoTextScreen", () => stub("autotext"));
vi.mock("../screens/ModelsScreen", () => stub("models"));
vi.mock("../screens/SettingsScreen", () => ({
  default: ({ focusShortcuts, tab }: { focusShortcuts?: boolean; tab?: string }) => (
    <div data-testid="screen-settings" data-focus-shortcuts={String(!!focusShortcuts)} data-tab={tab ?? ""} />
  ),
}));
vi.mock("../screens/OnboardingScreen", () => stub("onboarding"));
vi.mock("../screens/DeveloperScreen", () => stub("developer"));
vi.mock("../screens/TransformsScreen", () => ({
  default: ({ active, tab }: { active?: boolean; tab?: string }) => (
    <div data-testid="screen-transforms" data-active={String(active)} data-tab={tab} />
  ),
}));

function backend() {
  mockListenCapture();
  mockInvokeResponses({
    get_settings: { hasCompletedOnboarding: true, appIcon: "white", theme: "system" },
    get_permissions: [],
    recovery_status: null,
    get_runtime_status: {
      speech: { state: "ready", label: "Speech", modelId: "p", detail: "ready", blocking: false },
      llm: { state: "loaded", label: "LLM", modelId: "q", detail: "", blocking: false },
    },
  });
}

async function mountApp() {
  // jsdom has no matchMedia; App reads it for the narrow sidebar.
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    addEventListener: () => {},
    removeEventListener: () => {},
  })) as unknown as typeof window.matchMedia;
  backend();
  render(<App />);
  return screen.findByRole("navigation");
}

async function navigate(route: string) {
  await act(async () => {
    await emitTauriEvent("navigate", route);
  });
}

const polish = () => screen.getByTestId("screen-transforms");

afterEach(() => {
  cleanup();
  resetTauriMocks();
});

describe("App: Polish navigation", () => {
  it("lists Polish in the sidebar and no longer lists Style or Personalization", async () => {
    const nav = await mountApp();
    expect(within(nav).getByRole("button", { name: "Polish" })).toBeTruthy();
    expect(within(nav).queryByRole("button", { name: "AI Polish" })).toBeNull();
    expect(within(nav).queryByRole("button", { name: "Style" })).toBeNull();
    expect(within(nav).queryByRole("button", { name: "Personalization" })).toBeNull();
  });

  it("routes transforms:<tab> to Polish on that tab", async () => {
    await mountApp();
    expect(polish().dataset.active).toBe("false");
    await navigate("transforms:cleanup");
    expect(polish().dataset.active).toBe("true");
    expect(polish().dataset.tab).toBe("cleanup");
    expect(screen.getByRole("button", { name: "Polish" }).getAttribute("aria-current")).toBe("page");
  });

  it("aliases the old style and personalization routes", async () => {
    await mountApp();
    await navigate("personalization");
    expect(polish().dataset.active).toBe("true");
    expect(polish().dataset.tab).toBe("learning");
    await navigate("style");
    expect(polish().dataset.tab).toBe("style");
  });

  it("keeps the Polish tab after leaving and coming back", async () => {
    await mountApp();
    await navigate("transforms:try");
    await navigate("models");
    expect(polish().dataset.active).toBe("false");
    fireEvent.click(screen.getByRole("button", { name: "Polish" }));
    expect(polish().dataset.active).toBe("true");
    expect(polish().dataset.tab).toBe("try");
    // A bare "transforms" link also keeps the remembered tab.
    await navigate("models");
    await navigate("transforms");
    expect(polish().dataset.tab).toBe("try");
  });

  it("still lands settings:shortcuts on Shortcuts and ignores unknown routes", async () => {
    await mountApp();
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    await navigate("settings:shortcuts");
    expect(screen.getByTestId("screen-settings").dataset.focusShortcuts).toBe("true");
    await navigate("transforms:cleanup");
    expect(screen.getByTestId("screen-settings").dataset.focusShortcuts).toBe("false");
    await navigate("nowhere");
    expect(warn).toHaveBeenCalledWith(expect.stringContaining('navigate("nowhere")'));
    // The unknown route left Polish showing.
    expect(polish().dataset.active).toBe("true");
    warn.mockRestore();
  });

  it("routes settings:<tab> to that Settings tab, and only real tab ids", async () => {
    await mountApp();
    const settings = () => screen.getByTestId("screen-settings");
    await navigate("settings:system");
    expect(settings().dataset.tab).toBe("system");
    expect(screen.getByRole("button", { name: "Settings" }).getAttribute("aria-current")).toBe("page");
    await navigate("settings:privacy");
    expect(settings().dataset.tab).toBe("privacy");
    // "shortcuts" is the Shortcuts jump, not a tab id, so no tab is forced.
    await navigate("settings:shortcuts");
    expect(settings().dataset.tab).toBe("");
    expect(settings().dataset.focusShortcuts).toBe("true");
    // A bare "settings" clears the request, so the same link works again.
    await navigate("settings:experimental");
    await navigate("settings");
    expect(settings().dataset.tab).toBe("");
    await navigate("settings:experimental");
    expect(settings().dataset.tab).toBe("experimental");
  });
});
