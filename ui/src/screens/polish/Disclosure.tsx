// Collapsible band heading for the AI Polish screen.
// Moved verbatim from ui/src/screens/TransformsScreen.tsx in P3-1.

import { useState } from "react";
import type { ReactNode } from "react";

import { Icon } from "../../components/Icon";
import { BAND_SUBTITLE, BAND_TITLE } from "./bandStyles";

// A band heading that reveals its content on demand. Collapsed by default so
// the settings a user touches once (a shortcut, the raw prompt) cannot push the
// choices they actually make down the page.
export function Disclosure({
  title,
  subtitle,
  defaultOpen = false,
  children,
}: {
  title: string;
  subtitle?: string;
  defaultOpen?: boolean;
  children: ReactNode;
}) {
  const [open, setOpen] = useState<boolean>(defaultOpen);
  return (
    <section style={{ minWidth: 0 }}>
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        style={{
          display: "flex",
          alignItems: "center",
          gap: 7,
          width: "100%",
          padding: 0,
          background: "none",
          border: "none",
          cursor: "pointer",
          color: "var(--text)",
          font: "inherit",
          textAlign: "left",
        }}
      >
        <Icon
          name="arrow"
          size={13}
          color="var(--text-secondary)"
          style={{
            flexShrink: 0,
            transform: open ? "rotate(90deg)" : "none",
            transition: "transform var(--dur-fast) var(--ease)",
          }}
        />
        <span style={BAND_TITLE}>{title}</span>
      </button>
      {subtitle ? <p style={BAND_SUBTITLE}>{subtitle}</p> : null}
      {open ? <div style={{ marginTop: 12 }}>{children}</div> : null}
    </section>
  );
}
