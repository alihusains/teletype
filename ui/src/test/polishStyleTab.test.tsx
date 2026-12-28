// claim: ui-behavior
/**
 * Polish > Style tab (spec P2-2): the four category rows and their options,
 * set_category_style writes with optimistic update and rollback, hidden
 * Excited on models that cannot honour it, the browser and AI chat switches,
 * per-app add and remove (picked from dictated apps), the reserved-key error,
 * load failure and the active gate.
 */
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";

import { StyleTab } from "../screens/polish/StyleTab";
import { sampleFor } from "../screens/polish/style/samples";
import { dictatedAppsFrom } from "../screens/polish/style/useAppOverrides";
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

type Cat = "personal" | "work" | "email" | "other";
type Tone = "auto" | "formal" | "casual" | "veryCasual" | "excited";

const LABELS: Record<Cat, string> = {
  personal: "Personal messages",
  work: "Work messages",
  email: "Email",
  other: "Everything else",
};
const TONE_LABELS: Record<Tone, string> = {
  auto: "Auto (match my tone)",
  formal: "Formal",
  casual: "Casual",
  veryCasual: "Very casual",
  excited: "Excited",
};

interface State {
  tones: Record<Cat, Tone>;
  applyInBrowsers: boolean;
  applyInAiChat: boolean;
  excited: boolean;
  overrides: { appKey: string; styleId: string; tone: Tone | null; styleName: string }[];
}

function view(s: State) {
  return {
    categories: (Object.keys(LABELS) as Cat[]).map((category) => {
      const allowed: Tone[] =
        category === "personal" ? ["auto", "formal", "casual", "veryCasual"] : ["auto", "formal", "casual", "excited"];
      const tone = s.tones[category];
      return {
        category,
        label: LABELS[category],
        tone,
        effectiveTone: tone === "excited" && !s.excited ? "auto" : tone,
        options: allowed.map((t) => ({
          tone: t,
          label: TONE_LABELS[t],
          description: `${TONE_LABELS[t]} description`,
          available: t !== "excited" || s.excited,
        })),
      };
    }),
    applyInBrowsers: s.applyInBrowsers,
    applyInAiChat: s.applyInAiChat,
    modelId: "qwen3.5-2b",
    noStyleNote: "Code editors and terminals get no style. Styles apply to English.",
  };
}

const HISTORY = [
  { appName: "Slack", appType: "Chat" },
  { appName: "Slack", appType: "Chat" },
  { appName: "Mail", appType: "Email" },
  { appName: "Visual Studio Code", appType: "Coding" },
  { appName: "Terminal", appType: "Terminal" },
  { appName: "", appType: "Unknown" },
];

interface Opts {
  start?: Partial<State>;
  fail?: Partial<Record<string, string>>;
  failLoad?: string;
}

function backend(opts: Opts = {}) {
  const s: State = {
    tones: { personal: "auto", work: "auto", email: "auto", other: "auto" },
    applyInBrowsers: false,
    applyInAiChat: false,
    excited: true,
    overrides: [],
    ...opts.start,
  };
  const fail = opts.fail ?? {};
  mockListenCapture();
  mockInvokeResponses({});
  vi.mocked(invoke).mockImplementation(async (cmd: string, raw?: unknown) => {
    const args = (raw ?? {}) as Record<string, unknown>;
    if (fail[cmd]) throw { code: "E_USER", message: fail[cmd] };
    switch (cmd) {
      case "get_feature_access":
        // Per-app styles are a Pro feature; this suite exercises the unlocked
        // path, so the gate answers allowed.
        return { tier: "pro", status: "active", allowed: { style_per_app_routing: true } };
      case "get_style_categories":
        if (opts.failLoad) throw new Error(opts.failLoad);
        return view(s);
      case "set_category_style":
        s.tones = { ...s.tones, [args.category as Cat]: args.style as Tone };
        return view(s);
      case "set_category_flag":
        if (args.flag === "applyInBrowsers") s.applyInBrowsers = args.value as boolean;
        else s.applyInAiChat = args.value as boolean;
        return view(s);
      case "list_app_style_overrides":
        return s.overrides;
      case "list_dictation_history":
        return HISTORY;
      case "set_app_style": {
        const appKey = String(args.appKey).toLowerCase();
        const tone = args.style as Tone;
        s.overrides = [
          ...s.overrides.filter((o) => o.appKey !== appKey),
          { appKey, styleId: `style-${tone}`, tone, styleName: TONE_LABELS[tone] },
        ];
        return s.overrides;
      }
      case "remove_app_style_override":
        s.overrides = s.overrides.filter((o) => o.appKey !== args.appKey);
        return s.overrides;
      default:
        throw new Error(`[test] unexpected invoke: ${cmd}`);
    }
  });
  return s;
}

