// Reads the four category rows and the two surface switches, and writes them
// with an optimistic choice that rolls back on a failed write. Same contract
// as the Cleanup tab's hook: honest load state, the active gate, and a reread
// on `settings-changed` and after every write.

import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";

import { errorMessage } from "../../../lib/errors";
import { useTauriEvent } from "../../../lib/useTauriEvent";
import { useWrites } from "../../../lib/writeGuard";

import { parseCategoriesView } from "./types";
import type { CategoryFlag, StyleCategoriesView, StyleCategory, StyleTone } from "./types";

export type LoadStatus = "loading" | "ready" | "error";

export const categoryKey = (c: StyleCategory) => `category:${c}`;
export const flagKey = (f: CategoryFlag) => `flag:${f}`;

interface Pending {
  tones: Partial<Record<StyleCategory, StyleTone>>;
  flags: Partial<Record<CategoryFlag, boolean>>;
}

export interface StyleCategoriesModel {
  status: LoadStatus;
  loadError: string | null;
  /** The saved view with in-flight choices laid over it. */
  view: StyleCategoriesView | null;
  busy: (key: string) => boolean;
  error: (key: string) => string | null;
  /** The value the last failed write tried to save, per key, for Retry. */
  failed: Partial<Record<string, StyleTone | boolean>>;
  reload: () => void;
  chooseTone: (category: StyleCategory, tone: StyleTone) => void;
  setFlag: (flag: CategoryFlag, value: boolean) => void;
  dismiss: (key: string) => void;
}

const EMPTY: Pending = { tones: {}, flags: {} };

function overlay(view: StyleCategoriesView | null, p: Pending): StyleCategoriesView | null {
  if (!view) return null;
  return {
    ...view,
    applyInBrowsers: p.flags.applyInBrowsers ?? view.applyInBrowsers,
    applyInAiChat: p.flags.applyInAiChat ?? view.applyInAiChat,
    categories: view.categories.map((row) => {
      const t = p.tones[row.category];
      return t === undefined ? row : { ...row, tone: t };
    }),
  };
}

export function useStyleCategories(active: boolean): StyleCategoriesModel {
  const [saved, setSaved] = useState<StyleCategoriesView | null>(null);
  const [status, setStatus] = useState<LoadStatus>("loading");
  const [loadError, setLoadError] = useState<string | null>(null);
  const [nonce, setNonce] = useState(0);
  const [pending, setPending] = useState<Pending>(EMPTY);
  const [failed, setFailed] = useState<Partial<Record<string, StyleTone | boolean>>>({});
  const writes = useWrites();
  // Only the newest read may land, so a read started before a write cannot
  // paint the old choice over the new one.
  const readSeq = useRef(0);
  const inFlight = useRef(new Set<string>());

  useEffect(() => {
    if (!active) return;
    const seq = ++readSeq.current;
    let alive = true;
    invoke<unknown>("get_style_categories").then(
      (raw) => {
        if (!alive || seq !== readSeq.current) return;
        try {
          setSaved(parseCategoriesView(raw));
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

  /** One write per key at a time; a second press on the same row waits for the first. */
  const write = useCallback(
    (key: string, value: StyleTone | boolean, apply: (p: Pending) => Pending, drop: (p: Pending) => Pending, call: () => Promise<unknown>) => {
      if (inFlight.current.has(key)) return;
      inFlight.current.add(key);
      setPending(apply);
      setFailed((f) => {
        if (!(key in f)) return f;
        const next = { ...f };
        delete next[key];
        return next;
      });
      let reply: StyleCategoriesView | null = null;
      void run(key, async () => {
        reply = parseCategoriesView(await call());
      }).then((result) => {
        inFlight.current.delete(key);
        // Rollback on failure is dropping the overlay: the row goes back to
        // the saved value and the error stays on screen.
        setPending(drop);
        if (result.ok && reply) {
          readSeq.current++;
          setSaved(reply);
        } else {
          setFailed((f) => ({ ...f, [key]: value }));
        }
        setNonce((n) => n + 1);
      });
    },
    [run],
  );

  const chooseTone = useCallback(
    (category: StyleCategory, tone: StyleTone) =>
      write(
        categoryKey(category),
        tone,
        (p) => ({ ...p, tones: { ...p.tones, [category]: tone } }),
        (p) => {
          const tones = { ...p.tones };
          delete tones[category];
          return { ...p, tones };
        },
        () => invoke<unknown>("set_category_style", { category, style: tone }),
      ),
    [write],
  );

  const setFlag = useCallback(
    (flag: CategoryFlag, value: boolean) =>
      write(
        flagKey(flag),
        value,
        (p) => ({ ...p, flags: { ...p.flags, [flag]: value } }),
        (p) => {
          const flags = { ...p.flags };
          delete flags[flag];
          return { ...p, flags };
        },
        () => invoke<unknown>("set_category_flag", { flag, value }),
      ),
    [write],
  );

  const dismiss = useCallback(
    (key: string) => {
      clear(key);
      setFailed((f) => {
        const next = { ...f };
        delete next[key];
        return next;
      });
    },
    [clear],
  );

  return {
    status,
    loadError,
    view: overlay(saved, pending),
    busy: writes.busy,
    error: writes.error,
    failed,
    reload,
    chooseTone,
    setFlag,
    dismiss,
  };
}
