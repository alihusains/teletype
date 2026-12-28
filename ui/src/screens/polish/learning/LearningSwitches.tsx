// The two learning switches (spec B1, Polish > Learning).
//
// "Learn from my edits" is the master gate. The engine reads
// UserProfile.learnFromEdits; Settings.learnFromEdits is a mirror the backend
// still persists (finding F5). Both are written, exactly as the Settings
// Learning row does: the profile gate through `set_personalization_enabled`
// (which flips all three profile gates, the same command the old
// Personalization master switch used) and the mirror through the
// non-clobbering settings path. If the mirror write fails, the gate is put
// back to exactly what it was, so the two copies never disagree.
//
// "Add corrected words to my dictionary" is UserProfile.learnTerminology,
// written through `set_profile_settings` with the other two gates unchanged.
//
// The backend master command sets all three gates to the same value, so a
// plain off-then-on would silently turn the dictionary switch back on (review
// finding F9). The sub-gates are read before turning learning off and kept
// (in memory, plus localStorage so a restart keeps them too); turning it back
// on restores them through `set_profile_settings` right after
// `set_personalization_enabled`.

import { invoke } from "@tauri-apps/api/core";

import { Toggle } from "../../../settings/primitives";
import { ProLock } from "../../../components/ProLock";
import { FEATURES, useFeatureAccess } from "../../../lib/featureAccess";
import { WriteFailed } from "../../../components/StateRows";
import { useWrites } from "../../../lib/writeGuard";
import type { Resource } from "../../../lib/writeGuard";
import { writeSettingsPatch } from "./settingsMirror";
import type { Profile } from "./types";

type Gates = Pick<Profile, "learnFromEdits" | "learnAppSpecific" | "learnTerminology">;

function gatesOf(p: Profile): Gates {
  return {
    learnFromEdits: p.learnFromEdits,
    learnAppSpecific: p.learnAppSpecific,
    learnTerminology: p.learnTerminology,
  };
}

type SubGates = Pick<Gates, "learnAppSpecific" | "learnTerminology">;

const SUB_GATES_STORAGE_KEY = "teletype.learning.subGates";
let rememberedSubGates: SubGates | null = null;

function isSubGates(v: unknown): v is SubGates {
  if (typeof v !== "object" || v === null) return false;
  const o = v as Record<string, unknown>;
  return typeof o.learnAppSpecific === "boolean" && typeof o.learnTerminology === "boolean";
}

function rememberSubGates(gates: SubGates): void {
  rememberedSubGates = gates;
  try {
    window.localStorage.setItem(SUB_GATES_STORAGE_KEY, JSON.stringify(gates));
  } catch {
    // Storage unavailable (private window, blocked site data): memory still has it.
  }
}

/** The sub-gates saved when learning was last turned off, or null when unknown. */
function recalledSubGates(): SubGates | null {
  if (rememberedSubGates) return rememberedSubGates;
  try {
    const raw = window.localStorage.getItem(SUB_GATES_STORAGE_KEY);
    const parsed: unknown = raw ? JSON.parse(raw) : null;
    return isSubGates(parsed) ? parsed : null;
  } catch {
    return null;
  }
}

const MASTER_KEY = "learnFromEdits";
const TERMS_KEY = "learnTerminology";

