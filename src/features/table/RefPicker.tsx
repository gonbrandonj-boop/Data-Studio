// The id-reference picker: a search box under the cell that finds the rows a reference column can name, by name. A pick
// writes the key through `run` (one undo step, `table_set_ref` writes a pair's type and id together) to the row that was
// active when the picker opened: typedSet refuses it if rows were added or removed meanwhile. A character table's meshes,
// textures and actions are its own rows; a file the client has and the table does not is added to it first. A server map's
// monsters are found by the names its grid shows, also with no client open. An old client's table finds the rows of that
// client's own tables. An item's enchant material is found among the
// consumables only.

import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { api, errorMessage, type ColumnView, type LabelTarget, type Step } from "../../lib/api";
import { TextInput } from "../../components/ui/primitives";
import { shownKey } from "../../lib/format";
import { picksNames } from "../../lib/legacyTables";
import { useApp } from "../../stores/app";
import { materialSearch } from "../record/item.ts";
import { refEnterPicks, refWords, type PickTarget } from "./pickKeys";
import { typedSet } from "./useCellEdit";
import type { Seen } from "./seen";
import type { Run } from "./useChange";

const NOUN: Partial<Record<LabelTarget, string>> = { item: "item", monster: "monster", npc: "NPC", quest: "quest", playerSkill: "skill", npcSkill: "NPC skill", meshFile: "mesh", textureFile: "texture", action: "action", grade: "grade" };
const FILES: (LabelTarget | undefined)[] = ["meshFile", "textureFile", "action"];
/** `table_file_names` gives at most this many of the table's own, and as many it could add. */
const FILES_SHOWN = 60;
/** `key` null: not in the table yet. */
type Hit = { key: number | string | null; name: string };
const WIDTH = 340;

