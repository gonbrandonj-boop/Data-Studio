// What belongs to the whole scene: its project file, its named checkpoints and its steps, the pictures it names and
// whether their files are still there, its collections, and what the game would get of it.

import { useEffect, useState, type Dispatch, type SetStateAction } from "react";
import { api, errorMessage } from "../../../lib/api";
import { sceneApi, type ExportSeen, type RefFound, type SceneOp, type SceneView } from "../../../lib/legacy/sceneApi";
import { useApp } from "../../../stores/app";
import { Button, cx } from "../../../components/ui/primitives";
import { budget } from "../edit3d/ops";
import { LinkPart } from "./LinkPart";
import { Section } from "./ObjectPanel";
import { nameAsked } from "./sceneRules";

export const PROJECT_ENDING = "shmodel";
/** The picture files a scene names. */
const PICTURES = ["dds", "tga", "png", "bmp"];
const NAME = "h-7 min-w-0 flex-1 rounded-sm border border-line-strong bg-bg-2 px-1.5 text-xs text-text-0 outline-none focus:border-gold";
const CARD = "rounded-sm border border-line-strong bg-bg-2 px-2 py-1.5";

interface Props {
  view: SceneView;
  selection: number[];
  onSelect: (next: number[]) => void;
  busy: boolean;
  /** Makes a change of the scene, one at a time, and says whether it was made. */
  run: (what: () => Promise<SceneView>) => Promise<boolean>;
  ask: (op: SceneOp) => Promise<boolean>;
  say: (why: string) => void;
  /** The names typed and not used yet. The tab keeps them. */
  names: TypedNames;
  setNames: Dispatch<SetStateAction<TypedNames>>;
}
export interface TypedNames { checkpoint: string; collection: string }
export const NO_NAMES: TypedNames = { checkpoint: "", collection: "" };
/** `names` once what was named `sent` is made: its box is empty again, unless something else was typed since. */
const named = (of: keyof TypedNames, sent: string) => (names: TypedNames): TypedNames => (names[of] === sent ? { ...names, [of]: "" } : names);

const when = (at: number) => new Date(at).toLocaleString([], { dateStyle: "short", timeStyle: "short" });

/** Saves the scene to its project file, or as a new one when it has none it saves to. `say`: why the file could not be
 *  asked for. */
export async function saveScene(view: SceneView, run: Props["run"], say: Props["say"], as: boolean): Promise<boolean> {
  if (view.file && !as) return run(() => sceneApi.save(view.docId));
  const target = await api.saveFile("Save the scene as a project", `${view.title}.${PROJECT_ENDING}`, [PROJECT_ENDING], "Model project").catch((e: unknown) => (say(`The scene was not saved: ${errorMessage(e)}`), null));
  return target ? run(() => sceneApi.saveAs(view.docId, target)) : false;
}

function FilePart({ view, busy, run, say }: Pick<Props, "view" | "busy" | "run" | "say">) {
  return (
    <Section title="Project file">
      <p className="break-all text-text-1">{view.file ?? "Not saved to a file yet."}</p>
      {view.cameFrom && <p className="mt-1 break-all text-text-2">Opened from {view.cameFrom}, which stays as it is.</p>}
      <p className={cx("mt-1", view.changed ? "text-warn" : "text-text-2")}>{view.changed ? "It holds changes that are in no project file." : "Everything is in the project file."}</p>
      {view.damage && <p className="mt-1 text-warn">{view.damage}</p>}
      {view.unkept && <p className="mt-1 text-warn">{view.unkept}</p>}
      <div className="mt-2 flex justify-end gap-1.5">
        <Button type="button" tone="ghost" disabled={busy} onClick={() => void saveScene(view, run, say, true)} title="A new project file; the scene saves there from then on. A file that is there is never written over.">Save as…</Button>
        <Button type="button" tone="primary" disabled={busy || (!view.changed && !!view.file)} onClick={() => void saveScene(view, run, say, false)} title={view.file ? "Adds what was made since the last save to the end of the project file (Ctrl+S)" : "Asks where to save the project (Ctrl+S)"}>Save</Button>
      </div>
    </Section>
  );
}

