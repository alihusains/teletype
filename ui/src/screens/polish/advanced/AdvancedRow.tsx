// Layout pieces for Polish > Advanced: the collapsed area, a titled group card,
// and one labelled row. Styling lives in advanced.css, on tokens only.

import { useId, useState } from "react";
import type { ReactNode } from "react";

import { Icon } from "../../../components/Icon";
import { WriteFailed } from "../../../components/StateRows";

import "./advanced.css";

/** The collapsed Advanced area. Closed by default; the summary sits outside
 *  the button so the button's name stays just the title. */
export function AdvancedDisclosure({
  title,
  summary,
  children,
}: {
  title: string;
  summary: string;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const bodyId = useId();
  const summaryId = useId();
  return (
    <section className="tt-adv-disclosure" data-open={open ? "true" : undefined}>
      <button
        type="button"
        className="tt-adv-disclosure-toggle"
        aria-expanded={open}
        aria-controls={bodyId}
        aria-describedby={summaryId}
        onClick={() => setOpen((v) => !v)}
      >
        <Icon name="chevron-right" size={16} className="tt-adv-chevron" aria-hidden="true" />
        <span className="tt-adv-disclosure-title">{title}</span>
      </button>
      <p id={summaryId} className="tt-adv-disclosure-summary">
        {summary}
      </p>
      {open ? (
        <div id={bodyId} role="region" aria-label={title} className="tt-adv-disclosure-body">
          {children}
        </div>
      ) : null}
    </section>
  );
}

/** A titled card holding one or more rows. */
export function AdvancedGroup({ title, children }: { title: string; children: ReactNode }) {
  const headingId = useId();
  return (
    <section className="tt-adv-group" aria-labelledby={headingId}>
      <h3 id={headingId} className="tt-adv-group-title">
        {title}
      </h3>
      <div className="tt-adv-card">{children}</div>
    </section>
  );
}

/**
 * One Advanced row. `setting` names the backing `Settings` key for the
 * visibility guard (spec F2). `control` sits on the right of the title; `body`
 * spans the row below it, for lists and editors.
 */
export function AdvancedRow({
  title,
  hint,
  setting,
  control,
  children,
  error,
  onDismissError,
}: {
  title: string;
  hint?: ReactNode;
  setting: string;
  control?: ReactNode;
  children?: ReactNode;
  error?: string | null;
  onDismissError?: () => void;
}) {
  const titleId = useId();
  return (
    <div className="tt-adv-row" data-setting={setting} data-settings-label={title} role="group" aria-labelledby={titleId}>
      <div className="tt-adv-row-head">
        <div className="tt-adv-row-text">
          <h4 id={titleId} className="tt-adv-row-title">
            {title}
          </h4>
          {hint ? <p className="tt-adv-row-hint">{hint}</p> : null}
        </div>
        {control ? <div className="tt-adv-row-control">{control}</div> : null}
      </div>
      {children ? <div className="tt-adv-row-body">{children}</div> : null}
      {error ? (
        <div className="tt-adv-row-error">
          <WriteFailed label={title} message={error} onDismiss={onDismissError} />
        </div>
      ) : null}
    </div>
  );
}
