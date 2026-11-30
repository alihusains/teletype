// Band 1 of the AI Polish screen: the preset picker grid.
// Moved verbatim from ui/src/screens/TransformsScreen.tsx in P3-1.

import { Icon } from "../../components/Icon";
import { displayHotkey } from "../../components/HotkeyRecorder";

import { supportedProfileList, unsupportedProfileList } from "../../lib/profileLabels";
import type { RuntimeStatus } from "../../lib/runtimeStatus";
import { navigateTo } from "../../lib/useTauriEvent";

import { BAND_SUBTITLE, BAND_TITLE } from "./bandStyles";
import type { Transform } from "./types";

export function ChoosePolishBand({
  transforms,
  selected,
  cleanupOnly,
  runtime,
  selectPreset,
  deleteTransform,
  setModalOpen,
}: {
  transforms: Transform[];
  selected: Transform | null;
  cleanupOnly: boolean;
  runtime: RuntimeStatus | null;
  selectPreset: (t: Transform) => void;
  deleteTransform: (id: string) => void;
  setModalOpen: (open: boolean) => void;
}) {
  return (
    <section style={{ minWidth: 0 }}>
      <h3 style={BAND_TITLE}>Choose a polish</h3>
      <p style={BAND_SUBTITLE}>Polish rewrites your text to sound clearer, in your voice.</p>
      {cleanupOnly && (
        <div role="status" style={{ marginTop: 10, padding: "10px 12px", borderRadius: 8, border: "1px solid var(--border)", background: "var(--surface)", fontSize: 12.5, color: "var(--text-secondary)", lineHeight: 1.5 }}>
          <strong style={{ color: "var(--text)" }}>Cleanup-only model.</strong>{" "}
          {runtime?.llm.label || "This model"} can honor {supportedProfileList("cleanup-only")}; it cannot honor {unsupportedProfileList("cleanup-only")} — those fall back to Clean. The other presets are grayed out until you switch to a general model in{" "}
          <button
            type="button"
            onClick={() => navigateTo("models")}
            style={{ padding: 0, border: "none", background: "none", color: "var(--accent)", font: "inherit", fontWeight: 700, textDecoration: "underline", cursor: "pointer" }}
          >
            Models
          </button>
          .
        </div>
      )}
      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(min(170px, 100%), 1fr))", gap: 10, marginTop: 12 }}>
        {transforms.map((t) => {
          const presetBlocked = cleanupOnly && t.id !== "builtin-polish";
          return (
          <div
            key={t.id}
            role="button"
            tabIndex={presetBlocked ? -1 : 0}
            aria-pressed={selected?.id === t.id}
            aria-disabled={presetBlocked || undefined}
            onClick={() => { if (!presetBlocked) selectPreset(t); }}
            onKeyDown={(e) => {
              if (presetBlocked) return;
              if (e.key === "Enter" || e.key === " ") {
                e.preventDefault();
                selectPreset(t);
              }
            }}
            style={{
              padding: "14px 14px 12px",
              borderRadius: 12,
              border: selected?.id === t.id ? "2px solid var(--accent)" : "1px solid var(--border)",
              background: "var(--surface)",
              cursor: presetBlocked ? "not-allowed" : "pointer",
              position: "relative",
              minWidth: 0,
              textAlign: "left",
              opacity: presetBlocked ? 0.5 : 1,
            }}
          >
            {t.shortcut && (
              <kbd style={{ position: "absolute", top: 10, right: 10, fontSize: 10, background: "var(--bg)", padding: "1px 6px", borderRadius: 4, border: "1px solid var(--border)", color: "var(--text-secondary)" }}>
                {displayHotkey(t.shortcut)}
              </kbd>
            )}
            <div style={{ display: "flex", alignItems: "center", gap: 6, minWidth: 0, marginTop: t.shortcut ? 18 : 0 }}>
              <span style={{ fontSize: 14, fontWeight: 600, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {t.name}
              </span>
              {/* Selection cannot rest on the accent border alone. */}
              {selected?.id === t.id && (
                <span style={{ flexShrink: 0, padding: "1px 7px", borderRadius: 999, border: "1px solid var(--accent)", background: "var(--accent-soft)", color: "var(--accent)", fontSize: 10, fontWeight: 700, letterSpacing: 0.3, textTransform: "uppercase" }}>
                  Active
                </span>
              )}
            </div>
            <div style={{ fontSize: 12, color: "var(--text-secondary)", marginTop: 3, overflow: "hidden", textOverflow: "ellipsis", display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical" }}>
              {t.description}
            </div>
            {cleanupOnly && t.id !== "builtin-polish" && (
              <div style={{ fontSize: 10, color: "var(--warning)", marginTop: 3 }}>Needs a general model</div>
            )}
            {!t.builtIn && (
              <button
                onClick={(e) => { e.stopPropagation(); deleteTransform(t.id); }}
                style={{ position: "absolute", bottom: 8, right: 10, background: "none", border: "none", cursor: "pointer", color: "var(--text-tertiary, var(--text-secondary))", display: "inline-flex" }}
                title="Delete"
              >
                <Icon name="trash" size={12} />
              </button>
            )}
          </div>
          );
        })}
        {/* The dashed card is the only entry point to the create modal. */}
        <button
          type="button"
          onClick={() => setModalOpen(true)}
          style={{
            padding: "14px",
            borderRadius: 12,
            border: "1px dashed var(--border)",
            background: "var(--surface)",
            cursor: "pointer",
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            justifyContent: "center",
            minHeight: 90,
            gap: 6,
            minWidth: 0,
            font: "inherit",
            color: "var(--text)",
          }}
        >
          <span style={{ width: 28, height: 28, borderRadius: 999, background: "var(--bg)", display: "grid", placeItems: "center", border: "1px solid var(--border)" }}>
            <Icon name="plus" size={14} color="var(--text-secondary)" />
          </span>
          <div style={{ fontSize: 13, fontWeight: 600 }}>Create your own</div>
          <div style={{ fontSize: 11, color: "var(--text-secondary)" }}>Write the prompt it follows</div>
        </button>
      </div>
    </section>
  );
}
