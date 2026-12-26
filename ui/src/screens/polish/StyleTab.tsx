// Polish > Style tab (spec P2-2, section B1 Style rows, C). Four category
// rows (Personal, Work, Email, Everything else), the browser and AI chat
// switches, per-app styles, and the note lines. Replaces the old Style
// screen's content. The backend (B2) owns the table and the model limits.

import { LoadFailed, LoadingRow } from "../../components/StateRows";
import { ProLock } from "../../components/ProLock";
import { FEATURES, useFeatureAccess } from "../../lib/featureAccess";

import { AppOverrides } from "./style/AppOverrides";
import { StyleRow } from "./style/StyleRow";
import { SurfaceSwitches } from "./style/SurfaceSwitches";
import { useAppOverrides } from "./style/useAppOverrides";
import { categoryKey, flagKey, useStyleCategories } from "./style/useStyleCategories";
import type { CategoryFlag, StyleTone } from "./style/types";
import "./style/styleTab.css";

export interface StyleTabProps {
  /** True only while this tab is shown on a shown screen. Gates reads and event listeners. */
  active: boolean;
}

const ENGLISH_NOTE = "Styles apply to English only. Other languages keep your words as spoken.";
const NO_STYLE_FALLBACK = "Code editors and terminals get no style.";

/** The backend note may already say "Styles apply to English"; do not print it twice. */
function noteLines(noStyleNote: string): string[] {
  const note = noStyleNote || NO_STYLE_FALLBACK;
  return /english/i.test(note) ? [note] : [note, ENGLISH_NOTE];
}

export function StyleTab({ active }: StyleTabProps) {
  const m = useStyleCategories(active);
  const apps = useAppOverrides(active);
  // Per-app styles are a Pro feature (D058). While the answer is loading we
  // keep the section visible so it never flashes a lock at a paying user; a
  // failed read fails closed, same as every other gate.
  const gate = useFeatureAccess(active);
  const perAppAllowed = gate.loading || gate.allowed(FEATURES.stylePerApp);

  if (!m.view) {
    return (
      <div className="tt-polish-tab-body tt-style">
        {m.status === "error" ? (
          <LoadFailed
            what="Your styles"
            detail={m.loadError ?? "Nothing was lost. This is the read failing, not your styles being reset."}
            onRetry={m.reload}
          />
        ) : (
          <LoadingRow label="Reading your styles…" />
        )}
      </div>
    );
  }

  const view = m.view;
  const excitedAvailable = view.categories.some((r) => r.options.some((o) => o.tone === "excited" && o.available));
  const flags: Record<CategoryFlag, boolean> = {
    applyInBrowsers: view.applyInBrowsers,
    applyInAiChat: view.applyInAiChat,
  };

  return (
    <div className="tt-polish-tab-body tt-style" data-testid="style-tab">
      {m.status === "error" ? (
        <LoadFailed what="The latest styles" detail={m.loadError ?? undefined} onRetry={m.reload} />
      ) : null}

      <section className="tt-style-rows" aria-labelledby="tt-style-title">
        <header className="tt-style-head">
          <h3 id="tt-style-title" className="tt-style-title">
            How you sound
          </h3>
          <p className="tt-style-hint">
            Teletype picks the style from the app you dictate into. Match my tone keeps how you speak and still fixes,
            rewords and structures.
          </p>
        </header>
        {view.categories.map((row) => {
          const key = categoryKey(row.category);
          const failed = m.failed[key];
          return (
            <StyleRow
              key={row.category}
              row={row}
              pending={m.busy(key)}
              writeError={m.error(key)}
              failedTone={typeof failed === "string" ? (failed as StyleTone) : null}
              onChoose={(tone) => m.chooseTone(row.category, tone)}
              onDismissError={() => m.dismiss(key)}
            />
          );
        })}
      </section>

      <SurfaceSwitches
        values={flags}
        busy={(f) => m.busy(flagKey(f))}
        error={(f) => m.error(flagKey(f))}
        onChange={m.setFlag}
        onDismiss={(f) => m.dismiss(flagKey(f))}
      />

      {perAppAllowed ? (
        <AppOverrides model={apps} excitedAvailable={excitedAvailable} />
      ) : (
        <ProLock feature="style_per_app_routing" />
      )}

      <ul className="tt-style-notes" aria-label="About styles">
        {noteLines(view.noStyleNote).map((line) => (
          <li key={line} role="note">
            {line}
          </li>
        ))}
      </ul>
    </div>
  );
}
