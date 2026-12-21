// What changed in the table since its last save, under the grid: every changed value, added row and removed row, with
// the way to it and back. The host compares the table with what was saved (session/changes.rs); nothing is kept here.
// With `other`, the name of another file of the table (compared.ts), it lists what differs from that file, and takes
// lines of it in place of Revert.
// Loaded when it is opened.
import { useEffect, useRef, useState } from "react";
import { X } from "lucide-react";
import { api, errorMessage, type Step, type TableChange, type TableChanges, type TableInfo } from "../../lib/api";
import { Badge, Button, cx, IconButton } from "../../components/ui/primitives";
import { useApp, type TableFocus } from "../../stores/app";
import { besideNote, changeFocus, changeName, CHANGES_PAGE, fieldText, isCurrent, pageAt, pageText, rowText, sideText } from "./changed.ts";
import { differences, useCompared } from "./compared";
import { RENEW_DELAY } from "./issueList.ts";
import { isServerMap } from "../../lib/tableNames";
import { askReview } from "../review/ask";

interface ChangedProps {
  info: TableInfo;
  other?: string;
  navigate: (path: Step[]) => void;
  setFocus: (f: TableFocus) => void;
  /** One undo step that takes back `change`, or all of them; with `other`, that makes `change` as it is there. */
  revert: (seen: number, change: TableChange | null) => void;
  /** The grid is shown, not a map in 3D: a list can be opened where no row is selected. */
  grid: boolean;
  onClose: () => void;
}

const KIND = { cell: ["gold", "Changed"], added: ["ok", "Added"], removed: ["err", "Removed"] } as const;
const BESIDE = { cell: ["gold", "Differs"], added: ["ok", "Only here"], removed: ["info", "Only there"] } as const;
const BACK = { cell: ["Revert", "Put the saved value back"], added: ["Revert", "Remove this row"], removed: ["Revert", "Put this row back"] } as const;
const TAKE = { cell: ["Use this value", "Put the other file's value in this table"], added: ["Remove this row", "The other file does not have it"], removed: ["Add this row", "Put the other file's row in this table"] } as const;

