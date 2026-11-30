// The "Create your own" modal for the AI Polish screen.
// Moved verbatim from ui/src/screens/TransformsScreen.tsx in P3-1.

import { navigateTo } from "../../lib/useTauriEvent";

import { LinkButton } from "../../settings/primitives";

export function CreatePresetModal({
  modalOpen,
  setModalOpen,
  modalName,
  setModalName,
  modalPrompt,
  setModalPrompt,
  createFromModal,
}: {
  modalOpen: boolean;
  setModalOpen: (open: boolean) => void;
  modalName: string;
  setModalName: (value: string) => void;
  modalPrompt: string;
  setModalPrompt: (value: string) => void;
  createFromModal: () => void;
}) {
  // "Create your own" modal (item 4). A real dialog: name, a keyboard
  // shortcut recorder, and a custom prompt, with Create/Cancel at the
  // bottom — matching the Wispr Flow / EnviousWispr flow.
  return modalOpen && (
    <div
      onClick={() => setModalOpen(false)}
      style={{
        position: "fixed",
        inset: 0,
        background: "rgba(0,0,0,0.45)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        zIndex: 1000,
        padding: 20,
      }}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-modal="true"
        aria-label="Create your own polish preset"
        style={{
          width: "100%",
          maxWidth: 440,
          background: "var(--surface)",
          border: "1px solid var(--border)",
          borderRadius: 16,
          boxShadow: "var(--shadow-2, 0 12px 40px rgba(0,0,0,0.35))",
          display: "flex",
          flexDirection: "column",
          maxHeight: "90vh",
        }}
      >
        <div style={{ padding: "18px 20px 0" }}>
          <h3 style={{ margin: 0, fontSize: 18, fontWeight: 700 }}>Create your own</h3>
          <p style={{ margin: "4px 0 0", fontSize: 13, color: "var(--text-secondary)" }}>
            Name it, give it a shortcut, and write the prompt it should follow.
          </p>
        </div>

        <div style={{ padding: "16px 20px", display: "flex", flexDirection: "column", gap: 16, overflowY: "auto" }}>
          {/* Name */}
          <div>
            <label style={{ display: "block", fontSize: 13, fontWeight: 600, marginBottom: 6 }}>Name</label>
            <input
              autoFocus
              aria-label="Name"
              value={modalName}
              onChange={(e) => setModalName(e.target.value)}
              placeholder="e.g. Executive Summary"
              style={{ width: "100%", padding: "9px 12px", borderRadius: 8, border: "1px solid var(--border)", background: "var(--bg)", fontSize: 14 }}
            />
          </div>

          {/* Keyboard shortcut: assigned in the one canonical place. */}
          <div>
            <label style={{ display: "block", fontSize: 13, fontWeight: 600, marginBottom: 6 }}>
              Keyboard shortcut
            </label>
            <p style={{ margin: 0, fontSize: 12, color: "var(--text-secondary)" }}>
              Create the preset first, then assign its shortcut in{" "}
              <LinkButton onClick={() => { setModalOpen(false); navigateTo("settings:shortcuts"); }}>
                Settings → Shortcuts
              </LinkButton>
              .
            </p>
          </div>

          {/* Custom prompt */}
          <div>
            <label style={{ display: "block", fontSize: 13, fontWeight: 600, marginBottom: 6 }}>
              Customize prompt
            </label>
            <textarea
              rows={4}
              aria-label="Customize prompt"
              value={modalPrompt}
              onChange={(e) => setModalPrompt(e.target.value)}
              placeholder="e.g. Rewrite as a tight executive summary, max 3 sentences, no jargon."
              style={{ width: "100%", padding: "10px 12px", borderRadius: 8, border: "1px solid var(--border)", background: "var(--bg)", fontSize: 13, lineHeight: 1.5, resize: "vertical" }}
            />
          </div>
        </div>

        <div
          style={{
            padding: "14px 20px",
            borderTop: "1px solid var(--border)",
            display: "flex",
            justifyContent: "flex-end",
            gap: 10,
          }}
        >
          <button
            onClick={() => setModalOpen(false)}
            style={{ background: "none", border: "1px solid var(--border)", borderRadius: 8, padding: "8px 16px", fontSize: 13, cursor: "pointer", color: "var(--text)" }}
          >
            Cancel
          </button>
          <button
            onClick={createFromModal}
            disabled={!modalName.trim()}
            style={{
              background: modalName.trim() ? "var(--accent)" : "var(--surface-hover)",
              color: "var(--bg)",
              border: "none",
              borderRadius: 8,
              padding: "8px 18px",
              fontSize: 13,
              fontWeight: 600,
              cursor: modalName.trim() ? "pointer" : "default",
            }}
          >
            Create
          </button>
        </div>
      </div>
    </div>
  );
}
