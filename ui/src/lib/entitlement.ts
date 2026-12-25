// Teletype Pro state, from the Rust side.
//
// One rule: a failure here must never look like a payment problem and must
// never block the app. If the command errors, we show Free and keep going.

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { openExternal } from "./dialogs";
import { errorMessage } from "./errors";

export type Tier = "free" | "pro" | "pro_cloud";
export type EntitlementStatus = "free" | "active" | "grace" | "expired" | "unverifiable";

export interface Entitlement {
  tier: Tier;
  status: EntitlementStatus;
  daysLeft: number;
  paidThrough: number;
  grantedTier: Tier;
  evaluatedAt: number;
}

export interface Plan {
  id: string;
  name: string;
  tagline: string;
  monthlyCents: number;
  yearlyCents: number;
  highlights: string[];
  recommended: boolean;
}

const FREE: Entitlement = {
  tier: "free",
  status: "free",
  daysLeft: 0,
  paidThrough: 0,
  grantedTier: "free",
  evaluatedAt: 0,
};

/** `$2.99`: cents to a price with a bare decimal, no trailing `.00`. */
export function formatCents(cents: number): string {
  const dollars = cents / 100;
  return `$${Number.isInteger(dollars) ? dollars : dollars.toFixed(2)}`;
}

/** Yearly saving as a whole percent, e.g. 33. `0` when there is no saving. */
export function yearlySaving(plan: Plan): number {
  const full = plan.monthlyCents * 12;
  if (full <= 0 || plan.yearlyCents >= full) return 0;
  return Math.round((1 - plan.yearlyCents / full) * 100);
}

/** `2027-01-14` in the user's locale, or `""` for 0. */
export function formatPaidThrough(unixSeconds: number): string {
  if (!unixSeconds) return "";
  return new Date(unixSeconds * 1000).toLocaleDateString(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
}

export function isPro(entitlement: Entitlement): boolean {
  return entitlement.tier !== "free";
}

/** Load entitlement and plans once, with a manual refresh. */
export function useEntitlement(): {
  entitlement: Entitlement;
  plans: Plan[];
  loading: boolean;
  refresh: () => void;
} {
  const [entitlement, setEntitlement] = useState<Entitlement>(FREE);
  const [plans, setPlans] = useState<Plan[]>([]);
  const [loading, setLoading] = useState(true);
  const [nonce, setNonce] = useState(0);

  const refresh = useCallback(() => setNonce((n) => n + 1), []);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    Promise.all([
      invoke<Entitlement>("get_entitlement"),
      invoke<Plan[]>("get_pro_plans"),
    ])
      .then(([next, nextPlans]) => {
        if (!alive) return;
        setEntitlement(next ?? FREE);
        setPlans(nextPlans ?? []);
      })
      .catch((err) => {
        // Never surface this as a payment failure: the app keeps working.
        console.warn("entitlement load failed:", errorMessage(err));
        if (!alive) return;
        setEntitlement(FREE);
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [nonce]);

  return { entitlement, plans, loading, refresh };
}

/** Open the hosted checkout for `planId` in the system browser. */
export async function startCheckout(planId: string): Promise<void> {
  const url = await invoke<string>("start_pro_checkout", { plan: planId });
  await openExternal(url);
}
