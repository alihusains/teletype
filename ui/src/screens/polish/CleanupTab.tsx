// Polish > Cleanup tab (spec P2-3). The Off, Light and Standard choice with
// its sample, backtrack explainer and model notice. The "What Polish fixes"
// rules and list format moved to Advanced (spec B1, P2-6), and the old model
// limit note went with them: the level panel carries the model notice now.

import { CleanupLevelPanel } from "./cleanup/CleanupLevelPanel";

export interface CleanupTabProps {
  /**
   * False while the tab or screen is hidden: no read, no event subscription.
   * Defaults to true because the shell mounts a tab body only once it is shown.
   */
  active?: boolean;
  onOpenModels?: () => void;
}

export function CleanupTab({ active = true, onOpenModels }: CleanupTabProps) {
  return (
    <div className="tt-polish-tab-body">
      <CleanupLevelPanel active={active} onOpenModels={onOpenModels} />
    </div>
  );
}
