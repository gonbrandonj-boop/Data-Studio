// Compare's "Give several values…": every value another row holds differently, ticked or not, before any of them is
// given to the first row (compareRows.ts `takeMany`). The ticked ones are one change of the table. Reads only: its opener
// writes.

import { Fragment, useEffect, useRef, useState } from "react";
import { Button } from "../../components/ui/primitives";
import { FACTION_ROWS, type Given } from "./compareRows.ts";

export function GiveMany({ first, other, can, cannot, why, onGive, onCancel }: {
  /** The row that gets the values, and the one they are of. */
  first: string;
  other: string;
  can: Given[];
  cannot: { label: string; why: string }[];
  /** Why nothing can be given now, or null. */
  why: string | null;
  onGive: (given: Given[]) => void;
  onCancel: () => void;
}) {
  const [off, setOff] = useState<ReadonlySet<string>>(new Set());
  const box = useRef<HTMLElement>(null);
  useEffect(() => box.current?.focus(), []);
  const ticked = can.filter((g) => !off.has(g.id));
  const faction = can.filter((g) => FACTION_ROWS.includes(g.label));
  const flip = (id: string) => setOff((was) => {
    const next = new Set(was);
    if (!next.delete(id)) next.add(id);
    return next;
  });

  return (
    <section ref={box} tabIndex={-1} aria-label={`Give ${first} several values of ${other}`} className="flex flex-col gap-2 rounded-sm border border-gold/60 p-3 outline-none">
      <p className="text-sm text-text-0">
        Give <strong>{first}</strong> these values of <strong>{other}</strong>. Nothing changes until you press the button; all of them are then one change, which Undo takes back. {other} is not changed.
      </p>
      {can.length === 0 ? (
        <p className="text-sm text-text-1">No value of {other} can be given: see below.</p>
      ) : (
        <>
          <div className="flex flex-wrap gap-2">
            <Button tone="ghost" onClick={() => setOff(new Set())}>Tick all</Button>
            <Button tone="ghost" onClick={() => setOff(new Set(can.map((g) => g.id)))}>Tick none</Button>
            {faction.length > 0 && (
              <Button tone="ghost" title="For the same thing of the other faction: every value but who may use it" onClick={() => setOff(new Set(faction.map((g) => g.id)))}>All but the faction</Button>
            )}
          </div>
          <div className="max-h-[min(280px,32vh)] overflow-auto rounded-sm border border-line">
            <table className="w-full border-separate border-spacing-0 text-xs">
              <thead>
                <tr className="text-left text-text-2">
                  <th scope="col" className="sticky top-0 border-b border-line bg-bg-1 px-2 py-1.5 font-normal">Value</th>
                  <th scope="col" className="sticky top-0 border-b border-line bg-bg-1 px-2 py-1.5 font-normal">Now</th>
                  <th scope="col" className="sticky top-0 border-b border-line bg-bg-1 px-2 py-1.5 font-normal">Would be</th>
                </tr>
              </thead>
              <tbody>
                {can.map((g, i) => (
                  <Fragment key={g.id}>
                    {can[i - 1]?.group !== g.group && <tr><th scope="colgroup" colSpan={3} className="border-b border-line bg-bg-1 px-2 py-1 text-left font-semibold text-text-0">{g.group}</th></tr>}
                    <tr>
                      <th scope="row" className="border-b border-line px-2 py-1 text-left font-normal text-text-0">
                        <label className="flex min-h-6 items-center gap-2">
                          <input type="checkbox" checked={!off.has(g.id)} onChange={() => flip(g.id)} />
                          {g.label}
                        </label>
                      </th>
                      <td className="border-b border-line px-2 py-1 wrap-anywhere text-text-1">{g.now || "(empty)"}</td>
                      <td className="border-b border-line px-2 py-1 font-semibold wrap-anywhere text-text-0">{g.then || "(empty)"}</td>
                    </tr>
                  </Fragment>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}
      {cannot.length > 0 && (
        <details className="text-xs text-text-1">
          <summary className="cursor-pointer">{cannot.length === 1 ? "1 value that differs is not given" : `${cannot.length} values that differ are not given`}</summary>
          <ul className="mt-1 list-disc pl-5">
            {cannot.map((c) => <li key={c.label}>{c.label}: {c.why}</li>)}
          </ul>
        </details>
      )}
      <div className="flex flex-wrap items-center justify-end gap-2">
        {why && <p role="status" className="mr-auto text-xs text-warn">{why}</p>}
        <Button tone="ghost" onClick={onCancel}>Cancel</Button>
        <Button tone="primary" disabled={why !== null || ticked.length === 0} onClick={() => onGive(ticked)}>
          {ticked.length === 1 ? "Give 1 value" : `Give ${ticked.length} values`}
        </Button>
      </div>
    </section>
  );
}
