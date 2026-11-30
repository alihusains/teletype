// One row per learned word and per rule in "What Teletype learned". The chips
// are the point of the row: they say where it came from and whether it is in
// force yet. Copied from PersonalizationScreen (RuleRow, the learned-terms
// rows), restyled with tokens in polishShell.css.

import { Chip } from "../../../settings/primitives";
import { WriteFailed } from "../../../components/StateRows";
import { dateString, isApplied, plural, scopeLabel, sourceLabel, writtenText } from "./types";
import type { LearnedTerm, Preference } from "./types";

interface RowState {
  busy: boolean;
  error: string | null;
  onForget: () => void;
  onDismissError: () => void;
}

export function WordRow({ term, busy, error, onForget, onDismissError }: { term: LearnedTerm } & RowState) {
  const written = writtenText(term);
  const heard = term.heardAs.filter((h) => h.trim() !== "");
  const seen = dateString(term.lastSeen);
  return (
    <li className="tt-learn-item" data-busy={busy ? "true" : undefined}>
      <div className="tt-learn-item-main">
        <p className="tt-learn-item-title">
          {heard.length > 0 ? (
            <>
              <span className="tt-learn-heard">{heard.join(", ")}</span>
              <span className="tt-learn-arrow" aria-hidden>
                {" → "}
              </span>
              <span className="tt-learn-sr"> becomes </span>
              <strong>{written}</strong>
            </>
          ) : (
            <strong>{written}</strong>
          )}
        </p>
        <div className="tt-learn-chips">
          <Chip>{sourceLabel(term.source)}</Chip>
          <Chip>{plural(term.evidence, "correction")}</Chip>
          {seen ? <Chip>{`Last seen ${seen}`}</Chip> : null}
        </div>
      </div>
      <button
        type="button"
        className="tt-learn-forget"
        onClick={onForget}
        disabled={busy}
        aria-label={`Forget ${written}`}
      >
        {busy ? "Forgetting…" : "Forget"}
      </button>
      {error ? (
        <div className="tt-learn-item-error">
          <WriteFailed
            label={`Forget ${written}`}
            message={error}
            onRetry={onForget}
            onDismiss={onDismissError}
          />
        </div>
      ) : null}
    </li>
  );
}

export function RuleRow({ pref, busy, error, onForget, onDismissError }: { pref: Preference } & RowState) {
  const applied = isApplied(pref);
  const when = dateString(pref.createdAt);
  const correction =
    pref.learnedFrom && pref.learnedTo ? `Hears “${pref.learnedFrom}”, writes “${pref.learnedTo}”` : null;
  return (
    <li className="tt-learn-item" data-busy={busy ? "true" : undefined}>
      <div className="tt-learn-item-main">
        <p className="tt-learn-item-title">{pref.description}</p>
        <div className="tt-learn-chips">
          <Chip>{pref.explicit ? "You added this" : `Learned from ${plural(pref.count, "edit")}`}</Chip>
          {applied ? <Chip tone="success">In force</Chip> : <Chip tone="warning">Needs one more match</Chip>}
          <Chip>{scopeLabel(pref)}</Chip>
          {when ? <Chip>{pref.explicit ? `Added ${when}` : `Learned ${when}`}</Chip> : null}
        </div>
        {correction ? <p className="tt-learn-item-note">{correction}</p> : null}
      </div>
      <button
        type="button"
        className="tt-learn-forget"
        onClick={onForget}
        disabled={busy}
        aria-label={`Forget “${pref.description}”`}
      >
        {busy ? "Forgetting…" : "Forget"}
      </button>
      {error ? (
        <div className="tt-learn-item-error">
          <WriteFailed
            label={`Forget “${pref.description}”`}
            message={error}
            onRetry={onForget}
            onDismiss={onDismissError}
          />
        </div>
      ) : null}
    </li>
  );
}
