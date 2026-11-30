// Settings search: a combobox over the static settings index. Typing lists
// matches from every tab; Up and Down move through them, Enter (or a click)
// jumps to the row, switching tab and opening Advanced when needed. Escape
// clears the query.

import { useId, useMemo, useRef, useState } from "react";
import { searchSettings, whereLabel, type SettingsIndexEntry } from "./settingsIndex";

const MAX_RESULTS = 8;

export function SettingsSearchBox({ onSelect }: { onSelect: (entry: SettingsIndexEntry) => void }) {
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const [open, setOpen] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const listId = useId();

  const results = useMemo(() => searchSettings(query).slice(0, MAX_RESULTS), [query]);
  const showList = open && query.trim() !== "";

  const choose = (entry: SettingsIndexEntry | undefined) => {
    if (!entry) return;
    setOpen(false);
    onSelect(entry);
  };

  return (
    <div className="tt-settings-search">
      <input
        ref={inputRef}
        type="text"
        role="combobox"
        aria-label="Search settings"
        aria-expanded={showList}
        aria-controls={listId}
        aria-autocomplete="list"
        aria-activedescendant={showList && results[active] ? `${listId}-${active}` : undefined}
        placeholder="Search settings…"
        value={query}
        onChange={(e) => {
          setQuery(e.target.value);
          setActive(0);
          setOpen(true);
        }}
        onFocus={() => setOpen(true)}
        onBlur={() => setOpen(false)}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" && results.length > 0) {
            e.preventDefault();
            setOpen(true);
            setActive((i) => (i + 1) % results.length);
          } else if (e.key === "ArrowUp" && results.length > 0) {
            e.preventDefault();
            setActive((i) => (i - 1 + results.length) % results.length);
          } else if (e.key === "Enter") {
            choose(results[active]?.entry);
          } else if (e.key === "Escape") {
            setQuery("");
            setOpen(false);
          }
        }}
      />
      {query.trim() !== "" && !showList ? (
        <span className="tt-settings-search-count" aria-live="polite">
          {results.length} {results.length === 1 ? "match" : "matches"}
        </span>
      ) : null}
      {showList ? (
        <ul id={listId} role="listbox" aria-label="Matching settings" className="tt-settings-results">
          {results.length === 0 ? (
            <li className="tt-settings-result-empty" role="presentation">
              No setting matches “{query.trim()}”.
            </li>
          ) : (
            results.map(({ entry }, i) => (
              <li
                key={entry.label}
                id={`${listId}-${i}`}
                role="option"
                aria-selected={i === active}
                className="tt-settings-result"
                // mousedown, not click: the input's blur would close the list
                // before a click lands.
                onMouseDown={(e) => {
                  e.preventDefault();
                  choose(entry);
                }}
                onMouseEnter={() => setActive(i)}
              >
                <span>{entry.label}</span>
                <span className="tt-settings-result-where">{whereLabel(entry)}</span>
              </li>
            ))
          )}
        </ul>
      ) : null}
    </div>
  );
}
