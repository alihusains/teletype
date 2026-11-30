// Reads for the Learning tab: the profile (switches and learned rules) and the
// learned-terms store (learned words). Two independent resources, so a failed
// terms read never hides the switches.
//
// Gating: the shell mounts this tab only once it is shown. After that it stays
// mounted while hidden, so it re-reads when it is shown again and listens for
// backend changes only while shown.

import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";

import { useResource, type Resource } from "../../../lib/writeGuard";
import { useTauriEvent } from "../../../lib/useTauriEvent";
import type { LearnedTerm, Profile } from "./types";

export interface LearningData {
  profile: Resource<Profile>;
  terms: Resource<LearnedTerm[]>;
  reloadAll: () => void;
}

export function useLearningData(active: boolean): LearningData {
  const profile = useResource<Profile>(() => invoke<Profile>("get_profile"));
  const terms = useResource<LearnedTerm[]>(() => invoke<LearnedTerm[]>("list_learned_terms"));
  const reloadProfile = profile.reload;
  const reloadTerms = terms.reload;
  const reloadAll = () => {
    reloadProfile();
    reloadTerms();
  };

  // Re-read when the tab is shown again, not on the first show (the
  // resources already loaded on mount).
  const wasActive = useRef(active);
  useEffect(() => {
    if (active && !wasActive.current) {
      reloadProfile();
      reloadTerms();
    }
    wasActive.current = active;
  }, [active, reloadProfile, reloadTerms]);

  // A rule learned while the tab is open, another screen flipping a learning
  // switch, or a dictation finishing can each change what this tab shows.
  useTauriEvent("learned-preference", reloadAll, active);
  useTauriEvent("settings-changed", reloadProfile, active);
  useTauriEvent<{ phase: string }>(
    "dictation-state",
    ({ payload }) => {
      if (payload?.phase === "idle") reloadAll();
    },
    active,
  );

  return { profile, terms, reloadAll };
}
