// The Teletype Pro paywall, as a settings section.
//
// Design rules, chosen to keep it elegant and honest:
// - One hero line that says what is true right now, in the user's words.
// - Two cards, yearly billing selected by default, because yearly is the price
//   we actually want and the saving is real (33%).
// - Free is never framed as a trial. The footnote says what Free keeps.
// - No countdown, no fake scarcity, no dark pattern: the cross is "Not now",
//   and it is the same size as every other secondary button.
//
// All prices come from Rust (`get_pro_plans`), so the UI cannot invent one.

import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage } from "../lib/errors";
import {
  formatCents,
  formatPaidThrough,
  isPro,
  startCheckout,
  useEntitlement,
  yearlySaving,
  type Entitlement,
  type Plan,
} from "../lib/entitlement";
import { buy, openManagePortal, readStoreTier, type BillingConfig, type StoreTier } from "../lib/revenuecat";
import { Chip, Row, Section, SecondaryButton } from "./primitives";

type Billing = "yearly" | "monthly";

const STATE_LINE: Record<string, (e: Entitlement) => string> = {
  free: () => "You are on Free. Dictation, cleanup, the dictionary and AutoText stay free.",
  active: (e) =>
    e.paidThrough
      ? `Pro is active. Renews ${formatPaidThrough(e.paidThrough)}.`
      : "Pro is active.",
  grace: (e) =>
    `Pro is active. Last check was offline; ${e.daysLeft} day${
      e.daysLeft === 1 ? "" : "s"
    } left before it pauses.`,
  expired: (e) =>
    e.paidThrough
      ? `Pro ended on ${formatPaidThrough(e.paidThrough)}. Free features still work.`
      : "Pro ended. Free features still work.",
  unverifiable: () =>
    "We could not check your subscription, because this device's clock looks wrong. Free features work.",
};

/** Wait for the next paint, so a style change is on screen before we read it. */
function nextFrame(): Promise<void> {
  return new Promise((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
  });
}

