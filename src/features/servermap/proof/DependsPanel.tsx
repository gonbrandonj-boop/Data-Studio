// Dependencies (depends.ts): what this map's models need to be drawn, and what needs each. A list of the model files
// the map's rows name, or of the textures those name, and a picture of the one chosen: on its left what names it (this
// map's rows and the client's other maps for a model; the models for a texture), on its right what it names. A click
// on a box goes to it. Below it, what the map itself names beside its models: its terrain textures, its effect file,
// its music and its sounds. What the client does not have is red. Nothing is written.
import { useEffect, useMemo, useRef, useState } from "react";
import { errorMessage } from "../../../lib/api";
import { formatCount } from "../../../lib/format";
import { libraryApi, type Depends, type MapDepends } from "../../../lib/legacy/libraryApi";
import { cx } from "../../../components/ui/primitives";
import { ASKED_AT_ONCE, textureGone, factsOf, factsWords, graphOf, layoutOf, mapLines, mapWords, modelsShown, namedModels, ONLY_WORDS, pictureOf, texturesShown, type Box, type Only } from "./depends";
import { flyTo, type ProofProps } from "./shared";

/** Lines of a list drawn at once; the count says the rest. */
const SHOWN = 200;
const WIDTH = 540, ROW = 22;
const FIELD = "h-6 min-w-0 rounded-sm border border-line bg-bg-1 px-1.5 text-xs text-text-0";
type At = { kind: "model" | "texture"; key: string };
const ONLYS: Only[] = ["all", "missing", "shared"];
const TONES: Record<Box["tone"], string> = { plain: "border-line text-text-0", missing: "border-err/60 text-err", here: "border-gold text-gold" };

/** What the map's own file names beside its models, asked once for the map: as the client has the file now, so an
 *  edit of this tab that is not yet in the change list is not in it. */
function OfTheMap({ archiveId, entry }: { archiveId: number; entry: number }) {
  const [got, setGot] = useState<{ of: string; needs: MapDepends | null; problem: string | null }>({ of: "", needs: null, problem: null });
  const of = `${archiveId}:${entry}`;
  useEffect(() => {
    let live = true;
    libraryApi.mapDepends(archiveId, entry).then(
      (needs) => live && setGot({ of, needs, problem: null }),
      (e: unknown) => live && setGot({ of, needs: null, problem: errorMessage(e) }),
    );
    return () => void (live = false);
  }, [archiveId, entry, of]);
  if (got.of !== of) return <p role="status" className="text-2xs text-text-2">Reading what the map itself names…</p>;
  if (!got.needs) return <p role="alert" className="text-2xs text-err">What the map itself names could not be read: {got.problem}</p>;
  const lines = mapLines(got.needs);
  return (
    <div role="group" aria-label="What the map itself names" className="flex flex-col gap-1">
      <p role="status" className="text-2xs">{mapWords(got.needs)} Read from the map's file as the client has it now.</p>
      {lines.length > 0 && (
        <ul aria-label="Files the map itself names" className="max-h-32 overflow-y-auto rounded-sm border border-line">
          {lines.slice(0, SHOWN).map((l) => (
            <li key={`${l.what}:${l.by}:${l.path.toLowerCase()}`} className={cx("flex items-baseline gap-2 px-1.5 text-2xs", !l.there && "text-err")} data-selectable>
              <span className="w-12 shrink-0 text-text-2">{l.what}</span>
              <span className="min-w-0 flex-1 truncate" title={l.path}>{l.path}</span>
              <span className="shrink-0 text-text-2">{l.there ? l.by : `not in the client · ${l.by}`}</span>
            </li>
          ))}
          {lines.length > SHOWN && <li className="px-1.5 py-0.5 text-2xs text-text-2">{formatCount(lines.length - SHOWN)} more.</li>}
        </ul>
      )}
    </div>
  );
}

