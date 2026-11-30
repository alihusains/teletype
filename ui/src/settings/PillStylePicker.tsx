// The recording pill style picker for the Settings System tab: one card per
// style, each with a live miniature of the pill.

import { PillStylePreview, usePillPreviewLevels } from "./PillPreviews";

export const PILL_STYLES: { value: string; label: string; hint: string }[] = [
  { value: "default", label: "Teletype", hint: "The Teletype capsule: red dot, waveform, and expandable details." },
  { value: "classic", label: "Classic Capsule", hint: "The first-release design and current default: audio-reactive bars with a timer. Compact." },
  { value: "levelRail", label: "Level Rail", hint: "A 24-bar level meter with a timer." },
  { value: "well", label: "Reading Well", hint: "A wider panel with a header and a live-preview well." },
  { value: "dotGrid", label: "Dot Matrix", hint: "A retro dot-matrix grid that reacts to your voice, with sweep and scan animations. Ported from LiveKit Agents UI." },
  { value: "glow", label: "Glow", hint: "A small capsule with a live voice meter that folds into a glowing circle while Teletype works. Adapted from OpenWhispr (MIT)." },
];

export const PILL_POSITIONS: { value: string; label: string }[] = [
  { value: "topLeft", label: "Top left" },
  { value: "topCenter", label: "Top center" },
  { value: "topRight", label: "Top right" },
  { value: "centerLeft", label: "Middle left" },
  { value: "center", label: "Middle" },
  { value: "centerRight", label: "Middle right" },
  { value: "bottomLeft", label: "Bottom left" },
  { value: "bottomCenter", label: "Bottom center" },
  { value: "bottomRight", label: "Bottom right" },
];

export type PreviewTheme = "app" | "light" | "dark";

export function PillStylePicker({
  value,
  onSelect,
  active,
  previewTheme,
}: {
  value: string;
  onSelect: (v: string) => void;
  /** Runs the shared preview animation only while the picker is on screen. */
  active: boolean;
  previewTheme: PreviewTheme;
}) {
  const levels = usePillPreviewLevels(active);
  return (
    <div className="tt-pill-grid" role="radiogroup" aria-label="Pill style">
      {PILL_STYLES.map((style) => {
        const selected = value === style.value;
        return (
          <button
            key={style.value}
            type="button"
            role="radio"
            aria-checked={selected}
            className="tt-pill-option"
            onClick={() => onSelect(style.value)}
          >
            <div
              className="tt-pill-stage"
              data-preview-theme={previewTheme === "app" ? undefined : previewTheme}
              style={{ marginBottom: 10 }}
            >
              <PillStylePreview value={style.value} levels={levels} />
            </div>
            <div className="tt-pill-option-name">
              {style.label}
              {selected ? <span aria-hidden="true">✓</span> : null}
            </div>
            <div className="tt-pill-option-hint">{style.hint}</div>
          </button>
        );
      })}
    </div>
  );
}
