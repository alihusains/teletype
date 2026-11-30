// Static index of every control on the Settings screen and the Polish screen
// (spec F3, P3-4), so search can find a row that is on another tab, inside a
// closed Advanced area, or on Polish.
//
// Settings entries: `label` is the exact `data-settings-label` the row
// renders, which is how the screen finds the row after switching tabs.
// `anchor`, when set, is the label of the element to scroll to instead (a
// control that lives inside a larger editor).
//
// Polish entries (`screen: "transforms"`): picking one navigates to
// `transforms:<tab>`; `label` is the control's visible title on that tab.
//
// `keywords` carry old labels and plain synonyms so muscle memory still works
// after the rename. Internal settings are deliberately absent.

import type { PolishTab } from "../screens/polish/polishRoutes";
import { POLISH_TABS } from "../screens/polish/polishRoutes";
import { search } from "./settingsSearch";
import type { SettingsTabId } from "./tabs/shared";

export type SettingsArea = "main" | "advanced";

interface IndexEntryBase {
  label: string;
  /** The camelCase Settings key the control writes, when it writes one. */
  setting?: string;
  /** Further keys the same control writes (the Cleanup level writes three). */
  alsoWrites?: string[];
  keywords?: string[];
  anchor?: string;
}

/** A row on one of the four Settings tabs. */
export interface SettingsTabEntry extends IndexEntryBase {
  screen?: "settings";
  tab: SettingsTabId;
  area: SettingsArea;
}

/** A control on a Polish tab. Polish has no collapsed areas: Advanced is a tab. */
export interface PolishTabEntry extends IndexEntryBase {
  screen: "transforms";
  tab: PolishTab;
  area: "main";
}

export type SettingsIndexEntry = SettingsTabEntry | PolishTabEntry;

export function isPolishEntry(entry: SettingsIndexEntry): entry is PolishTabEntry {
  return entry.screen === "transforms";
}

/** The navigate route for a Polish entry: `transforms:<tab>`. */
export function polishRoute(entry: PolishTabEntry): string {
  return `transforms:${entry.tab}`;
}

const polish = (
  tab: PolishTab,
  label: string,
  extra: Omit<IndexEntryBase, "label"> = {},
): PolishTabEntry => ({ screen: "transforms", tab, area: "main", label, ...extra });

