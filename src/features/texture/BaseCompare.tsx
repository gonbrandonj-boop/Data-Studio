// The parts of a texture view that shows two pictures as one: the divider between them, and what the base and a
// lower level hold at the same place (v31 TEX-003). Both belong to the view; an export is made from the level
// itself and holds neither.
import { SplitSquareHorizontal } from "lucide-react";
import { hexOf } from "./pixels";
import { samePlace, valueAt, wipeKey, wipeWords, type Pixels } from "./baseRules.ts";

/** The divider: dragged, or moved by the arrow keys (Shift further, Home and End to an edge). It changes how much
 *  of each picture is seen and nothing else. */
export function WipeHandle({ at, onAt, left, right, box, onGrab }: {
  at: number;
  onAt: (to: number) => void;
  left: string;
  right: string;
  /** The view's own rectangle, which the divider's place is a share of. */
  box: () => DOMRect | undefined;
  onGrab: () => void;
}) {
  return (
    <div
      role="slider"
      tabIndex={0}
      data-wipe-handle
      aria-label={`Divider between ${left} and ${right}`}
      aria-orientation="horizontal"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(at * 100)}
      aria-valuetext={wipeWords(at, left, right)}
      title="Drag to compare, or use the arrow keys. Double-click to centre."
      className="absolute inset-y-0 flex w-5 touch-none items-center justify-center cursor-ew-resize"
      style={{ left: `clamp(0px, calc(${at * 100}% - 10px), 100% - 20px)` }}
      onKeyDown={(e) => {
        if (e.ctrlKey || e.altKey || e.metaKey) return;
        const to = wipeKey(e.key, e.shiftKey, at);
        if (to === null) return;
        e.preventDefault();
        e.stopPropagation();
        onAt(to);
      }}
      onPointerDown={(e) => {
        e.stopPropagation();
        onGrab();
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => {
        e.stopPropagation();
        if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
        const r = box();
        if (r?.width) onAt(Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)));
      }}
      onPointerUp={(e) => e.stopPropagation()}
      onDoubleClick={(e) => {
        e.stopPropagation();
        onAt(0.5);
      }}
    >
      <span className="studio-hud pointer-events-none flex h-10 w-5 items-center justify-center rounded-sm text-gold">
        <SplitSquareHorizontal size={14} />
      </span>
    </div>
  );
}

type Place = { side: "current" | "replacement" | "base"; x: number; y: number };

/** The base's value and the lower level's at one place of the picture, whichever of the two the pointer is on. */
export function BaseRead({ at, base, lower, lowerName }: { at: Place; base: Pixels | null; lower: Pixels | null; lowerName: string }) {
  if (!base || !lower || at.side === "replacement") return null;
  const inBase = at.side === "base" ? { x: at.x, y: at.y } : samePlace(lower, at.x, at.y, base);
  const inLower = at.side === "base" ? samePlace(base, at.x, at.y, lower) : { x: at.x, y: at.y };
  const both = [
    { name: "Base", place: inBase, value: valueAt(base, inBase.x, inBase.y) },
    { name: lowerName, place: inLower, value: valueAt(lower, inLower.x, inLower.y) },
  ];
  return (
    <span data-base-read className="flex flex-wrap items-center gap-x-4 gap-y-1 tabular">
      {both.map(({ name, place, value }) =>
        value ? (
          <span key={name} className="flex items-center gap-1.5">
            <span aria-hidden="true" className="size-3.5 rounded-xs border border-line-strong" style={{ backgroundColor: `rgb(${value.slice(0, 3).join(" ")})` }} />
            <span className="text-text-3">{name}</span>
            <span className="text-text-0">{hexOf(value)}</span>
            x {place.x} y {place.y} · RGBA {value.join(" ")}
          </span>
        ) : null,
      )}
    </span>
  );
}
