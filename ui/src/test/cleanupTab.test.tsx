// claim: ui-behavior
/**
 * Polish > Cleanup tab (spec P2-3): the Off, Light and Standard choice, the
 * worked sample, the backtrack explainer, the Custom state, the model-limit
 * notice, rollback on a failed write, and the active gate.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";

import { CleanupTab } from "../screens/polish/CleanupTab";
import { SAMPLE_OUTPUT } from "../screens/polish/cleanup/levels";
import {
  emitTauriEvent,
  invokeCalls,
  listenHandlersFor,
  mockInvokeResponses,
  mockListenCapture,
  resetTauriMocks,
} from "./tauriMock";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(), emit: vi.fn(() => Promise.resolve()) }));

type Level = "off" | "light" | "standard" | "custom";

function info(level: Level, over: Record<string, unknown> = {}) {
  return {
    level,
    modelId: "qwen3.5-2b",
    cleanupOnlyModel: false,
    lightEqualsStandard: false,
    backtrackEnabled: level !== "off",
    notice: null,
    ...over,
  };
}

/** A stateful fake backend: set_cleanup_level changes what get_cleanup_info returns. */
function backend(start: Level, opts: { infoOver?: Record<string, unknown>; failSet?: boolean } = {}) {
  let level: Level = start;
  mockListenCapture();
  // Programs the shared mock so unknown commands still reject loudly, then
  // layers the one command that needs its args on top.
  mockInvokeResponses({ get_cleanup_info: () => info(level, opts.infoOver) });
  const base = vi.mocked(invoke).getMockImplementation()!;
  vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
    if (cmd !== "set_cleanup_level") return base(cmd, args as never);
    if (opts.failSet) throw new Error("settings file is locked");
    level = (args as { level: Level }).level;
    return level;
  });
}

const props = {};

const flush = () =>
  act(async () => {
    for (let i = 0; i < 5; i++) await Promise.resolve();
  });

const radio = (name: string) => screen.getByRole("radio", { name: new RegExp(`^${name}`) }) as HTMLInputElement;
const count = (cmd: string) => invokeCalls().filter((c) => c.cmd === cmd).length;

afterEach(() => {
  cleanup();
  resetTauriMocks();
  vi.mocked(emit).mockClear();
});

