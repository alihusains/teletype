// Cleanup level copy, worked samples and the reply parser (spec B1, D1).
//
// The level is a view over existing settings, owned by the backend
// (`get_cleanup_info`, `set_cleanup_level`). Nothing here calls a model: the
// samples are fixed strings that show what each level does to one sentence.

export type CleanupLevel = "off" | "light" | "standard";
export type CleanupLevelState = CleanupLevel | "custom";

export interface CleanupInfo {
  level: CleanupLevelState;
  modelId: string;
  cleanupOnlyModel: boolean;
  lightEqualsStandard: boolean;
  backtrackEnabled: boolean;
  notice: string | null;
}

export interface LevelDef {
  id: CleanupLevel;
  label: string;
  summary: string;
  /** How many of the three meter bars are lit. */
  strength: 1 | 2 | 3;
}

export const DEFAULT_LEVEL: CleanupLevel = "standard";

/** Reading order is lightest to strongest, which is also the arrow-key order. */
export const LEVELS: readonly LevelDef[] = [
  { id: "off", label: "Off", summary: "Types exactly what you said.", strength: 1 },
  { id: "light", label: "Light", summary: "Removes ums and false starts, fixes punctuation.", strength: 2 },
  {
    id: "standard",
    label: "Standard",
    summary: "Also fixes grammar and makes it read well, in your tone.",
    strength: 3,
  },
];

const LEVEL_STATES: readonly CleanupLevelState[] = ["off", "light", "standard", "custom"];

export function isLevelState(value: unknown): value is CleanupLevelState {
  return typeof value === "string" && (LEVEL_STATES as readonly string[]).includes(value);
}

/** One spoken fragment. `cut` marks words a level removes from the output. */
export interface SpokenPart {
  text: string;
  cut?: boolean;
}

/** What the speaker said, split so the cut words can be struck through. */
export const SPOKEN: readonly SpokenPart[] = [
  { text: "um", cut: true },
  { text: " so I think we should " },
  { text: "uh", cut: true },
  { text: " meet at " },
  { text: "five, no wait,", cut: true },
  { text: " six on Friday and " },
  { text: "like", cut: true },
  { text: " go over " },
  { text: "the", cut: true },
  { text: " the budget" },
];

export const SPOKEN_TEXT = SPOKEN.map((p) => p.text).join("");

export const SAMPLE_OUTPUT: Readonly<Record<CleanupLevel, string>> = {
  off: SPOKEN_TEXT,
  light: "So I think we should meet at six on Friday and go over the budget.",
  standard: "Let's meet at six on Friday to go over the budget.",
};

/** What each level does to the sample, in a few words under the output. */
export const SAMPLE_NOTE: Readonly<Record<CleanupLevel, string>> = {
  off: "Nothing removed. Your dictionary and spoken punctuation still apply.",
  light: "Fillers and the false start are gone. Your wording stays.",
  standard: "Reworded so it reads well. Same meaning, same tone.",
};

/**
 * Validates a `get_cleanup_info` reply. The browser preview answers unknown
 * commands with null, and a stale backend could send an old shape, so a bad
 * reply is a load failure, never a silent default.
 */
export function parseCleanupInfo(raw: unknown): CleanupInfo {
  if (!raw || typeof raw !== "object") {
    throw new Error("The app sent no Cleanup settings.");
  }
  const r = raw as Record<string, unknown>;
  if (!isLevelState(r.level)) {
    throw new Error("The app sent a Cleanup level this screen does not know.");
  }
  return {
    level: r.level,
    modelId: typeof r.modelId === "string" ? r.modelId : "",
    cleanupOnlyModel: r.cleanupOnlyModel === true,
    lightEqualsStandard: r.lightEqualsStandard === true,
    backtrackEnabled: r.backtrackEnabled !== false,
    notice: typeof r.notice === "string" && r.notice.trim() ? r.notice : null,
  };
}

/** Whether "changing your mind mid-sentence" is handled at this level. */
export function backtrackOn(level: CleanupLevelState, info: CleanupInfo | null): boolean {
  if (level === "off") return false;
  if (level === "custom") return info?.backtrackEnabled ?? true;
  return true;
}
