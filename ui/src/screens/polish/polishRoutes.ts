// Deep-link routing for the Polish screen (spec P2-1, section F4).
//
// A `navigate` payload is either a bare screen id ("transforms", "models") or
// a `screen:tab` pair ("transforms:cleanup", "settings:shortcuts"). Old screen
// ids that no longer have a sidebar item are rewritten through ROUTE_ALIASES
// first, so a caller that still sends "style" or "personalization" lands on the
// tab that replaced the screen instead of on a blank page.

export type PolishTab = "style" | "cleanup" | "try" | "learning" | "advanced";

export interface PolishTabDef {
  id: PolishTab;
  label: string;
}

/** Tab order is the reading order and the arrow-key order. */
export const POLISH_TABS: readonly PolishTabDef[] = [
  { id: "style", label: "Style" },
  { id: "cleanup", label: "Cleanup" },
  { id: "try", label: "Try it" },
  { id: "learning", label: "Learning" },
  { id: "advanced", label: "Advanced" },
];

export const DEFAULT_POLISH_TAB: PolishTab = "style";

/**
 * Old routes and where they go now. Keep entries here even after every known
 * caller is fixed: the tray, a stale pill build, or a test can still send them.
 */
export const ROUTE_ALIASES: Readonly<Record<string, string>> = {
  style: "transforms:style",
  personalization: "transforms:learning",
};

export function isPolishTab(value: string | undefined): value is PolishTab {
  return POLISH_TABS.some((t) => t.id === value);
}

export interface ResolvedRoute {
  /** A screen id from `knownScreens`. */
  screen: string;
  /** The part after the colon, when one was given. Screens decide what it means. */
  tab?: string;
}

/**
 * Turns a navigate payload into a screen and an optional tab, or null when the
 * screen is unknown. An unknown Polish tab still opens Polish (on whatever tab
 * it had), because landing on the right screen beats dropping the jump.
 */
export function resolveRoute(payload: string, knownScreens: readonly string[]): ResolvedRoute | null {
  // Own keys only: a plain-object lookup would return Object.prototype members
  // for payloads such as "constructor".
  const route = Object.prototype.hasOwnProperty.call(ROUTE_ALIASES, payload) ? ROUTE_ALIASES[payload] : payload;
  const colon = route.indexOf(":");
  const screen = colon === -1 ? route : route.slice(0, colon);
  const tab = colon === -1 ? undefined : route.slice(colon + 1);
  if (!knownScreens.includes(screen)) return null;
  if (screen === "transforms") {
    return isPolishTab(tab) ? { screen, tab } : { screen };
  }
  return tab ? { screen, tab } : { screen };
}
