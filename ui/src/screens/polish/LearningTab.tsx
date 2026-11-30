// Polish > Learning tab (spec P2-4, section B1): two switches and what
// Teletype learned. Per-app language overrides live in Settings General
// Advanced (spec F6), and the learned-word undo window and
// learn-names-from-screen flag are INTERNAL, so none of them appear here.
// "Delete all learning data" has one home, Settings > Privacy (P3-3); this tab
// only links to it. That control deletes the learning history file only
// (learned words and edit history), so the note points to Forget everything
// here for the full reset of learned rules and words (review finding F10).

import { LoadFailed, LoadingRow } from "../../components/StateRows";
import { navigateTo } from "../../lib/useTauriEvent";
import { LinkButton } from "../../settings/primitives";
import { LearningSwitches } from "./learning/LearningSwitches";
import { useLearningData } from "./learning/useLearningData";
import { WhatTeletypeLearned } from "./learning/WhatTeletypeLearned";

export interface LearningTabProps {
  /** True only while this tab is shown on a shown screen. Gates refetch and event listeners. */
  active: boolean;
}

export function LearningTab({ active }: LearningTabProps) {
  const { profile, terms } = useLearningData(active);

  return (
    <div className="tt-polish-tab-body tt-learn">
      {profile.status === "error" && !profile.data ? (
        <LoadFailed
          what="Your learning settings"
          detail="Teletype could not read your learning settings from this computer. Nothing was lost; the file may be in use by another Teletype window."
          onRetry={profile.reload}
        />
      ) : !profile.data ? (
        <LoadingRow label="Reading your learning settings…" />
      ) : (
        <>
          <LearningSwitches profile={profile} />
          <WhatTeletypeLearned profile={profile} terms={terms} />
        </>
      )}
      <p className="tt-learn-note">
        To forget every learned rule and learned word at once, use Forget everything on this tab. To delete the
        learning history file (the words learned from your edits and the edit history behind them), use{" "}
        <LinkButton onClick={() => navigateTo("settings:privacy")}>Delete all learning data in Settings, Privacy</LinkButton>.
      </p>
    </div>
  );
}
