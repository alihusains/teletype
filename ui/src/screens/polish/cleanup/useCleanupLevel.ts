// Reads the Cleanup level and writes a new one, with an honest load state,
// an optimistic choice that rolls back on a failed write, and the active gate.

import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useRef, useState } from "react";

import { errorMessage } from "../../../lib/errors";
import { useTauriEvent } from "../../../lib/useTauriEvent";
import { useWrites } from "../../../lib/writeGuard";

import { isLevelState, parseCleanupInfo } from "./levels";
import type { CleanupInfo, CleanupLevel, CleanupLevelState } from "./levels";

export type LoadStatus = "loading" | "ready" | "error";

export const LEVEL_WRITE = "cleanup-level";

export interface CleanupLevelModel {
  status: LoadStatus;
  loadError: string | null;
  info: CleanupInfo | null;
  /** What the control shows: the in-flight choice, else the saved level. */
  shown: CleanupLevelState | null;
  pending: boolean;
  writeError: string | null;
  /** The level the last failed write tried to save, for Retry. */
  failedLevel: CleanupLevel | null;
  reload: () => void;
  choose: (level: CleanupLevel) => void;
  dismissError: () => void;
}

/**
 * `active` false means the tab is hidden: no read, no event subscription.
 * Each time it turns true the level is read again, because a change made on
 * another screen while this one was hidden sent no event we listened to.
 */
export function useCleanupLevel(active: boolean): CleanupLevelModel {
  const [info, setInfo] = useState<CleanupInfo | null>(null);
  const [status, setStatus] = useState<LoadStatus>("loading");
  const [loadError, setLoadError] = useState<string | null>(null);
  const [nonce, setNonce] = useState(0);
  const [optimistic, setOptimistic] = useState<CleanupLevel | null>(null);
  const [failedLevel, setFailedLevel] = useState<CleanupLevel | null>(null);
  const writes = useWrites();
  // Only the newest read may land, so a slow read started before a write
  // cannot paint the old level over the new one.
  const readSeq = useRef(0);
  const inFlight = useRef(false);

  useEffect(() => {
    if (!active) return;
    const seq = ++readSeq.current;
    let alive = true;
    invoke<unknown>("get_cleanup_info").then(
      (raw) => {
        if (!alive || seq !== readSeq.current) return;
        try {
          setInfo(parseCleanupInfo(raw));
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
      }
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
  const choose = useCallback(
    (level: CleanupLevel) => {
      // One write at a time: the radio stays on the in-flight choice, so a
      // second press cannot interleave two writes and roll back the wrong one.
      if (inFlight.current) return;
      inFlight.current = true;
      setOptimistic(level);
      setFailedLevel(null);
      let saved: CleanupLevelState | null = null;
      void run(LEVEL_WRITE, async () => {
        const reply = await invoke<unknown>("set_cleanup_level", { level });
        if (!isLevelState(reply)) throw new Error("The app did not confirm the new level.");
        saved = reply;
      }).then((result) => {
        inFlight.current = false;
        setOptimistic(null);
        if (result.ok && saved) {
          const next = saved;
          setInfo((prev) => (prev ? { ...prev, level: next } : prev));
        } else {
          // Rollback: the optimistic choice is dropped, so the control goes
          // back to the saved level, and the failure stays on screen.
          setFailedLevel(level);
        }
        setNonce((n) => n + 1);
      });
    },
    [run]
  );

  const dismissError = useCallback(() => {
    clear(LEVEL_WRITE);
    setFailedLevel(null);
  }, [clear]);

  return {
    status,
    loadError,
    info,
    shown: optimistic ?? info?.level ?? null,
    pending: writes.busy(LEVEL_WRITE),
    writeError: writes.error(LEVEL_WRITE),
    failedLevel,
    reload,
    choose,
    dismissError,
  };
}