const flush = () =>
  act(async () => {
    for (let i = 0; i < 6; i++) await Promise.resolve();
  });

const row = (c: Cat) => screen.getByRole("group", { name: LABELS[c] });
const radio = (c: Cat, name: string) =>
  within(row(c)).getByRole("radio", { name: new RegExp(`^${name}`) }) as HTMLInputElement;
const calls = (cmd: string) => invokeCalls().filter((c) => c.cmd === cmd);
const lastArgs = (cmd: string) => calls(cmd).slice(-1)[0]?.args;

afterEach(() => {
  cleanup();
  resetTauriMocks();
});

describe("Style tab: rows and options", () => {
  it("shows a loading row, then four rows with Match my tone as the default", async () => {
    backend();
    render(<StyleTab active />);
    expect(screen.getAllByRole("status")[0].textContent).toMatch(/Reading your styles/);
    await flush();
    for (const c of Object.keys(LABELS) as Cat[]) {
      expect(radio(c, "Match my tone").checked).toBe(true);
      expect(screen.getByTestId(`style-sample-${c}`).textContent).toBe(sampleFor(c, "auto"));
    }
    // The backend's "Auto (match my tone)" label never shows.
    expect(screen.queryByText(/^Auto \(match my tone\)$/)).toBeNull();
  });

  it.each([
    ["personal", ["Match my tone", "Formal", "Casual", "Very casual"]],
    ["work", ["Match my tone", "Formal", "Casual", "Excited"]],
    ["email", ["Match my tone", "Formal", "Casual", "Excited"]],
    ["other", ["Match my tone", "Formal", "Casual", "Excited"]],
  ] as const)("offers the right choices on the %s row", async (c, names) => {
    backend();
    render(<StyleTab active />);
    await flush();
    const radios = within(row(c)).getAllByRole("radio") as HTMLInputElement[];
    expect(radios.map((r) => r.value)).toHaveLength(names.length);
    for (const n of names) expect(radio(c, n)).toBeTruthy();
  });

  it("hides Excited, not greys it, when the model cannot honour it", async () => {
    backend({ start: { excited: false } });
    render(<StyleTab active />);
    await flush();
    for (const c of ["work", "email", "other"] as Cat[]) {
      expect(within(row(c)).queryByRole("radio", { name: /^Excited/ })).toBeNull();
      expect(within(row(c)).getAllByRole("radio")).toHaveLength(3);
    }
  });

  it("explains a stored Excited the model downgrades, and shows the tone dictations get", async () => {
    backend({ start: { excited: false, tones: { personal: "auto", work: "excited", email: "auto", other: "auto" } } });
    render(<StyleTab active />);
    await flush();
    expect(radio("work", "Match my tone").checked).toBe(true);
    expect(screen.getByTestId("style-downgraded-work").textContent).toMatch(/Excited needs a larger polish model/);
  });

  it("shows the sample for a hovered option, then goes back to the chosen one", async () => {
    backend();
    render(<StyleTab active />);
    await flush();
    fireEvent.mouseEnter(radio("personal", "Very casual").closest("label")!);
    expect(screen.getByTestId("style-sample-personal").textContent).toBe(sampleFor("personal", "veryCasual"));
    fireEvent.mouseLeave(within(row("personal")).getByRole("presentation"));
    expect(screen.getByTestId("style-sample-personal").textContent).toBe(sampleFor("personal", "auto"));
  });

  it("shows the backend's note line", async () => {
    backend();
    render(<StyleTab active />);
    await flush();
    expect(screen.getByText("Code editors and terminals get no style. Styles apply to English.")).toBeTruthy();
  });
});

