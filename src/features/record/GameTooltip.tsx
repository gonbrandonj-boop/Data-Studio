// An item's tooltip (tooltip.ts) drawn as the game draws it.

import type { Tooltip } from "./tooltip.ts";

/** The box under its title. */
export const Shop = ({ tip }: { tip: Tooltip }) => (
  <>
    <p className="mb-1.5 w-fit rounded-md bg-bg-0/90 px-2 py-1 text-xs text-text-1">In the game's shop</p>
    <GameTooltip tip={tip} />
  </>
);

/** The box in the order the game draws it: the description, white, then a dark 16-pixel square per slot, 20 apart. */
function GameTooltip({ tip }: { tip: Tooltip }) {
  return (
    <div aria-label="Tooltip in the game" role="group" data-selectable className="border border-[#55503f] bg-black px-2.5 py-2 text-xs leading-[1.5]">
      <div className="font-medium" style={{ color: tip.color }}>{tip.name || "(no name)"}</div>
      {tip.lines.map((l, i) => (
        <div key={i} style={{ color: l.color }}>{l.text}</div>
      ))}
      {tip.description && <div className="whitespace-pre-wrap text-white">{tip.description}</div>}
      {tip.slots > 0 && (
        <div className="my-1 flex gap-1" role="img" aria-label={`${tip.slots} lapis slots`}>
          {Array.from({ length: Math.min(6, tip.slots) }, (_, i) => (
            <span key={i} className="h-4 w-4 bg-[#2b2b30]" />
          ))}
        </div>
      )}
    </div>
  );
}
