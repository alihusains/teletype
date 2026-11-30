// Spec row 39, "Cleanup per app": a per-app-category override of how much
// Polish may do. Each category starts from a shipped default; the row shows
// what actually runs on the current model, because a cleanup-only model turns
// Natural and Structured into Clean (spec F4).

import {
  APP_PROFILE_ROWS,
  PROFILES,
  effectiveProfileFor,
  parseProfileKey,
  profileLabel,
  rowStoredOverride,
  supportsProfile,
  writeRowOverride,
} from "../../../lib/profileLabels";
import type { ModelCapability } from "../../../lib/profileLabels";

import { AdvancedRow } from "./AdvancedRow";
import type { PolishSettingsModel } from "./usePolishSettings";

export const APP_PROFILES_WRITE = "polishAppProfiles";

export function AppProfilesRow({
  polish,
  capability,
}: {
  polish: PolishSettingsModel;
  capability: ModelCapability;
}) {
  const overrides = polish.values.polishAppProfiles;
  const globalProfile = parseProfileKey(polish.values.polishProfile);
  const busy = polish.busy(APP_PROFILES_WRITE);

  return (
    <AdvancedRow
      title="Cleanup per app"
      setting="polishAppProfiles"
      hint="Give one kind of app its own amount of polish. Your Cleanup level stays the upper limit."
      error={polish.error(APP_PROFILES_WRITE)}
      onDismissError={() => polish.clearError(APP_PROFILES_WRITE)}
    >
      <ul className="tt-adv-apps">
        {APP_PROFILE_ROWS.map((row) => {
          const stored = rowStoredOverride(overrides, row);
          const base = stored ?? row.defaultProfile ?? globalProfile;
          const effective = effectiveProfileFor(base, capability);
          return (
            <li key={row.key} className="tt-adv-app" data-overridden={stored ? "true" : undefined}>
              <div className="tt-adv-app-text">
                <span className="tt-adv-app-name">{row.label}</span>
                <span className="tt-adv-app-detail" data-effective-profile={row.key}>
                  Runs {profileLabel(effective)}
                  {effective !== base ? ` (${profileLabel(base)} is not available on this model)` : ""}
                </span>
              </div>
              <select
                className="tt-adv-select"
                aria-label={`Cleanup for ${row.label}`}
                value={stored ?? ""}
                disabled={busy}
                onChange={(e) => {
                  const raw = e.target.value;
                  void polish.write(APP_PROFILES_WRITE, {
                    polishAppProfiles: writeRowOverride(overrides, row, raw === "" ? "" : parseProfileKey(raw)),
                  });
                }}
              >
                <option value="">Default ({profileLabel(row.defaultProfile ?? globalProfile)})</option>
                {PROFILES.filter((p) => supportsProfile(capability, p.key) || p.key === stored).map((p) => (
                  <option key={p.key} value={p.key}>
                    {p.label}
                  </option>
                ))}
              </select>
            </li>
          );
        })}
      </ul>
    </AdvancedRow>
  );
}
