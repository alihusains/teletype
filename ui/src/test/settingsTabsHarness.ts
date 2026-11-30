// Helpers for driving the tabbed Settings screen in tests.

import { fireEvent, screen, waitFor } from "@testing-library/react";
import { invokeCalls } from "./tauriMock";

/** Select a Settings tab by its visible name ("General", "System", ...). */
export function openTab(name: string): void {
  fireEvent.click(screen.getByRole("tab", { name: new RegExp(`^${name}`) }));
}

/** Open the current tab's Advanced disclosure (closed by default). */
export function openAdvanced(): void {
  const toggle = screen.getByRole("button", { name: /^Advanced/ });
  if (toggle.getAttribute("aria-expanded") !== "true") fireEvent.click(toggle);
}

/** Every `update_settings_patch` payload sent so far, in order. */
export function patches(): Record<string, unknown>[] {
  return invokeCalls()
    .filter((c) => c.cmd === "update_settings_patch")
    .map((c) => (c.args as { patch: Record<string, unknown> }).patch);
}

export async function waitForPatch(match: Record<string, unknown>): Promise<void> {
  await waitFor(() => {
    const hit = patches().some((p) => Object.entries(match).every(([k, v]) => JSON.stringify(p[k]) === JSON.stringify(v)));
    if (!hit) throw new Error(`no update_settings_patch with ${JSON.stringify(match)}; saw ${JSON.stringify(patches())}`);
  });
}
