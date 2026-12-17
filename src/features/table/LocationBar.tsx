import { useState } from "react";
import { ArrowLeft, ChevronRight, CircleAlert, Info, Lock } from "lucide-react";
import type { GridView, Step, TableInfo } from "../../lib/api";
import { isServerMap, listTitle } from "../../lib/tableNames";
import { cx, IconButton } from "../../components/ui/primitives";
import { identityText, stepsEqual } from "./common";
import { Popover } from "./Popover";

interface Place {
  info: TableInfo;
  head: GridView | null;
  path: Step[];
  navigate: (path: Step[]) => void;
}

function Crumbs({ info, head, path, navigate }: Place) {
  const crumbs: { label: string; path: Step[] }[] = [{ label: listTitle(info.schemaId, info.root), path: [] }];
  path.forEach((s, i) => crumbs.push({ label: typeof s === "number" ? `[${s}]` : listTitle(info.schemaId, s), path: path.slice(0, i + 1) }));
  return (
    <nav className="flex min-w-0 items-center gap-1 text-xs" aria-label="Location in the table">
      {crumbs.map((c, i) => (
        <span key={i} className="flex items-center gap-1">
          {i > 0 && <ChevronRight size={11} className="text-text-3" />}
          <button
            type="button"
            className={cx("font-mono", i === crumbs.length - 1 ? "text-text-0" : "cursor-pointer text-text-2 underline decoration-line-strong underline-offset-4 hover:text-gold")}
            onClick={() => navigate(c.path)}
          >
            {c.label}
          </button>
        </span>
      ))}
      {head && !isServerMap(info.schemaId) && <span className="ml-2 text-2xs text-text-3">{head.typeName}</span>}
    </nav>
  );
}

function Notes({ notes }: { notes: string[] }) {
  return notes.map((n) => (
    <div key={n} className="flex gap-1.5">
      <Info size={11} className="mt-0.5 shrink-0 text-text-3" />
      {n}
    </div>
  ));
}

const notesAt = (info: TableInfo, path: Step[]) => (stepsEqual(path, info.mainPath) ? info.notes : []);

/** The info button: where the list is in the table (the way to the table's root), how its rows are found, and the notes. */
export function AboutList(p: Place) {
  const [open, setOpen] = useState(false);
  const notes = notesAt(p.info, p.path);
  const identity = identityText(p.head?.identity ?? null);
  return (
    <span className="relative inline-flex shrink-0">
      <IconButton icon={Info} label={notes.length ? `About this list (${notes.length} note${notes.length === 1 ? "" : "s"})` : "About this list"} data-about-button aria-expanded={open} aria-haspopup="dialog" onClick={() => setOpen((o) => !o)} />
      {notes.length > 0 && <span aria-hidden className="pointer-events-none absolute top-0.5 right-0.5 size-1.5 rounded-full bg-info" />}
      {open && (
        <Popover button="[data-about-button]" label="About this list" className="flex w-[420px] flex-col gap-2 p-3 leading-relaxed text-text-1" onClose={() => setOpen(false)}>
          <Crumbs {...p} navigate={(path) => (setOpen(false), p.navigate(path))} />
          {identity && <div title={p.info.lists.find((l) => stepsEqual(p.path, [l.field]))?.referencedBy}>{identity}</div>}
          <Notes notes={notes} />
        </Popover>
      )}
    </span>
  );
}

export function LocationBar({
  info,
  head,
  path,
  error,
  navigate,
  backTo,
  back,
}: Place & {
  error: string | null;
  /** Where Back goes; null at the list the editor opened on. */
  backTo: Step[] | null;
  back: () => void;
}) {
  // What a drop rate means, and where drops are edited, stays in sight; other notes are in AboutList.
  const notes = info.schemaId === "sDRP" || (info.schemaId === "MONS" && info.file) ? notesAt(info, path) : [];
  return (
    <>
    {(backTo || !stepsEqual(path, info.mainPath) || info.lists.length > 1) && (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-1 border-b border-line bg-bg-1/60 px-3 py-1 whitespace-nowrap">
      {backTo && (
        <button
          type="button"
          onClick={back}
          title="Alt+Left, or the mouse's back button"
          className="flex shrink-0 items-center gap-1.5 rounded-sm border border-gold/40 bg-gold/10 px-2.5 py-0.5 text-xs text-gold hover:bg-gold/20"
        >
          <ArrowLeft size={13} /> Back to {listTitle(info.schemaId, backTo.findLast((s) => typeof s === "string") ?? info.root)}
        </button>
      )}
      {info.lists.length > 1 && (
        <div className="flex items-center gap-1">
          {info.lists.map((l) => (
            <button
              key={l.field}
              type="button"
              onClick={() => navigate([l.field])}
              className={cx("rounded-sm px-2 py-0.5 text-xs", stepsEqual(path, [l.field]) ? "bg-gold/15 text-gold" : "text-text-2 hover:bg-bg-3 hover:text-text-0")}
              title={l.referencedBy}
            >
              {listTitle(info.schemaId, l.field)}
            </button>
          ))}
          <div className="mx-1 h-4 w-px bg-line-strong" />
        </div>
      )}
      <Crumbs info={info} head={head} path={path} navigate={navigate} />
    </div>
    )}
    {info.readOnlyReason && (
      <div className="flex items-center gap-2 border-b border-warn/25 bg-warn/5 px-4 py-1.5 text-xs text-text-1">
        <Lock size={12} className="text-warn" /> {info.readOnlyReason}
      </div>
    )}
    {notes.length > 0 && (
      <div className="border-b border-line px-4 py-1.5 text-2xs leading-relaxed text-text-2">
        <Notes notes={notes} />
      </div>
    )}
    {error && (
      <div className="flex items-center gap-2 border-b border-err/30 bg-err/5 px-4 py-1.5 text-xs text-text-1">
        <CircleAlert size={12} className="text-err" /> {error}
      </div>
    )}
    </>
  );
}
