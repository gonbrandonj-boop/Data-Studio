// The icon picker: every value the row's icon can take as a grid of sprites, searchable by value or by the name of a
// row that uses it. A pick writes one value through the editor's `run` (one undo step) to the row that was active
// when the picker opened: typedSet refuses it if rows were added or removed meanwhile.

import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { api, errorMessage, type IconCell, type IconChoices, type RowView, type Step } from "../../lib/api";
import { IconButton, TextInput } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { enterPicks, type PickTarget } from "./pickKeys";
import { IconSprite, retryIconAtlases, useAtlasFailure } from "./IconSprite";
import { typedSet } from "./useCellEdit";
import { seenOfRow } from "./seen";
import type { Run } from "./useChange";

const COLUMNS = 16;

/** The index of the choice a search points at: a number is a value; words match the names of the rows that use a cell. */
function searchIndex(choices: IconChoices["choices"], query: string): number[] {
  const q = query.trim().toLowerCase();
  if (q === "") return [];
  if (/^\d+$/.test(q)) return choices.flatMap((c, i) => (c.value === Number(q) ? [i] : []));
  return choices.flatMap((c, i) => (c.users.some((u) => u.toLowerCase().includes(q)) ? [i] : []));
}

const NONE: IconChoices["choices"] = [];

export default function IconPicker(p: {
  tableId: number;
  list: Step[];
  row: RowView;
  field: string;
  /** The list's row count when the picker opened. */
  count: number;
  run: Run;
  /** The record editor: the pick goes to its draft, nothing is written. */
  onPick?: (value: number, cell: IconCell) => void;
  onClose: () => void;
  announce: (t: string) => void;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string) => void;
}) {
  const { tableId, list, row, field, run, onClose } = p;
  const [data, setData] = useState<IconChoices | null>(null);
  const [page, setPage] = useState<number | null>(null);
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  const [busy, setBusy] = useState(false);
  const first = useRef(true);
  const box = useRef<HTMLDivElement>(null);
  const listId = useId();

  useEffect(() => {
    let live = true;
    api.tableIconChoices(tableId, list, row.index, page).then(
      (d) => {
        if (!live) return;
        setData(d);
        if (first.current) setAt(Math.max(0, d.choices.findIndex((c) => c.value === d.current)));
        else setAt(0);
        first.current = false;
      },
      (e: unknown) => live && (p.toast("warn", errorMessage(e)), onClose()),
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tableId, row.index, page]);

  const choices = data?.choices ?? NONE;
  useEffect(retryIconAtlases, []); // opening the picker asks failed atlases again
  const failure = useAtlasFailure(useMemo(() => choices.map((c) => c.cell), [choices]));
  const found = useMemo(() => searchIndex(choices, query), [choices, query]);
  useEffect(() => {
    if (found.length > 0) setAt(found[0]!);
  }, [found]);
  useEffect(() => {
    box.current?.querySelector(`[data-at="${at}"]`)?.scrollIntoView({ block: "nearest" });
  }, [at, data]);

  const pick = async (i: number) => {
    const c = choices[i];
    if (!c || busy) return;
    if (p.onPick) return p.onPick(c.value, c.cell), onClose();
    setBusy(true);
    // The row as the picker's opener read it: its place may hold another row by now, which Rust refuses.
    const e = { path: [...list, row.step, field], rows: { list, count: p.count }, seen: seenOfRow(row) };
    const ok = await run(typedSet(tableId, e, String(c.value)), undefined, undefined, false);
    setBusy(false);
    if (ok) p.announce(`${field} set to ${c.value}`);
    // A refusal (the list's rows changed since the picker opened) leaves a stale count: close, the toast says why.
    onClose();
  };

  const onKey = (e: KeyboardEvent) => {
    const inInput = e.target instanceof HTMLInputElement;
    const step = e.key === "ArrowDown" ? COLUMNS : e.key === "ArrowUp" ? -COLUMNS : !inInput && e.key === "ArrowRight" ? 1 : !inInput && e.key === "ArrowLeft" ? -1 : 0;
    if (step !== 0) {
      e.preventDefault();
      setAt((a) => Math.max(0, Math.min(choices.length - 1, a + step)));
    } else if (e.key === "Enter") {
      const t = e.target;
      const target: PickTarget = inInput ? "input" : t instanceof Element && t.closest('[role="listbox"]') ? "grid" : "other";
      const i = enterPicks(target, query, found, at, choices.length);
      if (i === null && target === "other") return; // a button: let it act
      e.preventDefault();
      if (i !== null) void pick(i);
    }
  };

  const shown = data?.page ?? null;
  const turn = (d: number) => setPage((shown ?? 0) + d);
  const name = row.name ?? row.label;
  return (
    <Modal title={`Pick an icon for ${name}`} onClose={onClose} width={640}>
      <div className="flex flex-col gap-3 text-xs" onKeyDown={onKey}>
        <div className="flex items-center gap-2">
          <TextInput autoFocus value={query} onChange={(e) => setQuery(e.target.value)} placeholder="A value or a row name" aria-label="Search icons" aria-controls={listId} aria-activedescendant={choices[at] ? `icon-pick-${choices[at].value}` : undefined} />
          {shown !== null && (
            <>
              <IconButton icon={ChevronLeft} label="Previous page" disabled={shown <= 0} onClick={() => turn(-1)} />
              <span className="shrink-0 text-text-2">Page {shown}</span>
              <IconButton icon={ChevronRight} label="Next page" disabled={shown >= data!.pages - 1} onClick={() => turn(1)} />
            </>
          )}
        </div>
        {failure && <p role="alert" className="text-warn">{failure}</p>}
        <p className="text-text-3" aria-live="polite">
          {data === null ? "Loading…" : query.trim() === "" ? `${choices.length} icons · current ${data.current}` : found.length === 0 ? "No icon matches" : `${found.length} match${found.length === 1 ? "" : "es"}`}
        </p>
        <div ref={box} id={listId} role="listbox" aria-label="Icons" className="grid max-h-[50vh] gap-1 overflow-y-auto" style={{ gridTemplateColumns: `repeat(${COLUMNS}, 32px)` }}>
          {choices.map((c, i) => {
            const more = c.moreUsers > 0 ? ` and ${c.moreUsers} more` : "";
            const title = `${c.value}${c.users.length ? ` · used by ${c.users.join(", ")}${more}` : " · not used by another row"}`;
            return (
              <div
                key={c.value}
                id={`icon-pick-${c.value}`}
                data-at={i}
                role="option"
                aria-selected={c.value === data?.current}
                title={title}
                onClick={() => void pick(i)}
                className={`relative h-8 w-8 cursor-pointer ${i === at ? "outline-2 outline-gold" : found.includes(i) ? "outline-1 outline-gold/60" : c.value === data?.current ? "outline-1 outline-text-2" : ""}`}
              >
                <IconSprite cell={c.cell} size={32} label={title} quiet />
              </div>
            );
          })}
        </div>
      </div>
    </Modal>
  );
}
