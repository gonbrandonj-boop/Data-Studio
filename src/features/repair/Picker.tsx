// Choosing the record a repair points references at: a search of one kind of record in one open client, by name or
// number, as Find searches (findMore.ts). Chooses; changes nothing.
import { useEffect, useId, useRef, useState } from "react";
import { errorMessage, type LabelTarget } from "../../lib/api";
import type { Seen } from "../../lib/legacy/graph";
import { cx } from "../../components/ui/primitives";
import type { Found } from "../findMore";
import type { Scope } from "../findRules";

/** How long after a key the search starts. */
const WAIT_MS = 180;
const SHOWN = 8;

export function Picker({ archiveId, kind, onPick, label }: { archiveId: number; kind: LabelTarget; onPick: (to: Seen) => void; label: string }) {
  const [text, setText] = useState("");
  const [found, setFound] = useState<Found[]>([]);
  // The text the list is the answer to: Enter takes from the list only while it is the answer to what is typed.
  const [of, setOf] = useState("");
  const [at, setAt] = useState(0);
  const list = useId();
  const [said, setSaid] = useState<string | null>(null);
  const asked = useRef(0);
  useEffect(() => {
    const mine = ++asked.current;
    const q = text.trim();
    if (!q) return void (setFound([]), setSaid(null));
    const timer = window.setTimeout(() => {
      void import("../findMore")
        .then((more) => more.clientRecords(kind as Scope, q, true, archiveId))
        .then(
          (r) => {
            if (mine !== asked.current) return;
            setFound(r.records.filter((f) => f.at).slice(0, SHOWN));
            setOf(q);
            setAt(0);
            setSaid(r.problem ?? (r.records.length ? null : "No record of this kind is called that, or has that number"));
          },
          (e: unknown) => mine === asked.current && (setFound([]), setSaid(errorMessage(e))),
        );
    }, WAIT_MS);
    return () => window.clearTimeout(timer);
  }, [text, kind, archiveId]);
  const pick = (f: Found | undefined) => {
    if (!f?.at) return;
    onPick({ target: f.at.named.target, key: f.at.named.key, name: f.name, there: true });
    setText("");
  };
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <input
        type="text"
        role="combobox"
        aria-label={label}
        aria-expanded={found.length > 0}
        aria-controls={found.length > 0 ? list : undefined}
        aria-activedescendant={found[at] ? `${list}-${at}` : undefined}
        autoComplete="off"
        spellCheck={false}
        placeholder="A name or a number"
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            setAt((n) => Math.max(0, Math.min(found.length - 1, n + (e.key === "ArrowDown" ? 1 : -1))));
          } else if (e.key === "Enter" && found[at]) {
            e.preventDefault();
            if (of === text.trim()) pick(found[at]); // not from the answer to an earlier text
          } else if (e.key === "Escape" && (text || found.length > 0)) {
            // Esc puts the search away, not the whole repair with every choice made in it.
            e.stopPropagation();
            e.nativeEvent.stopImmediatePropagation();
            setText("");
          }
        }}
        className="h-7 w-56 rounded-sm border border-line-strong bg-bg-0 px-2 text-sm text-text-0 outline-none focus:border-gold"
      />
      {found.length > 0 && (
        <ul id={list} role="listbox" aria-label="Records found" className="flex max-h-48 flex-col overflow-y-auto rounded-sm border border-line bg-bg-1">
          {found.map((f, i) => (
            <li key={`${f.id}|${f.name}`} id={`${list}-${i}`} role="option" aria-selected={i === at}>
              <button type="button" tabIndex={-1} onClick={() => pick(f)} className={cx("flex w-full items-baseline gap-2 px-2 py-1 text-left text-xs", i === at ? "bg-[var(--tint)] text-text-0" : "text-text-1 hover:bg-bg-3")}>
                <span className="min-w-0 flex-1 truncate">{f.name}</span>
                <span className="shrink-0 font-mono text-text-2 tabular">{f.id}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      {said && <p className="text-xs text-text-2" role="status">{said}</p>}
    </div>
  );
}
