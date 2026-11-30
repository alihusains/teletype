// The one write path for `Settings` fields from the Learning tab.
//
// Same rule as the Settings screen writer (ui/src/settings/useSettingsWriter.ts):
// every key goes through `update_settings_patch`, which applies only the keys
// it is given, so this tab can never revert a field another screen changed.
// The backend patch carries every field (`learnFromEdits` included) and rejects
// an unknown key, so there is no whole-document fallback.

import { invoke } from "@tauri-apps/api/core";

import type { SettingsPatch } from "../../../settings/useSettingsWriter";

export async function writeSettingsPatch(patch: SettingsPatch): Promise<void> {
  await invoke("update_settings_patch", { patch });
}