export function LearningSwitches({ profile }: { profile: Resource<Profile> }) {
  const writes = useWrites();
  const gate = useFeatureAccess();
  const p = profile.data;
  if (!p) return null;
  // The learning loop is a Pro feature. A Free user keeps manual corrections
  // (that row stays free); this switch is where the paid loop begins.
  if (!gate.loading && !gate.allowed(FEATURES.learningLoop)) {
    return <ProLock feature="learning_loop" />;
  }

  const saving = writes.busy(MASTER_KEY) || writes.busy(TERMS_KEY);

  const restore = (gates: Gates) => profile.patch((cur) => ({ ...(cur as Profile), ...gates }));

  const setMaster = async (enabled: boolean) => {
    const before = gatesOf(p);
    // Read before toggling: turning off saves the sub-gates as they are now;
    // turning on brings back what was saved (all on when nothing was).
    if (!enabled && before.learnFromEdits) {
      rememberSubGates({ learnAppSpecific: before.learnAppSpecific, learnTerminology: before.learnTerminology });
    }
    const recalled = enabled ? recalledSubGates() : null;
    const target: Gates = enabled
      ? {
          learnFromEdits: true,
          learnAppSpecific: recalled?.learnAppSpecific ?? true,
          learnTerminology: recalled?.learnTerminology ?? true,
        }
      : { learnFromEdits: false, learnAppSpecific: false, learnTerminology: false };
    const needsRestore = enabled && (!target.learnAppSpecific || !target.learnTerminology);
    restore(target);
    const result = await writes.run(MASTER_KEY, async () => {
      await invoke("set_personalization_enabled", { enabled });
      try {
        await writeSettingsPatch({ learnFromEdits: enabled });
      } catch (e) {
        // Put the gate back so the profile and the settings mirror agree.
        await invoke("set_profile_settings", { ...before }).catch(() => undefined);
        throw e;
      }
      // The master command turned every sub-gate on; put back the ones the
      // user had turned off.
      if (needsRestore) await invoke("set_profile_settings", { ...target });
    });
    if (!result.ok) restore(before);
    profile.reload();
  };

  const setTerms = async (value: boolean) => {
    const before = gatesOf(p);
    restore({ ...before, learnTerminology: value });
    const result = await writes.run(TERMS_KEY, () =>
      invoke("set_profile_settings", { ...before, learnTerminology: value }),
    );
    if (!result.ok) restore(before);
    profile.reload();
  };

  const masterOn = p.learnFromEdits;
  const masterError = writes.error(MASTER_KEY);
  const termsError = writes.error(TERMS_KEY);

  return (
    <section className="tt-learn-card" aria-label="What Teletype may learn">
      <div
        className="tt-learn-switch-row"
        data-disabled={saving ? "true" : undefined}
        onClick={() => {
          if (!saving) void setMaster(!masterOn);
        }}
      >
        <div className="tt-learn-switch-text">
          <span className="tt-learn-switch-label">Learn from my edits</span>
          <span className="tt-learn-switch-hint">
            Teletype watches how you fix its text and improves.
          </span>
        </div>
        <Toggle label="Learn from my edits" checked={masterOn} disabled={saving} onChange={(v) => void setMaster(v)} />
      </div>
      {masterError ? (
        <div className="tt-learn-row-error">
          <WriteFailed
            label="Learn from my edits"
            message={masterError}
            onRetry={() => void setMaster(!masterOn)}
            onDismiss={() => writes.clear(MASTER_KEY)}
          />
        </div>
      ) : null}

      <div
        className="tt-learn-switch-row"
        data-disabled={!masterOn || saving ? "true" : undefined}
        onClick={() => {
          if (masterOn && !saving) void setTerms(!p.learnTerminology);
        }}
      >
        <div className="tt-learn-switch-text">
          <span className="tt-learn-switch-label">Add corrected words to my dictionary</span>
          <span className="tt-learn-switch-hint">
            {masterOn
              ? "When you fix a name or term, Teletype remembers it."
              : "When you fix a name or term, Teletype remembers it. Turn on Learn from my edits to use this."}
          </span>
        </div>
        <Toggle
          label="Add corrected words to my dictionary"
          checked={masterOn && p.learnTerminology}
          disabled={!masterOn || saving}
          onChange={(v) => void setTerms(v)}
        />
      </div>
      {termsError ? (
        <div className="tt-learn-row-error">
          <WriteFailed
            label="Add corrected words to my dictionary"
            message={termsError}
            onRetry={() => void setTerms(!p.learnTerminology)}
            onDismiss={() => writes.clear(TERMS_KEY)}
          />
        </div>
      ) : null}
    </section>
  );
}
