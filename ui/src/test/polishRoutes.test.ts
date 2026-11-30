// claim: ui-behavior
/**
 * Polish deep links (spec P2-1, section F4): `screen:tab` routes and the alias
 * table that keeps the old Style and Personalization links working after their
 * sidebar items were removed (owner decision Q5).
 */
import { describe, expect, it } from "vitest";
import {
  DEFAULT_POLISH_TAB,
  POLISH_TABS,
  ROUTE_ALIASES,
  isPolishTab,
  resolveRoute,
} from "../screens/polish/polishRoutes";

const SCREENS = ["home", "transforms", "dictionary", "models", "settings", "developer"];

describe("Polish routes", () => {
  it("has the five tabs in reading order, Style first", () => {
    expect(POLISH_TABS.map((t) => t.label)).toEqual(["Style", "Cleanup", "Try it", "Learning", "Advanced"]);
    expect(DEFAULT_POLISH_TAB).toBe("style");
  });

  it("aliases the retired screens to their Polish tabs", () => {
    expect(ROUTE_ALIASES).toEqual({ style: "transforms:style", personalization: "transforms:learning" });
    expect(resolveRoute("style", SCREENS)).toEqual({ screen: "transforms", tab: "style" });
    expect(resolveRoute("personalization", SCREENS)).toEqual({ screen: "transforms", tab: "learning" });
  });

  it("does not treat inherited object keys as aliases", () => {
    for (const key of ["constructor", "toString", "__proto__", "hasOwnProperty"]) {
      expect(() => resolveRoute(key, SCREENS)).not.toThrow();
      expect(resolveRoute(key, SCREENS)).toBeNull();
    }
  });

  it("resolves every transforms:<tab> route", () => {
    for (const t of POLISH_TABS) {
      expect(resolveRoute(`transforms:${t.id}`, SCREENS)).toEqual({ screen: "transforms", tab: t.id });
    }
  });

  it("keeps a bare screen id unchanged, with no tab", () => {
    expect(resolveRoute("transforms", SCREENS)).toEqual({ screen: "transforms" });
    expect(resolveRoute("models", SCREENS)).toEqual({ screen: "models" });
  });

  it("opens Polish without picking a tab when the tab is unknown", () => {
    expect(resolveRoute("transforms:nope", SCREENS)).toEqual({ screen: "transforms" });
  });

  it("passes other screens' tabs through, so settings:shortcuts still works", () => {
    expect(resolveRoute("settings:shortcuts", SCREENS)).toEqual({ screen: "settings", tab: "shortcuts" });
  });

  it("returns null for an unknown screen, including a retired id with no alias", () => {
    expect(resolveRoute("nowhere", SCREENS)).toBeNull();
    expect(resolveRoute("nowhere:style", SCREENS)).toBeNull();
    expect(resolveRoute("", SCREENS)).toBeNull();
  });

  it("only accepts real tab ids", () => {
    expect(isPolishTab("try")).toBe(true);
    expect(isPolishTab("Try it")).toBe(false);
    expect(isPolishTab(undefined)).toBe(false);
  });
});