export function ProSection() {
  const { entitlement, plans, refresh } = useEntitlement();
  const [billing, setBilling] = useState<Billing>("yearly");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Billing setup comes from Rust. When it is off, the section behaves as it
  // always has: the cached grant decides, and nothing here loads the SDK.
  const [billingConfig, setBillingConfig] = useState<BillingConfig | null>(null);
  const [storeTier, setStoreTier] = useState<StoreTier | null>(null);
  // Until Rust says whether billing is set up, the plan buttons are dead: a
  // click in that first moment used to fall through to the browser checkout,
  // which is not where the user is paying.
  const billingReady = billingConfig !== null;
  // RevenueCat draws its checkout form into this element, so the purchase
  // happens inside the app instead of a browser tab.
  const checkoutRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    let alive = true;
    invoke<BillingConfig>("get_billing_config")
      .then((config) => {
        if (alive) setBillingConfig(config);
      })
      .catch(() => {
        // Billing setup unknown: behave as off, never block the screen. A
        // sentinel (not null) means "we know it is off", so the plan buttons
        // stay usable and fall back to the browser checkout; null means "still
        // loading", which keeps them disabled for that one moment.
        if (alive) setBillingConfig({ configured: false, webApiKey: "", appUserId: "", entitlementId: "", cloudEntitlementId: "" });
      });
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    if (!billingConfig?.configured) return;
    let alive = true;
    readStoreTier(billingConfig).then((tier) => {
      if (alive && tier) setStoreTier(tier);
    });
    return () => {
      alive = false;
    };
  }, [billingConfig]);

  // The store answer wins when it exists, because it is the source of truth
  // for a web purchase; the cached grant covers offline and unconfigured runs.
  const tier = storeTier ?? entitlement.tier;
  const pro = storeTier ? storeTier !== "free" : isPro(entitlement);
  const cachedLine = (STATE_LINE[entitlement.status] ?? STATE_LINE.free)(entitlement);
  const stateLine =
    storeTier && storeTier !== "free" && entitlement.status === "free"
      ? "Pro is active."
      : cachedLine;

  // The plan whose checkout is open, and a counter that invalidates a late
  // answer after the user closes the panel: the SDK promise can settle after
  // a cancel, and it must not reopen or overwrite anything.
  const [activePlan, setActivePlan] = useState<Plan | null>(null);
  const attempt = useRef(0);
  const [formReady, setFormReady] = useState(false);
  const [waitedMs, setWaitedMs] = useState(0);

  async function choosePlan(plan: Plan) {
    setError(null);
    if (!billingConfig?.configured) {
      setBusy(plan.id);
      try {
        await startCheckout(plan.id);
        refresh();
      } catch (err) {
        setError(errorMessage(err));
      } finally {
        setBusy(null);
      }
      return;
    }
    const mine = ++attempt.current;
    setActivePlan(plan);
    setBusy(plan.id);
    setFormReady(false);
    setWaitedMs(0);
    try {
      // Let the panel and its empty card box have a real size before the SDK
      // measures the element and draws into it.
      await nextFrame();
      const next = await buy(plan.id, billing, billingConfig, checkoutRef.current ?? undefined);
      if (mine !== attempt.current) return;
      if (next) setStoreTier(next);
      refresh();
    } catch (err) {
      if (mine !== attempt.current) return;
      setError(errorMessage(err));
    } finally {
      if (mine === attempt.current) {
        setBusy(null);
        setActivePlan(null);
      }
    }
  }

  /** Close the checkout without paying, and ignore any answer still in flight. */
  function closeCheckout() {
    attempt.current += 1;
    if (checkoutRef.current) checkoutRef.current.innerHTML = "";
    setBusy(null);
    setActivePlan(null);
    setFormReady(false);
  }

  // Watch what the SDK does inside the card box: first pixels, and how long we
  // have been waiting. A form that never arrives becomes a message, a retry
  // and a close, instead of a button stuck on "Opening…" forever.
  useEffect(() => {
    if (busy === null) return;
    const started = Date.now();
    const id = setInterval(() => {
      setWaitedMs(Date.now() - started);
      if ((checkoutRef.current?.children.length ?? 0) > 0) setFormReady(true);
    }, 400);
    return () => clearInterval(id);
  }, [busy]);

  const stalled = busy !== null && !formReady && waitedMs > 25000;

  return (
    <Section title="Teletype Pro" hint="What Pro adds, and what stays free forever.">
      <div style={{ padding: "14px" }}>
        <div style={{ display: "flex", alignItems: "baseline", gap: 8, flexWrap: "wrap" }}>
          <span style={{ fontSize: "var(--text-sm)", color: "var(--text)" }}>{stateLine}</span>
          {pro ? <Chip tone="success">Pro</Chip> : null}
          {entitlement.status === "grace" ? <Chip tone="warning">Offline grace</Chip> : null}
        </div>

        {error ? (
          <div
            role="alert"
            style={{
              marginTop: 10,
              fontSize: "var(--text-xs)",
              color: "var(--danger)",
              background: "var(--danger-soft)",
              border: "1px solid var(--danger)",
              borderRadius: "var(--radius-sm)",
              padding: "8px 10px",
            }}
          >
            {error}
          </div>
        ) : null}

        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: 8,
            margin: "16px 0 12px",
          }}
        >
          <BillingToggle billing={billing} onChange={setBilling} />
          <span style={{ fontSize: "var(--text-xs)", color: "var(--text-tertiary)" }}>
            Yearly is the cheaper way to pay.
          </span>
        </div>

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))",
            gap: 12,
          }}
        >
          {plans.map((plan) => (
            <PlanCard
              key={plan.id}
              plan={plan}
              billing={billing}
              busy={busy === plan.id}
              disabled={!billingReady}
              current={pro && tier === plan.id}
              onBuy={() => choosePlan(plan)}
            />
          ))}
        </div>

        {/* The checkout is a panel over the page, not a box below the fold:
            paying is the one thing the user came here to do. The backdrop and
            panel stay mounted and are only faded and inert while nothing is
            open, because the SDK measures the box as it draws into it. */}
        <div
          aria-hidden={busy === null}
          onClick={closeCheckout}
          style={{
            position: "fixed",
            inset: 0,
            zIndex: 900,
            background: "rgba(18, 18, 24, 0.42)",
            backdropFilter: "blur(3px)",
            opacity: busy === null ? 0 : 1,
            pointerEvents: busy === null ? "none" : "auto",
            transition: "opacity 160ms ease",
          }}
        />
        <div
          role="dialog"
          aria-modal={busy !== null}
          aria-label="Checkout"
          style={{
            position: "fixed",
            left: "50%",
            top: "50%",
            transform: `translate(-50%, ${busy === null ? "-46%" : "-50%"})`,
            width: "min(660px, calc(100vw - 40px))",
            maxHeight: "min(88vh, 820px)",
            overflowY: "auto",
            zIndex: 901,
            background: "var(--surface)",
            border: "1px solid var(--border-subtle)",
            borderRadius: 18,
            boxShadow: "0 30px 80px rgba(16, 16, 24, 0.30)",
            opacity: busy === null ? 0 : 1,
            pointerEvents: busy === null ? "none" : "auto",
            transition: "opacity 160ms ease, transform 200ms ease",
          }}
        >
          <div
            style={{
              display: "flex",
              alignItems: "center",
              gap: 12,
              padding: "14px 16px",
              borderBottom: "1px solid var(--border-subtle)",
            }}
          >
            <div style={{ flex: 1, minWidth: 0 }}>
              <div style={{ fontSize: "var(--text-xs)", color: "var(--text-tertiary)" }}>
                Teletype Pro
              </div>
              <div style={{ fontSize: "var(--text-sm)", fontWeight: 600, color: "var(--text)" }}>
                {activePlan
                  ? `${activePlan.name.replace(/^Teletype\s+/, "")}, ${
                      billing === "yearly" ? "billed yearly" : "billed monthly"
                    }`
                  : ""}
              </div>
            </div>
            {activePlan ? (
              <span
                style={{
                  fontFamily: "var(--font-display)",
                  fontSize: "var(--text-md)",
                  fontWeight: 600,
                  color: "var(--text)",
                }}
              >
                {formatCents(billing === "yearly" ? activePlan.yearlyCents : activePlan.monthlyCents)}
                <span style={{ fontSize: "var(--text-xs)", color: "var(--text-tertiary)", fontWeight: 400 }}>
                  {billing === "yearly" ? " / year" : " / month"}
                </span>
              </span>
            ) : null}
            <button
              type="button"
              aria-label="Close checkout"
              onClick={closeCheckout}
              style={{
                width: 28,
                height: 28,
                display: "grid",
                placeItems: "center",
                fontSize: 16,
                lineHeight: 1,
                color: "var(--text-secondary)",
                background: "var(--surface-2)",
                border: "1px solid var(--border-subtle)",
                borderRadius: "50%",
                cursor: "pointer",
              }}
            >
              ×
            </button>
          </div>

          {stalled ? (
            <div role="alert" style={{ padding: "22px 18px 8px", textAlign: "center" }}>
              <div style={{ fontSize: "var(--text-sm)", fontWeight: 600, color: "var(--text)", marginBottom: 6 }}>
                The payment form did not load.
              </div>
              <div style={{ fontSize: "var(--text-xs)", color: "var(--text-secondary)", marginBottom: 14 }}>
                Check your connection, then try again. Nothing was charged.
              </div>
              <div style={{ display: "flex", gap: 8, justifyContent: "center" }}>
                <button
                  type="button"
                  className="primary"
                  onClick={() => activePlan && choosePlan(activePlan)}
                >
                  Try again
                </button>
                <button type="button" onClick={closeCheckout}>
                  Close
                </button>
              </div>
            </div>
          ) : !formReady ? (
            <div aria-live="polite" style={{ padding: "18px 18px 0" }}>
              <div style={{ fontSize: "var(--text-xs)", color: "var(--text-secondary)", marginBottom: 12 }}>
                Opening a secure checkout…
              </div>
              {[64, 44, 44].map((h, i) => (
                <div
                  key={i}
                  style={{
                    height: h,
                    marginBottom: 10,
                    borderRadius: "var(--radius-sm)",
                    background: "var(--surface-2)",
                    border: "1px solid var(--border-subtle)",
                  }}
                />
              ))}
            </div>
          ) : null}

          {/* RevenueCat draws the card form here. It is a full-height layout
              (height: 100%), so the box needs a real height while it is open;
              with none, the form collapses to 0 px and nothing appears. */}
          <div
            ref={checkoutRef}
            data-pro-checkout
            style={{
              height: busy === null || stalled ? 0 : "min(560px, 62vh)",
              overflow: "hidden",
            }}
          />

          <div
            style={{
              display: "flex",
              alignItems: "center",
              gap: 10,
              padding: "12px 16px",
              borderTop: "1px solid var(--border-subtle)",
              background: "var(--surface-2)",
              borderBottomLeftRadius: 18,
              borderBottomRightRadius: 18,
            }}
          >
            <span style={{ flex: 1, fontSize: "var(--text-xs)", color: "var(--text-tertiary)" }}>
              Payments are handled by Stripe. Teletype never sees your card. Cancel any time.
            </span>
            <button type="button" onClick={closeCheckout} style={{ fontSize: "var(--text-xs)" }}>
              Not now
            </button>
          </div>
        </div>

        <p
          style={{
            margin: "12px 0 0",
            fontSize: "var(--text-xs)",
            lineHeight: 1.55,
            color: "var(--text-tertiary)",
          }}
        >
          Free keeps dictation, cleanup, the dictionary, AutoText, history, insights and the
          small local polish model, forever, with no account and no word limit. Pro adds an
          account and a subscription check; audio and text still never leave this machine.
        </p>
      </div>

      {/* With billing configured there is no browser link here: the plan
          cards above are the checkout, and RevenueCat owns the card form. The
          row below only exists for a build that has no billing key, where the
          app has nowhere else to send someone. */}
      {!billingConfig?.configured && (
        <Row
          label="Subscription"
          hint="Billing opens in your browser. Nothing is stored in the app."
        >
          <SecondaryButton
            onClick={() =>
              startCheckout(pro ? "manage" : "pro").catch((err) => setError(errorMessage(err)))
            }
          >
            {pro ? "Manage" : "View plans"}
          </SecondaryButton>
        </Row>
      )}
      {pro && billingConfig?.configured && (
        <Row label="Subscription" hint="Change the plan, update the card, or cancel.">
          <SecondaryButton
            onClick={async () => {
              setError(null);
              try {
                const opened = await openManagePortal(billingConfig);
                if (!opened) {
                  await startCheckout("manage");
                }
              } catch (err) {
                setError(errorMessage(err));
              }
            }}
          >
            Manage
          </SecondaryButton>
        </Row>
      )}
    </Section>
  );
}

