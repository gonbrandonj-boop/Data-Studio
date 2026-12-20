// Find and replace across what the client's map places (findReplace.ts), and the repair of names the client has no
// file for. Every change is listed before it is written, with whether the client has the new file and, for a model,
// its picture; pressing the button writes the listed changes as one step of the tab's edits, which Undo takes back.
import { useEffect, useMemo, useRef, useState } from "react";
import { MousePointerClick, Replace, Wrench } from "lucide-react";
import { errorMessage } from "../../../lib/api";
import { formatCount } from "../../../lib/format";
import { mapsApi } from "../../../lib/legacy/mapsApi";
import { useKept } from "../../../lib/useKept";
import { Button, cx } from "../../../components/ui/primitives";
import type { WorldDoc } from "../../world/mapModel";
import { Float } from "../../workspace/Floating";
import { useShared } from "../../workspace/shared";
import { pathsOf } from "../atmosphere/atmosphere";
import type { MapActs } from "../library/ItemSide";
import { kindFiles } from "../library/kindFiles";
import { withOps } from "../library/replace";
import { thumbnail } from "../library/thumbs";
import { changesOf, FILE_KINDS, find, HOW_WORDS, opsOf, pathsFor, repairsOf, type Change, type How, type Query } from "./findReplace";
import type { Kind } from "../library/library";

export interface FindReplaceProps {
  tool: string | undefined;
  archiveId: number;
  doc: WorldDoc | null;
  /** The SHA-256 of the client's map as the page read it: the reading an edit is made on. */
  read: string;
  acts: MapActs;
}

/** Lines of a list drawn at once; the count says the rest. */
const SHOWN = 200;
const FIELD = "h-6 min-w-0 rounded-sm border border-line bg-bg-1 px-1.5 text-xs text-text-0";
const HOWS: How[] = ["part", "whole", "pattern"];
const plural = (n: number, word: string) => `${formatCount(n)} ${word}${n === 1 ? "" : "s"}`;
const keyOf = (kind: Kind, name: string) => `${kind.id}|${name.toLowerCase()}`;

/** Which of `wanted` (a kind and a name) the client has: true or false once it was asked, undefined before, and for
 *  one it could not be asked about. Each name is asked once while the window is open. */
function useHas(archiveId: number, wanted: readonly { kind: Kind; name: string }[]): { has: ReadonlyMap<string, number | null>; problem: string | null } {
  const [has, setHas] = useState<ReadonlyMap<string, number | null>>(new Map()), [problem, setProblem] = useState<string | null>(null);
  const asking = useRef(new Set<string>());
  useEffect(() => {
    const fresh = wanted.filter((w) => !has.has(keyOf(w.kind, w.name)) && !asking.current.has(keyOf(w.kind, w.name)));
    if (!fresh.length) return;
    const each = fresh.map((w) => ({ key: keyOf(w.kind, w.name), paths: pathsFor(w.kind, w.name, pathsOf) }));
    each.forEach((e) => asking.current.add(e.key));
    mapsApi.files(archiveId, each.flatMap((e) => e.paths)).then(
      (entries) => {
        setProblem(null);
        setHas((was) => {
          const next = new Map(was);
          let at = 0;
          for (const e of each) {
            // A path the client did not answer for is not said to be missing.
            const answered = at + e.paths.length <= entries.length, found = e.paths.map((_, i) => entries[at + i]).find((x) => x != null);
            at += e.paths.length;
            if (answered) next.set(e.key, found ?? null);
            asking.current.delete(e.key);
          }
          return next;
        });
      },
      (e: unknown) => (each.forEach((x) => asking.current.delete(x.key)), setProblem(errorMessage(e))),
    );
  }, [archiveId, wanted, has]);
  return { has, problem };
}

/** A model's small picture; nothing for a file that draws none. */
function Picture({ archiveId, entry }: { archiveId: number; entry: number | null | undefined }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    setSrc(null);
    if (entry != null) void thumbnail(archiveId, entry).then((s) => live && setSrc(s));
    return () => void (live = false);
  }, [archiveId, entry]);
  return src ? <img src={src} alt="" className="size-9 shrink-0 rounded-xs border border-line bg-bg-2 object-contain" /> : <span className="size-9 shrink-0" />;
}

