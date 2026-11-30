// "Changing your mind mid-sentence": read-only, no switch (spec B1, E1 item 4).
// It follows the Cleanup level: on for Light and Standard, off for Off.

export function BacktrackExplainer({ on }: { on: boolean }) {
  return (
    <section className="tt-cleanup-backtrack" aria-labelledby="tt-cleanup-backtrack-title" data-on={on || undefined}>
      <div className="tt-cleanup-backtrack-head">
        <h3 id="tt-cleanup-backtrack-title" className="tt-cleanup-subtitle">
          Changing your mind mid-sentence
        </h3>
        <span className="tt-cleanup-state" data-testid="backtrack-state">
          {on ? "On" : "Off"}
        </span>
      </div>
      <p className="tt-cleanup-backtrack-body">
        Say <q>at five, no wait, six</q> and Teletype types <q>at six</q>.
      </p>
      <p className="tt-cleanup-hint">
        {on
          ? "Comes with Light and Standard."
          : "Off types every word, corrections included. Pick Light or Standard to turn it on."}
      </p>
    </section>
  );
}
