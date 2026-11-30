// claim: ui-behavior
import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import OnboardingScreen from "../screens/OnboardingScreen";
import {
  mockInvokeResponses,
  mockListenCapture,
  resetTauriMocks,
} from "./tauriMock";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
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

// The Settings screen's "Polish profile" picker and per-app table moved to the
// Polish screen in P2-3 and P2-6: the level is the Cleanup tab
// (cleanupTab.test.tsx) and the per-app table is Advanced > "Cleanup per app"
// (polishAdvancedTab.test.tsx). Only the onboarding copy stays here.

const SPEAKOFLOW = {
  id: "speakoflow-mini",
  name: "SpeakoFlow Mini",
  sizeMb: 834,
  description: "Reliable cleanup that preserves names and numbers.",
  downloaded: true,
  selected: false,
  recommended: true,
  polishCapable: true,
};

const S1_MINI = {
  ...SPEAKOFLOW,
  id: "s1-mini",
  name: "S1-mini",
  sizeMb: 462,
  description: "Small open cleanup model, happiest in English.",
};

const QWEN = {
  ...SPEAKOFLOW,
  id: "qwen2.5-3b",
  name: "Qwen2.5 3B",
  sizeMb: 1900,
  description: "Best in our tests.",
};

const ULTRA = {
  id: "parakeet-ultra-coreml",
  name: "Parakeet Ultra (Neural Engine)",
  engine: "fluidaudio",
  sizeMb: 600,
  description: "Fast on-device transcription.",
  recommended: true,
  englishOnly: false,
  downloaded: true,
  selected: true,
};

async function toPolishStep(polishRows: Record<string, unknown>[]) {
  mockListenCapture();
  mockInvokeResponses({
    get_settings: { hotkey: "Fn", selectedSpeechModel: ULTRA.id, hasCompletedOnboarding: false },
    get_permissions: [
      { kind: "microphone", state: "granted" },
      { kind: "accessibility", state: "granted" },
    ],
    list_speech_models: [ULTRA],
    list_models: polishRows,
    get_speech_model_ready_state: {
      id: ULTRA.id,
      downloaded: true,
      ready: true,
      message: "Parakeet Ultra is loaded.",
    },
    download_model: null,
    select_model: null,
  });
  render(<OnboardingScreen onCompleted={vi.fn()} />);
  for (let i = 0; i < 3; i++) {
    const next = await screen.findByText(/^(Continue|Continue without polishing)$/);
    fireEvent.click(next);
    await new Promise((r) => setTimeout(r, 60));
  }
  await screen.findByText("Polish your writing (optional)");
}

describe("Onboarding Polish contract copy", () => {
  afterEach(() => {
    cleanup();
    resetTauriMocks();
  });

  it("states the cleanup-only contract when only cleanup models are offered", async () => {
    await toPolishStep([S1_MINI, SPEAKOFLOW]);
    // Wording follows the Polish screen's tabs and Cleanup levels (P3-5).
    expect(screen.getByText(/A cleanup-only model can do Light cleanup only/)).toBeTruthy();
    expect(screen.getByText(/cannot restructure a message, so Standard works like Light on it/)).toBeTruthy();
    expect(screen.getByText(/later on the Polish screen/)).toBeTruthy();
    fireEvent.click(screen.getByRole("radio", { name: /Ready-to-send emails and docs/ }));
    expect(screen.getByText(/None of the models offered here can do it/)).toBeTruthy();
  });

  it("names a capable model when Structured is picked", async () => {
    await toPolishStep([S1_MINI, QWEN]);
    fireEvent.click(screen.getByRole("radio", { name: /Ready-to-send emails and docs/ }));
    expect(screen.getByText(/Qwen2\.5 3B in the list below can do it/)).toBeTruthy();
  });
});