/** The changes listed: what each file's rows would name, and whether the client has it. */
function Changes({ archiveId, changes, has, onChoose }: { archiveId: number; changes: readonly Change[]; has: ReadonlyMap<string, number | null>; onChoose: (c: Change) => void }) {
  return (
    <ul aria-label="What would change" className="max-h-56 overflow-y-auto rounded-sm border border-line">
      {changes.slice(0, SHOWN).map((c) => {
        const entry = has.get(keyOf(c.kind, c.to));
        return (
          <li key={keyOf(c.kind, c.from)} className="flex items-center gap-1.5 border-b border-line/50 px-1.5 py-1 last:border-b-0">
            {c.kind.source === "models" && <Picture archiveId={archiveId} entry={entry} />}
            <div className="min-w-0 flex-1">
              <p className="break-all">
                <span className="text-text-2">{c.kind.label}:</span> {c.from} <span aria-hidden>→</span><span className="sr-only">becomes</span> <strong className="font-semibold text-text-0">{c.to || "(nothing)"}</strong>
              </p>
              <p className={cx("text-2xs", c.problem || entry === null ? "text-warn" : "text-text-2")}>
                {plural(c.rows.length, "row")}
                {c.problem ? `: not written, ${c.problem}` : entry === undefined ? ": asking the client for it..." : entry === null ? ": the client has no such file" : ": the client has it"}
              </p>
            </div>
            <Button tone="ghost" icon={MousePointerClick} onClick={() => onChoose(c)} title="Chooses these rows on the map, so they can be looked at before anything changes">Choose</Button>
          </li>
        );
      })}
      {changes.length > SHOWN && <li className="px-1.5 py-1 text-2xs text-text-2">And {plural(changes.length - SHOWN, "more file")}, changed with these.</li>}
    </ul>
  );
}

