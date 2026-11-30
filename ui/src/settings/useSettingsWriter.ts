// The Settings screen's single read and write path.
//
// Every write goes through `update_settings_patch`, which applies only the keys
// it is given, so a stale copy on this screen can never revert a field another
// screen changed in the meantime (spec finding F7, the B8 lost-update bug).
//
// The backend patch carries every `Settings` field and rejects an unknown key
// with E_REQUEST, so there is no whole-document fallback: a key it does not
// know is a bug to fix, not a reason to rewrite the whole file.
//
// The copy follows `settings-changed`, so a change saved elsewhere (another
// screen, the tray, "Reset hidden settings") shows here too. A read that would
// land over a write still in flight is dropped; the write's own event brings
// a fresh one.

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTauriEvent } from "../lib/useTauriEvent";
import { useWrites, type WriteResult } from "../lib/writeGuard";
import { errorMessage } from "../lib/errors";
import type { Settings } from "../screens/SettingsScreen";

export type SettingsPatch = Partial<Settings> & Record<string, unknown>;

/** The keys whose value differs between two copies of the settings. Used to
 *  turn an embedded editor's "here is the whole object" callback into a patch. */
export function diffSettings(prev: Settings, next: Settings): SettingsPatch {
  const out: SettingsPatch = {};
  const a = prev as unknown as Record<string, unknown>;
  const b = next as unknown as Record<string, unknown>;
  for (const key of Object.keys(b)) {
    if (JSON.stringify(a[key]) !== JSON.stringify(b[key])) out[key] = b[key];
  }
  return out;
}

async function persist(patch: SettingsPatch): Promise<void> {
  await invoke("update_settings_patch", { patch });
}

export interface SettingsWriter {
  settings: Settings | null;
  loadError: string | null;
  /** Re-read after a failed load. */
  reload: () => void;
  /** The last rejected write, shown under the header until dismissed. */
  saveError: string | null;
  dismissError: () => void;
  /** Optimistic write of a partial update; reverts only the written keys on
   *  failure. */
  write: (patch: SettingsPatch) => Promise<WriteResult>;
  /** Local-only update, for values a dedicated command persists (theme,
   *  app icon). */
  setLocal: (patch: SettingsPatch) => void;
  /** Reports a failure from a dedicated command in the same banner. */
  reportError: (message: string) => void;
  busy: (key: string) => boolean;
}

export function useSettingsWriter(): SettingsWriter {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [saveError, setSaveError] = useState<string | null>(null);
  const writes = useWrites();
  // The latest copy, read by `write` so two quick writes each revert to the
  // value they actually replaced.
  const latest = useRef<Settings | null>(null);
  latest.current = settings;

  const epoch = useRef(0);
  const inFlight = useRef(0);

  const [nonce, setNonce] = useState(0);
  useEffect(() => {
    let alive = true;
    const startedAt = epoch.current;
    setLoadError(null);
    invoke<Settings>("get_settings")
      .then((s) => {
        if (!alive || startedAt !== epoch.current || inFlight.current > 0) return;
        setSettings(s);
      })
      .catch((e) => {
        console.error("[teletype] get_settings failed:", e);
        if (alive) setLoadError(errorMessage(e));
      });
    return () => {
      alive = false;
    };
  }, [nonce]);
  const reload = useCallback(() => setNonce((n) => n + 1), []);
  useTauriEvent("settings-changed", reload);

  const setLocal = useCallback((patch: SettingsPatch) => {
    setSettings((s) => (s ? ({ ...s, ...patch } as Settings) : s));
  }, []);

  const { run } = writes;
  const write = useCallback(
    async (patch: SettingsPatch): Promise<WriteResult> => {
      const current = latest.current;
      if (!current) return { ok: false, error: "Settings are still loading." };
      const keys = Object.keys(patch);
      if (keys.length === 0) return { ok: true };
      const before: SettingsPatch = {};
      const source = current as unknown as Record<string, unknown>;
      for (const k of keys) before[k] = source[k];
      setSettings((s) => (s ? ({ ...s, ...patch } as Settings) : s));
      setSaveError(null);
      epoch.current += 1;
      inFlight.current += 1;
      const result = await run(keys.join(","), () => persist(patch));
      inFlight.current -= 1;
      if (!result.ok) {
        setSettings((s) => (s ? ({ ...s, ...before } as Settings) : s));
        setSaveError(result.error);
      }
      return result;
    },
    [run],
  );

  return {
    settings,
    loadError,
    reload,
    saveError,
    dismissError: () => setSaveError(null),
    write,
    setLocal,
    reportError: setSaveError,
    busy: writes.busy,
  };
}