export const SETTINGS_INDEX: SettingsIndexEntry[] = [
  // General
  { label: "Dictation shortcut", setting: "hotkey", tab: "general", area: "main", keywords: ["Hotkey", "Record hotkey", "Start / stop recording", "Keyboard shortcut"] },
  { label: "Hold or tap to talk", setting: "recordingMode", tab: "general", area: "main", keywords: ["Recording mode", "Push to talk", "Toggle"] },
  { label: "Language", setting: "language", tab: "general", area: "main", keywords: ["Dictation language", "Auto-detect"] },
  { label: "Microphone", setting: "inputDevice", tab: "general", area: "main", keywords: ["Input device", "Mic"] },
  { label: "Run setup again", tab: "general", area: "main", keywords: ["Onboarding", "First-run setup"] },
  { label: "Stop when I pause", setting: "vadAutoStop", tab: "general", area: "advanced", keywords: ["Stop automatically after a pause", "Auto stop", "Silence"] },
  { label: "Pause length", setting: "vadSilenceMs", tab: "general", area: "advanced", keywords: ["Silence duration", "Stop after ms of silence"] },
  { label: "Language per app", setting: "appLanguageOverrides", tab: "general", area: "advanced", keywords: ["Per-app language", "App language override"] },
  { label: "Cancel shortcut", setting: "cancelHotkey", tab: "general", area: "advanced", anchor: "All shortcuts", keywords: ["Cancel dictation", "Escape"] },
  { label: "Paste last dictation shortcut", setting: "pasteLastHotkey", tab: "general", area: "advanced", anchor: "All shortcuts", keywords: ["Paste Last", "Re-paste"] },
  { label: "All shortcuts", tab: "general", area: "advanced", keywords: ["Keyboard shortcuts", "Keybinds", "Quick Add shortcut", "Command shortcut"] },
  { label: "Reduce background noise", setting: "noiseReductionEnabled", tab: "general", area: "advanced", keywords: ["Noise reduction", "RNNoise"] },
  { label: "Lower other audio while I talk", setting: "duckOtherAudio", tab: "general", area: "advanced", keywords: ["Lower other audio while dictating", "Duck audio", "Volume"] },
  { label: "Pause music while I talk", setting: "pauseMediaWhileDictating", tab: "general", area: "advanced", keywords: ["Pause media while dictating", "Play pause"] },
  // System
  { label: "Show in menu bar", setting: "showTrayIcon", tab: "system", area: "main", keywords: ["Show menu bar / tray icon", "Tray icon", "System tray"] },
  { label: "Pill style", setting: "pillStyle", tab: "system", area: "main", keywords: ["Floating pill", "Recording pill design"] },
  { label: "Pill position", setting: "pillPosition", tab: "system", area: "main", keywords: ["Where the pill shows"] },
  { label: "Keep the pill on screen", setting: "alwaysShowPill", tab: "system", area: "main", keywords: ["Always show the pill", "Idle pill"] },
  { label: "Appearance", setting: "theme", tab: "system", area: "main", keywords: ["Theme", "Dark mode", "Light mode"] },
  { label: "Start and stop sounds", setting: "playRecordingSounds", tab: "system", area: "main", keywords: ["Play a sound when dictation starts and stops", "Recording sounds"] },
  { label: "Put my clipboard back after pasting", setting: "restoreClipboard", tab: "system", area: "advanced", keywords: ["Restore the previous clipboard", "Restore clipboard"] },
  { label: "Keep dictations in clipboard history", setting: "keepTextOnClipboard", tab: "system", area: "advanced", keywords: ["Keep dictations on the clipboard"] },
  { label: "App icon", setting: "appIcon", tab: "system", area: "advanced", keywords: ["Dock icon", "Purple icon"] },
  { label: "Show words while I talk", setting: "livePreviewEnabled", tab: "system", area: "advanced", keywords: ["Live preview", "Show live transcript while recording"] },
  { label: "Which sound", setting: "recordingSound", tab: "system", area: "advanced", keywords: ["Recording sound", "Sound"] },
  { label: "Language coach card", setting: "showLanguageCoach", tab: "system", area: "advanced", keywords: ["Language coach", "Strong language"] },
  // Privacy
  { label: "Keep recordings of my dictations", setting: "saveRecordings", tab: "privacy", area: "main", keywords: ["Save recordings", "Audio"] },
  { label: "Delete all recordings", tab: "privacy", area: "main", keywords: ["Saved recordings"] },
  { label: "Transcripts folder", setting: "transcriptsDir", tab: "privacy", area: "main", keywords: ["Transcripts", "Text files"] },
  { label: "Send crash reports", setting: "sendCrashReports", tab: "privacy", area: "main", keywords: ["Sentry", "Crash"] },
  { label: "Delete all learning data", tab: "privacy", area: "main", keywords: ["Learning", "Forget"] },
  { label: "Accessibility", tab: "privacy", area: "main", keywords: ["Permissions"] },
  // Experimental
  { label: "Command Mode", setting: "commandModeEnabled", tab: "experimental", area: "main", keywords: ["Voice commands"] },
  { label: "Start recording early", setting: "instantStart", tab: "experimental", area: "main", keywords: ["Instant start"] },
  { label: "Developer tab", setting: "enableDeveloperTab", tab: "experimental", area: "main", keywords: ["Show Developer tab", "Logs", "Diagnostics"] },
  // Polish, Style
  polish("style", "How you sound", {
    setting: "activeStyleProfile",
    keywords: ["Style", "Writing style", "Tone", "Formal", "Casual", "Very casual", "Excited", "Match my tone", "Everything else", "Personal messages", "Work messages", "Email style", "Active style profile"],
  }),
  polish("style", "Use a style in browsers", { keywords: ["Browsers", "Web mail"] }),
  polish("style", "Use a style in AI chat apps", { keywords: ["AI chat", "ChatGPT", "Prompts"] }),
  polish("style", "Different for one app", { keywords: ["Writing style per app", "Per-app style", "Style override", "App style"] }),
  // Polish, Cleanup
  polish("cleanup", "How much to tidy up", {
    setting: "polishProfile",
    alsoWrites: ["removeFillerWords", "fillerStrength"],
    keywords: ["Cleanup level", "Remove filler words", "How much filler to remove", "Filler strength", "Filler", "Um", "Uh", "Polish profile", "Skip polish for short takes", "Off", "Light", "Standard"],
  }),
  polish("cleanup", "Changing your mind mid-sentence", { keywords: ["Backtrack", "Scratch that", "No wait", "Correction"] }),
  // Polish, Try it
  polish("try", "Try it", { keywords: ["Try it on your own words", "Preview", "Playground", "Compare styles", "Before and after", "Test polish"] }),
  // Polish, Learning
  polish("learning", "Learn from my edits", { setting: "learnFromEdits", keywords: ["Learning", "Personalization", "Learn from corrections"] }),
  polish("learning", "Add corrected words to my dictionary", { keywords: ["Learn terminology", "Auto-add words", "Remember preferred terminology"] }),
  polish("learning", "What Teletype learned", { keywords: ["Learned words", "Learned rules", "Forget", "Forget everything", "What I learned"] }),
  polish("learning", "Import names from Contacts", { keywords: ["Contacts", "Names", "Import from Contacts…"] }),
  // Polish, Advanced
  polish("advanced", "Only polish when I press a shortcut", {
    setting: "autoApplyTransform",
    keywords: ["Auto-apply", "Auto apply after dictation", "Polish every dictation automatically"],
  }),
  polish("advanced", "Words to always remove", { setting: "fillerWords", keywords: ["Filler words list", "Custom filler words"] }),
  polish("advanced", "How much Polish may change", { setting: "polishMaxChangePercent", keywords: ["Polish change limit", "Change budget", "Max change percent"] }),
  polish("advanced", "Cleanup per app", { setting: "polishAppProfiles", keywords: ["Per-app polish", "Per-app polish profile", "App profiles"] }),
  polish("advanced", "What Polish fixes", { setting: "polishRules", keywords: ["Polish rules", "Concise", "Clarity", "Reorder"] }),
  polish("advanced", "List format", { setting: "listStyle", keywords: ["Bullets", "Numbered list", "List style"] }),
  polish("advanced", "Extra instructions", { setting: "polishCustomInstructions", keywords: ["Custom instructions"] }),
  polish("advanced", "Custom prompt", { setting: "polishPromptOverride", keywords: ["Prompt override", "System prompt"] }),
];

