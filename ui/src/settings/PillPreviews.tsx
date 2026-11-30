// Miniature, animated copies of each recording pill style, shown in the pill
// style picker on the Settings System tab. Moved out of SettingsScreen.tsx
// unchanged so the screen file stays a thin shell.

import type { CSSProperties } from "react";
import { useEffect, useRef, useState } from "react";
import { RainbowLips, RainbowMeter } from "../pill";

const PILL_PREVIEW_CLOCK = "0:07";
// The default pill's live waveform collapses to baseline dots between
// syllables. At preview scale that reads as "not animating", so keep the
// original seven-bar shape as a floor and let the live level stream grow it.
const PILL_PREVIEW_WAVE = [6, 14, 22, 16, 20, 12, 8];

// Feeds one shared 33 ms level stream to every preview in the picker, so all
// cards animate together exactly like the live pill. The timer only runs
// while the Settings tab is actually on screen and the window is visible:
// every screen stays mounted (display: none), so an unthrottled 30 FPS timer
// would burn CPU and battery in the background forever.
export function usePillPreviewLevels(active: boolean): number[] {
  const [levels, setLevels] = useState<number[]>(() => new Array(34).fill(0));
  const startRef = useRef(Date.now());
  useEffect(() => {
    if (!active) return;
    let visible = document.visibilityState === "visible";
    const onVisibility = () => {
      visible = document.visibilityState === "visible";
    };
    document.addEventListener("visibilitychange", onVisibility);
    const start = startRef.current;
    const id = window.setInterval(() => {
      if (!visible) return;
      const t = (Date.now() - start) / 1000;
      const v = Math.max(0, Math.min(1, 0.55 * Math.sin(t * 2.1) + 0.3 * Math.sin(t * 7.7) + Math.abs(Math.sin(t * 0.3)) * 0.6));
      setLevels((prev) => [...prev.slice(1), v]);
    }, 33);
    return () => {
      window.clearInterval(id);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [active]);
  return levels;
}

// The previews are miniature copies of the live pill, so they use the same
// tokens as CAPSULE/CLOCK in pill.tsx: --surface, --shadow-3, --text. That
// also makes them follow the app theme: a light pill in light mode and a
// dark pill in dark mode, exactly like the real thing.
function previewClockStyle(): CSSProperties {
  return {
    fontVariantNumeric: "tabular-nums",
    color: "var(--text)",
  };
}

function previewCapsule(width: number): CSSProperties {
  return {
    // Cap the width so the widest preview (Level Rail, 24 bars) fits inside
    // its card at the smallest grid column (280px - 24px padding = 256px).
    // `flexShrink: 1` lets a narrower column squeeze it further without the
    // pill spilling past the card edge (item 12).
    maxWidth: Math.min(width, 256),
    width: "100%",
    height: 44,
    borderRadius: 22,
    background: "var(--surface)",
    boxShadow: "var(--shadow-3)",
    display: "flex",
    alignItems: "center",
    gap: 12,
    padding: "0 18px",
    flexShrink: 1,
  };
}

function TeletypePreview({ levels }: { levels: number[] }) {
  // Animate the compact 7-bar miniature from the same live level stream as the
  // other previews. The full live pill renders all 34 bars; seven is the right
  // density for this 150px capsule.
  const recent = levels.slice(-7);
  return (
    <div style={previewCapsule(150)}>
      <span
        style={{
          position: "relative",
          width: 18,
          height: 18,
          borderRadius: "50%",
          background: "var(--danger-soft)",
          display: "inline-flex",
          alignItems: "center",
          justifyContent: "center",
          flexShrink: 0,
        }}
      >
        <span
          style={{
            position: "absolute",
            width: 8,
            height: 8,
            borderRadius: "50%",
            background: "var(--danger)",
            opacity: 0.35,
            animation: "tt-ping 1.4s cubic-bezier(0,0,0.2,1) infinite",
          }}
        />
        <span style={{ position: "relative", width: 8, height: 8, borderRadius: "50%", background: "var(--danger)" }} />
      </span>
      <div style={{ display: "flex", alignItems: "center", gap: 2, height: 22, flex: 1, overflow: "hidden" }}>
        {recent.map((level, i) => {
          const v = Math.max(0, Math.min(1, level));
          return (
            <span
              key={i}
              style={{
                width: 2.5,
                height: Math.max(4, Math.min(22, PILL_PREVIEW_WAVE[i] * (0.5 + 0.7 * v) + 4 * v)),
                borderRadius: 999,
                background: "var(--accent)",
                transition: "height 90ms ease-out",
              }}
            />
          );
        })}
      </div>
    </div>
  );
}

function ClassicPreview({ levels }: { levels: number[] }) {
  return (
    <div style={previewCapsule(185)}>
      <div style={{ flex: 1, minWidth: 0, height: 30 }}>
        <RainbowLips levels={levels} bars={26} />
      </div>
      <span style={{ flexShrink: 0, ...previewClockStyle(), fontSize: 15, fontWeight: 700, letterSpacing: 1 }}>{PILL_PREVIEW_CLOCK}</span>
    </div>
  );
}

function LevelRailPreview({ levels }: { levels: number[] }) {
  const hist = [...levels.slice(-24)];
  while (hist.length < 24) hist.unshift(0);
  return (
    <div style={{ ...previewCapsule(288), gap: 14 }}>
      <span style={{ ...previewClockStyle(), fontSize: 14, fontWeight: 700 }}>{PILL_PREVIEW_CLOCK}</span>
      <div style={{ display: "flex", alignItems: "center", gap: 2, height: 28, flex: 1 }}>
        {hist.map((lv, i) => (
          <span
            key={i}
            style={{
              // Flexible bars: the 24-bar meter scales to whatever width the
              // card gives it instead of overflowing past the pill edge.
              flex: "1 1 3px",
              maxWidth: 4,
              height: Math.max(28 * 0.14, lv * 28),
              borderRadius: 1.5,
              background: "var(--accent)",
              transition: "height 80ms ease-out",
            }}
          />
        ))}
      </div>
    </div>
  );
}

function ReadingWellPreview({ levels }: { levels: number[] }) {
  return (
    <div
      style={{
        width: "100%",
        maxWidth: 256,
        height: 96,
        borderRadius: "var(--radius)",
        background: "var(--surface)",
        boxShadow: "var(--shadow-3)",
        display: "flex",
        flexDirection: "column",
        overflow: "hidden",
        flexShrink: 1,
      }}
    >
      {/* Compact header at preview scale: the meter takes the remaining room,
          so the LISTENING badge never overflows the 256px capsule. */}
      <div style={{ display: "flex", alignItems: "center", gap: 8, padding: "10px 12px 8px 12px" }}>
        <span style={{ ...previewClockStyle(), fontSize: 14, fontWeight: 700, flexShrink: 0 }}>{PILL_PREVIEW_CLOCK}</span>
        <div style={{ display: "flex", flex: "1 1 0", minWidth: 0, overflow: "hidden" }}>
          <RainbowMeter levels={levels} height={16} />
        </div>
        <span style={{ fontSize: 9.5, fontWeight: 700, letterSpacing: 1, color: "var(--text-secondary)", padding: "2px 8px", borderRadius: 999, background: "var(--surface-2)", display: "inline-flex", alignItems: "center", gap: 5, flexShrink: 0, whiteSpace: "nowrap" }}>
          <span style={{ width: 5, height: 5, borderRadius: "50%", background: "var(--accent)" }} />
          LISTENING
        </span>
      </div>
      <div style={{ borderTop: "1px solid var(--border-subtle)" }} />
      <div style={{ flex: 1, padding: "10px 16px 10px 16px", background: "var(--surface-2)" }}>
        <p style={{ fontSize: 13, lineHeight: 1.5, color: "var(--text)", margin: 0 }}>Listening…</p>
      </div>
    </div>
  );
}

function DotGridPreview({ levels }: { levels: number[] }) {
  const [step, setStep] = useState(0);
  useEffect(() => {
    const id = window.setInterval(() => setStep((s) => s + 1), 100);
    return () => window.clearInterval(id);
  }, []);
  // Same geometry as the live pill (24 x 3) at half dot size.
  const cols = 15;
  const rows = 3;
  const dot = 4;
  const gap = 2;
  const hist = [...levels.slice(-cols)];
  while (hist.length < cols) hist.unshift(0);
  const speaking = levels.length > 0 && levels[levels.length - 1] > 0.05;
  const mid = Math.floor(rows / 2);
  const center = { x: Math.floor(cols / 2), y: mid };
  return (
    <div style={previewCapsule(150)}>
      <span style={{ ...previewClockStyle(), fontSize: 14, fontWeight: 700, flexShrink: 0 }}>{PILL_PREVIEW_CLOCK}</span>
      <div
        style={{
          display: "grid",
          // Dots scale to the available width (min 3px, max 4px) so the
          // matrix never overflows the pill at narrow card widths (item 12).
          gridTemplateColumns: `repeat(${cols}, minmax(3px, 4px))`,
          gap,
          pointerEvents: "none",
          overflow: "hidden",
        }}
      >
        {Array.from({ length: rows * cols }, (_, k) => {
          const y = Math.floor(k / cols);
          const x = k % cols;
          let on = false;
          if (speaking) {
            const chunk = 1 / (mid + 1);
            on = (hist[x] ?? 0) >= Math.abs(mid - y) * chunk + 0.02;
          } else {
            on = x === center.x && y === center.y && step % 9 !== 0;
          }
          return (
            <span
              key={k}
              style={{
                width: "100%",
                height: dot,
                borderRadius: "50%",
                background: "var(--accent)",
                opacity: on ? 1 : 0.12,
                transition: "opacity 90ms linear",
              }}
            />
          );
        })}
      </div>
    </div>
  );
}

// The glow pill at full size: the 108x36 recording capsule (dot plus an
// 11-bar lane fed by the shared preview levels) beside the 36px working
// circle it folds into. The ring is static here; the live pill spins it.
const GLOW_PREVIEW_RING =
  "conic-gradient(from 0deg, transparent 0deg, #8a2be2 200deg, #4169e1 290deg, #1e90ff 340deg, #00ffff 356deg, transparent 360deg)";
const GLOW_PREVIEW_MASK = "radial-gradient(farthest-side, transparent calc(100% - 2px), #000 calc(100% - 1.5px))";

function GlowPreview({ levels }: { levels: number[] }) {
  // The live pill samples its history every 80ms; the preview stream ticks
  // every 33ms, so every third sample gives the same bar spacing (11 adjacent
  // samples would be one flat comb).
  const hist = levels.filter((_, i) => (levels.length - 1 - i) % 3 === 0).slice(-11);
  while (hist.length < 11) hist.unshift(0);
  const shell: CSSProperties = {
    position: "relative",
    boxSizing: "border-box",
    height: 36,
    borderRadius: 18,
    background: "var(--surface)",
    boxShadow: "var(--shadow-3)",
    border: "0.5px solid var(--border-subtle)",
    flexShrink: 0,
  };
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
      <div style={{ ...shell, width: 108, display: "flex", alignItems: "center", gap: 6, paddingLeft: 6 }}>
        <span style={{ display: "inline-flex", width: 24, height: 24, alignItems: "center", justifyContent: "center", flexShrink: 0 }}>
          <span style={{ width: 10, height: 10, borderRadius: "50%", background: "var(--danger)" }} />
        </span>
        <span style={{ display: "flex", alignItems: "center", justifyContent: "center", gap: 3, width: 60, height: 22 }}>
          {hist.map((lv, i) => (
            <span
              key={i}
              style={{
                width: 2,
                height: 22,
                flexShrink: 0,
                borderRadius: 1,
                background: "var(--text)",
                opacity: 0.9,
                transform: `scaleY(${(4 + Math.max(0, Math.min(1, lv)) * 18) / 22})`,
                transition: "transform 75ms linear",
              }}
            />
          ))}
        </span>
      </div>
      <div style={{ ...shell, width: 36, display: "flex", alignItems: "center", justifyContent: "center", gap: 2 }}>
        <span
          style={{
            position: "absolute",
            inset: 0,
            borderRadius: "50%",
            background: GLOW_PREVIEW_RING,
            mask: GLOW_PREVIEW_MASK,
            WebkitMask: GLOW_PREVIEW_MASK,
            opacity: 0.8,
          }}
        />
        {[8, 12, 8].map((h, i) => (
          <span key={i} style={{ width: 2.5, height: h, borderRadius: 999, background: "var(--text)", opacity: 0.7 }} />
        ))}
      </div>
    </div>
  );
}

export function PillStylePreview({ value, levels }: { value: string; levels: number[] }) {
  if (value === "glow") return <GlowPreview levels={levels} />;
  if (value === "classic") return <ClassicPreview levels={levels} />;
  if (value === "levelRail") return <LevelRailPreview levels={levels} />;
  if (value === "well") return <ReadingWellPreview levels={levels} />;
  if (value === "dotGrid") return <DotGridPreview levels={levels} />;
  return <TeletypePreview levels={levels} />;
}
