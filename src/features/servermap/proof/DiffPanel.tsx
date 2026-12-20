// What changed between two versions: two saved copies, or a copy and the map now, from the map's history; or from a
// world file that is not of this map's history (one on disk, or the same map of another open client) to the client's
// map. What moved, appeared, went away or changed is drawn on the map in colour (diffDraw.ts) and listed; a placed
// model is drawn itself, see-through, where it stands or stood (diffModels.ts); a click on an item flies to it.
import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorMessage } from "../../../lib/api";
import { baseName, formatCount } from "../../../lib/format";
import { worldApi, type Entry } from "../../../lib/legacy/worldApi";
import { useKept } from "../../../lib/useKept";
import { useApp } from "../../../stores/app";
import { clientTitle } from "../../legacy/clients";
import { Button } from "../../../components/ui/primitives";
import { HALF_NAMES, halvesOf, whenText } from "../worldWords";
import { drawDiff, drawModels, HOW_COLOURS, HOW_WORDS, whereOf } from "./diffDraw";
import { modelFacts, standsOf } from "./diffModels";
import { proofApi, type Diffed, type How, type Moved, type Other } from "./proofApi";
import { flyTo, groundOf, useDrawn, type ProofProps } from "./shared";
import { useModelShapes } from "./useModelShapes";

/** The most items listed; all are drawn. */
const LISTED = 400;
const NOW = "now";
/** "From" a world file on disk, and from another open client's map (its archive's id after the colon). */
const FILE = "file", CLIENT = "client:";

const entryWords = (e: Entry) => `${whenText(e.at)} (${halvesOf(e).map((h) => HALF_NAMES[h]).join(", ")})`;

