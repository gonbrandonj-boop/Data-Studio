// What changed between two versions: two saved copies, or a copy and the map now, from the map's history. What moved,
// appeared, went away or changed in both halves is drawn on the map in colour (diffDraw.ts) and listed; a click on an
// item flies to it.
import { useEffect, useMemo, useState } from "react";
import { errorMessage } from "../../../lib/api";
import { formatCount } from "../../../lib/format";
import { worldApi, type Entry } from "../../../lib/legacy/worldApi";
import { Button } from "../../../components/ui/primitives";
import { HALF_NAMES, halvesOf, whenText } from "../worldWords";
import { drawDiff, HOW_COLOURS, HOW_WORDS, whereOf } from "./diffDraw";
import { proofApi, type Diffed, type How, type Moved } from "./proofApi";
import { flyTo, groundOf, useDrawn, type ProofProps } from "./shared";

/** The most items listed; all are drawn. */
const LISTED = 400;
const NOW = "now";

const entryWords = (e: Entry) => `${whenText(e.at)} (${halvesOf(e).map((h) => HALF_NAMES[h]).join(", ")})`;

export default function DiffPanel(p: ProofProps) {
  const { map, floor, view } = p;
  const [entries, setEntries] = useState<Entry[] | null>(null);
  const [from, setFrom] = useState<string>(""), [to, setTo] = useState<string>(NOW);
  const [found, setFound] = useState<Diffed[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let live = true;
    worldApi.history(map).then(
      (e) => live && (setEntries(e), setFrom((f) => f || (e[0] ? String(e[0].id) : ""))),
      (x: unknown) => live && setProblem(errorMessage(x)),
    );
    return () => void (live = false);
  }, [map]);
  const compare = () => {
    if (!from) return;
    setBusy(true);
    setProblem(null);
    proofApi.diff(map, Number(from), to === NOW ? null : Number(to)).then(setFound, (x: unknown) => (setFound(null), setProblem(errorMessage(x)))).finally(() => setBusy(false));
  };
  const items = useMemo(() => found?.flatMap((d) => d.items.map((m) => ({ ...m, half: d.half }))) ?? [], [found]);
  const ground = groundOf(view);
  useDrawn(p.handle, useMemo(() => (floor && items.length ? () => drawDiff(items, floor, ground) : null), [floor, items, ground]));
  const counts = (Object.keys(HOW_COLOURS) as How[]).map((h) => [h, items.filter((m) => m.how === h).length] as const);
  const go = (m: Moved) => {
    const at = whereOf(m);
    if (at) flyTo(p, at[0], at[1], 24);
  };
  const pick = (value: string, set: (v: string) => void, label: string, withNow: boolean) => (
    <label className="flex items-center gap-1 text-2xs">
      {label}
      <select value={value} onChange={(e) => (set(e.target.value), setFound(null))} className="h-6 max-w-64 rounded-sm border border-line bg-bg-1 px-1">
        {withNow && <option value={NOW}>The map now</option>}
        {entries?.map((e) => <option key={e.id} value={e.id}>{entryWords(e)}</option>)}
      </select>
    </label>
  );
  return (
    <div className="flex flex-col gap-1.5">
      {entries?.length === 0 && <p className="text-2xs text-text-2">No copy is kept yet: each Save keeps one.</p>}
      {!!entries?.length && (
        <div className="flex flex-wrap items-center gap-2">
          {pick(from, setFrom, "From", false)}
          {pick(to, setTo, "to", true)}
          <Button disabled={busy || !from || from === to} onClick={compare}>Compare</Button>
        </div>
      )}
      {problem && <p role="alert" className="text-2xs break-words text-err">{problem}</p>}
      {found?.map((d) => d.problem && <p key={d.half} role="note" className="text-2xs text-warn">{d.problem}</p>)}
      {found && (
        <p className="flex flex-wrap gap-2 text-2xs" role="status">
          {counts.map(([h, n]) => (
            <span key={h} className="flex items-center gap-1">
              <span className="inline-block size-2.5 rounded-full" style={{ background: HOW_COLOURS[h] }} />
              {formatCount(n)} {HOW_WORDS[h]}
            </span>
          ))}
          {found.some((d) => d.more) && <span className="text-text-2">and {formatCount(found.reduce((n, d) => n + d.more, 0))} more not shown</span>}
        </p>
      )}
      {found && !items.length && !found.some((d) => d.problem) && <p className="text-2xs text-text-2">Nothing is different.</p>}
      {items.length > 0 && (
        <ul aria-label="What changed" className="max-h-48 overflow-y-auto">
          {items.slice(0, LISTED).map((m, i) => (
            <li key={i}>
              <button type="button" disabled={!whereOf(m)} title={whereOf(m) ? "Fly to it" : "It has no place on the map"} className="flex w-full items-center gap-1.5 rounded-sm px-1 text-left hover:bg-bg-3 disabled:hover:bg-transparent" onClick={() => go(m)}>
                <span className="inline-block size-2 shrink-0 rounded-full" style={{ background: HOW_COLOURS[m.how] }} />
                <span className="truncate">
                  {HALF_NAMES[m.half]}, {m.label}{m.row !== null ? ` row ${m.row}` : ""}: {HOW_WORDS[m.how]}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