describe("Style tab: writes", () => {
  it.each(["personal", "work", "email", "other"] as const)("writes the %s row through set_category_style", async (c) => {
    backend();
    render(<StyleTab active />);
    await flush();
    fireEvent.click(radio(c, "Formal"));
    expect(radio(c, "Formal").checked).toBe(true); // optimistic
    await flush();
    expect(lastArgs("set_category_style")).toEqual({ category: c, style: "formal" });
    expect(radio(c, "Formal").checked).toBe(true);
    expect(screen.getByTestId(`style-sample-${c}`).textContent).toBe(sampleFor(c, "formal"));
  });

  it("rolls back and keeps the error on screen when a write fails", async () => {
    backend({ fail: { set_category_style: "styles file is locked" } });
    render(<StyleTab active />);
    await flush();
    fireEvent.click(radio("email", "Casual"));
    expect(radio("email", "Casual").checked).toBe(true);
    await flush();
    expect(radio("email", "Match my tone").checked).toBe(true);
    const alert = within(row("email")).getByRole("alert");
    expect(alert.textContent).toMatch(/Email: Casual did not save: styles file is locked/);
    expect(within(alert).getByRole("button", { name: "Retry" })).toBeTruthy();
    fireEvent.click(within(alert).getByRole("button", { name: "Dismiss this error" }));
    expect(within(row("email")).queryByRole("alert")).toBeNull();
  });

  it.each([
    ["Use a style in browsers", "applyInBrowsers"],
    ["Use a style in AI chat apps", "applyInAiChat"],
  ] as const)("turns on %s through set_category_flag", async (label, flag) => {
    backend();
    render(<StyleTab active />);
    await flush();
    const sw = screen.getByRole("switch", { name: label });
    expect(sw.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(sw);
    expect(sw.getAttribute("aria-checked")).toBe("true");
    await flush();
    expect(lastArgs("set_category_flag")).toEqual({ flag, value: true });
    expect(screen.getByRole("switch", { name: label }).getAttribute("aria-checked")).toBe("true");
  });

  it("rolls a switch back when its write fails", async () => {
    backend({ fail: { set_category_flag: "disk full" } });
    render(<StyleTab active />);
    await flush();
    fireEvent.click(screen.getByRole("switch", { name: "Use a style in browsers" }));
    await flush();
    expect(screen.getByRole("switch", { name: "Use a style in browsers" }).getAttribute("aria-checked")).toBe("false");
    expect(screen.getByRole("alert").textContent).toMatch(/Use a style in browsers did not save: disk full/);
  });
});

describe("Style tab: different for one app", () => {
  const openApps = async () => {
    fireEvent.click(screen.getByRole("button", { name: /Different for one app/ }));
    await flush();
  };

  it("is collapsed by default and lists existing overrides when opened", async () => {
    backend({ start: { overrides: [{ appKey: "slack", styleId: "style-casual", tone: "casual", styleName: "Casual" }] } });
    render(<StyleTab active />);
    await flush();
    expect(screen.queryByTestId("style-app-slack")).toBeNull();
    await openApps();
    const sel = screen.getByRole("combobox", { name: "Style for slack" }) as HTMLSelectElement;
    expect(sel.value).toBe("casual");
  });

  it("adds an app picked from dictated apps, never code editors or terminals", async () => {
    backend();
    render(<StyleTab active />);
    await flush();
    await openApps();
    expect(screen.getByTestId("style-apps-empty")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Add an app" }));
    await flush();
    const app = screen.getByRole("combobox", { name: "App" }) as HTMLSelectElement;
    expect([...app.options].map((o) => o.textContent)).toEqual(["Slack", "Mail"]);
    expect(screen.queryByRole("textbox")).toBeNull();
    fireEvent.change(app, { target: { value: "mail" } });
    fireEvent.change(screen.getByRole("combobox", { name: "Style" }), { target: { value: "formal" } });
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    await flush();
    expect(lastArgs("set_app_style")).toEqual({ appKey: "mail", style: "formal" });
    expect((screen.getByRole("combobox", { name: "Style for Mail" }) as HTMLSelectElement).value).toBe("formal");
  });

  it("changes and removes a per-app style", async () => {
    backend({ start: { overrides: [{ appKey: "slack", styleId: "style-casual", tone: "casual", styleName: "Casual" }] } });
    render(<StyleTab active />);
    await flush();
    await openApps();
    fireEvent.change(screen.getByRole("combobox", { name: "Style for slack" }), { target: { value: "veryCasual" } });
    await flush();
    expect(lastArgs("set_app_style")).toEqual({ appKey: "slack", style: "veryCasual" });
    fireEvent.click(screen.getByRole("button", { name: "Remove the style for slack" }));
    expect(screen.queryByTestId("style-app-slack")).toBeNull(); // optimistic
    await flush();
    expect(lastArgs("remove_app_style_override")).toEqual({ appKey: "slack" });
    expect(screen.getByTestId("style-apps-empty")).toBeTruthy();
  });

  it("shows the reserved-key error and rolls the add back", async () => {
    backend({ fail: { set_app_style: '"email" is a style category, not an app. Pick an app instead.' } });
    render(<StyleTab active />);
    await flush();
    await openApps();
    fireEvent.click(screen.getByRole("button", { name: "Add an app" }));
    await flush();
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    await flush();
    expect(screen.getByRole("alert").textContent).toMatch(/is a style category, not an app/);
    expect(screen.getByTestId("style-apps-empty")).toBeTruthy();
  });

  it("rolls a failed remove back", async () => {
    backend({
      start: { overrides: [{ appKey: "slack", styleId: "style-casual", tone: "casual", styleName: "Casual" }] },
      fail: { remove_app_style_override: "locked" },
    });
    render(<StyleTab active />);
    await flush();
    await openApps();
    fireEvent.click(screen.getByRole("button", { name: "Remove the style for slack" }));
    await flush();
    expect(screen.getByTestId("style-app-slack")).toBeTruthy();
    expect(screen.getByRole("alert").textContent).toMatch(/did not save: locked/);
  });

  it("derives dictated apps by use count", () => {
    expect(dictatedAppsFrom(HISTORY).map((a) => [a.name, a.count])).toEqual([
      ["Slack", 2],
      ["Mail", 1],
    ]);
  });
});

describe("Style tab: load failure and active gate", () => {
  it("shows a failed read with Try again, not an empty tab", async () => {
    backend({ failLoad: "styles.json is unreadable" });
    render(<StyleTab active />);
    await flush();
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toMatch(/Your styles could not be read/);
    expect(alert.textContent).toMatch(/styles.json is unreadable/);
    expect(screen.queryByRole("radio")).toBeNull();
    backend();
    fireEvent.click(within(alert).getByRole("button", { name: "Try again" }));
    await flush();
    expect(radio("personal", "Match my tone").checked).toBe(true);
  });

  it("reads nothing and listens to nothing while inactive, then reads and refetches on settings-changed", async () => {
    backend();
    const { rerender } = render(<StyleTab active={false} />);
    await flush();
    expect(invokeCalls()).toHaveLength(0);
    expect(listenHandlersFor("settings-changed")).toHaveLength(0);

    rerender(<StyleTab active />);
    await flush();
    expect(calls("get_style_categories")).toHaveLength(1);
    expect(calls("list_app_style_overrides")).toHaveLength(1);
    expect(listenHandlersFor("settings-changed").length).toBeGreaterThan(0);

    await act(async () => {
      await emitTauriEvent("settings-changed", undefined);
    });
    await flush();
    expect(calls("get_style_categories")).toHaveLength(2);

    rerender(<StyleTab active={false} />);
    await flush();
    expect(listenHandlersFor("settings-changed")).toHaveLength(0);
  });
});
