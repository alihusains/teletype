// One category row: a native radio group styled as segmented tiles, and a
// sample of the same sentence in the selected (or hovered, or focused) style.
// Options the current model cannot honour are hidden, not greyed (spec C3).

import { useState } from "react";

import { WriteFailed } from "../../../components/StateRows";

import { sampleFor, STYLE_SAMPLES } from "./samples";
import { labelForTone, shownTone, toneLabel } from "./types";
import type { CategoryRow, StyleCategory, StyleTone } from "./types";

/** Which apps land in each row, from `style_category::category_for_app`. */
const WHERE: Record<StyleCategory, string> = {
  personal: "iMessage, WhatsApp and other messengers",
  work: "Slack, Teams and LinkedIn",
  email: "Your email app",
  other: "Documents, notes and every other app",
};

export interface StyleRowProps {
  row: CategoryRow;
  pending: boolean;
  writeError: string | null;
  failedTone: StyleTone | null;
  onChoose: (tone: StyleTone) => void;
  onDismissError: () => void;
}

export function StyleRow({ row, pending, writeError, failedTone, onChoose, onDismissError }: StyleRowProps) {
  const [preview, setPreview] = useState<StyleTone | null>(null);
  const options = row.options.filter((o) => o.available);
  const chosen = shownTone(row);
  const sampleTone = preview ?? chosen;
  const sampleOption = options.find((o) => o.tone === sampleTone);
  const name = `tt-style-${row.category}`;
  const sampleId = `${name}-sample`;
  const downgraded = row.tone !== row.effectiveTone && !row.options.some((o) => o.tone === row.tone && o.available);

  return (
    <fieldset
      className="tt-style-row"
      data-testid={`style-row-${row.category}`}
      aria-busy={pending || undefined}
      aria-describedby={sampleId}
    >
      <legend className="tt-style-row-title">{row.label}</legend>
      <p className="tt-style-row-where">{WHERE[row.category]}</p>
      <div className="tt-style-seg" role="presentation" onMouseLeave={() => setPreview(null)}>
        {options.map((o) => {
          const checked = o.tone === chosen;
          return (
            <label
              key={o.tone}
              className="tt-style-seg-item"
              data-checked={checked || undefined}
              data-saving={(checked && pending) || undefined}
              onMouseEnter={() => setPreview(o.tone)}
            >
              <input
                type="radio"
                className="tt-style-radio"
                name={name}
                value={o.tone}
                checked={checked}
                onChange={() => onChoose(o.tone)}
                onFocus={() => setPreview(o.tone)}
                onBlur={() => setPreview(null)}
              />
              <span className="tt-style-seg-label">{toneLabel(o)}</span>
              {o.tone === "auto" ? <span className="tt-style-seg-tag">Default</span> : null}
            </label>
          );
        })}
      </div>

      <div className="tt-style-sample" id={sampleId} data-previewing={preview !== null && preview !== chosen ? "true" : undefined}>
        <p className="tt-style-sample-said">
          <span className="tt-style-sample-label">You say</span>
          <span>{STYLE_SAMPLES[row.category].spoken}</span>
        </p>
        <p className="tt-style-sample-out-row" aria-live="polite">
          <span className="tt-style-sample-label">
            {sampleOption ? toneLabel(sampleOption) : labelForTone(sampleTone)}
          </span>
          {/* Keyed by style so the new line fades in instead of swapping in place. */}
          <span key={sampleTone} className="tt-style-sample-out" data-testid={`style-sample-${row.category}`}>
            {sampleFor(row.category, sampleTone)}
          </span>
        </p>
        {sampleOption?.description ? <p className="tt-style-sample-desc">{sampleOption.description}</p> : null}
      </div>

      {pending ? (
        <span className="tt-style-saving" role="status">
          Saving…
        </span>
      ) : null}
      {downgraded ? (
        <p className="tt-style-row-note" role="note" data-testid={`style-downgraded-${row.category}`}>
          {labelForTone(row.tone)} needs a larger polish model. Your dictations here get {labelForTone(row.effectiveTone)} until you switch.
        </p>
      ) : null}
      {writeError ? (
        <WriteFailed
          label={failedTone ? `${row.label}: ${labelForTone(failedTone)}` : row.label}
          message={writeError}
          onRetry={failedTone ? () => onChoose(failedTone) : undefined}
          onDismiss={onDismissError}
        />
      ) : null}
    </fieldset>
  );
}