export default function DiffPanel(p: ProofProps) {
  const { map, floor, view } = p;
  const [entries, setEntries] = useState<Entry[] | null>(null);
  const [from, setFrom] = useState<string>(""), [to, setTo] = useState<string>(NOW);
  const [found, setFound] = useState<Diffed[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // Which comparison was asked last: an answer to an earlier one (the choice changed meanwhile) is not shown.
  const asked = useRef(0);
  const [path, setPath] = useState<string | null>(null);
  const [models, setModels] = useKept<boolean>("server-maps:diff-models", true);
  const mine = map.archiveId, number = view.number;
  const archives = useApp((s) => s.archives);
  // The same map of the other open clients: only a map with a client's half has a world file to compare with.
  const others = useMemo(() => (mine === null || number === null ? [] : Object.values(archives).filter((a) => a.id !== mine)), [archives, mine, number]);
  const outside = from === FILE || from.startsWith(CLIENT);
  const other: Other | null =
    from === FILE ? (path ? { kind: "file", path } : null)
    : from.startsWith(CLIENT) && number !== null ? { kind: "client", archiveId: Number(from.slice(CLIENT.length)), number }
    : null;
  const browse = () => void api.pickFile("A world file to compare this map with", ["wld"], "World files").then((picked) => picked && (asked.current++, setBusy(false), setPath(picked), setFound(null)), (x: unknown) => setProblem(errorMessage(x)));
  useEffect(() => {
    let live = true;
    worldApi.history(map).then(
      (e) => live && (setEntries(e), setFrom((f) => f || (e[0] ? String(e[0].id) : ""))),
      (x: unknown) => live && setProblem(errorMessage(x)),
    );
    return () => void (live = false);
  }, [map]);
  const compare = () => {
    if (!from || (outside && !other)) return;
    setBusy(true);
    setProblem(null);
    const upTo = to === NOW ? null : Number(to), mine = ++asked.current;
    (other ? proofApi.diffWith(map, other, upTo) : proofApi.diff(map, Number(from), upTo))
      .then(
        (got) => void (asked.current === mine && setFound(got)),
        (x: unknown) => void (asked.current === mine && (setFound(null), setProblem(errorMessage(x)))),
      )
      .finally(() => asked.current === mine && setBusy(false));
  };
  const items = useMemo(() => found?.flatMap((d) => d.items.map((m) => ({ ...m, half: d.half }))) ?? [], [found]);
  const ground = groundOf(view);
  useDrawn(p.handle, useMemo(() => (floor && items.length ? () => drawDiff(items, floor, ground) : null), [floor, items, ground]));
  // The placed models among them, each drawn itself in the colour of how it changed.
  const { stands, left } = useMemo(() => standsOf(models && found ? found : []), [found, models]);
  const shapes = useModelShapes(mine, useMemo(() => [...stands.keys()], [stands]));
  const facts = useMemo(() => modelFacts(stands, shapes), [stands, shapes]);
  useDrawn(p.handle, useMemo(() => (stands.size ? () => drawModels(stands, shapes) : null), [stands, shapes]));
  const counts = (Object.keys(HOW_COLOURS) as How[]).map((h) => [h, items.filter((m) => m.how === h).length] as const);
  const go = (m: Moved) => {
    const at = whereOf(m);
    if (at) flyTo(p, at[0], at[1], 24);
  };
  const pick = (value: string, set: (v: string) => void, label: string, withNow: boolean) => (
    <label className="flex items-center gap-1 text-2xs">
      {label}
      <select value={value} onChange={(e) => (asked.current++, setBusy(false), set(e.target.value), setFound(null))} className="h-6 max-w-64 rounded-sm border border-line bg-bg-1 px-1">
        {withNow && <option value={NOW}>The map now</option>}
        {entries?.map((e) => <option key={e.id} value={e.id}>{entryWords(e)}</option>)}
        {!withNow && mine !== null && <option value={FILE}>A world file on disk (.wld)</option>}
        {!withNow && others.map((a) => <option key={a.id} value={CLIENT + a.id}>Map {number} of the client {clientTitle(a.path)}</option>)}
      </select>
    </label>
  );
  return (
    <div className="flex flex-col gap-1.5">
      {entries?.length === 0 && <p className="text-2xs text-text-2">No copy is kept yet: each Save keeps one.{mine !== null ? " A world file on disk, or another open client's, can be compared with the map now." : ""}</p>}
      {(!!entries?.length || mine !== null) && (
        <div className="flex flex-wrap items-center gap-2">
          {pick(from, setFrom, "From", false)}
          {pick(to, setTo, "to", true)}
          <Button disabled={busy || !from || from === to || (outside && !other)} onClick={compare}>Compare</Button>
        </div>
      )}
      {from === FILE && (
        <div className="flex items-center gap-2 text-2xs">
          <Button onClick={browse}>Pick the file</Button>
          <span className="truncate" title={path ?? undefined}>{path ?? "No file is picked yet."}</span>
        </div>
      )}
      {outside && <p className="text-2xs text-text-2">Only the client's map is compared: a world file is the client's half. The file is read and nothing is written to it.</p>}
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
      {found && found.some((d) => d.ghosts.length > 0) && (
        <div className="flex flex-col gap-0.5 text-2xs">
          <label className="flex items-center gap-1">
            <input type="checkbox" checked={models} onChange={(e) => setModels(e.target.checked)} />
            Draw the placed models themselves, in the colour of how each changed
          </label>
          {models && (
            <p role="status" aria-label="The models drawn">
              {formatCount(facts.drawn)} {facts.drawn === 1 ? "model is" : "models are"} drawn where {facts.drawn === 1 ? "it stands or stood" : "they stand or stood"}
              {facts.waiting > 0 ? `; ${formatCount(facts.waiting)} wait for their file` : ""}.
              {facts.missing.length > 0 && ` ${formatCount(facts.missing.reduce((n, f) => n + f.rows, 0))} keep their dot alone, of ${formatCount(facts.missing.length)} ${facts.missing.length === 1 ? "file" : "files"} this client does not have or cannot open: ${facts.missing.slice(0, 3).map((f) => baseName(f.file)).join(", ")}${facts.missing.length > 3 ? "..." : ""}.`}
              {left.rows > 0 && ` ${formatCount(left.rows)} more, of ${formatCount(left.files)} more files, keep their dot alone.`}
            </p>
          )}
        </div>
      )}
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
