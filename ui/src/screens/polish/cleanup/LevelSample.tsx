// A worked before and after for the shown level. Static strings, no model call.

import { SAMPLE_NOTE, SAMPLE_OUTPUT, SPOKEN } from "./levels";
import type { CleanupLevelState } from "./levels";

export function LevelSample({ level }: { level: CleanupLevelState }) {
  const strikes = level === "light" || level === "standard";
  return (
    <section className="tt-cleanup-sample" aria-labelledby="tt-cleanup-sample-title" data-level={level}>
      <h3 id="tt-cleanup-sample-title" className="tt-cleanup-eyebrow">
        Example
      </h3>
      <div className="tt-cleanup-sample-row">
        <span className="tt-cleanup-sample-label">You say</span>
        <p className="tt-cleanup-sample-said" data-testid="cleanup-sample-said">
          {SPOKEN.map((part, i) =>
            part.cut && strikes ? (
              <del key={i} className="tt-cleanup-cut">
                {part.text}
              </del>
            ) : (
              <span key={i}>{part.text}</span>
            )
          )}
        </p>
      </div>
      <div className="tt-cleanup-sample-row" aria-live="polite">
        <span className="tt-cleanup-sample-label">Teletype types</span>
        {level === "custom" ? (
          <p className="tt-cleanup-sample-out" data-testid="cleanup-sample-out" data-muted="true">
            Depends on your Advanced settings.
          </p>
        ) : (
          <>
            {/* Keyed by level so the new line fades in instead of swapping in place. */}
            <p key={level} className="tt-cleanup-sample-out" data-testid="cleanup-sample-out">
              {SAMPLE_OUTPUT[level]}
            </p>
            <p className="tt-cleanup-sample-note">{SAMPLE_NOTE[level]}</p>
          </>
        )}
      </div>
    </section>
  );
}
