// Shared style constants for the AI Polish screen bands.
// Moved verbatim from ui/src/screens/TransformsScreen.tsx in P3-1.

import type { CSSProperties } from "react";

export const BAND_TITLE: CSSProperties = { fontSize: 15, fontWeight: 700, margin: 0 };
export const BAND_SUBTITLE: CSSProperties = {
  fontSize: 12.5,
  color: "var(--text-secondary)",
  margin: "3px 0 0",
};

// Label above one pane of the before/after preview.
export const PANE_LABEL: CSSProperties = {
  fontSize: 12,
  fontWeight: 600,
  color: "var(--text-secondary)",
  marginBottom: 6,
};
