// Settings, Privacy tab (spec B2): what Teletype keeps on this computer and
// the one thing that can leave it. Three settings plus actions: delete
// recordings, delete learning data, and the permission rows. No Advanced area.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { WriteFailed } from "../../components/StateRows";
import { confirmDialog } from "../../lib/dialogs";
import { errorMessage } from "../../lib/errors";
import { useWrites } from "../../lib/writeGuard";
import type { RecordingsUsage } from "../../components/dictation/types";
import { recordingsUsageLabel } from "../DictationPolishSections";
import { PermissionsSection } from "../PermissionsUpdatesLicenseSections";
import { Row, SecondaryButton, Section, Toggle } from "../primitives";
import { TranscriptsDirField } from "../TranscriptsDirField";
import { ActionRow, TabLead, type TabProps } from "./shared";

type Note = { ok: boolean; text: string } | null;

function NoteLine({ note }: { note: Note }) {
  if (!note) return null;
  return (
    <div
      role={note.ok ? "status" : "alert"}
      style={{ padding: "0 14px 10px", fontSize: "var(--text-xs)", color: note.ok ? "var(--text-secondary)" : "var(--danger)" }}
    >
      {note.text}
    </div>
  );
}

function RecordingsRows({ settings, write }: Pick<TabProps, "settings" | "write">) {
  const [usage, setUsage] = useState<RecordingsUsage | null>(null);
  const [note, setNote] = useState<Note>(null);
  const [deleting, setDeleting] = useState(false);
  const where = /Windows/i.test(navigator.userAgent) ? "this PC" : "this Mac";

  useEffect(() => {
    let alive = true;
    invoke<RecordingsUsage>("get_recordings_usage")
      .then((u) => alive && setUsage(u))
      .catch(() => alive && setUsage(null));
    return () => {
      alive = false;
    };
  }, []);

  const deleteAll = async () => {
    const ok = await confirmDialog("Delete all recordings? Your dictation text is kept.", {
      title: "Delete recordings",
      kind: "warning",
    });
    if (!ok) return;
    setDeleting(true);
    try {
      setUsage(await invoke<RecordingsUsage>("delete_all_dictation_recordings"));
      setNote({ ok: true, text: "Recordings deleted." });
    } catch (e) {
      setNote({ ok: false, text: `Could not delete recordings: ${errorMessage(e)}` });
    } finally {
      setDeleting(false);
    }
  };

  return (
    <>
      <Row
        label="Keep recordings of my dictations"
        hint={`So you can play them back on the Dictation screen. About 2 MB per minute, kept on ${where} and never uploaded.`}
        first
      >
        <Toggle
          label="Keep recordings of my dictations"
          checked={settings.saveRecordings}
          onChange={(v) => write({ saveRecordings: v })}
        />
      </Row>
      <ActionRow title="Delete all recordings" hint={usage ? recordingsUsageLabel(usage) : undefined}>
        <SecondaryButton onClick={() => void deleteAll()} disabled={deleting || usage?.count === 0} danger>
          {deleting ? "Deleting…" : "Delete all recordings"}
        </SecondaryButton>
      </ActionRow>
      <NoteLine note={note} />
    </>
  );
}

const DELETE_LEARNING_KEY = "delete-learning-data";

/**
 * The one "Delete all learning data" control in the app (spec B2, P3-3).
 *
 * `delete_learning_data` deletes the learning store on this computer: the
 * words Teletype learned from your edits and the edit history it learned them
 * from. It does not touch the profile's rules (Polish, Learning, Forget) or
 * the words you added to the dictionary yourself, so the copy says only that.
 */
function DeleteLearningRow() {
  const writes = useWrites();
  const [done, setDone] = useState(false);
  const busy = writes.busy(DELETE_LEARNING_KEY);
  const error = writes.error(DELETE_LEARNING_KEY);

  const onDelete = async () => {
    const ok = await confirmDialog(
      "Delete all learning data?\n\nThis permanently deletes every word Teletype learned from your edits and the edit history it learned them from. It cannot be undone. Learned rules, the words you added to the dictionary yourself, your dictations and your transcripts are not affected.",
      { title: "Delete learning data", kind: "error" },
    );
    if (!ok) return;
    setDone(false);
    const result = await writes.run(DELETE_LEARNING_KEY, () => invoke("delete_learning_data"));
    if (result.ok) setDone(true);
  };

  return (
    <>
      <ActionRow
        title="Delete all learning data"
        hint="Deletes every word Teletype learned from your edits and the edit history behind them. Learned rules and your own dictionary words stay."
      >
        <SecondaryButton onClick={() => void onDelete()} disabled={busy} danger>
          {busy ? "Deleting…" : "Delete all learning data"}
        </SecondaryButton>
      </ActionRow>
      {error ? (
        <div style={{ padding: "0 14px 10px" }}>
          <WriteFailed
            label="Delete all learning data"
            message={error}
            onRetry={() => void onDelete()}
            onDismiss={() => writes.clear(DELETE_LEARNING_KEY)}
          />
        </div>
      ) : null}
      <NoteLine note={done ? { ok: true, text: "Learning data deleted." } : null} />
    </>
  );
}

export function PrivacyTab({ settings, write }: TabProps) {
  return (
    <>
      <TabLead>
        Your words and audio stay on this computer. The one thing that can leave it is a crash report, and you can turn
        that off.
      </TabLead>

      <Section title="What Teletype keeps">
        <RecordingsRows settings={settings} write={write} />
        <div data-settings-label="Transcripts folder" className="tt-settings-action" style={{ flexWrap: "wrap" }}>
          <div className="tt-settings-action-text" style={{ flexBasis: "100%" }}>
            <div className="tt-settings-action-title">Transcripts folder</div>
            <div className="tt-settings-action-hint">Every dictation is also saved here as a text file, one per day.</div>
          </div>
          <TranscriptsDirField customDir={settings.transcriptsDir} onSave={(dir) => write({ transcriptsDir: dir })} />
          <SecondaryButton onClick={() => invoke("reveal_transcripts_dir").catch(console.error)}>Open folder</SecondaryButton>
        </div>
        <DeleteLearningRow />
      </Section>

      <Section title="What can leave this computer">
        <Row
          label="Send crash reports"
          hint="When Teletype crashes it sends the error and your app and system versions. Never your words, audio or keystrokes. Off keeps crash reports on this computer."
          first
        >
          <Toggle
            label="Send crash reports"
            checked={settings.sendCrashReports}
            onChange={(v) => write({ sendCrashReports: v })}
          />
        </Row>
      </Section>

      <PermissionsSection settings={settings} onChange={write} />
    </>
  );
}
