// The toolbar of a server map's 3D page: Save, Undo and Redo; the tools (ToolRow); Snap; and how the map is shown.

import type { ReactNode } from "react";
import { Magnet, Redo2, Save, Undo2 } from "lucide-react";
import { cx } from "../../components/ui/primitives";

const SEP = <span aria-hidden className="h-5 w-px shrink-0 bg-line" />;
const button = (on = false) => cx("flex h-7 shrink-0 items-center gap-1.5 rounded-xs px-2 text-xs font-medium disabled:cursor-not-allowed disabled:text-text-3", on ? "bg-bg-3 text-gold" : "text-text-1 hover:bg-bg-3 hover:text-text-0");

export function MapToolbar(p: {
  save: () => void; saveTitle: string; dirty: boolean;
  undo: () => void; undoWhy: string | null; undoTitle: string;
  redo: () => void; redoWhy: string | null; redoTitle: string;
  snap: boolean; setSnap: (on: boolean) => void;
  /** The tools (ToolRow), once the map is drawn. */
  tools: ReactNode;
  /** How the map is shown: 3D, table or the client's file; the game's picture or the studio's. */
  views: ReactNode;
}) {
  return (
    <div className="flex min-h-9 shrink-0 flex-wrap items-center gap-x-2 gap-y-1 border-b border-line bg-bg-0 px-1.5 py-1">
      <div role="group" aria-label="Save and history" className="flex shrink-0 items-center gap-0.5">
        <button type="button" className={button()} onClick={p.save} title={p.saveTitle}>
          <Save size={14} aria-hidden className={p.dirty ? "text-gold" : undefined} />
          Save
        </button>
        <button type="button" className={button()} disabled={!!p.undoWhy} onClick={p.undo} title={p.undoWhy ?? p.undoTitle}>
          <Undo2 size={14} aria-hidden />
          Undo
        </button>
        <button type="button" className={button()} disabled={!!p.redoWhy} onClick={p.redo} title={p.redoWhy ?? p.redoTitle}>
          <Redo2 size={14} aria-hidden />
          Redo
        </button>
      </div>
      {p.tools && SEP}
      {p.tools}
      {SEP}
      <button type="button" className={button(p.snap)} aria-pressed={p.snap} onClick={() => p.setSnap(!p.snap)} title="On: a client place moved or turned ends on whole steps and whole 15 degrees, and the NPC's ring turns in 15 degree steps, as with Ctrl held">
        <Magnet size={14} aria-hidden />
        Snap
      </button>
      <div className="flex-1" />
      {p.views}
    </div>
  );
}
