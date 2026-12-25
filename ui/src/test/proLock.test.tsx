// claim: ui-behavior
/**
 * The Pro gate. Proves three things the offer depends on:
 * 1. Free users see a panel where a Pro feature lives, with one button.
 * 2. The button goes to Settings → System, where the plans are.
 * 3. A failed access read locks the feature instead of leaking it.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({
  emit: vi.fn(() => Promise.resolve()),
  listen: vi.fn(() => Promise.resolve(() => {})),
}));

import { ProLock } from "../components/ProLock";
import { useFeatureAccess } from "../lib/featureAccess";
import CommandModeScreen from "../screens/CommandModeScreen";

const FREE_ACCESS = {
  tier: "free",
  status: "free",
  allowed: {
    command_mode: false,
    learning_loop: false,
    style_per_app_routing: false,
    polish_local_premium: false,
    cloud_polish: false,
    dictation_core: true,
  },
};

const PRO_ACCESS = {
  tier: "pro",
  status: "active",
  allowed: { ...FREE_ACCESS.allowed, command_mode: true, learning_loop: true },
};

function backend(featureAccess: unknown) {
  vi.mocked(invoke).mockImplementation(async (cmd: string) => {
    if (cmd === "get_feature_access") {
      if (featureAccess instanceof Error) throw featureAccess;
      return featureAccess;
    }
    if (cmd === "get_settings") return { commandModeEnabled: true, commandDeciderModel: "" };
    if (cmd === "list_command_deciders") return [];
    if (cmd === "get_runtime_status") return {};
    return {};
  });
}

function GateProbe() {
  const { allowed, loading, access } = useFeatureAccess();
  return (
    <div>
      <span data-testid="loading">{String(loading)}</span>
      <span data-testid="tier">{access.tier}</span>
      <span data-testid="cmd">{String(allowed("command_mode"))}</span>
      <span data-testid="unknown">{String(allowed("not_a_feature"))}</span>
    </div>
  );
}

beforeEach(() => {
  vi.mocked(invoke).mockReset();
  vi.mocked(emit).mockClear();
});
afterEach(() => cleanup());

describe("useFeatureAccess", () => {
  it("allows a feature only when Rust says so", async () => {
    backend(PRO_ACCESS);
    render(<GateProbe />);
    await waitFor(() => expect(screen.getByTestId("loading").textContent).toBe("false"));
    expect(screen.getByTestId("cmd").textContent).toBe("true");
    expect(screen.getByTestId("tier").textContent).toBe("pro");
  });

  it("locks an unknown feature name", async () => {
    backend(PRO_ACCESS);
    render(<GateProbe />);
    await waitFor(() => expect(screen.getByTestId("loading").textContent).toBe("false"));
    expect(screen.getByTestId("unknown").textContent).toBe("false");
  });

  it("locks everything when the read fails", async () => {
    backend(new Error("backend down"));
    render(<GateProbe />);
    await waitFor(() => expect(screen.getByTestId("loading").textContent).toBe("false"));
    expect(screen.getByTestId("cmd").textContent).toBe("false");
    expect(screen.getByTestId("tier").textContent).toBe("free");
  });
});

describe("ProLock panel", () => {
  it("says what the feature does before it mentions a price", () => {
    render(<ProLock feature="command_mode" />);
    expect(screen.getByText("Command Mode is part of Pro")).toBeTruthy();
    expect(screen.getByText(/does it in the app you are in/i)).toBeTruthy();
    expect(screen.getByRole("button", { name: "See plans" })).toBeTruthy();
  });

  it("opens the plans in Settings → System", () => {
    render(<ProLock feature="learning_loop" />);
    fireEvent.click(screen.getByRole("button", { name: "See plans" }));
    expect(vi.mocked(emit)).toHaveBeenCalledWith("navigate", "settings:system");
  });
});

describe("Command Mode gate", () => {
  it("shows the panel instead of the screen on Free", async () => {
    backend(FREE_ACCESS);
    render(<CommandModeScreen />);
    await screen.findByText("Command Mode is part of Pro");
    expect(screen.queryByText(/Spoken commands like/i)).toBeNull();
  });

  it("draws the real screen for Pro", async () => {
    backend(PRO_ACCESS);
    render(<CommandModeScreen />);
    await waitFor(() =>
      expect(screen.queryByText("Command Mode is part of Pro")).toBeNull(),
    );
  });
});