function Checkpoints({ view, busy, run, names, setNames }: Pick<Props, "view" | "busy" | "run" | "names" | "setNames">) {
  const name = names.checkpoint;
  const make = () => {
    const asked = nameAsked(name) ?? `Checkpoint ${view.checkpoints.length + 1}`;
    void run(() => sceneApi.checkpoint(view.docId, asked)).then((ok) => ok && setNames(named("checkpoint", name)));
  };
  const forget = (id: number, named: string) =>
    useApp.getState().askConfirm({ title: "Forget this checkpoint?", text: `"${named}" will no longer be offered. The scene itself and its steps stay as they are.`, yes: "Forget", onYes: () => void run(() => sceneApi.dropCheckpoint(view.docId, id)) });
  return (
    <Section title="Checkpoints">
      <div className="flex gap-1.5">
        <input aria-label="Name of a new checkpoint" placeholder="Name it, e.g. Blade done" maxLength={120} className={NAME} value={name} onChange={(e) => setNames({ ...names, checkpoint: e.target.value })} onKeyDown={(e) => e.key === "Enter" && make()} />
        <Button type="button" disabled={busy} onClick={make} title="Names the scene as it stands now, so it can be gone back to whatever is done after">Keep</Button>
      </div>
      <ul className="mt-1.5 flex flex-col gap-1">
        {view.checkpoints.map((c) => (
          <li key={c.id} className={cx(CARD, "flex items-center gap-2")}>
            <span className="min-w-0 flex-1">
              <span className="block truncate text-text-0" title={c.name}>{c.name}</span>
              <span className="text-2xs text-text-2">{when(c.at)}, after {c.steps} step{c.steps === 1 ? "" : "s"}</span>
            </span>
            <Button type="button" tone="ghost" disabled={busy} onClick={() => forget(c.id, c.name)}>Forget</Button>
            <Button type="button" disabled={busy} onClick={() => void run(() => sceneApi.restore(view.docId, c.id))} title="Puts the scene back as it stood then, as a step of its own: Undo takes you back to now">Go back to it</Button>
          </li>
        ))}
      </ul>
      {view.checkpoints.length === 0 && <p className="mt-1 text-2xs text-text-2">None yet. A checkpoint is kept in the project file with the steps.</p>}
    </Section>
  );
}

function History({ view, busy, run }: Pick<Props, "view" | "busy" | "run">) {
  return (
    <Section title={`Steps: ${view.done} of ${view.steps.length} in effect`}>
      <ol aria-label="The scene's steps" className="max-h-56 overflow-y-auto">
        <li>
          <button type="button" disabled={busy || view.done === 0} onClick={() => void run(() => sceneApi.go(view.docId, 0))} className={cx("block w-full truncate px-1.5 py-0.5 text-left hover:bg-bg-3", view.done === 0 ? "text-gold" : "text-text-2")}>The scene as it began</button>
        </li>
        {view.steps.map((words, i) => (
          <li key={i}>
            <button type="button" aria-current={view.done === i + 1 ? "step" : undefined} disabled={busy || view.done === i + 1} onClick={() => void run(() => sceneApi.go(view.docId, i + 1))} title={`${words}. Click: the scene as it was after this step.`} className={cx("block w-full truncate px-1.5 py-0.5 text-left hover:bg-bg-3", view.done === i + 1 ? "text-gold" : i < view.done ? "text-text-1" : "text-text-3 line-through")}>
              {i + 1}. {words}
            </button>
          </li>
        ))}
      </ol>
    </Section>
  );
}

