// Reads which hidden settings differ from the defaults, and resets them
// (spec section A, rule for INTERNAL-CONSTANT, and risk "Hidden non-default
// values"). The backend owns the list: `get_hidden_settings_diff` returns every
// Advanced or Internal field whose saved value is not the default, and
// `reset_hidden_settings` puts one scope back and returns the new full list.

import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";

import { errorMessage } from "../../../lib/errors";
import { useTauriEvent } from "../../../lib/useTauriEvent";
import { useWrites } from "../../../lib/writeGuard";

export type HiddenScope = "polish" | "settings";

export interface HiddenSettingDiff {
  field: string;
  visibility: "advanced" | "internal";
  scope: HiddenScope;
  current: unknown;
  default: unknown;
}

export function parseHiddenDiff(raw: unknown): HiddenSettingDiff[] {
  if (!Array.isArray(raw)) throw new Error("The app sent the hidden settings in a shape this screen does not understand.");
  return raw.filter(
    (row): row is HiddenSettingDiff =>
      typeof row === "object" &&
      row !== null &&
      typeof (row as HiddenSettingDiff).field === "string" &&
      ((row as HiddenSettingDiff).scope === "polish" || (row as HiddenSettingDiff).scope === "settings"),
  );
}

/** "polishMaxChangePercent" to "Polish max change percent", for the list of
 *  what differs. The backend sends wire keys, not labels. */
export function humanizeField(field: string): string {
  const words = field.replace(/([a-z0-9])([A-Z])/g, "$1 $2").toLowerCase();
  return words.charAt(0).toUpperCase() + words.slice(1);
}

export function hiddenCountLabel(n: number): string {
  return n === 1 ? "1 hidden setting differs from the defaults" : `${n} hidden settings differ from the defaults`;
}

export const RESET_WRITE = "reset-hidden-settings";

export interface HiddenSettingsModel {
  /** Rows in this scope only. */
  rows: HiddenSettingDiff[];
  status: "loading" | "ready" | "error";
  loadError: string | null;
  reload: () => void;
  pending: boolean;
  resetError: string | null;
  dismissResetError: () => void;
  /** Resets this scope. Optimistic: the rows clear at once and come back on failure. */
  reset: () => Promise<boolean>;
}

export function useHiddenSettings(scope: HiddenScope, active: boolean, onReset?: () => void): HiddenSettingsModel {
  const [all, setAll] = useState<HiddenSettingDiff[]>([]);
  const [status, setStatus] = useState<"loading" | "ready" | "error">("loading");
  const [loadError, setLoadError] = useState<string | null>(null);
  const [nonce, setNonce] = useState(0);
  const writes = useWrites();
  const seq = useRef(0);
  const latest = useRef(all);
  latest.current = all;
  const onResetRef = useRef(onReset);
  onResetRef.current = onReset;

  useEffect(() => {
    if (!active) return;
    const mine = ++seq.current;
    invoke<unknown>("get_hidden_settings_diff").then(
      (raw) => {
        if (mine !== seq.current) return;
        try {
          setAll(parseHiddenDiff(raw));
          setLoadError(null);
          setStatus("ready");
        } catch (e) {
          setLoadError(errorMessage(e));
          setStatus("error");
        }
      },
      (e) => {
        if (mine !== seq.current) return;
        setLoadError(errorMessage(e));
        setStatus("error");
      },
    );
  }, [active, nonce]);

  // Drop any read still in flight when the owner hides or unmounts.
  useEffect(() => () => {
    seq.current += 1;
  }, []);

  const reload = useCallback(() => setNonce((n) => n + 1), []);
  useTauriEvent("settings-changed", reload, active);

  const { run, clear } = writes;
  const reset = useCallback(async () => {
    const before = latest.current;
    // Optimistic: this scope's rows go at once. A read in flight is dropped so
    // it cannot paint the old rows back.
    seq.current += 1;
    setAll(before.filter((r) => r.scope !== scope));
    let reply: HiddenSettingDiff[] | null = null;
    const result = await run(RESET_WRITE, async () => {
      reply = parseHiddenDiff(await invoke<unknown>("reset_hidden_settings", { scope }));
    });
    if (result.ok && reply) {
      setAll(reply);
      setStatus("ready");
      onResetRef.current?.();
      return true;
    }
    // Rollback: the rows that were there come back, with the failure shown.
    setAll(before);
    return false;
  }, [run, scope]);

  return {
    rows: all.filter((r) => r.scope === scope),
    status,
    loadError,
    reload,
    pending: writes.busy(RESET_WRITE),
    resetError: writes.error(RESET_WRITE),
    dismissResetError: () => clear(RESET_WRITE),
    reset,
  };
}
