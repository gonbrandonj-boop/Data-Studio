// The tool row over a server map's 3D view: the tools, what is chosen, and what can be done with it.

import { ClipboardPaste, Copy, CopyPlus, SquareStack, Trash2 } from "lucide-react";
import { cx } from "../../../components/ui/primitives";
import type { Mode } from "./useMapTools";
import { shown } from "../../../lib/keyBindings";

type Tools = {
  mode: Mode;
  setMode: (m: Mode) => void;
  count: number;
  many: readonly unknown[];
  copy: () => void;
  paste: () => void;
  duplicate: () => void;
  remove: () => void;
  selectLike: () => void;
  clear: () => void;
  addPoint: () => void;
  removePoint: (point: number) => void;
  points: number;
  canPaste: () => boolean;
  boxText: string;
  setBoxText: (text: string) => void;
};

/** Each tool with what its key (lib/keyBindings.ts) does. */
const TOOLS: ["select" | "move" | "turn" | "size", string, string][] = [
  ["select", "Select", "a click selects; a box drawn on empty ground selects what is in it"],
  ["move", "Move", "drag what is chosen; arrows step it, Shift by 10"],
  ["turn", "Rotate", "the ring turns an NPC or a client place, Ctrl in 15 degree steps"],
  ["size", "Size", "drag a corner of an area or a client box, or a sound's ring. Models do not grow in the game"],
];
const DRAW: [Mode, string, string][] = [
  ["area", "Monster area", "A new one: draw it on the ground with the left button held. Escape stops"],
  ["respawn", "Respawn area", "A new one: draw it on the ground with the left button held; it copies the chosen respawn area, else the last"],
  ["soundZone", "Sound zone", "A new one, the client's: type its sounds, then draw it on the ground with the left button held. Delete takes one out"],
  ["namedBox", "Named box", "A new one, the client's: type its name, then draw it on the ground. Any named box can be deleted: the save re-points the label files that name a box by its place"],
];

const tab = (on: boolean) => cx("h-7 rounded-xs px-2.5 text-xs font-medium", on ? "bg-bg-3 text-gold" : "text-text-1 hover:bg-bg-3 hover:text-text-0");
/** An action shown by its icon alone: its name is its label and the start of its tip. */
const icon = "grid size-7 place-items-center rounded-xs text-text-1 hover:bg-bg-3 hover:text-text-0 disabled:cursor-not-allowed disabled:text-text-3";
const act = "h-7 rounded-xs px-2 text-xs text-text-1 hover:bg-bg-3 hover:text-text-0 disabled:cursor-not-allowed disabled:text-text-3";

export default function ToolRow({ t, focusMap }: { t: Tools; focusMap: () => void }) {
  const then = (run: () => void) => () => (run(), focusMap());
  const none = t.count === 0;
  return (
    <div role="toolbar" aria-label="Map tools" className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
      <div role="group" aria-label="Tool" className="flex shrink-0 gap-0.5 rounded-sm border border-line bg-bg-1 p-0.5">
        {TOOLS.map(([m, name, title]) => (
          <button key={m} type="button" aria-pressed={t.mode === m} title={`${shown(m)}: ${title}`} onClick={then(() => t.setMode(m))} className={tab(t.mode === m)}>
            {name}
          </button>
        ))}
      </div>
      <div role="group" aria-label="Draw a new" className="flex shrink-0 items-center gap-0.5 rounded-sm border border-line bg-bg-1 p-0.5">
        <span className="px-1.5 text-2xs text-text-2">New</span>
        {DRAW.map(([m, name, title]) => (
          <button key={m} type="button" aria-pressed={t.mode === m} title={title} onClick={then(() => t.setMode(t.mode === m ? "move" : m))} className={tab(t.mode === m)}>
            {name}
          </button>
        ))}
      </div>
      {(t.mode === "soundZone" || t.mode === "namedBox") && (
        <label className="flex shrink-0 items-center gap-1 text-2xs text-text-2">
          {t.mode === "soundZone" ? "Sounds" : "Name"}
          <input
            aria-label={t.mode === "soundZone" ? "The new sound zone's sounds, split by commas" : "The new named box's name"}
            placeholder={t.mode === "soundZone" ? "wind.wav, birds.wav (1 to 4)" : "Harbour"}
            value={t.boxText}
            maxLength={t.mode === "soundZone" ? 1100 : 255}
            onChange={(e) => t.setBoxText(e.target.value)}
            className="h-6 w-48 rounded-sm border border-line bg-bg-0 px-1.5 text-xs text-text-0"
          />
        </label>
      )}
      <div role="group" aria-label="What is chosen" className="flex shrink-0 items-center gap-0.5">
        <span className="px-1 text-2xs text-text-2" role="status">
          {t.many.length > 0 ? `${t.many.length} chosen` : none ? "Nothing chosen" : "1 chosen"}
        </span>
        <button type="button" className={icon} disabled={none} onClick={then(t.selectLike)} aria-label="All like this" title="All like this. Chooses every row of its kind, or every place of the same model">
          <SquareStack size={14} aria-hidden />
        </button>
        <button type="button" className={icon} disabled={none} onClick={then(t.copy)} aria-label="Copy" title={`Copy. ${shown("copy")}: with the other halves of portals, NPCs and ladders`}>
          <Copy size={14} aria-hidden />
        </button>
        <button type="button" className={icon} disabled={!t.canPaste()} onClick={then(t.paste)} aria-label="Paste" title={`Paste. ${shown("paste")}: under the pointer, on the ground`}>
          <ClipboardPaste size={14} aria-hidden />
        </button>
        <button type="button" className={icon} disabled={none} onClick={then(t.duplicate)} aria-label="Duplicate" title={`Duplicate. ${shown("duplicate")}: beside it`}>
          <CopyPlus size={14} aria-hidden />
        </button>
        <button type="button" className={icon} disabled={none} onClick={then(t.remove)} aria-label="Delete" title={`Delete. ${shown("remove")}: with the other halves. Portals and ladders go only from the end of their lists; an NPC of the client goes from anywhere with its NPC of the server's map, and only from the end without one`}>
          <Trash2 size={14} aria-hidden />
        </button>
        {t.many.length > 0 && (
          <button type="button" className={act} onClick={then(t.clear)} title="Escape">
            Let go
          </button>
        )}
      </div>
      {t.points > 0 && (
        <div role="group" aria-label="The NPC's way" className="flex shrink-0 items-center gap-0.5">
          <span className="px-1 text-2xs text-text-2">{t.points} point{t.points === 1 ? "" : "s"}</span>
          <button type="button" className={act} onClick={then(t.addPoint)} title="A point after the last, two steps on: drag it where it goes">
            Add point
          </button>
          <button type="button" className={act} disabled={t.points < 2} onClick={then(() => t.removePoint(t.points - 1))} title="Takes the last point out; the first stays, where the NPC stands">
            Take last point out
          </button>
        </div>
      )}
    </div>
  );
}