export default function RefPicker(p: {
  tableId: number;
  column: ColumnView;
  /** The row's path: its list, then its step. */
  rowPath: Step[];
  /** The list's row count when the picker opened. */
  count: number;
  /** What its opener saw of the row (seen.ts): the pick is refused once another row may sit at its place. */
  seen?: Seen;
  anchor: DOMRect;
  run: Run;
  /** The record editor: the pick goes to its draft, nothing is written. */
  onPick?: (hit: { key: number | string; name: string }) => void;
  onClose: () => void;
  announce: (t: string) => void;
}) {
  const { tableId, column, rowPath, run, onClose } = p;
  const narrow = materialSearch(useApp((s) => s.tables[tableId]?.schemaId ?? ""), column.key);
  const noun = narrow ? "enchant material" : (NOUN[column.refers ?? "item"] ?? "row");
  const files = FILES.includes(column.refers);
  const searches = useApp((s) => files || (column.refers && s.tables[tableId] && picksNames(s, s.tables[tableId], column.refers)));
  const [query, setQuery] = useState("");
  // The hits belong to `for`: while the box says something else, Enter picks nothing.
  const [found, setFound] = useState<{ for: string; hits: Hit[] } | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [at, setAt] = useState(0);
  const [busy, setBusy] = useState(false);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const q = query.trim();
    if ((q === "" && !files) || !column.refers || !searches) return setFound(null);
    const { refers } = column;
    let live = true; // the latest answer wins
    const timer = setTimeout(() => {
      api.tableFileNames(tableId, refers, q, narrow?.category).then(
        (hits: Hit[]) => live && (setFound({ for: query, hits }), setProblem(null), setAt(q === "" ? -1 : 0)),
        (e: unknown) => live && (setFound({ for: query, hits: [] }), setProblem(errorMessage(e))),
      );
    }, 150);
    return () => (live = false, clearTimeout(timer));
  }, [query, column.refers, files, searches, tableId, narrow?.category]);
  useEffect(() => {
    box.current?.querySelector(`[data-at="${at}"]`)?.scrollIntoView({ block: "nearest" });
  }, [at, found]);
  useEffect(() => {
    // A pick on its way ends by itself.
    const away = (e: Event) => !busy && box.current && !box.current.contains(e.target as Node) && onClose();
    const esc = (e: globalThis.KeyboardEvent) => e.key === "Escape" && (e.preventDefault(), !busy && onClose());
    window.addEventListener("mousedown", away, true);
    window.addEventListener("keydown", esc);
    return () => (window.removeEventListener("mousedown", away, true), window.removeEventListener("keydown", esc));
  }, [onClose, busy]);

  const hits = found && found.for === query ? found.hits : [];
  const pick = async (h: Hit | undefined) => {
    if (!h || busy) return;
    let { key } = h;
    if (key === null) {
      setBusy(true);
      await run(async () => {
        const [state, row] = await api.tableAddFileName(tableId, column.refers!, h.name);
        key = row;
        return state;
      });
      if (key === null) return onClose(); // refused: the toast says why
      p.announce(`${h.name} added to this file`);
    }
    const to = key;
    if (p.onPick) return p.onPick({ key: to, name: h.name }), onClose();
    setBusy(true);
    const rows = { list: rowPath.slice(0, -1), count: p.count };
    const write = typedSet(tableId, { path: rowPath, rows, seen: p.seen }, h.name, undefined, (at) => api.tableSetRef(tableId, rowPath, column.key, Number(to), at));
    const ok = await run(write, undefined, undefined, false);
    setBusy(false);
    if (ok) p.announce(`${column.key} set to ${h.name}`);
    // A refusal (the list's rows changed since the picker opened) leaves a stale count: close, the toast says why.
    onClose();
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      setAt((a) => Math.max(0, Math.min(hits.length - 1, a + (e.key === "ArrowDown" ? 1 : -1))));
    } else if (e.key === "Enter") {
      const t = e.target;
      const target: PickTarget = t instanceof HTMLInputElement ? "input" : t instanceof Element && t.closest('[role="listbox"]') ? "grid" : "other";
      const i = refEnterPicks(target, query, found?.for ?? null, at, hits.length);
      if (i === null && target === "other") return; // a button: let it act
      e.preventDefault();
      if (i !== null) void pick(hits[i]);
    }
  };

  const left = Math.max(4, Math.min(p.anchor.left, window.innerWidth - WIDTH - 4));
  const top = Math.max(4, Math.min(p.anchor.bottom + 4, window.innerHeight - 320));
  const words = refWords(noun);
  const status = problem ?? (query.trim() === "" && !files ? words.empty : found === null || found.for !== query ? "Searching…" : hits.length === 0 ? `No ${noun} named “${query.trim()}”` : hits.length >= FILES_SHOWN ? "Type part of a name to see fewer" : `${hits.length} found`);
  return (
    <div ref={box} role="dialog" aria-label={`${words.pick} for ${column.key}`} onKeyDown={onKey} className="fixed z-50 flex flex-col gap-2 rounded-sm border border-line-strong bg-bg-1 p-2 text-xs float-shadow" style={{ left, top, width: WIDTH }}>
      <TextInput autoFocus value={query} onChange={(e) => (setQuery(e.target.value), setAt(0))} placeholder={words.placeholder} aria-label={`Search ${noun} names`} aria-activedescendant={hits[at] ? `ref-pick-${at}` : undefined} />
      {narrow && <p className="text-text-2">{narrow.words}</p>}
      <p className="text-text-3" aria-live="polite">{status}</p>
      <div role="listbox" aria-label={`${noun} matches`} className="flex max-h-60 flex-col overflow-y-auto">
        {hits.map((h, i) => (
          <div key={`${h.key}-${h.name}`} id={`ref-pick-${i}`} data-at={i} role="option" aria-selected={i === at} onClick={() => void pick(h)} onMouseMove={() => setAt(i)} className={`flex cursor-pointer items-baseline justify-between gap-3 px-2 py-1 ${i === at ? "bg-bg-3 text-text-0" : "text-text-1"}`}>
            <span className="truncate">{h.name}</span>
            {h.key === null ? <span className="shrink-0 text-2xs text-gold" title="The client has this file; this table does not list it yet">Add to this file</span> : <span className="shrink-0 font-mono text-2xs text-text-3">{shownKey(column.refers ?? "", h.key)}</span>}
          </div>
        ))}
      </div>
    </div>
  );
}
