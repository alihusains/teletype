// claim: ui-behavior
/**
 * The Teletype Pro page. It is the answer to "what do I get for free, and why
 * pay?", so the tests check the three things that make that answer honest:
 * Free is shown in full, every Pro claim is one the app gates, and the buttons
 * go to the feature instead of describing it.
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

import ProScreen from "../screens/ProScreen";

const PLANS = [
  {
    id: "pro",
    name: "Teletype Pro",
    tagline: "For people who dictate all day",
    monthlyCents: 299,
    yearlyCents: 2399,
    highlights: [
      "Command Mode: speak an action, it happens",
      "The learning loop: it learns from your edits",
      "Every update, signed and notarized",
      "Priority support by email",
    ],
    recommended: true,
  },
  {
    id: "pro_cloud",
    name: "Teletype Pro + Cloud",
    tagline: "Pro, plus a cloud model when local is not enough",
    monthlyCents: 599,
    yearlyCents: 4999,
    highlights: ["Everything in Pro", "A monthly allowance of cloud polish"],
    recommended: false,
  },
];

function backend(pro = false) {
  vi.mocked(invoke).mockImplementation(async (cmd: string) => {
    switch (cmd) {
      case "get_feature_access":
        return {
          tier: pro ? "pro" : "free",
          status: pro ? "active" : "free",
          allowed: { command_mode: pro, learning_loop: pro },
        };
      case "get_entitlement":
        return {
          tier: pro ? "pro" : "free",
          status: pro ? "active" : "free",
          daysLeft: 0,
          paidThrough: pro ? 1900000000 : 0,
          grantedTier: pro ? "pro" : "free",
          evaluatedAt: 1800000000,
        };
      case "get_pro_plans":
        return PLANS;
      case "get_billing_config":
        // Billing off is a normal state: the page must still render.
        return {
          configured: false,
          webApiKey: "",
          appUserId: "preview",
          entitlementId: "pro",
          cloudEntitlementId: "cloud",
        };
      default:
        return null;
    }
  });
}

beforeEach(() => {
  vi.mocked(invoke).mockReset();
  vi.mocked(emit).mockClear();
});
afterEach(() => cleanup());

describe("Teletype Pro page", () => {
  it("shows the whole Free plan before it asks for money", async () => {
    backend();
    render(<ProScreen />);
    expect(await screen.findByText("In Free, forever")).toBeTruthy();
    for (const name of ["Dictation", "Cleanup", "Dictionary", "AutoText", "History", "Insights"]) {
      expect(screen.getAllByText(name).length).toBeGreaterThan(0);
    }
    expect(screen.getByText(/This is not a trial/)).toBeTruthy();
  });

  it("describes only what the app gates, and labels the rest as in development", async () => {
    backend();
    render(<ProScreen />);
    expect(await screen.findByRole("heading", { name: "Command Mode" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "The learning loop" })).toBeTruthy();
    // Two unbuilt features: named, but never sold.
    expect(screen.getAllByText("In development").length).toBeGreaterThanOrEqual(2);
    expect(screen.getByText(/not sold yet/i)).toBeTruthy();
  });

  it("says how to use each paid feature", () => {
    backend();
    render(<ProScreen />);
    expect(screen.getByText(/Enable Command Mode/)).toBeTruthy();
    expect(screen.getByText(/Learn from my edits/)).toBeTruthy();
  });

  it("opens the feature itself, not a description of it", () => {
    backend();
    render(<ProScreen />);
    fireEvent.click(screen.getByRole("button", { name: /Open Command Mode/ }));
    expect(vi.mocked(emit)).toHaveBeenCalledWith("navigate", "command-mode");
    fireEvent.click(screen.getByRole("button", { name: /Open Learning/ }));
    expect(vi.mocked(emit)).toHaveBeenCalledWith("navigate", "transforms:learning");
  });

  it("shows the two prices and the checkout", async () => {
    backend();
    render(<ProScreen />);
    await waitFor(() => expect(screen.getByText("$23.99")).toBeTruthy());
    expect(screen.getByText("$49.99")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Choose Pro" })).toBeTruthy();
  });

  it("marks the paid features as unlocked when Pro is active", async () => {
    backend(true);
    render(<ProScreen />);
    await waitFor(() => expect(screen.getByRole("button", { name: /Pro is active/ })).toBeTruthy());
    expect(screen.getAllByText("Unlocked").length).toBe(2);
  });
});
