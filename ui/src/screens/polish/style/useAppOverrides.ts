// Per-app style overrides ("Different for one app"), plus the apps the user
// has dictated into, which is what "Add an app" offers. Every write is
// optimistic and rolls back on failure, with the error kept on screen.
//
// App keys: the backend matches an override against the app's bundle id and
// then its display name (`style_category::resolve_take_style`), lowercased. A
// dictation's history entry records the display name, so the picker offers
// names from `list_dictation_history`, the same history the Insights app card
// counts. No bundle-id text box.

import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";

import { errorMessage } from "../../../lib/errors";
import { useTauriEvent } from "../../../lib/useTauriEvent";
import { useWrites } from "../../../lib/writeGuard";

import { parseOverrides } from "./types";
import type { AppStyleOverride, StyleTone } from "./types";
import { labelForTone } from "./types";

export type LoadStatus = "loading" | "ready" | "error";
export const ADD_KEY = "app-add";
export const appKeyOf = (key: string) => `app:${key}`;

/** Apps that never get a style (owner decision), so the picker leaves them out. */
const NO_STYLE_APP_TYPES = new Set(["coding", "terminal"]);

export interface DictatedApp {
  /** What the user sees, as history recorded it. */
  name: string;
  /** The override key: the lowercased name. */
  key: string;
  count: number;
}

export interface DictatedApps {
  status: "idle" | LoadStatus;
  error: string | null;
  apps: DictatedApp[];
}

interface HistoryRow {
  appName?: unknown;
  appType?: unknown;
}

/** Distinct apps from history, most used first. Code editors and terminals are dropped. */
export function dictatedAppsFrom(rows: unknown): DictatedApp[] {
  if (!Array.isArray(rows)) throw new Error("The app sent a dictation history this version cannot read.");
  const byKey = new Map<string, DictatedApp>();
  for (const row of rows as HistoryRow[]) {
    const name = typeof row?.appName === "string" ? row.appName.trim() : "";
    if (!name) continue;
    const type = typeof row.appType === "string" ? row.appType.toLowerCase() : "";
    if (NO_STYLE_APP_TYPES.has(type)) continue;
    const key = name.toLowerCase();
    const prev = byKey.get(key);
    byKey.set(key, prev ? { ...prev, count: prev.count + 1 } : { name, key, count: 1 });
  }
  return [...byKey.values()].sort((a, b) => b.count - a.count || a.name.localeCompare(b.name));
}

export interface AppOverridesModel {
  status: LoadStatus;
  loadError: string | null;
  overrides: AppStyleOverride[];
  reload: () => void;
  busy: (key: string) => boolean;
  error: (key: string) => string | null;
  dismiss: (key: string) => void;
  setStyle: (appKey: string, tone: StyleTone) => void;
  add: (appKey: string, tone: StyleTone) => void;
  remove: (appKey: string) => void;
  dictated: DictatedApps;
  loadDictated: () => void;
}

const asOverride = (appKey: string, tone: StyleTone): AppStyleOverride => ({
  appKey,
  styleId: "",
  tone,
  styleName: labelForTone(tone),
});

export function useAppOverrides(active: boolean): AppOverridesModel {
  const [saved, setSaved] = useState<AppStyleOverride[] | null>(null);
  const [status, setStatus] = useState<LoadStatus>("loading");
  const [loadError, setLoadError] = useState<string | null>(null);
  const [nonce, setNonce] = useState(0);
  const [dictated, setDictated] = useState<DictatedApps>({ status: "idle", error: null, apps: [] });
  const writes = useWrites();
  const readSeq = useRef(0);
  const inFlight = useRef(new Set<string>());
  // The list as last rendered, so a failed write can put exactly that back.
  const savedRef = useRef(saved);
  savedRef.current = saved;

  useEffect(() => {
    if (!active) return;
    const seq = ++readSeq.current;
    let alive = true;
    invoke<unknown>("list_app_style_overrides").then(
      (raw) => {
        if (!alive || seq !== readSeq.current) return;
        try {
          setSaved(parseOverrides(raw));
          setLoadError(null);
          setStatus("ready");
        } catch (e) {
          setLoadError(errorMessage(e));
          setStatus("error");
        }
      },
      (e) => {
        if (!alive || seq !== readSeq.current) return;
        setLoadError(errorMessage(e));
        setStatus("error");
      },
    );
    return () => {
      alive = false;
    };
  }, [active, nonce]);

  const reload = useCallback(() => {
    setStatus((s) => (s === "error" ? "loading" : s));
    setNonce((n) => n + 1);
  }, []);
  useTauriEvent("settings-changed", reload, active);

  const { run, clear } = writes;

  const write = useCallback(
    (key: string, optimistic: (list: AppStyleOverride[]) => AppStyleOverride[], call: () => Promise<unknown>) => {
      if (inFlight.current.has(key)) return;
      inFlight.current.add(key);
      const before = savedRef.current;
      setSaved(optimistic(before ?? []));
      let reply: AppStyleOverride[] | null = null;
      void run(key, async () => {
        reply = parseOverrides(await call());
      }).then((result) => {
        inFlight.current.delete(key);
        readSeq.current++;
        if (result.ok && reply) setSaved(reply);
        else setSaved(before);
        setNonce((n) => n + 1);
      });
    },
    [run],
  );

  const setStyle = useCallback(
    (appKey: string, tone: StyleTone) =>
      write(
        appKeyOf(appKey),
        (list) => list.map((o) => (o.appKey === appKey ? { ...o, tone, styleName: labelForTone(tone) } : o)),
        () => invoke<unknown>("set_app_style", { appKey, style: tone }),
      ),
    [write],
  );

  const add = useCallback(
    (appKey: string, tone: StyleTone) =>
      write(
        ADD_KEY,
        (list) => [...list.filter((o) => o.appKey !== appKey), asOverride(appKey, tone)].sort((a, b) => a.appKey.localeCompare(b.appKey)),
        () => invoke<unknown>("set_app_style", { appKey, style: tone }),
      ),
    [write],
  );

  const remove = useCallback(
    (appKey: string) =>
      write(
        appKeyOf(appKey),
        (list) => list.filter((o) => o.appKey !== appKey),
        () => invoke<unknown>("remove_app_style_override", { appKey }),
      ),
    [write],
  );

  const loadDictated = useCallback(() => {
    setDictated((d) => ({ ...d, status: "loading", error: null }));
    invoke<unknown>("list_dictation_history").then(
      (rows) => {
        try {
          setDictated({ status: "ready", error: null, apps: dictatedAppsFrom(rows) });
        } catch (e) {
          setDictated({ status: "error", error: errorMessage(e), apps: [] });
        }
      },
      (e) => setDictated({ status: "error", error: errorMessage(e), apps: [] }),
    );
  }, []);

  return {
    status,
    loadError,
    overrides: saved ?? [],
    reload,
    busy: writes.busy,
    error: writes.error,
    dismiss: clear,
    setStyle,
    add,
    remove,
    dictated,
    loadDictated,
  };
}