export default function ChangedFields({ info, other, navigate, setFocus, revert, grid, onClose }: ChangedProps) {
  const { tableId, state, codePage } = info;
  const note = besideNote(useCompared((s) => s.codePages[tableId]));
  const [offset, setOffset] = useState(0);
  const [list, setList] = useState<TableChanges | null>(null);
  const [error, setError] = useState<string | null>(null);
  const panel = useRef<HTMLDivElement>(null);
  useEffect(() => panel.current?.focus({ preventScroll: true }), []);

  // Read again a moment after the table changed: a comparison holds the table, so none starts between two typed values.
  const first = useRef(true);
  useEffect(() => {
    let left = false;
    const read = () =>
      void (other ? differences : api.tableChanges)(tableId, offset, CHANGES_PAGE).then(
        (l) => {
          if (left) return;
          const at = pageAt(offset, l.total);
          if (at !== offset) return setOffset(at);
          held.current = panel.current?.contains(document.activeElement) ?? false;
          setError(null);
          setList(l);
        },
        (e) => !left && (setError(errorMessage(e)), setList(null)), // an old list would take old values
      );
    const timer = setTimeout(read, first.current ? 0 : RENEW_DELAY);
    first.current = false;
    return () => {
      left = true;
      clearTimeout(timer);
    };
  }, [tableId, other, offset, state.revision, state.dirty, codePage]);
  // The button pressed can be gone with its change: the keyboard stays in the list.
  const held = useRef(false);
  useEffect(() => {
    if (held.current && !panel.current?.contains(document.activeElement)) panel.current?.focus({ preventScroll: true });
  }, [list]);
  const page = (to: number) => {
    first.current = true; // asked for: no pause
    setOffset(to);
  };

  const now = () => useApp.getState().tables[tableId]?.state;
  const stale = list !== null && !isCurrent(list.revision, state);
  const off = stale || !info.editable;
  const goTo = (c: TableChange) => {
    if (!list || !isCurrent(list.revision, now())) return;
    const { path, focus } = changeFocus(c, () => isCurrent(list.revision, now()));
    if (focus) setFocus(focus);
    if (grid) navigate(path);
  };
  const back = (change: TableChange | null) => list && !off && revert(list.revision, change);
  const shown = list?.changes.length ?? 0, total = list?.total ?? 0;

  return (
    <div
      ref={panel}
      tabIndex={-1}
      role="region"
      aria-label={other ? `Differences from ${other}` : "Changes since the last save"}
      aria-busy={stale || (!list && !error)}
      className="max-h-[40%] min-h-[120px] overflow-y-auto border-t border-line bg-bg-1 focus:outline-none"
      onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), onClose())}
    >
      <div className="sticky top-0 flex items-center gap-2 border-b border-line bg-bg-1 px-3 py-1.5 text-xs">
        <span className="font-medium text-text-0" role="status">
          {error ?? (!list ? `Comparing with ${other ?? "what was saved"}…` : total > 0 ? pageText(offset, shown, total, other) : other ? `No differences from ${other}` : state.dirty ? "Every value is as it was saved" : "Nothing changed since the last save")}
        </span>
        <span className="min-w-0 truncate text-text-3" title={other && note}>
          {stale ? "Reading again…" : other ? note : list?.gone ? "Its saved copy is gone, so the table stays unsaved until you save it." : ""}
        </span>
        <div className="flex-1" />
        {total > CHANGES_PAGE && (
          <>
            <Button tone="ghost" disabled={offset === 0} onClick={() => page(offset - CHANGES_PAGE)}>Previous {CHANGES_PAGE}</Button>
            <Button tone="ghost" disabled={offset + shown >= total} onClick={() => page(offset + CHANGES_PAGE)}>Next {CHANGES_PAGE}</Button>
          </>
        )}
        {!other && !info.file && !isServerMap(info.schemaId) && <Button disabled={total === 0} onClick={() => askReview(info.tableId)} title="Each change beside the client's file, the server and its database: choose which to save, and where">Review changes…</Button>}
        {!other && <Button tone="ghost" disabled={!info.editable || total === 0} aria-disabled={off} onClick={() => back(null)} title="Take back every change since the last save, as one undo step">Revert all</Button>}
        <IconButton icon={X} label={other ? "Close the comparison" : "Close the list of changes"} onClick={onClose} />
      </div>
      <ul className="px-3 py-1">
        {list?.changes.map((c) => {
          const name = changeName(c), [tone, word] = (other ? BESIDE : KIND)[c.kind], [act, title] = (other ? TAKE : BACK)[c.kind];
          return (
            <li key={`${c.kind}:${c.path.join("/")}`} className="flex items-center gap-2 py-0.5 text-xs">
              <Badge tone={tone}>{word}</Badge>
              <span className="w-[24%] max-w-[260px] shrink-0 truncate text-text-1" title={rowText(c)}>{rowText(c)}</span>
              <span className="w-[18%] max-w-[220px] shrink-0 truncate text-text-2" title={c.field ? `${fieldText(c)} · ${c.field}` : fieldText(c)}>{fieldText(c)}</span>
              <span className="flex min-w-0 flex-1 gap-2" data-selectable>
                {c.kind === "cell" && (
                  other ? (
                    <>
                      <span className="shrink-0 text-text-3">here</span>
                      <Value text={sideText(c, "now")} className="text-text-0" />
                      <span className="shrink-0 text-text-3">there</span>
                      <Value text={sideText(c, "was")} className="text-text-0" />
                    </>
                  ) : (
                  <>
                    <Value label="Was" text={c.was} className="text-text-3" />
                    <span aria-hidden className="text-text-3">→</span>
                    <Value label="now" text={c.now} className="text-text-0" />
                  </>
                  )
                )}
              </span>
              {(grid || c.kind !== "removed") && <Button tone="ghost" aria-disabled={stale} aria-label={`Go to ${name}`} title={c.kind === "removed" ? "Show the list it was in" : "Show it in the table"} onClick={() => goTo(c)}>Go to</Button>}
              <Button tone="ghost" disabled={!info.editable} aria-disabled={off} aria-label={`${act}: ${name}`} title={title} onClick={() => back(c)}>{act}</Button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

function Value({ label, text, className }: { label?: string; text: string; className: string }) {
  return (
    <span className={cx("min-w-0 truncate font-mono", className)} title={text}>
      {label && <span className="sr-only">{label} </span>}
      {text === "" ? <i className="font-sans">empty</i> : text}
    </span>
  );
}