function BillingToggle({
  billing,
  onChange,
}: {
  billing: Billing;
  onChange: (b: Billing) => void;
}) {
  return (
    <div
      role="group"
      aria-label="Billing period"
      style={{
        display: "inline-flex",
        padding: 2,
        background: "var(--surface-2)",
        border: "1px solid var(--border-subtle)",
        borderRadius: "var(--radius-pill)",
      }}
    >
      {(["yearly", "monthly"] as const).map((option) => {
        const active = billing === option;
        return (
          <button
            key={option}
            type="button"
            aria-pressed={active}
            onClick={() => onChange(option)}
            style={{
              padding: "4px 12px",
              fontSize: "var(--text-xs)",
              fontWeight: active ? 600 : 500,
              color: active ? "var(--text)" : "var(--text-tertiary)",
              background: active ? "var(--surface)" : "transparent",
              border: "none",
              borderRadius: "var(--radius-pill)",
              cursor: "pointer",
            }}
          >
            {option === "yearly" ? "Yearly" : "Monthly"}
          </button>
        );
      })}
    </div>
  );
}

function PlanCard({
  plan,
  billing,
  busy,
  disabled,
  current,
  onBuy,
}: {
  plan: Plan;
  billing: Billing;
  busy: boolean;
  /** Billing setup is not known yet: the card cannot start a purchase. */
  disabled: boolean;
  current: boolean;
  onBuy: () => void;
}) {
  const price = billing === "yearly" ? plan.yearlyCents : plan.monthlyCents;
  const saving = yearlySaving(plan);
  const accent = plan.recommended;

  return (
    <div
      data-plan={plan.id}
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 10,
        padding: "14px",
        background: accent ? "var(--accent-soft)" : "var(--surface-2)",
        border: `1px solid ${accent ? "var(--accent)" : "var(--border-subtle)"}`,
        borderRadius: "var(--radius)",
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
        <span style={{ fontSize: "var(--text-sm)", fontWeight: 600, color: "var(--text)" }}>
          {plan.name}
        </span>
        {current ? (
          <Chip tone="success">Current</Chip>
        ) : accent ? (
          <Chip>Best value</Chip>
        ) : null}
      </div>

      <div style={{ display: "flex", alignItems: "baseline", gap: 6 }}>
        <span
          style={{
            fontFamily: "var(--font-display)",
            fontSize: "var(--text-lg)",
            fontWeight: 600,
            letterSpacing: "var(--tracking-tight)",
            color: "var(--text)",
          }}
        >
          {formatCents(price)}
        </span>
        <span style={{ fontSize: "var(--text-xs)", color: "var(--text-tertiary)" }}>
          per {billing === "yearly" ? "year" : "month"}
        </span>
        {billing === "yearly" && saving > 0 ? (
          <span style={{ fontSize: "var(--text-xs)", color: "var(--success)" }}>
            save {saving}%
          </span>
        ) : null}
      </div>

      <div style={{ fontSize: "var(--text-xs)", color: "var(--text-secondary)" }}>
        {plan.tagline}
      </div>

      <ul
        style={{
          margin: 0,
          padding: 0,
          listStyle: "none",
          display: "grid",
          gap: 5,
          fontSize: "var(--text-xs)",
          color: "var(--text-secondary)",
        }}
      >
        {plan.highlights.map((line) => (
          <li key={line} style={{ display: "flex", gap: 6 }}>
            <span aria-hidden style={{ color: "var(--accent)" }}>
              ✓
            </span>
            <span>{line}</span>
          </li>
        ))}
      </ul>

      <div style={{ marginTop: "auto", paddingTop: 4 }}>
        <PrimaryAction
          busy={busy}
          disabled={disabled}
          current={current}
          primary={plan.recommended}
          onClick={onBuy}
          plan={plan}
        />
      </div>
    </div>
  );
}

