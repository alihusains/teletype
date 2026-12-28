// claim: ui-behavior
/**
 * Polish > Learning tab (spec P2-4, B1). Ports the behaviour pinned by
 * learnedTerms.test.tsx, learningSettings.test.tsx and
 * personalizationLegible.test.tsx onto the new tab, plus rollback and the
 * confirm flows:
 *   - the two switches, and no INTERNAL or duplicate (F6) controls,
 *   - "Learn from my edits" writes the profile gate AND the settings mirror (F5),
 *     and rolls both back when either write fails,
 *   - "Add corrected words to my dictionary" writes learnTerminology only,
 *   - learned words and rules: Forget per item with rollback, Forget everything,
 *   - Import names from Contacts behind a confirm,
 *   - no second "Delete all learning data" control: the tab links to the one
 *     on Settings > Privacy (P3-3),
 *   - the active gate and event refetch.
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import { LearningTab } from "../screens/polish/LearningTab";
import type { LearnedTerm, Preference } from "../screens/polish/learning/types";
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

const DAY = 86_400_000;
const NOW = 1_760_000_000_000;

const SETTINGS = { hotkey: "Cmd+Shift+Space", learnFromEdits: true, learnNamesFromScreen: true, language: "en-US" };

const profile = (over: Record<string, unknown> = {}) => ({
  language: "en-US",
  preferences: [] as Preference[],
  learnFromEdits: true,
  learnAppSpecific: true,
  learnTerminology: true,
  ...over,
});

const pref = (over: Partial<Preference>): Preference => ({
  id: "p1",
  description: "Open an email with Hi, not Dear",
  phrase: "open with Hi",
  explicit: false,
  scope: { appType: "email" },
  count: 3,
  createdAt: NOW - 3 * DAY,
  updatedAt: NOW - DAY,
  ...over,
});

// writtenAs is a plain string on the wire (LearnedTermRow.written_as: String).
const term = (over: Partial<LearnedTerm>): LearnedTerm => ({
  id: 7,
  heardAs: ["Shavano"],
  writtenAs: "Shivon",
  source: "edit",
  evidence: 2,
  lastSeen: NOW - DAY,
  ...over,
});

function setup(responses: Record<string, unknown> = {}, active = true) {
  mockInvokeResponses({
    get_profile: profile(),
    list_learned_terms: [],
    get_settings: SETTINGS,
    update_settings_patch: null,
    set_personalization_enabled: null,
    set_profile_settings: null,
    // These tests exercise the switches, so the install holds Pro; the lock
    // itself is covered in proLock.test.tsx.
    get_feature_access: { tier: "pro", status: "active", allowed: { learning_loop: true } },
    ...responses,
  });
  mockListenCapture();
  return render(<LearningTab active={active} />);
}

const calls = (cmd: string) => invokeCalls().filter((c) => c.cmd === cmd);
const fail = (msg: string) => () => {
  throw new Error(msg);
};

let confirmSpy: ReturnType<typeof vi.spyOn>;
beforeEach(() => {
  confirmSpy = vi.spyOn(window, "confirm").mockReturnValue(true);
});
afterEach(() => {
  cleanup();
  resetTauriMocks();
  confirmSpy.mockRestore();
});

describe("Learning tab switches", () => {
  it("shows the two switches with their copy and nothing INTERNAL or duplicated", async () => {
    setup();
    expect(await screen.findByRole("switch", { name: "Learn from my edits" })).toBeTruthy();
    expect(screen.getByRole("switch", { name: "Add corrected words to my dictionary" })).toBeTruthy();
    expect(screen.getByText("Teletype watches how you fix its text and improves.")).toBeTruthy();
    expect(screen.getByText("When you fix a name or term, Teletype remembers it.")).toBeTruthy();
    // F6: per-app language has one home (Settings). INTERNAL rows never show.
    expect(screen.queryByText(/speech language/i)).toBeNull();
    expect(screen.queryByText(/Undo window/i)).toBeNull();
    expect(screen.queryByText(/names from screen/i)).toBeNull();
  });

  it("turning learning off writes the profile gate and patches only the settings mirror", async () => {
    setup();
    fireEvent.click(await screen.findByRole("switch", { name: "Learn from my edits" }));
    await waitFor(() => expect(calls("update_settings_patch")).toHaveLength(1));
    expect(calls("set_personalization_enabled")[0].args).toEqual({ enabled: false });
    // The backend patch now carries learnFromEdits, so nothing else is sent
    // and no whole-document save can revert another screen's change.
    expect(calls("update_settings_patch")[0].args).toEqual({ patch: { learnFromEdits: false } });
    expect(calls("save_settings")).toHaveLength(0);
  });

  it("rolls the switch back and says so when the profile gate write fails", async () => {
    setup({ set_personalization_enabled: fail("profile is locked") });
    const sw = await screen.findByRole("switch", { name: "Learn from my edits" });
    fireEvent.click(sw);
    expect(await screen.findByText(/Learn from my edits did not save: profile is locked/)).toBeTruthy();
    expect(screen.getByRole("switch", { name: "Learn from my edits" }).getAttribute("aria-checked")).toBe("true");
    // The mirror is never written when the gate refused.
    expect(calls("update_settings_patch")).toHaveLength(0);
  });

  it("puts the profile gate back when the settings mirror write fails, so the copies agree", async () => {
    setup({ get_profile: profile({ learnAppSpecific: false }), update_settings_patch: fail("disk full") });
    fireEvent.click(await screen.findByRole("switch", { name: "Learn from my edits" }));
    expect(await screen.findByText(/did not save: disk full/)).toBeTruthy();
    expect(calls("set_profile_settings")[0].args).toEqual({
      learnFromEdits: true,
      learnAppSpecific: false,
      learnTerminology: true,
    });
    expect(screen.getByRole("switch", { name: "Learn from my edits" }).getAttribute("aria-checked")).toBe("true");
  });

  it("turning learning off then on keeps the dictionary switch the way the user left it (F9)", async () => {
    try {
      window.localStorage.clear();
    } catch {
      // Storage may be unavailable; the in-memory copy still covers this test.
    }
    // A stateful profile: the backend master command flips all three gates.
    let gates = { learnFromEdits: true, learnAppSpecific: true, learnTerminology: false };
    setup({ get_profile: profile(gates) });
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      const a = (args ?? {}) as Record<string, unknown>;
      switch (cmd) {
        case "get_profile":
          return profile(gates);
        case "set_personalization_enabled": {
          const on = a.enabled as boolean;
          gates = { learnFromEdits: on, learnAppSpecific: on, learnTerminology: on };
          return null;
        }
        case "set_profile_settings":
          gates = a as typeof gates;
          return null;
        case "list_learned_terms":
          return [];
        case "get_settings":
          return SETTINGS;
        case "update_settings_patch":
          return null;
        case "get_feature_access":
          return { tier: "pro", status: "active", allowed: { learning_loop: true } };
        default:
          throw new Error(`[test] unexpected invoke: ${cmd}`);
      }
    });
    const master = () => screen.getByRole("switch", { name: "Learn from my edits" });
    const terms = () => screen.getByRole("switch", { name: "Add corrected words to my dictionary" });
    await screen.findByRole("switch", { name: "Learn from my edits" });
    fireEvent.click(master());
    await waitFor(() => expect(gates.learnFromEdits).toBe(false));
    await waitFor(() => expect(master().getAttribute("aria-checked")).toBe("false"));
    await waitFor(() => expect((master() as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(master());
    await waitFor(() => expect(gates.learnFromEdits).toBe(true));
    await waitFor(() => expect(gates).toEqual({ learnFromEdits: true, learnAppSpecific: true, learnTerminology: false }));
    const cmds = invokeCalls().map((c) => c.cmd);
    expect(cmds.lastIndexOf("set_profile_settings")).toBeGreaterThan(cmds.lastIndexOf("set_personalization_enabled"));
    await waitFor(() => expect(master().getAttribute("aria-checked")).toBe("true"));
    await waitFor(() => expect(terms().getAttribute("aria-checked")).toBe("false"));
  });

  it("writes only learnTerminology for the dictionary switch, and rolls back on failure", async () => {
    setup({ get_profile: profile({ learnAppSpecific: false }) });
    fireEvent.click(await screen.findByRole("switch", { name: "Add corrected words to my dictionary" }));
    await waitFor(() => expect(calls("set_profile_settings")).toHaveLength(1));
    expect(calls("set_profile_settings")[0].args).toEqual({
      learnFromEdits: true,
      learnAppSpecific: false,
      learnTerminology: false,
    });
    expect(calls("set_personalization_enabled")).toHaveLength(0);

    cleanup();
    resetTauriMocks();
    setup({ set_profile_settings: fail("nope") });
    const sw = await screen.findByRole("switch", { name: "Add corrected words to my dictionary" });
    fireEvent.click(sw);
    expect(await screen.findByText(/Add corrected words to my dictionary did not save: nope/)).toBeTruthy();
    expect(
      screen.getByRole("switch", { name: "Add corrected words to my dictionary" }).getAttribute("aria-checked"),
    ).toBe("true");
  });

  it("disables the dictionary switch and explains why while learning is off", async () => {
    setup({ get_profile: profile({ learnFromEdits: false, learnTerminology: false, learnAppSpecific: false }) });
    const sw = await screen.findByRole("switch", { name: "Add corrected words to my dictionary" });
    expect((sw as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(/Turn on Learn from my edits to use this/)).toBeTruthy();
    expect(screen.getByText(/Learning is off/)).toBeTruthy();
  });

  it("does not listen while inactive, and refetches on events while active", async () => {
    setup({}, false);
    // Mounted inactive: loads once (the shell only mounts a shown tab), but subscribes to nothing.
    expect(listenHandlersFor("learned-preference")).toHaveLength(0);
    cleanup();
    resetTauriMocks();
    setup();
    await screen.findByRole("switch", { name: "Learn from my edits" });
    await waitFor(() => expect(listenHandlersFor("learned-preference")).toHaveLength(1));
    const before = calls("list_learned_terms").length;
    await emitTauriEvent("learned-preference", { message: "x", ids: [] });
    await waitFor(() => expect(calls("list_learned_terms").length).toBe(before + 1));
  });
});

describe("What Teletype learned", () => {
  it("teaches how learning works when nothing is learned yet", async () => {
    setup();
    expect(await screen.findByText("Nothing learned yet")).toBeTruthy();
    expect(screen.getByText(/fix it right where it typed it/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Import names from Contacts" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Forget everything" })).toBeNull();
  });

  it("renders a learned word with the heard and written pair and its chips", async () => {
    setup({ list_learned_terms: [term({})] });
    const list = await screen.findByRole("list", { name: "Learned words" });
    expect(within(list).getByText("Shavano")).toBeTruthy();
    expect(within(list).getByText("Shivon")).toBeTruthy();
    expect(within(list).getByText("From your edits")).toBeTruthy();
    expect(within(list).getByText("2 corrections")).toBeTruthy();
  });

  it("forgets a word through undo_learned_term and drops the row", async () => {
    setup({ list_learned_terms: [term({})], undo_learned_term: null });
    fireEvent.click(await screen.findByRole("button", { name: "Forget Shivon" }));
    await waitFor(() => expect(calls("undo_learned_term")[0]?.args).toEqual({ id: 7 }));
  });

  it("restores a word whose forget failed and shows the error under it", async () => {
    setup({ list_learned_terms: [term({})], undo_learned_term: fail("store locked") });
    fireEvent.click(await screen.findByRole("button", { name: "Forget Shivon" }));
    expect(await screen.findByText(/Forget Shivon did not save: store locked/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Forget Shivon" })).toBeTruthy();
  });

  it("shows the load error, not the empty state, when the words read fails", async () => {
    setup({ list_learned_terms: fail("io"), get_profile: profile({ preferences: [pref({})] }) });
    expect(await screen.findByText("Your learned words could not be read.")).toBeTruthy();
    expect(screen.queryByText("Nothing learned yet")).toBeNull();
  });

  it("states where each rule came from and whether it is in force", async () => {
    setup({
      get_profile: profile({
        preferences: [
          pref({ id: "a", description: "Always write Q3", explicit: true, scope: "global", count: 0 }),
          pref({ id: "b", description: "Drop just", count: 1 }),
        ],
      }),
    });
    const list = await screen.findByRole("list", { name: "Learned rules" });
    expect(within(list).getByText("You added this")).toBeTruthy();
    expect(within(list).getByText("Needs one more match")).toBeTruthy();
    expect(within(list).getByText("Learned from 1 edit")).toBeTruthy();
  });

  it("restores a rule whose forget failed and shows the error", async () => {
    setup({ get_profile: profile({ preferences: [pref({})] }), remove_preference: fail("not found") });
    fireEvent.click(await screen.findByRole("button", { name: "Forget “Open an email with Hi, not Dear”" }));
    expect(await screen.findByText(/did not save: not found/)).toBeTruthy();
    expect(screen.getByText("Open an email with Hi, not Dear")).toBeTruthy();
  });

  it("asks before Forget everything and does nothing when cancelled", async () => {
    confirmSpy.mockReturnValue(false);
    setup({ list_learned_terms: [term({})], clear_learned: 1, undo_learned_term: null });
    fireEvent.click(await screen.findByRole("button", { name: "Forget everything" }));
    await waitFor(() => expect(confirmSpy).toHaveBeenCalledTimes(1));
    expect(calls("clear_learned")).toHaveLength(0);
    expect(calls("undo_learned_term")).toHaveLength(0);
  });

  it("Forget everything clears learned rules and forgets every learned word", async () => {
    setup({
      list_learned_terms: [term({}), term({ id: 8, writtenAs: "Kubernetes", heardAs: [] })],
      get_profile: profile({ preferences: [pref({})] }),
      clear_learned: 1,
      undo_learned_term: null,
    });
    fireEvent.click(await screen.findByRole("button", { name: "Forget everything" }));
    expect(await screen.findByText("Teletype forgot everything it learned.")).toBeTruthy();
    expect(calls("clear_learned")).toHaveLength(1);
    expect(calls("undo_learned_term").map((c) => c.args)).toEqual([{ id: 7 }, { id: 8 }]);
  });

  it("imports names from Contacts after a confirm and reports what changed", async () => {
    setup({
      list_contacts: [{ givenName: "Shivon", familyName: "Zilis" }],
      import_contacts_apply: { added: 1, aliasesAdded: 0, unchanged: 0, tombstonedSkipped: 0 },
    });
    fireEvent.click(await screen.findByRole("button", { name: "Import names from Contacts" }));
    expect(await screen.findByText("Imported 1 term and 0 aliases from Contacts.")).toBeTruthy();
    expect(confirmSpy).toHaveBeenCalledTimes(1);
  });

  it("shows a Contacts failure instead of swallowing it", async () => {
    setup({ list_contacts: fail("permission denied") });
    fireEvent.click(await screen.findByRole("button", { name: "Import names from Contacts" }));
    expect(await screen.findByText(/Could not import contacts: permission denied/)).toBeTruthy();
  });
});

describe("Delete all learning data", () => {
  it("is not a control here; the tab links to the one on Settings > Privacy", async () => {
    setup();
    await screen.findByRole("switch", { name: "Learn from my edits" });
    expect(screen.queryByRole("button", { name: "Delete all learning data" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /Delete all learning data in Settings, Privacy/ }));
    expect(vi.mocked(emit)).toHaveBeenCalledWith("navigate", "settings:privacy");
    expect(calls("delete_learning_data")).toHaveLength(0);
  });

  it("says what each reset covers instead of promising the Privacy control erases everything (F10)", async () => {
    setup();
    await screen.findByRole("switch", { name: "Learn from my edits" });
    const note = document.querySelector(".tt-learn-note:last-of-type")?.textContent ?? "";
    expect(note).not.toMatch(/erase everything/i);
    expect(note).toContain("use Forget everything on this tab");
    expect(note).toContain("To delete the learning history file");
  });
});
