// claim: ui-behavior
/**
 * The Pro paywall in Settings → System. Proves the section renders the state
 * Rust reports, that yearly is the default and the only filled button is the
 * recommended plan, that a Pro subscriber sees "Your plan" and "Manage", and
 * that a broken entitlement command shows Free instead of an error.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("../lib/dialogs", () => ({ openExternal: vi.fn(async () => {}) }));

import { ProSection } from "../settings/ProSection";

const PLANS = [
  {
    id: "pro",
    name: "Teletype Pro",
    tagline: "Everything local, plus an account.",
    monthlyCents: 299,
    yearlyCents: 2399,
    highlights: ["Every feature, on this machine", "Updates and support"],
    recommended: true,
  },
  {
    id: "pro_cloud",
    name: "Teletype Pro + Cloud",
    tagline: "Adds the hosted model.",
    monthlyCents: 599,
    yearlyCents: 4999,
    highlights: ["Everything in Pro", "Hosted polish, metered"],
    recommended: false,
  },
];

const FREE = {
  tier: "free",
  status: "free",
  daysLeft: 0,
  paidThrough: 0,
  grantedTier: "free",
  evaluatedAt: 0,
};

const ACTIVE = {
  tier: "pro",
  status: "active",
  daysLeft: 0,
  paidThrough: 1798761600,
  grantedTier: "pro",
  evaluatedAt: 1700000000,
};

function backend(entitlement: unknown, plans: unknown[] = PLANS) {
  vi.mocked(invoke).mockImplementation(async (cmd: string) => {
    if (cmd === "get_entitlement") {
      if (entitlement instanceof Error) throw entitlement;
      return entitlement;
    }
    if (cmd === "get_pro_plans") return plans;
    throw new Error(`[test] unexpected invoke: ${cmd}`);
  });
}

beforeEach(() => {
  vi.mocked(invoke).mockReset();
});
afterEach(() => cleanup());

describe("Pro paywall section", () => {
  it("shows Free in the user's words and both plans at the yearly price", async () => {
    backend(FREE);
    render(<ProSection />);
    await screen.findByText("You are on Free. Everything local is on.");
    expect(screen.getByText("$23.99")).toBeTruthy();
    expect(screen.getByText("$49.99")).toBeTruthy();
    expect(screen.getByText("save 33%")).toBeTruthy();
    expect(screen.getByText("Best value")).toBeTruthy();
  });

  it("has exactly one filled button: the recommended plan", async () => {
    backend(FREE);
    render(<ProSection />);
    const pro = await screen.findByRole("button", { name: "Choose Pro" });
    expect(pro.getAttribute("style")).toContain("background: var(--action)");
    const cloud = screen.getByRole("button", { name: "Choose Pro + Cloud" });
    expect(cloud.getAttribute("style")).not.toContain("background: var(--action)");
  });

  it("switches to monthly prices when the toggle is pressed", async () => {
    backend(FREE);
    render(<ProSection />);
    await screen.findByText("$23.99");
    fireEvent.click(screen.getByRole("button", { name: "Monthly" }));
    expect(screen.getByText("$2.99")).toBeTruthy();
    expect(screen.getByText("$5.99")).toBeTruthy();
    expect(screen.queryByText(/save \d+%/)).toBeNull();
  });

  it("shows a Pro subscriber their plan and a Manage action", async () => {
    backend(ACTIVE);
    render(<ProSection />);
    await screen.findByText(/^Pro is active\. Renews/);
    expect(screen.getByText("Your plan")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Manage" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Choose Pro" })).toBeNull();
  });

  it("opens checkout for the plan that was chosen", async () => {
    const { openExternal } = await import("../lib/dialogs");
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "get_entitlement") return FREE;
      if (cmd === "get_pro_plans") return PLANS;
      if (cmd === "start_pro_checkout") return "https://teletype.app/pro";
      throw new Error(`[test] unexpected invoke: ${cmd}`);
    });
    render(<ProSection />);
    fireEvent.click(await screen.findByRole("button", { name: "Choose Pro" }));
    await waitFor(() =>
      expect(vi.mocked(invoke)).toHaveBeenCalledWith("start_pro_checkout", { plan: "pro" }),
    );
    await waitFor(() => expect(vi.mocked(openExternal)).toHaveBeenCalledWith("https://teletype.app/pro"));
  });

  it("falls back to Free when the entitlement command fails", async () => {
    backend(new Error("service unreachable"));
    render(<ProSection />);
    await screen.findByText("You are on Free. Everything local is on.");
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.queryByRole("button", { name: "Manage" })).toBeNull();
  });
});
