// Transcripts folder field for the Settings Privacy tab. Moved out of
// SettingsScreen.tsx unchanged.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

// Shows the real transcripts folder path (item 13). The backend resolves the
// default location when no custom dir is set, so the user always sees exactly
// where transcripts land instead of an opaque "(default)" placeholder.
export function TranscriptsDirField({
  customDir,
  onSave,
}: {
  customDir: string;
  onSave: (dir: string) => void;
}) {
  const [resolved, setResolved] = useState<string>("");
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");

  useEffect(() => {
    invoke<string>("get_transcripts_dir").then(setResolved).catch(() => {});
  }, [customDir]);

  const startEdit = () => {
    setDraft(customDir);
    setEditing(true);
  };
  const commit = () => {
    setEditing(false);
    onSave(draft.trim());
  };

  if (editing) {
    return (
      <input
        autoFocus
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit();
          if (e.key === "Escape") setEditing(false);
        }}
        placeholder="Leave blank for the default folder"
        style={{
          flex: "1 1 320px",
          minWidth: 240,
          height: 32,
          padding: "0 10px",
          borderRadius: "var(--radius-sm)",
          border: "1px solid var(--border)",
          background: "var(--surface)",
          fontSize: "var(--text-sm)",
          color: "var(--text)",
        }}
      />
    );
  }

  return (
    <button
      onClick={startEdit}
      title="Click to change the transcripts folder"
      style={{
        flex: "1 1 320px",
        minWidth: 240,
        height: 32,
        padding: "0 10px",
        borderRadius: "var(--radius-sm)",
        border: "1px solid var(--border)",
        background: "var(--surface)",
        fontSize: "var(--text-sm)",
        color: "var(--text)",
        textAlign: "left",
        cursor: "text",
        overflow: "hidden",
        textOverflow: "ellipsis",
        whiteSpace: "nowrap",
      }}
    >
      {resolved || "…"}
    </button>
  );
}