describe("Cleanup tab", () => {
  it("shows a loading row, then Standard by default with its sample", async () => {
    backend("standard");
    render(<CleanupTab {...props} />);
    expect(screen.getByRole("status").textContent).toMatch(/Reading your Cleanup level/);
    await flush();
    const group = screen.getByRole("group", { name: "How much to tidy up" });
    expect(within(group).getAllByRole("radio")).toHaveLength(3);
    expect(radio("Standard").checked).toBe(true);
    expect(screen.getByTestId("cleanup-sample-out").textContent).toBe(SAMPLE_OUTPUT.standard);
    expect(screen.getByTestId("backtrack-state").textContent).toBe("On");
    // The rules band and the old model-limit note moved to Advanced (P2-6).
    expect(screen.queryByRole("heading", { name: "What Polish fixes" })).toBeNull();
    expect(screen.queryByText(/follows a fixed prompt/)).toBeNull();
  });

  it.each([
    ["off", "Off", "Off"],
    ["light", "Light", "On"],
    ["standard", "Standard", "On"],
  ] as const)("renders the %s level, its sample and the backtrack state", async (level, label, backtrack) => {
    backend(level);
    render(<CleanupTab {...props} />);
    await flush();
    expect(radio(label).checked).toBe(true);
    expect(screen.getByTestId("cleanup-sample-out").textContent).toBe(SAMPLE_OUTPUT[level]);
    expect(screen.getByTestId("backtrack-state").textContent).toBe(backtrack);
    // Off strikes nothing; Light and Standard strike the fillers and false start.
    const struck = screen.getByTestId("cleanup-sample-said").querySelectorAll("del").length;
    expect(struck > 0).toBe(level !== "off");
    expect(screen.queryByTestId("cleanup-custom")).toBeNull();
  });

  it("writes a new level through set_cleanup_level and updates the sample", async () => {
    backend("standard");
    render(<CleanupTab {...props} />);
    await flush();
    fireEvent.click(radio("Light"));
    // Optimistic while the write is in flight.
    expect(radio("Light").checked).toBe(true);
    await flush();
    expect(invokeCalls()).toContainEqual({ cmd: "set_cleanup_level", args: { level: "light" } });
    expect(radio("Light").checked).toBe(true);
    expect(screen.getByTestId("cleanup-sample-out").textContent).toBe(SAMPLE_OUTPUT.light);

    fireEvent.click(radio("Off"));
    await flush();
    expect(invokeCalls()).toContainEqual({ cmd: "set_cleanup_level", args: { level: "off" } });
    expect(screen.getByTestId("backtrack-state").textContent).toBe("Off");
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("rolls back and says so when the write fails, and Retry tries again", async () => {
    backend("standard", { failSet: true });
    render(<CleanupTab {...props} />);
    await flush();
    fireEvent.click(radio("Off"));
    await flush();
    expect(radio("Standard").checked).toBe(true);
    expect(radio("Off").checked).toBe(false);
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toMatch(/Cleanup level Off did not save: settings file is locked/);
    expect(screen.getByTestId("cleanup-sample-out").textContent).toBe(SAMPLE_OUTPUT.standard);

    const before = count("set_cleanup_level");
    fireEvent.click(within(alert).getByRole("button", { name: "Retry" }));
    await flush();
    expect(count("set_cleanup_level")).toBe(before + 1);
    expect(invokeCalls().filter((c) => c.cmd === "set_cleanup_level").slice(-1)[0]).toEqual({ cmd: "set_cleanup_level", args: { level: "off" } });

    fireEvent.click(within(screen.getByRole("alert")).getByRole("button", { name: /Dismiss/ }));
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("shows the Custom state with nothing selected and resets to Standard", async () => {
    backend("custom");
    render(<CleanupTab {...props} />);
    await flush();
    const custom = screen.getByTestId("cleanup-custom");
    expect(custom.textContent).toMatch(/Your settings do not match a level/);
    for (const r of within(screen.getByRole("group", { name: "How much to tidy up" })).getAllByRole("radio")) expect((r as HTMLInputElement).checked).toBe(false);
    expect(screen.getByTestId("cleanup-sample-out").textContent).toMatch(/Advanced settings/);

    fireEvent.click(within(custom).getByRole("button", { name: "Reset to Standard" }));
    await flush();
    expect(invokeCalls()).toContainEqual({ cmd: "set_cleanup_level", args: { level: "standard" } });
    expect(screen.queryByTestId("cleanup-custom")).toBeNull();
    expect(radio("Standard").checked).toBe(true);
  });

  it("shows the model notice only on a cleanup-only model, with a link to Models", async () => {
    const notice = "Your current model does Light cleanup. Pick a larger model for Standard.";
    backend("standard", { infoOver: { cleanupOnlyModel: true, lightEqualsStandard: true, notice, modelId: "s1-mini" } });
    render(<CleanupTab {...props} />);
    await flush();
    const note = screen.getByTestId("cleanup-model-notice");
    expect(note.textContent).toMatch(notice);
    expect(screen.getByText("Same as Light on your current model.")).toBeTruthy();
    fireEvent.click(within(note).getByRole("button", { name: "Open Models" }));
    expect(vi.mocked(emit)).toHaveBeenCalledWith("navigate", "models");
  });

  it("hides the model notice on a model that can do Standard", async () => {
    backend("standard", { infoOver: { notice: "stale text" } });
    render(<CleanupTab {...props} />);
    await flush();
    expect(screen.queryByTestId("cleanup-model-notice")).toBeNull();
  });

  it("shows LoadFailed on a failed read, and Try again reads again", async () => {
    mockListenCapture();
    let fail = true;
    mockInvokeResponses({
      get_cleanup_info: () => {
        if (fail) throw new Error("backend not ready");
        return info("light");
      },
    });
    render(<CleanupTab {...props} />);
    await flush();
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toMatch(/Your Cleanup level could not be read/);
    expect(alert.textContent).toMatch(/backend not ready/);
    fail = false;
    fireEvent.click(within(alert).getByRole("button", { name: "Try again" }));
    await flush();
    expect(radio("Light").checked).toBe(true);
  });

  it("treats a malformed reply as a failed read, not as a default", async () => {
    mockListenCapture();
    mockInvokeResponses({ get_cleanup_info: null });
    render(<CleanupTab {...props} />);
    await flush();
    expect(screen.getByRole("alert").textContent).toMatch(/could not be read/);
    expect(screen.queryByRole("group", { name: "How much to tidy up" })).toBeNull();
  });

  it("does not read or subscribe while hidden, and reads again when shown", async () => {
    backend("standard");
    const { rerender } = render(<CleanupTab {...props} active={false} />);
    await flush();
    expect(count("get_cleanup_info")).toBe(0);
    expect(listenHandlersFor("settings-changed")).toHaveLength(0);

    rerender(<CleanupTab {...props} active />);
    await flush();
    expect(count("get_cleanup_info")).toBe(1);
    expect(listenHandlersFor("settings-changed")).toHaveLength(1);

    rerender(<CleanupTab {...props} active={false} />);
    await flush();
    expect(listenHandlersFor("settings-changed")).toHaveLength(0);
    rerender(<CleanupTab {...props} active />);
    await flush();
    expect(count("get_cleanup_info")).toBe(2);
  });

  it("refetches on settings-changed", async () => {
    let level: Level = "standard";
    mockListenCapture();
    mockInvokeResponses({ get_cleanup_info: () => info(level) });
    render(<CleanupTab {...props} />);
    await flush();
    expect(radio("Standard").checked).toBe(true);
    level = "off";
    await act(async () => {
      await emitTauriEvent("settings-changed", undefined);
    });
    await flush();
    expect(radio("Off").checked).toBe(true);
    expect(count("get_cleanup_info")).toBe(2);
  });
});
