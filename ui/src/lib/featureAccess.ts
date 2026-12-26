// Which gated features this install may use, straight from Rust.
//
// The rule this file exists to keep: a screen asks about one feature by name
// and never compares tiers itself. The tier table lives in
// `crates/teletype-entitlements`, and `get_feature_access` applies it, so the
// UI cannot drift from the backend.
//
// Fail closed. If the command errors, every gate reads locked. A paying user
// who hits that sees a plan panel once, and the next successful read clears
// it; a Free user never sees a paid feature by accident.

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage } from "./errors";

export type TierName = "free" | "pro" | "pro_cloud";

export interface FeatureAccess {
  tier: TierName;
  status: "free" | "active" | "grace" | "expired" | "unverifiable";
  /** Feature wire name to allowed. A missing key means locked. */
  allowed: Record<string, boolean>;
}

const NOTHING: FeatureAccess = { tier: "free", status: "free", allowed: {} };

/** Names used by the UI gates. They match `Feature::name()` in Rust. */
export const FEATURES = {
  commandMode: "command_mode",
  learningLoop: "learning_loop",
  stylePerApp: "style_per_app_routing",
  premiumPolish: "polish_local_premium",
  cloudPolish: "cloud_polish",
} as const;

export function useFeatureAccess(
  /** When false, the read is deferred. A hidden tab must not call Rust (the
   *  Style tab's "reads nothing while inactive" contract depends on this). */
  enabled = true,
): {
  access: FeatureAccess;
  /** True only when Rust says this feature is on. */
  allowed: (feature: string) => boolean;
  /** True until the first answer arrives, so a gate does not flash. */
  loading: boolean;
  refresh: () => void;
} {
  const [access, setAccess] = useState<FeatureAccess>(NOTHING);
  const [loading, setLoading] = useState(true);
  const [nonce, setNonce] = useState(0);

  const refresh = useCallback(() => setNonce((n) => n + 1), []);

  useEffect(() => {
    if (!enabled) return;
    let alive = true;
    setLoading(true);
    invoke<FeatureAccess>("get_feature_access")
      .then((next) => {
        if (alive) setAccess(next ?? NOTHING);
      })
      .catch((err) => {
        console.warn("feature access failed:", errorMessage(err));
        if (alive) setAccess(NOTHING);
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [nonce, enabled]);

  const allowed = useCallback((feature: string) => access.allowed?.[feature] === true, [access]);

  return { access, allowed, loading, refresh };
}
