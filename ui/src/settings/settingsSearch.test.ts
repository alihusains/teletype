import { describe, expect, it } from "vitest";
import { search } from "./settingsSearch";

const LABELS = [
  "Record hotkey",
  "Recording mode",
  "Restore the previous clipboard",
  "Language",
  "Noise reduction",
  "Reduce Motion",
  "Spoken punctuation",
  "café",
];

describe("search", () => {
  it("returns nothing for an empty or whitespace query", () => {
    expect(search(LABELS, "")).toEqual([]);
    expect(search(LABELS, "   ")).toEqual([]);
  });

  it("matches case-insensitively", () => {
    const m = search(LABELS, "record hotkey");
    expect(m.map((x) => x.label)).toContain("Record hotkey");
    expect(search(LABELS, "noisE").map((x) => x.label)).toContain("Noise reduction");
  });

  it("matches a subsequence, not just a prefix", () => {
    const m = search(LABELS, "nr");
    expect(m.map((x) => x.label)).toContain("Noise reduction");
  });

  it("does not match when characters are out of order", () => {
    expect(search(LABELS, "eudcer")).toEqual([]);
    expect(search(LABELS, "xyz")).toEqual([]);
  });

  it("is diacritic-tolerant on both sides", () => {
    expect(search(LABELS, "cafe").map((x) => x.label)).toContain("café");
    expect(search(["Accents"], "ACCENTS").length).toBe(1);
    expect(search(LABELS, "caf\u0301").map((x) => x.label)).toContain("café");
  });

  it("ranks contiguous word-start runs above scattered letters", () => {
    const m = search(LABELS, "rec");
    // "Record hotkey" and "Recording mode" both open with a contiguous
    // word-start run; the scattered match must not beat them.
    expect(m[0].label).toBe("Record hotkey");
    expect(m[1].label).toBe("Recording mode");
    expect(m[0].score).toBeGreaterThan(m[m.length - 1].score);
  });

  it("ranks an exact word-start run above a mid-word run", () => {
    const m = search(LABELS, "reduce");
    expect(m[0].label).toBe("Reduce Motion");
  });

  it("does not report a label as a false positive", () => {
    const m = search(["Smart insertion"], "sssmmarrtt");
    expect(m).toEqual([]);
  });
});

// ---- Settings index (spec F3, P2-5) ----

import { SETTINGS_INDEX, isPolishEntry, polishRoute, searchSettings, whereLabel } from "./settingsIndex";

const toCamel = (snake: string) => snake.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());

/** Registry rows whose home is a Settings tab: [camelKey, visibility, tab]. */
// The Rust visibility registry, read as text so the index cannot drift from
// it. The UI tsconfig has no Node types, so the module is typed by hand; the
// path sits outside Vite's allowed roots, so a `?raw` import is refused.
async function readRegistry(): Promise<string> {
  const fs = (await import(/* @vite-ignore */ "node:" + "fs")) as {
    readFileSync: (p: string, enc: "utf8") => string;
  };
  // Vitest runs from ui/ (jsdom makes import.meta.url an http URL).
  const cwd = (globalThis as unknown as { process: { cwd: () => string } }).process.cwd();
  return fs.readFileSync(`${cwd}/../crates/teletype-desktop/src/commands/settings_registry.rs`, "utf8");
}

function settingsHomedRows(src: string): [string, string, string][] {
  const rows: [string, string, string][] = [];
  for (const m of src.matchAll(/row\("([a-z_]+)",\s*(\w+),\s*"settings\/([a-z]+)"\)/g)) {
    rows.push([toCamel(m[1]), m[2], m[3]]);
  }
  return rows;
}

/** Registry rows homed on Polish: [camelKey, visibility, polish tab]. */
function polishHomedRows(src: string): [string, string, string][] {
  const rows: [string, string, string][] = [];
  for (const m of src.matchAll(/row\("([a-z_]+)",\s*(\w+),\s*"polish\/([a-z]+)"\)/g)) {
    rows.push([toCamel(m[1]), m[2], m[3]]);
  }
  return rows;
}

describe("settings index", () => {
  it("indexes every Visible and Advanced registry row homed in Settings, on its tab and area", async () => {
    const rows = settingsHomedRows(await readRegistry());
    expect(rows.length).toBe(30);
    for (const [key, visibility, tab] of rows) {
      const entry = SETTINGS_INDEX.find((e) => !isPolishEntry(e) && e.setting === key);
      expect(entry, `${key} has an index entry`).toBeTruthy();
      expect(entry!.tab, key).toBe(tab);
      expect(entry!.area, key).toBe(visibility === "Advanced" ? "advanced" : "main");
    }
  });

  it("has one entry per label", () => {
    const labels = SETTINGS_INDEX.map((e) => e.label);
    expect(new Set(labels).size).toBe(labels.length);
  });

  it("finds a renamed control by its old label", () => {
    expect(searchSettings("Restore the previous clipboard")[0].entry.label).toBe("Put my clipboard back after pasting");
    expect(searchSettings("tray icon")[0].entry.label).toBe("Show in menu bar");
    expect(searchSettings("instant start")[0].entry.label).toBe("Start recording early");
  });

  it("ranks a direct label hit first and drops scattered noise", () => {
    expect(searchSettings("pill position")[0].entry.label).toBe("Pill position");
    expect(searchSettings("zzqx")).toEqual([]);
  });

  it("indexes every Visible, Merged and Advanced registry row homed on Polish, on its Polish tab, and search finds it", async () => {
    const rows = polishHomedRows(await readRegistry());
    // Every polish/* row; a change to this count is a registry change and
    // must come with an index entry.
    expect(rows.length).toBe(13);
    for (const [key, visibility, tab] of rows) {
      expect(["Visible", "Merged", "Advanced"], key).toContain(visibility);
      const entry = SETTINGS_INDEX.find((e) => isPolishEntry(e) && (e.setting === key || e.alsoWrites?.includes(key)));
      expect(entry, `${key} has a Polish index entry`).toBeTruthy();
      if (!entry || !isPolishEntry(entry)) continue;
      expect(entry.tab, key).toBe(tab);
      expect(polishRoute(entry), key).toBe(`transforms:${tab}`);
      // Findable by its own label: the label search ranks it first.
      expect(searchSettings(entry.label)[0]?.entry, key).toBe(entry);
    }
  });

  it("routes old Polish labels to the Polish tab that replaced them", () => {
    const top = (q: string) => searchSettings(q)[0]?.entry;
    for (const [q, label, tab] of [
      ["Remove filler words", "How much to tidy up", "cleanup"],
      ["Polish profile", "How much to tidy up", "cleanup"],
      ["Writing style per app", "Different for one app", "style"],
      ["Learn from my edits", "Learn from my edits", "learning"],
      ["Polish change limit", "How much Polish may change", "advanced"],
    ] as const) {
      const entry = top(q);
      expect(entry?.label, q).toBe(label);
      expect(entry && isPolishEntry(entry) ? polishRoute(entry) : null, q).toBe(`transforms:${tab}`);
    }
  });

  it("names the Polish tab beside a Polish result", () => {
    const entry = SETTINGS_INDEX.find((e) => e.label === "Custom prompt")!;
    expect(whereLabel(entry)).toBe("Polish, Advanced");
  });
});
