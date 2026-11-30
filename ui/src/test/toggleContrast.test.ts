// claim: ui-behavior
/**
 * The Toggle's off state must be visible in both themes (WCAG 1.4.11: 3:1 for
 * the parts that identify a control's state). The off track outline and thumb
 * use TOGGLE_TOKENS.offOutline / offThumb; this reads the real token values
 * from ui/index.html and checks them against the surfaces a switch sits on.
 */
import { describe, expect, it } from "vitest";
import html from "../../index.html?raw";
import { TOGGLE_TOKENS } from "../settings/primitives";

/** The token values declared in the first block whose selector matches. */
function tokens(selector: string): Record<string, string> {
  const start = html.indexOf(`${selector} {`);
  if (start < 0) throw new Error(`no ${selector} block in index.html`);
  const body = html.slice(start, html.indexOf("}", start));
  const out: Record<string, string> = {};
  for (const m of body.matchAll(/(--[\w-]+):\s*(#[0-9a-fA-F]{6})\s*;/g)) out[m[1]] = m[2];
  return out;
}

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const lin = (c: number) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

export function contrastRatio(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

const varName = (v: string) => v.replace(/^var\((--[\w-]+)\)$/, "$1");

describe("Toggle off state contrast", () => {
  it("knows the formula", () => {
    expect(contrastRatio("#000000", "#ffffff")).toBeCloseTo(21, 0);
    expect(contrastRatio("#777777", "#777777")).toBe(1);
  });

  it.each([
    ["light", ":root"],
    ["dark", ':root[data-theme="dark"]'],
  ])("clears 3:1 against the surfaces in %s mode", (_theme, selector) => {
    const light = tokens(":root");
    const t = { ...light, ...tokens(selector) };
    const outline = t[varName(TOGGLE_TOKENS.offOutline)];
    const thumb = t[varName(TOGGLE_TOKENS.offThumb)];
    const track = t[varName(TOGGLE_TOKENS.offTrack)];
    for (const surface of [t["--surface"], t["--surface-2"], t["--bg"]]) {
      expect(contrastRatio(outline, surface)).toBeGreaterThanOrEqual(3);
    }
    // The thumb sits on the off track and must read against it too.
    expect(contrastRatio(thumb, track)).toBeGreaterThanOrEqual(3);
  });

  it("the old off state (surface-2 track, bg thumb) failed in dark mode, which is why it changed", () => {
    const t = { ...tokens(":root"), ...tokens(':root[data-theme="dark"]') };
    expect(contrastRatio(t["--surface-2"], t["--surface"])).toBeLessThan(1.5);
    expect(contrastRatio(t["--bg"], t["--surface-2"])).toBeLessThan(1.5);
  });
});
