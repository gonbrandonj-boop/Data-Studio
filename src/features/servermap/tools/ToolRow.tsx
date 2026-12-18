// The tool row over a server map's 3D view: the tools, what is chosen, and what can be done with it.

import { cx } from "../../../components/ui/primitives";
import type { Mode } from "./useMapTools";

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

const TOOLS: [Mode, string, string][] = [
  ["select", "Select", "Q: a click selects; a box drawn on empty ground selects what is in it"],
  ["move", "Move", "W: drag what is chosen; arrows step it, Shift by 10"],
  ["turn", "Turn", "E: the ring turns an NPC or a client place, Ctrl in 15 degree steps"],
  ["size", "Size", "R: drag a corner of an area or a client box, or a sound's ring. Models do not grow in the game"],
];
const DRAW: [Mode, string, string][] = [
  ["area", "New monster area", "Draw it on the ground with the left button held. Escape stops"],
  ["respawn", "New respawn area", "Draw it on the ground with the left button held; it copies the chosen respawn area, else the last"],
  ["soundZone", "New sound zone", "The client's: type its sounds, then draw it on the ground with the left button held. Delete takes one out"],
  ["namedBox", "New named box", "The client's: type its name, then draw it on the ground. Any named box can be deleted: the save re-points the label files that name a box by its place"],
];

const tab = (on: boolean) => cx("h-7 rounded-xs px-2.5 text-xs font-medium", on ? "bg-bg-3 text-gold" : "text-text-1 hover:bg-bg-3 hover:text-text-0");
const act = "h-7 rounded-xs px-2 text-xs text-text-1 hover:bg-bg-3 hover:text-text-0 disabled:cursor-not-allowed disabled:text-text-3";

export default function ToolRow({ t, focusMap }: { t: Tools; focusMap: () => void }) {
  const then = (run: () => void) => () => (run(), focusMap());
  const none = t.count === 0;
  return (
    <div role="toolbar" aria-label="Map tools" className="studio-hud flex max-w-full flex-wrap items-center gap-x-2 gap-y-1 rounded-md p-1.5">
      <div role="group" aria-label="Tool" className="flex shrink-0 gap-0.5 rounded-sm border border-line bg-bg-1 p-0.5">
        {TOOLS.map(([m, name, title]) => (
          <button key={m} type="button" aria-pressed={t.mode === m} title={title} onClick={then(() => t.setMode(m))} className={tab(t.mode === m)}>
            {name}
          </button>
        ))}
      </div>
      <div role="group" aria-label="Draw" className="flex shrink-0 gap-0.5 rounded-sm border border-line bg-bg-1 p-0.5">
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
        <button type="button" className={act} disabled={none} onClick={then(t.selectLike)} title="Chooses every row of its kind, or every place of the same model">
          All like this
        </button>
        <button type="button" className={act} disabled={none} onClick={then(t.copy)} title="Ctrl+C: with the other halves of portals, NPCs and ladders">
          Copy
        </button>
        <button type="button" className={act} disabled={!t.canPaste()} onClick={then(t.paste)} title="Ctrl+V: under the pointer, on the ground">
          Paste
        </button>
        <button type="button" className={act} disabled={none} onClick={then(t.duplicate)} title="Ctrl+D: beside it">
          Duplicate
        </button>
        <button type="button" className={act} disabled={none} onClick={then(t.remove)} title="Delete: with the other halves. Portals, NPCs of the client and ladders go only from the end">
          Delete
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
