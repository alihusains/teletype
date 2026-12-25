// The one panel a Free user sees where a Pro feature lives.
//
// Rules it follows:
// - It says what the feature does, in one line, before it mentions money.
// - It never blames the user and never shows a countdown or a "limited offer".
// - One button. It opens the Teletype Pro page (`pro`), which shows Free in
//   full, the paid features and the checkout; this panel does not sell
//   anything itself.
// - It is a panel, not a wall: the rest of the screen stays usable, and the
//   Free features it names are true (they are rows in FEATURE_TABLE).

import { navigateTo } from "../lib/useTauriEvent";
import { Icon } from "./Icon";

export type LockedFeature = "command_mode" | "learning_loop" | "style_per_app_routing" | "polish_local_premium";

const COPY: Record<LockedFeature, { title: string; line: string }> = {
  command_mode: {
    title: "Command Mode is part of Pro",
    line: "Hold the key, say what to do, and Teletype does it in the app you are in. Nothing leaves this Mac.",
  },
  learning_loop: {
    title: "The learning loop is part of Pro",
    line: "Teletype reads the edits you make and stops repeating the same fix.",
  },
  style_per_app_routing: {
    title: "Per-app styles are part of Pro",
    line: "Emails sound like emails and notes sound like notes, without changing a setting.",
  },
  polish_local_premium: {
    title: "Bigger local polish models are part of Pro",
    line: "The larger models that rewrite more than a sentence, still on this Mac.",
  },
};

// Only what the app locks today. Nothing here is a plan for later.
const PRO_INCLUDES = [
  "Command Mode: speak an action, it happens",
  "The learning loop: it learns from your edits",
  "Every update, signed and notarized",
  "Priority support by email",
];

export function ProLock({ feature }: { feature: LockedFeature }) {
  const copy = COPY[feature];
  return (
    <section
      aria-label={copy.title}
      data-pro-lock={feature}
      style={{
        display: "flex",
        flexDirection: "column",
        gap: 14,
        maxWidth: 560,
        margin: "32px auto",
        padding: "22px 24px",
        background: "var(--surface)",
        border: "1px solid var(--border-subtle)",
        borderRadius: "var(--radius)",
        boxShadow: "var(--shadow-sm, 0 1px 2px rgba(0,0,0,0.04))",
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
        <span
          aria-hidden
          style={{
            display: "inline-flex",
            alignItems: "center",
            justifyContent: "center",
            width: 28,
            height: 28,
            borderRadius: 8,
            background: "var(--accent-soft)",
            color: "var(--accent)",
          }}
        >
          <Icon name="lock" size={15} />
        </span>
        <h2 style={{ margin: 0, fontSize: "var(--text-md)", fontWeight: 600, color: "var(--text)" }}>
          {copy.title}
        </h2>
      </div>

      <p style={{ margin: 0, fontSize: "var(--text-sm)", lineHeight: 1.5, color: "var(--text-secondary)" }}>
        {copy.line}
      </p>

      <ul
        style={{
          margin: 0,
          padding: 0,
          listStyle: "none",
          display: "grid",
          gap: 6,
          fontSize: "var(--text-xs)",
          color: "var(--text-secondary)",
        }}
      >
        {PRO_INCLUDES.map((line) => (
          <li key={line} style={{ display: "flex", gap: 8 }}>
            <span aria-hidden style={{ color: "var(--accent)" }}>
              ✓
            </span>
            <span>{line}</span>
          </li>
        ))}
      </ul>

      <div style={{ display: "flex", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
        <button
          type="button"
          onClick={() => navigateTo("pro")}
          style={{
            padding: "8px 16px",
            fontSize: "var(--text-xs)",
            fontWeight: 600,
            color: "var(--on-action)",
            background: "var(--action)",
            border: "1px solid transparent",
            borderRadius: "var(--radius-pill)",
            cursor: "pointer",
          }}
        >
          See plans
        </button>
        <span style={{ fontSize: "var(--text-xs)", color: "var(--text-tertiary)" }}>
          $2.99 a month or $23.99 a year. Free keeps dictation, cleanup, the dictionary,
          AutoText, history and insights.
        </span>
      </div>
    </section>
  );
}

export default ProLock;