function PrimaryAction({
  plan,
  busy,
  disabled,
  current,
  primary,
  onClick,
}: {
  plan: Plan;
  busy: boolean;
  disabled: boolean;
  current: boolean;
  /** Only the recommended plan gets a filled button: two filled buttons
   *  compete, and the eye cannot tell which one is the suggested path. */
  primary: boolean;
  onClick: () => void;
}) {
  // "Teletype Pro + Cloud" is too long for a button; drop the brand word.
  const short = plan.name.replace(/^Teletype\s+/, "");
  const label = current ? "Your plan" : busy ? "Opening…" : `Choose ${short}`;

  // The current plan is a state, not an action: draw it as quiet text in a
  // border, so the only filled button on screen is the one that can be pressed.
  if (current) {
    return (
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
          gap: 6,
          padding: "7px 14px",
          fontSize: "var(--text-xs)",
          fontWeight: 500,
          color: "var(--text-tertiary)",
          border: "1px dashed var(--border-strong)",
          borderRadius: "var(--radius-pill)",
        }}
      >
        {label}
      </div>
    );
  }

  return (
    <button
      type="button"
      onClick={onClick}
      disabled={busy || disabled}
      style={{
        width: "100%",
        padding: "8px 14px",
        fontSize: "var(--text-xs)",
        fontWeight: 600,
        color: primary ? "var(--on-action)" : "var(--text)",
        background: primary ? "var(--action)" : "transparent",
        border: primary ? "1px solid transparent" : "1px solid var(--border-strong)",
        borderRadius: "var(--radius-pill)",
        cursor: busy || disabled ? "default" : "pointer",
        opacity: busy || disabled ? 0.7 : 1,
      }}
    >
      {label}
    </button>
  );
}

export default ProSection;
