import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useTauriEvent } from "./useTauriEvent";

export interface Permission {
  kind: string;
  state: "granted" | "denied" | "notDetermined" | "unsupported";
}

/** How often the UI re-reads permissions while one is still missing. */
export const PERMISSION_POLL_MS = 1000;

/** Permissions the user still has to act on. `unsupported` has nothing to grant. */
export function missingPermissions(perms: Permission[]): Permission[] {
  return perms.filter((p) => p.state !== "granted" && p.state !== "unsupported");
}

/**
 * Whether the permission step must be shown. An empty or not-yet-loaded list
 * is "unknown", never "missing": a slow TCC lookup must not trap a configured
 * user on a setup screen.
 */
export function needsPermissionStep(perms: Permission[] | null): boolean {
  return perms !== null && perms.length > 0 && missingPermissions(perms).length > 0;
}

/**
 * Launch-time rule: a user who finished onboarding earlier still lands on the
 * permission step when a required permission is missing (revoked, or reset by
 * a changed code signature on update). First-run users get the full flow
 * regardless, so this only decides the repair case.
 */
export function shouldShowPermissionRepair(
  onboardingDone: boolean,
  perms: Permission[] | null,
): boolean {
  return onboardingDone && needsPermissionStep(perms);
}

/**
 * Live permission state. Updates from the backend watcher's
 * `permissions-changed` event, and independently re-reads every second while
 * something is missing and whenever the window regains focus (the user is
 * coming back from System Settings), so it never depends on a restart.
 */
/** How long one permission read may take before the UI says so instead of
 * waiting forever. The backend caps its own work; this is the outer guard. */
export const PERMISSION_READ_TIMEOUT_MS = 8000;

/** Rejects when `promise` takes longer than `ms`, so a lost IPC reply cannot
 * leave the permission step on "Loading permissions…" for good. */
function withTimeout<T>(promise: Promise<T>, ms: number): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    const id = setTimeout(
      () => reject(new Error("The app did not answer in time.")),
      ms,
    );
    promise.then(
      (value) => {
        clearTimeout(id);
        resolve(value);
      },
      (error) => {
        clearTimeout(id);
        reject(error);
      },
    );
  });
}

export function usePermissions(): {
  permissions: Permission[] | null;
  error: string | null;
  refresh: () => void;
} {
  const [permissions, setPermissions] = useState<Permission[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(() => {
    withTimeout(invoke<Permission[]>("get_permissions"), PERMISSION_READ_TIMEOUT_MS)
      .then((next) => {
        setError(null);
        setPermissions(next);
      })
      .catch((e) => {
        console.error("get_permissions failed:", e);
        setError(String(e instanceof Error ? e.message : e));
      });
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  useTauriEvent<Permission[]>("permissions-changed", ({ payload }) => {
    if (Array.isArray(payload)) setPermissions(payload);
  });

  // Poll only once a first answer arrived: while the read is still pending, a
  // second one every second would pile up behind a slow accessibility check.
  const stillMissing =
    permissions !== null && (needsPermissionStep(permissions) || permissions.length === 0);
  useEffect(() => {
    if (!stillMissing) return;
    const id = setInterval(refresh, PERMISSION_POLL_MS);
    return () => clearInterval(id);
  }, [stillMissing, refresh]);

  useEffect(() => {
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, [refresh]);

  return { permissions, error, refresh };
}

/** Observable liveness of the dictation hotkey, matching the backend's
 * HotkeyStatus wire shape (camelCase). `active: null` means the binding has no
 * tap-level liveness signal and cannot be checked; `reason` carries the last
 * re-registration failure. */
export interface HotkeyStatus {
  active: boolean | null;
  binding: string;
  reason: string | null;
}

/** Reads hotkey liveness once on mount and keeps it fresh from the backend's
 * `hotkey-status` push (emitted on liveness changes and after re-registration). */
export function useHotkeyStatus(): HotkeyStatus | null {
  const [status, setStatus] = useState<HotkeyStatus | null>(null);

  const refresh = useCallback(() => {
    invoke<HotkeyStatus>("hotkey_status")
      .then(setStatus)
      .catch((e) => console.error("hotkey_status failed:", e));
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  useTauriEvent<HotkeyStatus>("hotkey-status", ({ payload }) => {
    setStatus(payload);
  });

  return status;
}
