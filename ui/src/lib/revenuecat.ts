// RevenueCat billing, inside the app's own webview.
//
// The whole reason this lives in the UI: RevenueCat's Web SDK needs only the
// **public** web key (`rcb_...`) and it renders the checkout into an element we
// hand it. So there is no server between the user and their subscription.
//
// Rules:
// - Billing off (no key) is normal, not an error. The screen then shows Free
//   and the cached grant, and nothing here is even loaded.
// - The SDK is imported lazily, so a Free user never downloads it.
// - A cancelled checkout is not a failure. Only a real error reaches the user.
//
// What this cannot do: prove the subscription to a third party. The gate is
// local. A user who edits the cache can unlock Pro, which is the accepted
// trade for shipping the code and keeping the app local-first.

import type { CustomerInfo } from "@revenuecat/purchases-js";
import { errorMessage } from "./errors";

/** What Rust reports about billing setup. */
export interface BillingConfig {
  configured: boolean;
  webApiKey: string;
  appUserId: string;
  entitlementId: string;
  cloudEntitlementId: string;
}

export type Billing = "yearly" | "monthly";
export type StoreTier = "free" | "pro" | "pro_cloud";

/** RevenueCat package identifier for a plan and billing period. */
export function packageId(planId: string, billing: Billing): string {
  return `${planId}_${billing}`;
}

/** A cancelled checkout arrives as `errorCode === 1`; it is not an error. */
function isCancelled(err: unknown): boolean {
  const code = (err as { errorCode?: number })?.errorCode;
  return code === 1;
}

type Client = import("@revenuecat/purchases-js").Purchases;

let clientPromise: Promise<Client | null> | null = null;

/** Configure the SDK once. Returns null when billing is not set up. */
async function client(config: BillingConfig): Promise<Client | null> {
  if (!config.configured) return null;
  clientPromise ??= (async () => {
    const { Purchases } = await import("@revenuecat/purchases-js");
    return Purchases.configure({
      apiKey: config.webApiKey,
      appUserId: config.appUserId,
    });
  })();
  return clientPromise;
}

/** The tier a `CustomerInfo` proves. `cloud` implies `pro`. */
export function tierFrom(info: CustomerInfo, config: BillingConfig): StoreTier {
  const active = info?.entitlements?.active ?? {};
  if (config.cloudEntitlementId && active[config.cloudEntitlementId]) return "pro_cloud";
  if (config.entitlementId && active[config.entitlementId]) return "pro";
  return "free";
}

/**
 * Ask RevenueCat what this install has, from its local cache, refreshing in the
 * background. `null` means "billing is off, ask the cached grant instead".
 */
export async function readStoreTier(config: BillingConfig): Promise<StoreTier | null> {
  const purchases = await client(config);
  if (!purchases) return null;
  try {
    return tierFrom(await purchases.getCustomerInfo(), config);
  } catch (err) {
    // Offline, or the service is down. Say "unknown" so the caller keeps the
    // last known state instead of dropping the user to Free.
    console.warn("RevenueCat read failed:", errorMessage(err));
    return null;
  }
}

/**
 * Run a checkout for one plan inside `htmlTarget`.
 *
 * The SDK draws its checkout form into that element, so the user never leaves
 * the app. Resolves with the new tier; a cancel resolves with `null`.
 */
export async function buy(
  planId: string,
  billing: Billing,
  config: BillingConfig,
  htmlTarget?: HTMLElement,
): Promise<StoreTier | null> {
  const purchases = await client(config);
  if (!purchases) throw new Error("Billing is not set up in this build.");

  const offerings = await purchases.getOfferings();
  const current = offerings.current;
  const wanted = packageId(planId, billing);
  const pkg =
    current?.packagesById?.[wanted] ??
    current?.availablePackages?.find((p) => p.identifier === wanted);

  if (!pkg) {
    throw new Error(`This plan is not for sale right now (${wanted}).`);
  }

  try {
    const result = await purchases.purchase({ rcPackage: pkg, htmlTarget });
    return tierFrom(result.customerInfo, config);
  } catch (err) {
    if (isCancelled(err)) return null;
    throw new Error(errorMessage(err));
  }
}

/** Reset the configured client. Tests only; production configures once. */
export function __resetRevenueCatForTests(): void {
  clientPromise = null;
}

/**
 * Open the subscriber's billing portal (change card, cancel, etc.) using
 * RevenueCat's own management URL, not a teletype.app page. Returns true when
 * a portal URL was opened. Returns false when billing is off or RevenueCat has
 * no portal URL, so the caller can fall back to the browser flow.
 */
export async function openManagePortal(config: BillingConfig): Promise<boolean> {
  const purchases = await client(config);
  if (!purchases) return false;
  try {
    const info = await purchases.getCustomerInfo();
    const url = info?.managementURL;
    if (url) {
      const { openExternal } = await import("./dialogs");
      await openExternal(url);
      return true;
    }
  } catch (err) {
    console.warn("RevenueCat manage portal read failed:", errorMessage(err));
  }
  return false;
}
