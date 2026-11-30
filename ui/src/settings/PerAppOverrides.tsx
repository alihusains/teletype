// Per-app language overrides, written through their own command
// (set_app_language_override), not through the Settings document. Keys are
// lowercased bundle ids, or app names where no id is exposed.
//
// Lives in Settings, General, Advanced ("Language per app"). Per-app style
// overrides belong to Polish, Style ("Different for one app",
// ui/src/screens/polish/style/AppOverrides.tsx).

import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage } from "../lib/errors";
import { useSpeechLanguages } from "../lib/useSpeechLanguages";
import { SecondaryButton } from "./primitives";

function OverrideList({
  entries,
  nameFor,
  onRemove,
  empty,
}: {
  entries: [string, string][];
  nameFor: (value: string) => string;
  onRemove: (appKey: string) => void;
  empty: string;
}) {
  if (entries.length === 0) {
    return <div className="tt-settings-action-hint" style={{ padding: "0 14px 10px" }}>{empty}</div>;
  }
  return (
    <ul style={{ listStyle: "none", padding: "0 14px" }}>
      {entries.map(([appKey, value]) => (
        <li key={appKey} style={rowStyle}>
          <code style={{ flex: 1, minWidth: 0, overflow: "hidden", textOverflow: "ellipsis" }}>{appKey}</code>
          <span className="tt-settings-value">{nameFor(value)}</span>
          <SecondaryButton onClick={() => onRemove(appKey)}>Remove</SecondaryButton>
        </li>
      ))}
    </ul>
  );
}

const rowStyle = { display: "flex", alignItems: "center", gap: 8, padding: "6px 0", fontSize: "var(--text-sm)" };
const addRow = { ...rowStyle, padding: "8px 14px 14px", flexWrap: "wrap" as const };
const field = { height: 32, padding: "0 10px", fontSize: "var(--text-sm)" };

function useOverrides(getCmd: string) {
  const [map, setMap] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const refresh = useCallback(() => {
    invoke<Record<string, string>>(getCmd)
      .then((m) => setMap(m ?? {}))
      .catch(() => setMap({}));
  }, [getCmd]);
  useEffect(refresh, [refresh]);
  const run = async (fn: () => Promise<unknown>) => {
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(errorMessage(e));
    }
    refresh();
  };
  return { map, error, run };
}

function ErrorLine({ text }: { text: string | null }) {
  if (!text) return null;
  return (
    <div role="alert" style={{ padding: "0 14px 12px", fontSize: "var(--text-xs)", color: "var(--danger)" }}>
      That change did not save: {text}
    </div>
  );
}

export function PerAppLanguage() {
  const { map, error, run } = useOverrides("get_app_language_overrides");
  const languages = useSpeechLanguages();
  const [appKey, setAppKey] = useState("");
  const [lang, setLang] = useState("en");
  const nameFor = (code: string) => languages.find((l) => l.code === code)?.name ?? code;

  return (
    <div data-settings-label="Language per app">
      <OverrideList
        entries={Object.entries(map)}
        nameFor={nameFor}
        empty="Every app uses your main language."
        onRemove={(key) => void run(() => invoke("set_app_language_override", { appKey: key, lang: "" }))}
      />
      <div style={addRow}>
        <input
          aria-label="App for a language override"
          placeholder="App id, for example com.google.gmail"
          value={appKey}
          onChange={(e) => setAppKey(e.target.value)}
          style={{ ...field, flex: "1 1 220px" }}
        />
        <select aria-label="Language for that app" value={lang} onChange={(e) => setLang(e.target.value)} style={field}>
          {languages.map((l) => (
            <option key={l.code} value={l.code}>
              {l.name}
            </option>
          ))}
        </select>
        <SecondaryButton
          disabled={!appKey.trim()}
          onClick={() => {
            const key = appKey.trim();
            if (!key) return;
            setAppKey("");
            void run(() => invoke("set_app_language_override", { appKey: key, lang }));
          }}
        >
          Add
        </SecondaryButton>
      </div>
      <ErrorLine text={error} />
    </div>
  );
}
