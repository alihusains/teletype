// Band 2 of the AI Polish screen: the before/after preview.
// Moved verbatim from ui/src/screens/TransformsScreen.tsx in P3-1.

import type { RuntimeStatus } from "../../lib/runtimeStatus";

import { BAND_SUBTITLE, BAND_TITLE, PANE_LABEL } from "./bandStyles";
import { PE_EXAMPLE_INPUT, PE_EXAMPLE_OUTPUT } from "./types";
import type { Transform } from "./types";

export function TryItBand({
  selected,
  selectedBlocked,
  runtime,
  onNavigate,
  previewInput,
  setPreviewInput,
  runPreview,
  previewing,
  previewOutput,
  previewFailure,
  previewNotice,
}: {
  selected: Transform | null;
  selectedBlocked: boolean;
  runtime: RuntimeStatus | null;
  onNavigate?: (screen: string) => void;
  previewInput: string;
  setPreviewInput: (value: string) => void;
  runPreview: () => void;
  previewing: boolean;
  previewOutput: string;
  previewFailure: string | null;
  previewNotice: string | null;
}) {
  return (
    <section style={{ minWidth: 0 }}>
      <h3 style={BAND_TITLE}>Try {selected?.name ?? "it"} on your own words</h3>
      <p style={BAND_SUBTITLE}>Runs the {selected?.name ?? "selected"} preset with your rules and custom instructions applied. Pick a different preset under Advanced.</p>
      {selectedBlocked && (
        <div
          role="status"
          style={{
            marginTop: 12,
            padding: "12px 14px",
            borderRadius: 10,
            background: "var(--warning-soft)",
            border: "1px solid color-mix(in srgb, var(--warning) 30%, transparent)",
            fontSize: 13,
            lineHeight: 1.5,
          }}
        >
          <div style={{ fontWeight: 700, color: "var(--warning)" }}>
            {runtime?.llm.label || "This model"} can only clean transcripts
          </div>
          <div style={{ marginTop: 3, color: "var(--text-secondary)" }}>
            {selected?.name} needs a general model, so it would return your words unchanged. Pick the Polish preset, or switch to a general or cloud polish model.
          </div>
          {onNavigate && (
            <button
              type="button"
              onClick={() => onNavigate("models")}
              style={{
                marginTop: 10,
                background: "var(--surface)",
                border: "1px solid color-mix(in srgb, var(--warning) 30%, transparent)",
                borderRadius: 8,
                padding: "6px 12px",
                fontSize: 12,
                fontWeight: 600,
                cursor: "pointer",
                color: "var(--text)",
              }}
            >
              Open Models
            </button>
          )}
        </div>
      )}
      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(min(280px, 100%), 1fr))", gap: 12, marginTop: 12 }}>
        <div style={{ minWidth: 0 }}>
          <div style={PANE_LABEL}>Your words</div>
          <textarea
            rows={8}
            value={previewInput}
            onChange={(e) => setPreviewInput(e.target.value)}
            style={{
              width: "100%",
              fontSize: 13,
              lineHeight: 1.55,
              padding: "10px 12px",
              borderRadius: 8,
              border: "1px solid var(--border)",
              background: "var(--bg)",
              resize: "vertical",
            }}
          />
          <button
            className="primary"
            onClick={runPreview}
            disabled={previewing || !selected || !previewInput.trim()}
            style={{ width: "100%", marginTop: 10, padding: "9px 0", fontSize: 14, fontWeight: 600 }}
          >
            {previewing ? "Running…" : "Show me"}
          </button>
        </div>
        <div style={{ minWidth: 0 }}>
          <div style={PANE_LABEL}>Polished</div>
          <div
            aria-live="polite"
            style={{
              minHeight: 208,
              padding: "10px 12px",
              borderRadius: 8,
              border: previewOutput
                ? "1px solid var(--accent, #3b82f6)"
                : previewFailure
                  ? "1px solid color-mix(in srgb, var(--warning) 40%, transparent)"
                  : "1px solid var(--border)",
              background: previewOutput
                ? "var(--accent-soft, rgba(59,130,246,0.08))"
                : "var(--bg)",
              fontSize: 13,
              lineHeight: 1.55,
              whiteSpace: "pre-wrap",
            }}
          >
            {previewOutput ? (
              previewOutput
            ) : previewFailure ? (
              <div style={{ whiteSpace: "normal" }}>
                <div style={{ fontWeight: 700, color: "var(--warning)" }}>No polished text</div>
                <div style={{ marginTop: 6, color: "var(--text-secondary)" }}>{previewFailure}</div>
                <div style={{ marginTop: 8, fontSize: 12, color: "var(--text-tertiary)" }}>
                  Your words are unchanged. Pick a preset this model can run, or switch model in Models.
                </div>
              </div>
            ) : (
              <span style={{ color: "var(--text-tertiary)" }}>
                {previewing ? "Running…" : "Nothing yet - press Show me to run this polish."}
              </span>
            )}
          </div>
          {previewNotice && (
            <div
              role="status"
              style={{
                marginTop: 8,
                padding: "8px 10px",
                borderRadius: 8,
                fontSize: 12,
                lineHeight: 1.45,
                color: "var(--warning)",
                background: "var(--warning-soft)",
                border: "1px solid color-mix(in srgb, var(--warning) 30%, transparent)",
              }}
            >
              {previewNotice}
            </div>
          )}
        </div>
      </div>

      {/* Prompt Engineer: a static worked example of the 10-section
          output, so the format is visible before running anything. */}
      {selected?.id === "builtin-prompt-engineer" && (
        <div style={{ marginTop: 16 }}>
          <div style={PANE_LABEL}>Example of transformed text</div>
          <div
            style={{
              padding: "12px 14px",
              borderRadius: 8,
              border: "1px solid var(--border)",
              background: "var(--bg)",
              fontSize: 13,
              lineHeight: 1.55,
            }}
          >
            <div style={{ textDecoration: "line-through", color: "var(--text-secondary)" }}>
              {PE_EXAMPLE_INPUT}
            </div>
            <div style={{ marginTop: 10 }}>
              {PE_EXAMPLE_OUTPUT.map((s) => (
                <div key={s.heading} style={{ marginBottom: 8 }}>
                  <div style={{ fontWeight: 700, color: "var(--accent)" }}>{s.heading.replace(/^\*+|\*+$/g, "")}</div>
                  <div style={{ color: "var(--text)" }}>{s.body}</div>
                </div>
              ))}
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
