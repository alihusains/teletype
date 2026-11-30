// What is left of the old Dictation and Polish settings sections.
//
// Every section that used to live here has a final home now (spec B, P3-3):
// the polish, filler, Learning and per-app style controls are tabs on the
// Polish screen (ui/src/screens/polish/**), and the transcription, audio and
// general rows are on the four Settings tabs (ui/src/settings/tabs/**). Only
// the helper the Privacy tab still uses remains.

import type { RecordingsUsage } from "../components/dictation/types";

/** "42 recordings, 61 MB". */
export function recordingsUsageLabel(usage: RecordingsUsage): string {
  const mb = usage.bytes / (1024 * 1024);
  const size = mb < 1 && usage.bytes > 0 ? "under 1 MB" : `${Math.round(mb)} MB`;
  return `${usage.count} ${usage.count === 1 ? "recording" : "recordings"}, ${size}`;
}
