// "What Teletype learned" (spec B1): the learned words and rules, Forget per
// item, "Forget everything", and "Import names from Contacts".
//
// Logic copied from PersonalizationScreen (lists, forget, forget everything)
// and from the Settings Learning section (Contacts import). Every write goes
// through useWrites: the list drops the row at once, puts it back if the
// backend refuses, and shows the failure under the row until dismissed.

import { useId, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

import { LoadFailed, LoadingRow } from "../../../components/StateRows";
import { confirmDialog } from "../../../lib/dialogs";
import { runWrite, useWrites } from "../../../lib/writeGuard";
import type { Resource } from "../../../lib/writeGuard";
import { RuleRow, WordRow } from "./LearnedRows";
import { plural } from "./types";
import type { ContactRecord, ContactsImportResult, LearnedTerm, Preference, Profile } from "./types";

interface Note {
  ok: boolean;
  text: string;
}

const FORGET_ALL_KEY = "forget-all";
const CONTACTS_KEY = "contacts";

/** Put `item` back at `index` (or the end) unless it is already there. */
function reinsert<T extends { id: unknown }>(list: T[], item: T, index: number): T[] {
  if (list.some((x) => x.id === item.id)) return list;
  const at = Math.min(Math.max(index, 0), list.length);
  return [...list.slice(0, at), item, ...list.slice(at)];
}

function importSummary(r: ContactsImportResult): string {
  const notes: string[] = [];
  if (r.unchanged > 0) notes.push(`${r.unchanged} already learned`);
  if (r.tombstonedSkipped > 0) notes.push(`${r.tombstonedSkipped} you deleted stay deleted`);
  return (
    `Imported ${plural(r.added, "term")} and ${plural(r.aliasesAdded, "alias", "aliases")} from Contacts` +
    (notes.length > 0 ? ` (${notes.join(", ")})` : "") +
    "."
  );
}

export interface WhatTeletypeLearnedProps {
  profile: Resource<Profile>;
  terms: Resource<LearnedTerm[]>;
}

export function WhatTeletypeLearned({ profile, terms }: WhatTeletypeLearnedProps) {
  const writes = useWrites();
  const [note, setNote] = useState<Note | null>(null);
  const headingId = useId();
  const p = profile.data;

  const prefs = p?.preferences ?? [];
  const learnedRules = prefs.filter((x) => !x.explicit);
  const words = terms.data ?? [];
  const learningOn = p?.learnFromEdits ?? true;
  const nothingLearned = prefs.length === 0 && words.length === 0;

  const forgetRule = async (pref: Preference) => {
    const key = `rule:${pref.id}`;
    const index = prefs.findIndex((x) => x.id === pref.id);
    profile.patch((cur) => ({ ...(cur as Profile), preferences: (cur?.preferences ?? []).filter((x) => x.id !== pref.id) }));
    const result = await writes.run(key, () => invoke("remove_preference", { id: pref.id }));
    if (!result.ok) {
      profile.patch((cur) => ({ ...(cur as Profile), preferences: reinsert(cur?.preferences ?? [], pref, index) }));
      return;
    }
    profile.reload();
  };

  const forgetWord = async (term: LearnedTerm) => {
    const key = `word:${term.id}`;
    const index = words.findIndex((x) => x.id === term.id);
    terms.patch((cur) => (cur ?? []).filter((x) => x.id !== term.id));
    const result = await writes.run(key, () => invoke("undo_learned_term", { id: term.id }));
    if (!result.ok) {
      terms.patch((cur) => reinsert(cur ?? [], term, index));
      return;
    }
    terms.reload();
  };

  // "Forget everything" empties both lists: `clear_learned` removes every
  // learned rule and learned dictionary word, and each learned word is
  // forgotten the same way its own Forget button does it.
  const forgetEverything = async () => {
    const confirmed = await confirmDialog(
      "Forget everything Teletype learned?\n\nThis removes every learned rule and every learned word, and Teletype will not learn those words again. Rules and words you added yourself are kept.",
      { title: "Forget everything", kind: "warning" },
    );
    if (!confirmed) return;
    setNote(null);
    const wordsBefore = words;
    profile.patch((cur) => ({ ...(cur as Profile), preferences: (cur?.preferences ?? []).filter((x) => x.explicit) }));
    terms.patch(() => []);
    const result = await writes.run(FORGET_ALL_KEY, async () => {
      await invoke("clear_learned");
      const failed: string[] = [];
      for (const t of wordsBefore) {
        const r = await runWrite(() => invoke("undo_learned_term", { id: t.id }));
        if (!r.ok) failed.push(r.error);
      }
      if (failed.length > 0) {
        throw new Error(`${plural(failed.length, "word")} could not be forgotten (${failed[0]})`);
      }
    });
    // Re-read either way: on failure the lists show what the disk still holds.
    profile.reload();
    terms.reload();
    if (result.ok) setNote({ ok: true, text: "Teletype forgot everything it learned." });
  };

  const importContacts = async () => {
    if (writes.busy(CONTACTS_KEY)) return;
    setNote(null);
    // Two round trips: the address-book read can raise a macOS permission
    // prompt, then the user confirms the count before anything is written.
    const out: { note: Note | null } = { note: null };
    const result = await writes.run(CONTACTS_KEY, async () => {
      const contacts = await invoke<ContactRecord[]>("list_contacts");
      if (contacts.length === 0) {
        out.note = { ok: true, text: "No contacts found to import." };
        return;
      }
      const confirmed = await confirmDialog(
        `Import names from ${plural(contacts.length, "contact")}? ` +
          "Teletype learns them as vocabulary hints you can forget like any other learned word.",
        { title: "Import from Contacts", kind: "info" },
      );
      if (!confirmed) return;
      const r = await invoke<ContactsImportResult>("import_contacts_apply", { contacts });
      out.note = { ok: true, text: importSummary(r) };
    });
    if (result.ok && out.note) {
      setNote(out.note);
      terms.reload();
    }
  };

  const forgetAllError = writes.error(FORGET_ALL_KEY);
  const contactsError = writes.error(CONTACTS_KEY);
  const contactsBusy = writes.busy(CONTACTS_KEY);
  const forgetAllBusy = writes.busy(FORGET_ALL_KEY);
  const hasLearned = learnedRules.length > 0 || words.length > 0;

  return (
    <section className="tt-learn-section" aria-labelledby={headingId}>
      <div className="tt-learn-section-head">
        <h3 id={headingId} className="tt-learn-section-title">
          What Teletype learned
        </h3>
        <p className="tt-learn-section-sub">
          Kept in a file on this computer and never sent anywhere. Forget anything that looks wrong.
        </p>
      </div>

      {!learningOn ? (
        <p className="tt-learn-paused" role="note">
          Learning is off. Teletype keeps nothing new, and the rules below are not added to your text.
        </p>
      ) : null}

      {terms.status === "ready" && profile.status === "ready" && nothingLearned ? (
        <div className="tt-learn-empty">
          <p className="tt-learn-empty-title">Nothing learned yet</p>
          <ol className="tt-learn-steps">
            <li>Dictate as usual.</li>
            <li>If Teletype gets a name or word wrong, fix it right where it typed it.</li>
            <li>
              Teletype keeps the fix. A corrected name or term goes into your dictionary, and a change in how
              you write becomes a rule once you make it twice.
            </li>
          </ol>
          <p className="tt-learn-empty-foot">Names from your address book can give it a head start.</p>
        </div>
      ) : (
        <>
          <div className="tt-learn-group">
            <h4 className="tt-learn-group-title">
              Words <span className="tt-learn-count">{terms.status === "ready" ? words.length : ""}</span>
            </h4>
            {terms.status === "error" ? (
              <LoadFailed
                what="Your learned words"
                detail="The list of words Teletype learned from your corrections could not be read."
                onRetry={terms.reload}
              />
            ) : terms.status === "loading" ? (
              <LoadingRow label="Reading your learned words…" />
            ) : words.length === 0 ? (
              <p className="tt-learn-group-empty">
                No words yet. Fix a misheard name after dictating and it shows up here.
              </p>
            ) : (
              <ul className="tt-learn-list" aria-label="Learned words">
                {words.map((t) => (
                  <WordRow
                    key={t.id}
                    term={t}
                    busy={writes.busy(`word:${t.id}`)}
                    error={writes.error(`word:${t.id}`)}
                    onForget={() => void forgetWord(t)}
                    onDismissError={() => writes.clear(`word:${t.id}`)}
                  />
                ))}
              </ul>
            )}
          </div>

          <div className="tt-learn-group">
            <h4 className="tt-learn-group-title">
              Rules <span className="tt-learn-count">{p ? prefs.length : ""}</span>
            </h4>
            {prefs.length === 0 ? (
              <p className="tt-learn-group-empty">
                No rules yet. When you change the same thing the same way twice, Teletype starts doing it for you.
              </p>
            ) : (
              <ul className="tt-learn-list" aria-label="Learned rules">
                {prefs.map((x) => (
                  <RuleRow
                    key={x.id}
                    pref={x}
                    busy={writes.busy(`rule:${x.id}`)}
                    error={writes.error(`rule:${x.id}`)}
                    onForget={() => void forgetRule(x)}
                    onDismissError={() => writes.clear(`rule:${x.id}`)}
                  />
                ))}
              </ul>
            )}
          </div>
        </>
      )}

      <div className="tt-learn-actions">
        <button
          type="button"
          className="tt-learn-action"
          onClick={() => void importContacts()}
          disabled={contactsBusy}
        >
          {contactsBusy ? "Checking Contacts…" : "Import names from Contacts"}
        </button>
        {hasLearned ? (
          <button
            type="button"
            className="tt-learn-action"
            data-tone="danger"
            onClick={() => void forgetEverything()}
            disabled={forgetAllBusy}
          >
            {forgetAllBusy ? "Forgetting…" : "Forget everything"}
          </button>
        ) : null}
      </div>

      {contactsError ? (
        <p className="tt-learn-note" data-ok="false" role="alert">
          Could not import contacts: {contactsError}
          <button type="button" className="tt-learn-note-dismiss" onClick={() => writes.clear(CONTACTS_KEY)}>
            Dismiss
          </button>
        </p>
      ) : null}
      {forgetAllError ? (
        <p className="tt-learn-note" data-ok="false" role="alert">
          Forget everything did not finish: {forgetAllError}
          <button type="button" className="tt-learn-note-dismiss" onClick={() => writes.clear(FORGET_ALL_KEY)}>
            Dismiss
          </button>
        </p>
      ) : null}
      {note ? (
        <p className="tt-learn-note" data-ok="true" role="status">
          {note.text}
        </p>
      ) : null}
    </section>
  );
}
