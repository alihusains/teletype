// The current model's polish prompt and whether it takes a custom prompt
// (`get_polish_prompt_info`). Read while the Advanced tab is shown, again when
// the model changes, and on settings-changed.

import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";

import { errorMessage } from "../../../lib/errors";
import { useTauriEvent } from "../../../lib/useTauriEvent";

export interface PolishPromptInfo {
  modelId: string;
  editable: boolean;
  defaultPrompt: string;
  note: string;
}

export interface PromptInfoModel {
  info: PolishPromptInfo | null;
  error: string | null;
}

function parse(raw: unknown): PolishPromptInfo {
  const r = (typeof raw === "object" && raw !== null ? raw : {}) as Record<string, unknown>;
  return {
    modelId: typeof r.modelId === "string" ? r.modelId : "",
    editable: r.editable === true,
    defaultPrompt: typeof r.defaultPrompt === "string" ? r.defaultPrompt : "",
    note: typeof r.note === "string" ? r.note : "",
  };
}

export function usePromptInfo(active: boolean, modelId: string): PromptInfoModel {
  const [info, setInfo] = useState<PolishPromptInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [nonce, setNonce] = useState(0);

  useEffect(() => {
    if (!active) return;
    let alive = true;
    invoke<unknown>("get_polish_prompt_info").then(
      (raw) => {
        if (!alive) return;
        setInfo(parse(raw));
        setError(null);
      },
      (e) => {
        if (!alive) return;
        setError(errorMessage(e));
      },
    );
    return () => {
      alive = false;
    };
  }, [active, modelId, nonce]);

  const reload = useCallback(() => setNonce((n) => n + 1), []);
  useTauriEvent("settings-changed", reload, active);

  return { info, error };
}
