// An item's tooltip (tooltip.ts) drawn as the game draws it.

import type { TipMarks } from "./stripRules.ts";
import type { Tooltip } from "./tooltip.ts";

/** A part the other tooltip does not have: a blue bar at its left, over the game's own colours. */
const MARK = "-ml-2.5 border-l-2 border-gold bg-gold/15 pl-2";

/** The box under its title. */
export const Shop = ({ tip }: { tip: Tooltip }) => (
  <>
    <p className="mb-1.5 w-fit rounded-md bg-bg-0/90 px-2 py-1 text-xs text-text-1">In the game's shop</p>
    <GameTooltip tip={tip} />
  </>
);

/** The box in the order the game draws it: the description, white, then a dark 16-pixel square per slot, 20 apart.
 *  `marks`: the parts that differ from the tooltip it is read against (stripRules.ts `tipDiff`). `only`: with marks,
 *  the parts that differ alone under the name, or a word that none does. */
export function GameTooltip({ tip, marks, only }: { tip: Tooltip; marks?: TipMarks; only?: boolean }) {
  const cut = !!only && !!marks;
  const none = cut && !marks.lines.some(Boolean) && !marks.description && !marks.slots;
  return (
    <div aria-label="Tooltip in the game" role="group" data-selectable className="border border-[#55503f] bg-black px-2.5 py-2 text-xs leading-[1.5]">
      <div data-differs={marks?.name || undefined} className={marks?.name ? `font-medium ${MARK}` : "font-medium"} style={{ color: tip.color }}>{tip.name || "(no name)"}</div>
      {none && <div className="text-[#8a8a92]">Nothing here differs</div>}
      {tip.lines.map((l, i) => (cut && !marks.lines[i] ? null :
        <div key={i} data-differs={marks?.lines[i] || undefined} className={marks?.lines[i] ? MARK : undefined} style={{ color: l.color }}>{l.text}{marks?.lines[i] && <span className="sr-only"> (differs)</span>}</div>
      ))}
      {tip.description && !(cut && !marks.description) && <div data-differs={marks?.description || undefined} className={marks?.description ? `whitespace-pre-wrap text-white ${MARK}` : "whitespace-pre-wrap text-white"}>{tip.description}</div>}
      {tip.slots > 0 && !(cut && !marks.slots) && (
        <div data-differs={marks?.slots || undefined} className={marks?.slots ? `my-1 flex gap-1 ${MARK}` : "my-1 flex gap-1"} role="img" aria-label={`${tip.slots} lapis slots`}>
          {Array.from({ length: Math.min(6, tip.slots) }, (_, i) => (
            <span key={i} className="h-4 w-4 bg-[#2b2b30]" />
          ))}
        </div>
      )}
    </div>
  );
}