function Pictures({ view, busy, run, ask, say }: Pick<Props, "view" | "busy" | "run" | "ask" | "say">) {
  const [found, setFound] = useState<RefFound[]>([]);
  const [looked, setLooked] = useState(0);
  // Looked at whenever the scene changes, and when asked: a file can change while nothing here does.
  useEffect(() => {
    let gone = false;
    if (!view.refs.length) return setFound([]);
    sceneApi.refsFound(view.docId).then((f) => !gone && setFound(f), (e) => !gone && say(errorMessage(e)));
    return () => void (gone = true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [view.docId, view.revision, looked]);
  const pick = async (relink?: number) => {
    const file = await api.pickFile(relink === undefined ? "Name a picture in the scene" : "Where is this picture now?", PICTURES, "Pictures").catch((e: unknown) => (say(errorMessage(e)), null));
    if (file) void run(async () => (await sceneApi.refAdd(view.docId, file, relink)).view).then(() => setLooked((n) => n + 1));
  };
  return (
    <Section title="Pictures">
      <ul className="flex flex-col gap-1">
        {view.refs.map((r) => {
          const f = found.find((x) => x.id === r.id);
          const wrong = f?.state === "missing" ? `Not found: ${f.why}` : f?.state === "changed" ? "The file was changed since the scene named it. Find it again to take it as it is now." : null;
          return (
            <li key={r.id} className={CARD} data-picture={r.id} data-state={f?.state ?? ""}>
              <span className="block break-all text-text-0" title={f?.at}>{r.path}</span>
              <span className={cx("block text-2xs", wrong ? "text-warn" : "text-text-2")}>{wrong ?? `Drawn on ${r.users} object${r.users === 1 ? "" : "s"}.`}</span>
              <div className="mt-1 flex justify-end gap-1.5">
                <Button type="button" tone="ghost" disabled={busy || r.users > 0} onClick={() => void ask({ op: "refRemove", id: r.id })} title={r.users > 0 ? "Objects are drawn with it: give them another picture first" : "The scene no longer names it. The file is not touched."}>Forget</Button>
                <Button type="button" disabled={busy} onClick={() => void pick(r.id)} title="Names another file as this picture. Every object drawn with it is drawn with that one.">Find again…</Button>
              </div>
            </li>
          );
        })}
      </ul>
      {view.refs.length === 0 && <p className="text-2xs text-text-2">A scene names its pictures by where their files lie beside the project. Their bytes stay in their files.</p>}
      <div className="mt-1.5 flex justify-end gap-1.5">
        {view.refs.length > 0 && <Button type="button" tone="ghost" onClick={() => setLooked((n) => n + 1)}>Look again</Button>}
        <Button type="button" disabled={busy} onClick={() => void pick()}>Add a picture…</Button>
      </div>
    </Section>
  );
}

function Collections({ view, selection, onSelect, busy, ask, names, setNames }: Pick<Props, "view" | "selection" | "onSelect" | "busy" | "ask" | "names" | "setNames">) {
  const name = names.collection;
  const add = () => void ask({ op: "collectionAdd", name: nameAsked(name) ?? "" }).then((ok) => ok && setNames(named("collection", name)));
  return (
    <Section title="Collections">
      <div className="flex gap-1.5">
        <input aria-label="Name of a new collection" placeholder="A new collection" maxLength={120} className={NAME} value={name} onChange={(e) => setNames({ ...names, collection: e.target.value })} />
        <Button type="button" disabled={busy || !nameAsked(name)} onClick={add}>Add</Button>
      </div>
      <ul className="mt-1.5 flex flex-col gap-1">
        {view.collections.map((c) => (
          <li key={c.id} className={CARD}>
            <button type="button" className="block w-full truncate text-left text-text-0 hover:text-gold" title="Select its objects" onClick={() => onSelect(c.objects)}>{c.name} <span className="text-text-2">({c.objects.length})</span></button>
            <div className="mt-1 flex justify-end gap-1.5">
              <Button type="button" tone="ghost" disabled={busy} onClick={() => void ask({ op: "collectionRemove", collection: c.id })} title="The collection goes; its objects stay in the scene">Remove</Button>
              <Button type="button" tone="ghost" disabled={busy || !selection.length} onClick={() => void ask({ op: "collectionPut", collection: c.id, objects: selection, inside: false })}>Take out</Button>
              <Button type="button" disabled={busy || !selection.length} onClick={() => void ask({ op: "collectionPut", collection: c.id, objects: selection, inside: true })} title="Puts what is selected into it. An object can be in several collections.">Put in</Button>
            </div>
          </li>
        ))}
      </ul>
    </Section>
  );
}

const FATE = { joined: "in the file", leftOut: "left out", noMesh: "no mesh" } as const;

function ExportPart({ view, busy, say }: Pick<Props, "view" | "busy" | "say">) {
  const [seen, setSeen] = useState<{ revision: number; seen: ExportSeen } | null>(null);
  const [working, setWorking] = useState(false);
  const toast = useApp((s) => s.toast);
  const look = () => {
    setWorking(true);
    sceneApi.exportSeen(view.docId).then((s) => setSeen({ revision: view.revision, seen: s }), (e) => say(errorMessage(e))).finally(() => setWorking(false));
  };
  const write = async () => {
    const kind = seen?.seen.kind;
    if (!kind) return;
    const ending = kind === "item" ? "3DO" : "3DC";
    try {
      const target = await api.saveFile("Export the scene as a mesh file of the game", `${view.title}.${ending}`, [ending], kind === "item" ? "Item mesh" : "Character mesh");
      if (!target) return;
      setWorking(true);
      const written = await sceneApi.export(view.docId, target);
      toast("ok", `Exported as ${target}: ${written.vertices} vertices, ${written.triangles} triangles.`);
    } catch (e) {
      say(errorMessage(e));
    } finally {
      setWorking(false);
    }
  };
  const stale = !!seen && seen.revision !== view.revision;
  const s = seen?.seen;
  const size = s ? budget(s.vertices, s.triangles) : null;
  return (
    <Section title="What the game gets">
      <p className="text-2xs text-text-2">The game's file holds one mesh and one picture. Every object that goes into it is joined into that mesh where it stands; the scene itself stays as it is, with its separate objects, in the project file.</p>
      {s && (
        <div aria-label="Export preview" data-export-preview className={cx("mt-1.5", CARD, stale && "opacity-60")}>
          {stale && <p className="mb-1 text-warn">The scene changed since this was looked at: look again.</p>}
          <p className={size?.over ? "text-err" : "text-text-0"}>{s.kind ? `${s.kind === "item" ? "An item mesh (.3DO)" : "A character mesh (.3DC)"}: ${size?.words}${s.kind === "character" ? `, ${s.bones} bones` : s.frames ? `, ${s.frames} vertex frame${s.frames === 1 ? "" : "s"}` : ""}.` : "Nothing to write."}</p>
          {s.own && <p className="text-text-2">The one object's own file goes out as it is, byte for byte.</p>}
          <ul className="mt-1 max-h-40 overflow-y-auto">
            {s.parts.map((part) => (
              <li key={part.object} className="flex justify-between gap-2">
                <span className="min-w-0 truncate" title={part.name}>{part.name}{part.hidden ? " (hidden)" : ""}{part.mirrored ? " (mirrored)" : ""}</span>
                <span className={cx("shrink-0", part.fate === "joined" ? "text-text-1" : "text-text-3")}>{FATE[part.fate]}{part.fate === "joined" ? `, ${part.triangles} tri` : ""}</span>
              </li>
            ))}
          </ul>
          {s.stops.map((stop) => (
            <p key={stop} role="alert" className="mt-1 text-err">{stop}</p>
          ))}
          {s.notes.map((note) => (
            <p key={note} className="mt-1 text-text-2">{note}</p>
          ))}
        </div>
      )}
      <div className="mt-2 flex justify-end gap-1.5">
        <Button type="button" disabled={busy || working} onClick={look}>{seen ? "Look again" : "Look at it"}</Button>
        <Button type="button" tone="primary" disabled={busy || working || !s || stale || s.stops.length > 0 || !s.kind} onClick={() => void write()} title={!s ? "Look at what would be written first" : stale ? "The scene changed: look again first" : s.stops.length ? "Something stops the export: it is said above" : "Writes it as a new file. Never into a client, never over a file that is there."}>Export as a new file…</Button>
      </div>
    </Section>
  );
}

export function ScenePanel(p: Props) {
  return (
    <>
      <FilePart view={p.view} busy={p.busy} run={p.run} say={p.say} />
      <Checkpoints view={p.view} busy={p.busy} run={p.run} names={p.names} setNames={p.setNames} />
      <ExportPart view={p.view} busy={p.busy} say={p.say} />
      <LinkPart view={p.view} busy={p.busy} say={p.say} />
      <Pictures view={p.view} busy={p.busy} run={p.run} ask={p.ask} say={p.say} />
      <Collections view={p.view} selection={p.selection} onSelect={p.onSelect} busy={p.busy} ask={p.ask} names={p.names} setNames={p.setNames} />
      <History view={p.view} busy={p.busy} run={p.run} />
    </>
  );
}
