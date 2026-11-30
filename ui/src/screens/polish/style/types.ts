// Payload types and parsers for the Polish > Style tab (spec B1 Style rows, C).
//
// The backend (B2, `commands/style_categories.rs`) owns the category table,
// the browser and AI chat switches and the per-app overrides. Every reply is
// parsed here so a malformed payload renders as a failed read, not as a tab
// that silently shows the wrong choice.

export type StyleCategory = "personal" | "work" | "email" | "other";
export type StyleTone = "auto" | "formal" | "casual" | "veryCasual" | "excited";
export type CategoryFlag = "applyInBrowsers" | "applyInAiChat";

export const CATEGORIES: readonly StyleCategory[] = ["personal", "work", "email", "other"];
export const TONES: readonly StyleTone[] = ["auto", "formal", "casual", "veryCasual", "excited"];
/** Category keys the backend refuses as app keys. */
export const RESERVED_APP_KEYS: readonly string[] = CATEGORIES;

export interface ToneOption {
  tone: StyleTone;
  label: string;
  description: string;
  /** False: the current model cannot honour it. The tab hides the option. */
  available: boolean;
}

export interface CategoryRow {
  category: StyleCategory;
  label: string;
  /** The stored tone. */
  tone: StyleTone;
  /** What a dictation actually gets on the current model. */
  effectiveTone: StyleTone;
  options: ToneOption[];
}

export interface StyleCategoriesView {
  categories: CategoryRow[];
  applyInBrowsers: boolean;
  applyInAiChat: boolean;
  modelId: string;
  noStyleNote: string;
}

export interface AppStyleOverride {
  appKey: string;
  styleId: string;
  /** The built-in tone, null for a user-made style. */
  tone: StyleTone | null;
  styleName: string;
}

/** Owner decision: Auto is shown as "Match my tone" everywhere in the tab. */
export const AUTO_LABEL = "Match my tone";

export function toneLabel(option: Pick<ToneOption, "tone" | "label">): string {
  return option.tone === "auto" ? AUTO_LABEL : option.label;
}

const FALLBACK_TONE_LABELS: Record<StyleTone, string> = {
  auto: AUTO_LABEL,
  formal: "Formal",
  casual: "Casual",
  veryCasual: "Very casual",
  excited: "Excited",
};

export function labelForTone(tone: StyleTone): string {
  return FALLBACK_TONE_LABELS[tone];
}

const isObj = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;
const isStr = (v: unknown): v is string => typeof v === "string";

export function isTone(v: unknown): v is StyleTone {
  return isStr(v) && (TONES as readonly string[]).includes(v);
}

function isCategory(v: unknown): v is StyleCategory {
  return isStr(v) && (CATEGORIES as readonly string[]).includes(v);
}

function bad(what: string): never {
  throw new Error(`The app sent ${what} this version cannot read.`);
}

function parseOption(raw: unknown): ToneOption {
  if (!isObj(raw) || !isTone(raw.tone) || typeof raw.available !== "boolean") bad("a style choice");
  return {
    tone: raw.tone,
    label: isStr(raw.label) && raw.label ? raw.label : labelForTone(raw.tone),
    description: isStr(raw.description) ? raw.description : "",
    available: raw.available,
  };
}

function parseRow(raw: unknown): CategoryRow {
  if (!isObj(raw) || !isCategory(raw.category) || !isTone(raw.tone) || !Array.isArray(raw.options)) {
    bad("a style row");
  }
  return {
    category: raw.category,
    label: isStr(raw.label) && raw.label ? raw.label : raw.category,
    tone: raw.tone,
    effectiveTone: isTone(raw.effectiveTone) ? raw.effectiveTone : raw.tone,
    options: raw.options.map(parseOption),
  };
}

export function parseCategoriesView(raw: unknown): StyleCategoriesView {
  if (!isObj(raw) || !Array.isArray(raw.categories)) bad("a Style view");
  if (typeof raw.applyInBrowsers !== "boolean" || typeof raw.applyInAiChat !== "boolean") bad("a Style view");
  const rows = raw.categories.map(parseRow);
  // Render in the spec's order, whatever order the reply used.
  const categories = CATEGORIES.map((c) => rows.find((r) => r.category === c)).filter(
    (r): r is CategoryRow => r !== undefined,
  );
  return {
    categories,
    applyInBrowsers: raw.applyInBrowsers,
    applyInAiChat: raw.applyInAiChat,
    modelId: isStr(raw.modelId) ? raw.modelId : "",
    noStyleNote: isStr(raw.noStyleNote) ? raw.noStyleNote.trim() : "",
  };
}

export function parseOverrides(raw: unknown): AppStyleOverride[] {
  if (!Array.isArray(raw)) bad("a per-app style list");
  return raw.map((item) => {
    if (!isObj(item) || !isStr(item.appKey) || !isStr(item.styleId)) bad("a per-app style");
    return {
      appKey: item.appKey,
      styleId: item.styleId,
      tone: isTone(item.tone) ? item.tone : null,
      styleName: isStr(item.styleName) ? item.styleName : item.styleId,
    };
  });
}

/** What the row shows as chosen: a hidden (unavailable) stored tone shows as the tone dictations get. */
export function shownTone(row: CategoryRow): StyleTone {
  const visible = row.options.some((o) => o.tone === row.tone && o.available);
  return visible ? row.tone : row.effectiveTone;
}
