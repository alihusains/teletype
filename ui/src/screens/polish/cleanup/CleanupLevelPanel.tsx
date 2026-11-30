// The Cleanup tab's own content (spec B1 Cleanup rows, D): level choice,
// worked sample, backtrack explainer, model-limit notice and the Custom state.

import { LoadFailed, LoadingRow, WriteFailed } from "../../../components/StateRows";
import { navigateTo } from "../../../lib/useTauriEvent";

import { BacktrackExplainer } from "./BacktrackExplainer";
import { LevelPicker } from "./LevelPicker";
import { LevelSample } from "./LevelSample";
import { backtrackOn, DEFAULT_LEVEL, LEVELS } from "./levels";
import { useCleanupLevel } from "./useCleanupLevel";
import "./cleanupTab.css";

export interface CleanupLevelPanelProps {
  active: boolean;
  /** Opens Models. Defaults to the app-wide navigate event. */
  onOpenModels?: () => void;
}

const labelOf = (id: string) => LEVELS.find((l) => l.id === id)?.label ?? id;

export function CleanupLevelPanel({ active, onOpenModels }: CleanupLevelPanelProps) {
  const m = useCleanupLevel(active);
  const openModels = onOpenModels ?? (() => navigateTo("models"));

  if (!m.info) {
    if (m.status === "error") {
      return (
        <LoadFailed
          what="Your Cleanup level"
          detail={m.loadError ?? undefined}
          onRetry={m.reload}
        />
      );
    }
    return <LoadingRow label="Reading your Cleanup level…" />;
  }

  const info = m.info;
  const shown = m.shown ?? info.level;
  const isCustom = shown === "custom";
  const showNotice = info.cleanupOnlyModel && info.notice !== null;

  return (
    <div className="tt-cleanup" data-testid="cleanup-level-panel" data-level={shown}>
      {m.status === "error" ? (
        <LoadFailed what="The latest Cleanup level" detail={m.loadError ?? undefined} onRetry={m.reload} />
      ) : null}

      {isCustom ? (
        <div className="tt-cleanup-custom" role="note" data-testid="cleanup-custom">
          <div className="tt-cleanup-custom-text">
            <strong>Your settings do not match a level</strong>
            <span>Set in Advanced. Pick a level below, or go back to the default.</span>
          </div>
          <button
            type="button"
            className="tt-btn tt-btn-sm tt-cleanup-reset"
            onClick={() => m.choose(DEFAULT_LEVEL)}
            disabled={m.pending}
          >
            {m.pending ? "Resetting…" : "Reset to Standard"}
          </button>
        </div>
      ) : null}

      <LevelPicker
        shown={shown}
        pending={m.pending}
        lightEqualsStandard={info.lightEqualsStandard}
        onChoose={m.choose}
      />

      {m.writeError ? (
        <WriteFailed
          label={m.failedLevel ? `Cleanup level ${labelOf(m.failedLevel)}` : "The Cleanup level"}
          message={m.writeError}
          onRetry={m.failedLevel ? () => m.choose(m.failedLevel!) : undefined}
          onDismiss={m.dismissError}
        />
      ) : null}

      {showNotice ? (
        <p className="tt-cleanup-notice" role="note" data-testid="cleanup-model-notice">
          <span>{info.notice}</span>
          <button type="button" className="tt-cleanup-link" onClick={openModels}>
            Open Models
          </button>
        </p>
      ) : null}

      <div className="tt-cleanup-pair">
        <LevelSample level={shown} />
        <BacktrackExplainer on={backtrackOn(shown, info)} />
      </div>
    </div>
  );
}
