// Under "Play animations" in the map page's list: what moves on this map, and what of it is the game's own rule and what
// the studio's approximation (facts.ts).

import { cx } from "../../../components/ui/primitives";
import type { Fact } from "../../effectInspect/inspect";
import { MOTION_FACTS, motionState, motionWords, type MotionSaid } from "./facts";

function Facts({ title, facts, tone }: { title: string; facts: Fact[]; tone: "ok" | "warn" }) {
  return (
    <section aria-label={title} className="min-w-0">
      <h5 className={cx("mb-1 text-2xs font-medium tracking-wide uppercase", tone === "ok" ? "text-ok" : "text-warn")}>{title}</h5>
      <ul className="flex flex-col gap-1 text-xs">
        {facts.map((f) => (
          <li key={f.what}>
            <span className="text-text-0">{f.what}</span>
            <span className="block text-2xs text-text-2">{f.by}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** `game`: the game's own picture is shown, which plays none of it. */
export function MotionNote({ said, on, game }: { said: MotionSaid; on: boolean; game: boolean }) {
  return (
    <details aria-label="What moves on this map" className="px-2 pb-1 text-2xs text-text-2">
      <summary className="cursor-pointer py-1 select-none" title="What moves here, and what of it is the game's own rule">
        <span role="status">{motionState(on, game)}: {motionWords(said)}</span>
      </summary>
      <div className="flex flex-col gap-2 rounded-sm border border-line p-2">
        {said.failed.length > 0 && (
          <section aria-label="Standing clips that did not read" className="min-w-0">
            <h5 className="mb-1 text-2xs font-medium tracking-wide text-warn uppercase">Not read: these stand still</h5>
            <ul className="flex flex-col gap-1 text-xs break-words">
              {said.failed.map((f, i) => <li key={i}>{f}</li>)}
            </ul>
          </section>
        )}
        <Facts title="Proven by Episode 6's game" facts={MOTION_FACTS.verified} tone="ok" />
        <Facts title="The studio's own: approximate" facts={MOTION_FACTS.approximate} tone="warn" />
      </div>
    </details>
  );
}
