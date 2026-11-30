// Wire shapes and display helpers for the Polish > Learning tab (spec P2-4).
// Moved here from the retired PersonalizationScreen.tsx (deleted in P3-3).
// The profile is `UserProfile`, serde camelCase (BUG-08).

export interface Preference {
  id: string;
  description: string;
  phrase: string;
  explicit: boolean;
  /** Serialized PreferenceScope: "global" or { appType: "email" | ... }. */
  scope: string | { appType: string };
  count: number;
  createdAt: number;
  updatedAt: number;
  /** Set on a learned word correction (personalization::Preference). */
  learnedFrom?: string;
  learnedTo?: string;
}

export interface Profile {
  language: string;
  preferences: Preference[];
  learnFromEdits: boolean;
  learnAppSpecific: boolean;
  learnTerminology: boolean;
}

/** One row of `list_learned_terms` (LearnedTermRow). `writtenAs` is a single
 *  string in Rust (`written_as: String`); older UI code typed it as an array,
 *  so both are accepted and normalised by `writtenText`. */
export interface LearnedTerm {
  id: number;
  heardAs: string[];
  writtenAs: string | string[];
  source: "edit" | "settle" | "contacts";
  evidence: number;
  lastSeen: number;
}

/** `list_contacts` row (crates/teletype-core/src/learning/contacts.rs). */
export interface ContactRecord {
  givenName: string;
  familyName: string;
  nickname?: string | null;
  organization?: string | null;
}

/** `import_contacts_apply` result (crates/teletype-desktop/src/contacts_cmd.rs). */
export interface ContactsImportResult {
  added: number;
  aliasesAdded: number;
  unchanged: number;
  tombstonedSkipped: number;
}

export function writtenText(t: LearnedTerm): string {
  return Array.isArray(t.writtenAs) ? t.writtenAs.join(", ") : t.writtenAs;
}

export function sourceLabel(source: LearnedTerm["source"]): string {
  switch (source) {
    case "edit":
      return "From your edits";
    case "settle":
      return "Kept corrections";
    case "contacts":
      return "Contacts";
    default:
      return "Learned";
  }
}

const APP_TYPE_LABELS: Record<string, string> = {
  email: "Email apps",
  chat: "Chat apps",
  social: "Social apps",
  coding: "Coding apps",
  document: "Document apps",
  browser: "Browser apps",
  terminal: "Terminal apps",
  unknown: "Other apps",
};

export function scopeLabel(p: Preference): string {
  const t =
    typeof p.scope === "object" && p.scope !== null && "appType" in p.scope ? p.scope.appType : null;
  return t === null ? "Everywhere" : (APP_TYPE_LABELS[t] ?? t);
}

/** A learned rule reaches the model once seen twice: the filter in
 *  personalization::packet::resolve (`explicit || count >= 2`). */
export function isApplied(p: Preference): boolean {
  return p.explicit || p.count >= 2;
}

export function dateString(ms: number): string | null {
  if (!ms) return null;
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return null;
  return d.toLocaleDateString(undefined, { day: "numeric", month: "short" });
}

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}
