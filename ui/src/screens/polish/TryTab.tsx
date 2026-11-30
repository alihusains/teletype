// Polish > Try it tab (spec B1, P2-6): the existing before-and-after
// playground, unchanged in behaviour. The lead line says what a run uses.

import type { ComponentProps } from "react";

import { TryItBand } from "./TryItBand";

export type TryTabProps = ComponentProps<typeof TryItBand>;

export function TryTab(props: TryTabProps) {
  return (
    <div className="tt-polish-tab-body">
      <p className="tt-polish-tab-note" data-testid="try-lead">
        Uses your current Style. Your Cleanup level shapes every dictation; this preview always runs the
        model, so you can see what it would do with your words.
      </p>
      <TryItBand {...props} />
    </div>
  );
}