export default function DependsPanel(p: ProofProps) {
  const { doc } = p, archiveId = p.map.archiveId, entry = p.map.entry;
  const named = useMemo(() => (doc ? namedModels(doc) : []), [doc]);
  // What the client answered of each model, kept while the window is open; another client or map starts again.
  const [answers, setAnswers] = useState<ReadonlyMap<string, Depends>>(new Map()), [problem, setProblem] = useState<string | null>(null);
  const of = useRef("");
  // The models by their keys alone: an edit that moves a row names the same files, and asks nothing again.
  const names = useMemo(() => named.map((n) => n.key).join("\n"), [named]);
  const namedNow = useRef(named);
  namedNow.current = named;
  useEffect(() => {
    if (archiveId === null || entry === null) return;
    const mine = `${archiveId}:${entry}`;
    if (of.current !== mine) return void ((of.current = mine), setAnswers(new Map()), setProblem(null));
    const ask = namedNow.current.filter((n) => !answers.has(n.key)).slice(0, ASKED_AT_ONCE);
    if (!ask.length || problem) return;
    let live = true;
    libraryApi.depends(archiveId, entry, ask.map((n) => ({ list: n.kind.list, name: n.name }))).then(
      // One the studio did not answer is said so, and is not asked for ever.
      (got) => live && setAnswers((was) => new Map([...was, ...ask.map((n, i): [string, Depends] => [n.key, got[i] ?? { file: null, there: false, problem: "the studio gave no answer for it", textures: [] }])])),
      (e: unknown) => live && setProblem(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId, entry, names, answers, problem]);
  // A failure is of the models asked about then: with other models named, they are asked again.
  useEffect(() => setProblem(null), [names]);

  const graph = useMemo(() => graphOf(named, answers), [named, answers]);
  const facts = useMemo(() => factsOf(graph), [graph]);
  const [list, setList] = useState<"model" | "texture">("model"), [text, setText] = useState(""), [only, setOnly] = useState<Only>("all");
  const [at, setAt] = useState<At | null>(null);
  const models = useMemo(() => modelsShown(graph, text, only), [graph, text, only]);
  const textures = useMemo(() => texturesShown(graph, text, only), [graph, text, only]);

  // The client's maps naming the chosen model: asked when it is chosen.
  const chosen = at?.kind === "model" ? graph.models.get(at.key) : undefined;
  const [maps, setMaps] = useState<{ key: string; files: string[] | null; problem: string | null }>({ key: "", files: null, problem: null });
  useEffect(() => {
    if (!chosen || archiveId === null) return;
    const key = chosen.key;
    let live = true;
    setMaps({ key, files: null, problem: null });
    libraryApi.maps(archiveId, chosen.kind.list, chosen.name).then(
      (files) => live && setMaps({ key, files, problem: null }),
      (e: unknown) => live && setMaps({ key, files: null, problem: errorMessage(e) }),
    );
    return () => void (live = false);
  }, [archiveId, chosen?.key]);

  if (archiveId === null || entry === null || !doc) return <p role="status" className="text-2xs text-text-2">This map has no client's map open: there is nothing to follow.</p>;
  const picture = at ? pictureOf(graph, at, maps.key === at.key ? maps.files : null) : null;
  const drawn = picture ? layoutOf(picture, WIDTH, ROW) : null;
  const first = chosen && p.placed ? p.placed().find((r) => r.layer === chosen.kind.layer && chosen.rows.includes(r.row)) : undefined;
  const box = (b: Box, x: number, y: number, w: number) => {
    const cls = cx("absolute truncate rounded-sm border bg-bg-1 px-1.5 text-left text-2xs leading-[18px]", TONES[b.tone], b.to && "hover:bg-bg-3");
    const style = { left: x, top: y + 1, width: w, height: ROW - 2 };
    const to = b.to;
    return to ? (
      <button key={b.id} type="button" className={cls} style={style} title={`${b.text}${b.tone === "missing" ? " (not in the client)" : ""}: show what it names and what names it`} onClick={() => setAt(to)}>{b.text}</button>
    ) : (
      <div key={b.id} className={cls} style={style} title={b.tone === "missing" ? `${b.text} (not in the client)` : b.text}>{b.text}</div>
    );
  };
  const rows = list === "model" ? models.length : textures.length;
  return (
    <div className="flex w-[34rem] max-w-full flex-col gap-1.5">
      <p role="status" className="text-2xs">{factsWords(facts)}</p>
      {problem && <p role="alert" className="text-2xs text-err">What the models need could not be read: {problem}</p>}
      <div className="flex flex-wrap items-center gap-1.5">
        <div role="radiogroup" aria-label="What is listed" className="flex overflow-hidden rounded-sm border border-line">
          {(["model", "texture"] as const).map((k) => (
            <button key={k} type="button" role="radio" aria-checked={list === k} onClick={() => setList(k)} className={cx("h-6 px-2 text-xs", list === k ? "bg-bg-3 text-text-0" : "text-text-1 hover:bg-bg-2")}>
              {k === "model" ? `Models (${formatCount(facts.models)})` : `Textures (${formatCount(facts.textures)})`}
            </button>
          ))}
        </div>
        <input aria-label="Part of a name" placeholder="Part of a name" value={text} onChange={(e) => setText(e.target.value)} className={cx(FIELD, "w-36")} />
        <select aria-label="Which are listed" value={only} onChange={(e) => setOnly(e.target.value as Only)} className={FIELD}>
          {ONLYS.map((o) => <option key={o} value={o}>{ONLY_WORDS[o]}</option>)}
        </select>
      </div>
      <ul aria-label={list === "model" ? "Model files" : "Textures"} className="max-h-40 overflow-y-auto rounded-sm border border-line">
        {rows === 0 && <li className="px-1.5 py-0.5 text-2xs text-text-2">{facts.asked < facts.models ? "Reading…" : "None."}</li>}
        {list === "model"
          ? models.slice(0, SHOWN).map((m) => {
              const lacks = m.textures.filter((t) => textureGone(graph.textures.get(t))).length;
              const gone = m.needs && !m.needs.there && m.needs.file !== null;
              return (
                <li key={m.key}>
                  <button type="button" aria-current={at?.key === m.key || undefined} onClick={() => setAt({ kind: "model", key: m.key })} className={cx("flex w-full items-baseline gap-2 px-1.5 text-left text-2xs hover:bg-bg-3", at?.key === m.key && "bg-bg-3", gone && "text-err")}>
                    <span className="min-w-0 flex-1 truncate">{m.name}</span>
                    <span className="shrink-0 text-text-2">
                      {m.kind.label} · {formatCount(m.rows.length)} {m.rows.length === 1 ? "row" : "rows"} ·{" "}
                      {!m.needs ? "reading" : m.needs.file === null ? "not looked for" : gone ? "not in the client" : m.needs.problem ? "does not read" : `${formatCount(m.textures.length)} ${m.textures.length === 1 ? "texture" : "textures"}`}
                    </span>
                    {lacks > 0 && <span className="shrink-0 text-err">{formatCount(lacks)} missing</span>}
                  </button>
                </li>
              );
            })
          : textures.slice(0, SHOWN).map((t) => (
              <li key={t.key}>
                <button type="button" aria-current={at?.key === t.key || undefined} onClick={() => setAt({ kind: "texture", key: t.key })} className={cx("flex w-full items-baseline gap-2 px-1.5 text-left text-2xs hover:bg-bg-3", at?.key === t.key && "bg-bg-3", !t.there && "text-err")}>
                  <span className="min-w-0 flex-1 truncate">{t.label}</span>
                  <span className="shrink-0 text-text-2">{t.there ? "" : t.asked ? "not in the client · " : "its name gives no file · "}{formatCount(t.models.length)} {t.models.length === 1 ? "model" : "models"}</span>
                </button>
              </li>
            ))}
        {rows > SHOWN && <li className="px-1.5 py-0.5 text-2xs text-text-2">{formatCount(rows - SHOWN)} more: type part of a name.</li>}
      </ul>
      {!picture && <p className="text-2xs text-text-2">Choose a model or a texture to see what names it and what it names.</p>}
      {picture && drawn && (
        <div role="group" aria-label="What names it, and what it names" className="flex flex-col gap-1">
          <div className="grid grid-cols-3 text-2xs text-text-2" style={{ width: WIDTH }}>
            <span>{at?.kind === "model" ? "Named by" : "Named by these models"}</span>
            <span className="text-center">{at?.kind === "model" ? "The model" : "The texture"}</span>
            <span className="text-right">{at?.kind === "model" ? "Its textures" : ""}</span>
          </div>
          <div className="relative" style={{ width: WIDTH, height: drawn.height }}>
            <svg aria-hidden className="absolute inset-0 text-line" width={WIDTH} height={drawn.height}>
              {drawn.left.map((l) => <line key={l.box.id} x1={l.x + drawn.boxW} y1={l.y + ROW / 2} x2={drawn.centre.x} y2={drawn.centre.y + ROW / 2} stroke="currentColor" />)}
              {drawn.right.map((r) => <line key={r.box.id} x1={drawn.centre.x + drawn.boxW} y1={drawn.centre.y + ROW / 2} x2={r.x} y2={r.y + ROW / 2} stroke="currentColor" />)}
            </svg>
            {drawn.left.map((l) => box(l.box, l.x, l.y, drawn.boxW))}
            {box(picture.centre, drawn.centre.x, drawn.centre.y, drawn.boxW)}
            {drawn.right.map((r) => box(r.box, r.x, r.y, drawn.boxW))}
          </div>
          {(picture.moreNeededBy > 0 || picture.moreNeeds > 0) && (
            <p className="flex justify-between text-2xs text-text-2" style={{ width: WIDTH }}>
              <span>{picture.moreNeededBy > 0 ? `and ${formatCount(picture.moreNeededBy)} more` : ""}</span>
              <span>{picture.moreNeeds > 0 ? `and ${formatCount(picture.moreNeeds)} more` : ""}</span>
            </p>
          )}
          {chosen && (
            <p className="text-2xs text-text-1" data-selectable>
              {chosen.needs?.file ?? chosen.name}
              {chosen.needs && chosen.needs.file === null && `: ${chosen.needs.problem ?? "it was not looked for"}.`}
              {chosen.needs && chosen.needs.file !== null && !chosen.needs.there && ": the client has no such file, so these rows draw nothing."}
              {chosen.needs?.problem && chosen.needs.file !== null && `: it does not read (${chosen.needs.problem}), so its textures are not known.`}
              {maps.key === chosen.key && maps.problem && ` The client's maps naming it could not be listed: ${maps.problem}`}
              {maps.key === chosen.key && maps.files && ` ${formatCount(maps.files.length)} of the client's maps name it.`}
              {first && (
                <button type="button" className="ml-2 rounded-sm border border-line px-1.5 hover:bg-bg-3" onClick={() => flyTo(p, first.x, first.z, 24)}>
                  Fly to one of its rows
                </button>
              )}
            </p>
          )}
          {at?.kind === "texture" && graph.textures.get(at.key) && (
            <p className="text-2xs text-text-1" data-selectable>
              {graph.textures.get(at.key)?.label}
              {graph.textures.get(at.key)?.there ? "" : graph.textures.get(at.key)?.asked ? ": the client has no such file, so the models naming it draw without it." : ": this name gives no file to look for, so the models naming it draw without it."}
            </p>
          )}
        </div>
      )}
      <OfTheMap archiveId={archiveId} entry={entry} />
    </div>
  );
}