export interface SettingsSearchResult {
  entry: SettingsIndexEntry;
  score: number;
}

/** Best match per entry across its label and keywords, label hits first. */
export function searchSettings(query: string): SettingsSearchResult[] {
  const byText = new Map<string, SettingsIndexEntry[]>();
  for (const entry of SETTINGS_INDEX) {
    for (const text of [entry.label, ...(entry.keywords ?? [])]) {
      byText.set(text, [...(byText.get(text) ?? []), entry]);
    }
  }
  const best = new Map<SettingsIndexEntry, number>();
  for (const m of search([...byText.keys()], query)) {
    for (const entry of byText.get(m.label) ?? []) {
      // A label hit outranks a keyword hit of the same strength.
      const score = m.label === entry.label ? m.score + 1 : m.score;
      if (score > (best.get(entry) ?? -Infinity)) best.set(entry, score);
    }
  }
  // Scattered-letter hits with long gaps score at or below zero; they are
  // noise, not matches.
  return [...best.entries()]
    .filter(([, score]) => score > 0)
    .map(([entry, score]) => ({ entry, score }))
    .sort((a, b) => b.score - a.score || a.entry.label.localeCompare(b.entry.label));
}

const TAB_NAMES: Record<SettingsTabId, string> = {
  general: "General",
  system: "System",
  privacy: "Privacy",
  experimental: "Experimental",
};

/** "System, Advanced" or "Polish, Cleanup": where a result lives, shown beside it in the list. */
export function whereLabel(entry: SettingsIndexEntry): string {
  if (isPolishEntry(entry)) {
    const tab = POLISH_TABS.find((t) => t.id === entry.tab)?.label ?? entry.tab;
    return `Polish, ${tab}`;
  }
  const tab = TAB_NAMES[entry.tab];
  if (entry.area === "advanced") return `${tab}, Advanced`;
  return tab;
}
