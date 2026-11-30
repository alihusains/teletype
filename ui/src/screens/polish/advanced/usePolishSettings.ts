// The Polish screen's read and write path for its `Settings` fields (spec P2-6).
//
// Every write goes through `update_settings_patch` with only the keys it
// changes, so this screen can never revert a field another screen saved (spec
// finding F7). Each write is optimistic, rolls back on failure, and leaves its
// error on the row that made it. Reads honour the active gate: nothing is read
// and no event is heard while the screen is hidden, and each time it is shown
// again the fields are read fresh.

import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";

import { errorMessage } from "../../../lib/errors";
import { useTauriEvent } from "../../../lib/useTauriEvent";
import { useWrites, type WriteResult } from "../../../lib/writeGuard";
import { DEFAULT_RULES } from "../types";
import type { ListStyle, PolishInstruction } from "../types";

export interface PolishSettingsValues {
  autoApplyTransform: boolean;
  fillerWords: string[];
  polishMaxChangePercent: number;
  polishAppProfiles: Record<string, string>;
  polishRules: Record<string, boolean>;
  listStyle: ListStyle;
  polishCustomInstructions: PolishInstruction[];
  polishPromptOverride: string | null;
  polishProfile: string;
}

export type PolishSettingsKey = keyof PolishSettingsValues;
export type PolishSettingsPatch = Partial<PolishSettingsValues>;

export const DEFAULT_POLISH_SETTINGS: PolishSettingsValues = {
  autoApplyTransform: true,
  fillerWords: [],
  polishMaxChangePercent: 40,
  polishAppProfiles: {},
  polishRules: { ...DEFAULT_RULES },
  listStyle: "bullets",
  polishCustomInstructions: [],
  polishPromptOverride: null,
  polishProfile: "natural",
};

const isRecord = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);

/** Reads the fields this screen owns out of a `get_settings` reply. A missing
 *  or malformed field keeps the shipped default instead of breaking the tab. */
export function parsePolishSettings(raw: unknown): PolishSettingsValues {
  if (!isRecord(raw)) throw new Error("The app sent settings in a shape this screen does not understand.");
  const d = DEFAULT_POLISH_SETTINGS;
  const rules = isRecord(raw.polishRules) ? (raw.polishRules as Record<string, boolean>) : {};
  const profiles = isRecord(raw.polishAppProfiles) ? (raw.polishAppProfiles as Record<string, string>) : {};
  return {
    autoApplyTransform: typeof raw.autoApplyTransform === "boolean" ? raw.autoApplyTransform : d.autoApplyTransform,
    fillerWords: Array.isArray(raw.fillerWords)
      ? raw.fillerWords.filter((w): w is string => typeof w === "string")
      : d.fillerWords,
    polishMaxChangePercent:
      typeof raw.polishMaxChangePercent === "number" ? raw.polishMaxChangePercent : d.polishMaxChangePercent,
    polishAppProfiles: { ...profiles },
    polishRules: { ...d.polishRules, ...rules },
    listStyle: raw.listStyle === "numbered" ? "numbered" : "bullets",
    polishCustomInstructions: Array.isArray(raw.polishCustomInstructions)
      ? (raw.polishCustomInstructions as PolishInstruction[])
      : d.polishCustomInstructions,
    polishPromptOverride: typeof raw.polishPromptOverride === "string" ? raw.polishPromptOverride : null,
    polishProfile: typeof raw.polishProfile === "string" ? raw.polishProfile : d.polishProfile,
  };
}

export type LoadStatus = "loading" | "ready" | "error";

export interface PolishSettingsModel {
  values: PolishSettingsValues;
  status: LoadStatus;
  loadError: string | null;
  reload: () => void;
  /** Optimistic patch write under `key`. Never throws. */
  write: (key: string, patch: PolishSettingsPatch) => Promise<WriteResult>;
  busy: (key: string) => boolean;
  error: (key: string) => string | null;
  clearError: (key: string) => void;
}

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

export function usePolishSettings(active: boolean): PolishSettingsModel {
  const [values, setValues] = useState<PolishSettingsValues>(DEFAULT_POLISH_SETTINGS);
  const [status, setStatus] = useState<LoadStatus>("loading");
  const [loadError, setLoadError] = useState<string | null>(null);
  const [nonce, setNonce] = useState(0);
  const writes = useWrites();
  const latest = useRef(values);
  latest.current = values;
  // A read that started before a write, or lands while one is in flight, would
  // paint the old value over the optimistic one. Such a read is dropped; the
  // write's own settings-changed event brings a fresh one.
  const epoch = useRef(0);
  const inFlight = useRef(0);

  useEffect(() => {
    if (!active) return;
    let alive = true;
    const startedAt = epoch.current;
    invoke<unknown>("get_settings").then(
      (raw) => {
        if (!alive || startedAt !== epoch.current || inFlight.current > 0) return;
        try {
          setValues(parsePolishSettings(raw));
          setLoadError(null);
          setStatus("ready");
        } catch (e) {
          setLoadError(errorMessage(e));
          setStatus("error");
        }
      },
      (e) => {
        if (!alive) return;
        setLoadError(errorMessage(e));
        setStatus("error");
      },
    );
    return () => {
      alive = false;
    };
  }, [active, nonce]);

  const reload = useCallback(() => setNonce((n) => n + 1), []);
  useTauriEvent("settings-changed", reload, active);

  const { run } = writes;
  const write = useCallback(
    async (key: string, patch: PolishSettingsPatch): Promise<WriteResult> => {
      const keys = Object.keys(patch) as PolishSettingsKey[];
      if (keys.length === 0) return { ok: true };
      const before: PolishSettingsPatch = {};
      for (const k of keys) (before as Record<string, unknown>)[k] = latest.current[k];
      setValues((v) => ({ ...v, ...patch }));
      epoch.current += 1;
      inFlight.current += 1;
      const result = await run(key, () => invoke("update_settings_patch", { patch }));
      inFlight.current -= 1;
      if (!result.ok) {
        // Roll back only the keys still showing this write's value, so a
        // newer write to the same key is not undone by an older failure.
        setValues((v) => {
          const next = { ...v } as Record<string, unknown>;
          for (const k of keys) {
            if (same(next[k], patch[k])) next[k] = before[k];
          }
          return next as unknown as PolishSettingsValues;
        });
      }
      return result;
    },
    [run],
  );

  return {
    values,
    status,
    loadError,
    reload,
    write,
    busy: writes.busy,
    error: writes.error,
    clearError: writes.clear,
  };
}