export default function FindReplacePanel(p: FindReplaceProps) {
  const [open] = useShared(p.tool, false);
  const [mode, setMode] = useKept<"find" | "repair">("server-maps:replace-mode", "find");
  const [how, setHow] = useKept<How>("server-maps:replace-how", "part");
  const [text, setText] = useState(""), [kind, setKind] = useState(""), [to, setTo] = useState("");
  const [lacking, setLacking] = useState(false), [busy, setBusy] = useState(false);
  const { doc, archiveId, acts } = p;
  const q: Query = useMemo(() => ({ text, how, kind }), [text, how, kind]);

  // ---- find and replace ----
  const found = useMemo(() => (doc && open && mode === "find" ? find(doc, q) : []), [doc, open, mode, q]);
  const rowsFound = found.reduce((n, f) => n + f.rows.length, 0);
  const changes = useMemo(() => changesOf(found, q, to), [found, q, to]);
  const typed = to !== "";
  const wantedFind = useMemo(() => (typed ? changes.filter((c) => !c.problem).map((c) => ({ kind: c.kind, name: c.to })) : []), [changes, typed]);

  // ---- repair ----
  // Every file the map names is asked of the client; the kinds' files are read for what a missing one may have meant.
  const named = useMemo(() => {
    if (!doc || !open || mode !== "repair") return [];
    const all = find(doc, { text: "*", how: "pattern", kind: "" });
    return all.map((f) => ({ kind: f.kind, name: f.name }));
  }, [doc, open, mode]);
  const [files, setFiles] = useState<ReadonlyMap<string, readonly { name: string; entry: number }[]>>(new Map());
  const [picked, setPicked] = useState<Record<string, string>>({});
  const asked = useHas(archiveId, mode === "repair" ? named : wantedFind);
  const missing = useMemo(() => new Set(named.filter((n) => asked.has.get(keyOf(n.kind, n.name)) === null).map((n) => keyOf(n.kind, n.name))), [named, asked.has]);
  const unknown = named.filter((n) => !asked.has.has(keyOf(n.kind, n.name))).length;
  useEffect(() => {
    if (mode !== "repair" || !open) return;
    let live = true;
    const kinds = [...new Set([...missing].map((k) => k.split("|")[0]!))].filter((id) => !files.has(id));
    for (const id of kinds) {
      const k = FILE_KINDS.find((x) => x.id === id);
      if (k) void kindFiles(archiveId, k).then((f) => live && setFiles((was) => new Map(was).set(id, f ?? [])), () => live && setFiles((was) => new Map(was).set(id, [])));
    }
    return () => void (live = false);
  }, [mode, open, missing, files, archiveId]);
  const repairs = useMemo(() => (doc ? repairsOf(doc, missing, new Map([...files].map(([id, f]) => [id, f.map((x) => x.name)]))) : []), [doc, missing, files]);
  /** What a missing file's rows would name: the proposal picked, the nearest when none was, or "" (left as it is). */
  const choice = (r: (typeof repairs)[number]) => picked[keyOf(r.kind, r.name)] ?? r.proposals[0]?.name ?? "";
  const repairChanges: Change[] = repairs.flatMap((r) => (choice(r) ? [{ kind: r.kind, from: r.name, to: choice(r), rows: r.rows, problem: null }] : []));
  const entryOf = (kindId: string, name: string) => files.get(kindId)?.find((f) => f.name.toLowerCase() === name.toLowerCase())?.entry ?? null;

  if (!open) return null;
  const take = (c: { kind: Kind; rows: readonly number[] }) => acts.take(c.rows.map((row) => ({ layer: c.kind.layer, row })));
  const write = async (list: readonly Change[], about: (rows: number, files: number) => string) => {
    if (!doc || busy) return;
    const made = opsOf(doc, list);
    if (!made.ops.length) return;
    setBusy(true);
    try {
      if (await acts.write(withOps(p.read, made.ops), about(made.rows, made.ops.length))) (setTo(""), setPicked({}));
    } finally {
      setBusy(false);
    }
  };
  // What is written: the changes with no problem whose new file the client has, and the others only when asked for.
  const ready = changes.filter((c) => !c.problem && (lacking || asked.has.get(keyOf(c.kind, c.to)) != null));
  const waiting = typed && changes.some((c) => !c.problem && !asked.has.has(keyOf(c.kind, c.to)));
  const absent = changes.filter((c) => !c.problem && asked.has.get(keyOf(c.kind, c.to)) === null).length;
  const readyRows = ready.reduce((n, c) => n + c.rows.length, 0);

  return (
    <Float tool={p.tool} title="Find and replace">
      <div className="flex w-[34rem] max-w-full flex-col gap-1.5 px-2 py-1.5 text-xs text-text-1">
        <div role="radiogroup" aria-label="What to do" className="flex flex-wrap gap-1">
          {([["find", "Find and replace", Replace], ["repair", "Repair missing files", Wrench]] as const).map(([m, name, Icon]) => (
            <button key={m} type="button" role="radio" aria-checked={mode === m} onClick={() => setMode(m)} className={cx("flex h-7 items-center gap-1 rounded-sm px-2 hover:bg-bg-3", mode === m && "bg-gold/15 text-text-0")}>
              <Icon size={13} aria-hidden /> {name}
            </button>
          ))}
        </div>
        {!doc ? (
          <p role="status" className="text-text-2">The client's map is not open.</p>
        ) : mode === "find" ? (
          <>
            <div className="flex flex-wrap items-center gap-1.5">
              <label className="flex min-w-0 flex-1 items-center gap-1">
                Find
                <input value={text} onChange={(e) => setText(e.target.value)} aria-label="Find rows that name" placeholder={how === "pattern" ? "tree*.smod" : "a file's name"} spellCheck={false} className={cx(FIELD, "flex-1")} />
              </label>
              <select value={how} onChange={(e) => setHow(e.target.value as How)} aria-label="How the name is matched" className={FIELD}>
                {HOWS.map((h) => <option key={h} value={h}>{HOW_WORDS[h]}</option>)}
              </select>
              <select value={kind} onChange={(e) => setKind(e.target.value)} aria-label="Among" className={FIELD}>
                <option value="">Every kind</option>
                {FILE_KINDS.map((k) => <option key={k.id} value={k.id}>{k.label}</option>)}
              </select>
            </div>
            <div className="flex flex-wrap items-center gap-1.5">
              <p role="status" className="flex-1">{!text.trim() ? "Type what the rows name: a file's name, in either case." : found.length ? `Found: ${plural(rowsFound, "row")} of ${plural(found.length, "file")}.` : "No row of this map names such a file."}</p>
              <Button tone="ghost" icon={MousePointerClick} disabled={!rowsFound} onClick={() => acts.take(found.flatMap((f) => f.rows.map((row) => ({ layer: f.kind.layer, row }))))} title="Chooses every row found, in the view and in the list of placed things">
                Choose all found
              </Button>
            </div>
            {found.length > 0 && !typed && (
              <ul aria-label="What was found" className="max-h-56 overflow-y-auto rounded-sm border border-line">
                {found.slice(0, SHOWN).map((f) => (
                  <li key={keyOf(f.kind, f.name)} className="flex items-center gap-1.5 border-b border-line/50 px-1.5 py-0.5 last:border-b-0">
                    <span className="min-w-0 flex-1 break-all"><span className="text-text-2">{f.kind.label}:</span> {f.name}</span>
                    <span className="shrink-0 text-2xs text-text-2 tabular">{plural(f.rows.length, "row")}</span>
                    <Button tone="ghost" icon={MousePointerClick} onClick={() => take(f)} title="Chooses these rows on the map">Choose</Button>
                  </li>
                ))}
                {found.length > SHOWN && <li className="px-1.5 py-1 text-2xs text-text-2">And {plural(found.length - SHOWN, "more file")}.</li>}
              </ul>
            )}
            <label className="flex items-center gap-1">
              Replace with
              <input value={to} onChange={(e) => setTo(e.target.value)} aria-label="Replace with" placeholder={how === "part" ? "what the found part becomes" : how === "pattern" ? "pine*.smod" : "the file they name instead"} spellCheck={false} className={cx(FIELD, "flex-1")} />
            </label>
            {typed && found.length > 0 && (
              <>
                {changes.length ? <Changes archiveId={archiveId} changes={changes} has={asked.has} onChoose={take} /> : <p role="status">Every found row names that already: nothing would change.</p>}
                {absent > 0 && (
                  <label className="flex items-center gap-1 text-warn">
                    <input type="checkbox" checked={lacking} onChange={(e) => setLacking(e.target.checked)} />
                    Also the {plural(absent, "file")} the client does not have (their rows would draw nothing)
                  </label>
                )}
                <div className="flex flex-wrap items-center gap-2">
                  <Button
                    icon={Replace} disabled={busy || waiting || !ready.length}
                    onClick={() => void write(ready, (rows, n) => `${plural(rows, "row")} of ${plural(n, "file")} renamed by Find and replace`)}
                    title="Writes the changes listed as one step of the map's edits: Undo takes all of it back. Where each row stands, how it is turned and its other values stay"
                  >
                    Replace in {plural(readyRows, "row")}
                  </Button>
                  <span className="text-2xs text-text-2">{waiting ? "Asking the client which of the new files it has..." : "One step: Undo takes it back. Nothing is saved until you save the map."}</span>
                </div>
              </>
            )}
          </>
        ) : (
          <>
            <p role="status">
              {unknown > 0 ? `Asking the client for ${plural(unknown, "file")} the map names... ` : ""}
              {repairs.length ? `${plural(repairs.length, "file")} the map names ${repairs.length === 1 ? "is" : "are"} not in the client: ${plural(repairs.reduce((n, r) => n + r.rows.length, 0), "row")} draw nothing.` : unknown ? "" : "The client has every file this map's rows name."}
            </p>
            {repairs.length > 0 && (
              <ul aria-label="Missing files and what each may have meant" className="max-h-72 overflow-y-auto rounded-sm border border-line">
                {repairs.slice(0, SHOWN).map((r) => {
                  const k = keyOf(r.kind, r.name), now = choice(r), why = r.proposals.find((x) => x.name === now)?.why;
                  return (
                    <li key={k} className="flex items-center gap-1.5 border-b border-line/50 px-1.5 py-1 last:border-b-0">
                      {r.kind.source === "models" && <Picture archiveId={archiveId} entry={now ? entryOf(r.kind.id, now) : null} />}
                      <div className="min-w-0 flex-1">
                        <p className="break-all"><span className="text-text-2">{r.kind.label}:</span> {r.name} <span className="text-2xs text-text-2">({plural(r.rows.length, "row")})</span></p>
                        {r.proposals.length ? (
                          <label className="flex items-center gap-1 text-2xs">
                            <span aria-hidden>→</span><span className="sr-only">becomes</span>
                            <select value={now} onChange={(e) => setPicked((was) => ({ ...was, [k]: e.target.value }))} aria-label={`What the rows of ${r.name} name instead`} className={cx(FIELD, "max-w-64 flex-1")}>
                              {r.proposals.map((x) => <option key={x.name} value={x.name}>{x.name}</option>)}
                              <option value="">leave it as it is</option>
                            </select>
                            <span className="text-text-2">{why ?? "not changed"}</span>
                          </label>
                        ) : (
                          <p className="text-2xs text-text-2">{files.has(r.kind.id) ? "The client has no file with a name near it: pick one in the Content Browser and replace these rows with it." : "Reading the client's files of this kind..."}</p>
                        )}
                      </div>
                      <Button tone="ghost" icon={MousePointerClick} onClick={() => take(r)} title="Chooses these rows on the map">Choose</Button>
                    </li>
                  );
                })}
                {repairs.length > SHOWN && <li className="px-1.5 py-1 text-2xs text-text-2">And {plural(repairs.length - SHOWN, "more file")}: repair these first.</li>}
              </ul>
            )}
            {repairs.length > 0 && (
              <div className="flex flex-wrap items-center gap-2">
                <Button
                  icon={Wrench} disabled={busy || !repairChanges.length}
                  onClick={() => void write(repairChanges, (rows, n) => `${plural(rows, "row")} of ${plural(n, "missing file")} now name files the client has`)}
                  title="Writes the repairs listed as one step of the map's edits: Undo takes all of it back"
                >
                  Repair {plural(repairChanges.reduce((n, c) => n + c.rows.length, 0), "row")}
                </Button>
                <span className="text-2xs text-text-2">A proposal is a file whose name is near the missing one: the picture is that file. Which is right is yours to say; one with no proposal is left as it is.</span>
              </div>
            )}
          </>
        )}
        {asked.problem && <p role="alert" className="text-2xs text-err">The client could not be asked which files it has: {asked.problem}</p>}
      </div>
    </Float>
  );
}
