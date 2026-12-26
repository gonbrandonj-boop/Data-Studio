// An old client's mesh: a .3DC, .3DO, .SMOD, .VANI or .DG read as the client reads it, drawn in the viewer a
// row's model is drawn in, seen from outside (turn lock), in first person or in third; its Box, Copy as text, another texture
// and, for a .3DC or .3DO, the client's other readers; what names it, and a new file of it in the other
// layout or scaled (MeshFile). Loaded on first use (route.ts).

import { useEffect, useMemo, useRef, useState, type FormEvent, type ReactNode, type RefObject } from "react";
import "../media.css";
import { Box, CircleAlert, ClipboardCopy, Grid3x3, Info, Lock, Unlock } from "lucide-react";
import { api, errorMessage, type MeshBuffers, type ModelInfo } from "../../lib/api";
import { meshDocApi } from "../../lib/legacy/meshDocApi";
import { modelsApi, type LegacyModel as Opened, type MeshReader } from "../../lib/legacy/modelsApi";
import { useApp } from "../../stores/app";
import { Badge, Button, EmptyState, IconButton } from "../../components/ui/primitives";
import { ModelViewport, type ViewFloor, type ViewOptions, type ViewWalk } from "../../components/ModelViewport";
import { ClipBar } from "../../components/ClipBar";
import { useFront } from "../../components/paneFocus";
import { FRAME, frameAt } from "../../components/clipTime.ts";
import { latestOnly } from "./meshDoc";
import { GRID_CELLS, LOOKS, countsOf, gridCell, lookFrom, sidesOf, type Look } from "./viewGuides";
import { viewMeshes } from "../modelParts";
import { MeshFile } from "./MeshFile";
import MlxSets from "./MlxSets";
import { isLegacyMlx } from "./meshNames";
import { NO_KEYS, READER_LABEL, boxLines, eye, keyOf, look, readerOfName, readersFor, startOf, step, type Keys, type Walker } from "./meshView";

type Camera = "outside" | "first" | "third";
type Texture = { width: number; height: number; rgba: Uint8ClampedArray; alpha: boolean } | null;

/** An .MLX opens its set list's page from here, so the startup chunk holds no route of its own for it. */
/** Whether a key pressed on `target` is for the view in `root`: pressed in it, or with nothing focused. */
const forView = (target: EventTarget | null, root: HTMLElement | null) => target === document.body || (target instanceof Node && !!root?.contains(target));

export default function LegacyModel(p: { tabKey: string; archiveId: number; entry: number }) {
  const title = useApp((s) => s.tabs.find((t) => t.key === p.tabKey)?.title ?? "");
  return isLegacyMlx(title) ? <MlxSets {...p} /> : <MeshPage {...p} />;
}

function MeshPage({ tabKey, archiveId, entry }: { tabKey: string; archiveId: number; entry: number }) {
  const [opened, setOpened] = useState<Opened | null>(null);
  const [reader, setReader] = useState<MeshReader | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);
  const setAssetDoc = useApp((s) => s.setAssetDoc);
  const title = useApp((s) => s.tabs.find((t) => t.key === tabKey)?.title ?? "");

  useEffect(() => {
    let cancelled = false;
    modelsApi
      .open(archiveId, entry, reader)
      .then((o) => {
        if (cancelled) return void api.modelClose(o.info.modelId).catch(() => undefined);
        const old = useApp.getState().assetDocs[tabKey];
        if (old !== undefined && old !== o.info.modelId) void api.modelClose(old).catch(() => undefined);
        setOpened(o);
        setError(null);
        setAssetDoc(tabKey, o.info.modelId);
      })
      .catch((e) => !cancelled && setError(errorMessage(e)));
    return () => {
      cancelled = true;
    };
  }, [archiveId, entry, reader, tabKey, setAssetDoc]);

  const choice = (byPath: MeshReader | null, current: MeshReader | undefined) =>
    readersFor(byPath).length > 1 && (
    <label className="flex items-center gap-1.5 text-xs text-text-2">
      Read as
      <select className="h-7 rounded-sm border border-line-strong bg-bg-2 px-1 text-sm text-text-0" value={current ?? byPath ?? ""} onChange={(e) => setReader(e.target.value as MeshReader)}>
        {/* With no reader yet, every reader is a choice that changes it. */}
        {!(current ?? byPath) && (
          <option value="" disabled>
            Choose…
          </option>
        )}
        {readersFor(byPath).map((r) => (
          <option key={r} value={r}>
            {READER_LABEL[r]}
            {r === byPath ? " (by its path)" : ""}
          </option>
        ))}
      </select>
    </label>
  );
  if (error)
    return (
      <EmptyState icon={CircleAlert} title="The client does not read this file" action={choice(opened?.byPath ?? readerOfName(title), reader)}>
        {error}
      </EmptyState>
    );
  if (!opened) return <div className="p-6 text-sm text-text-2">Reading…</div>;
  return <MeshPane key={opened.info.modelId} opened={opened} tabKey={tabKey} archiveId={archiveId} entry={entry} readerChoice={choice(opened.byPath, opened.reader)} />;
}

function MeshPane({ opened, tabKey, archiveId, entry, readerChoice }: { opened: Opened; tabKey: string; archiveId: number; entry: number; readerChoice: ReactNode }) {
  const [info, setInfo] = useState<ModelInfo>(opened.info);
  const [buffers, setBuffers] = useState<MeshBuffers[] | null>(null);
  const [textures, setTextures] = useState<Texture[]>([]);
  const [frame, setFrame] = useState(0);
  const [camera, setCamera] = useState<Camera>("outside");
  const [turnLock, setTurnLock] = useState(false);
  const [box, setBox] = useState(false);
  const [guides, setGuides] = useState(true);
  // The look asked for last, and a count that makes asking for the same one again move the camera again.
  const [aim, setAim] = useState<{ to: Look; n: number }>({ to: "fit", n: 0 });
  const counts = useMemo(() => (buffers ? countsOf(buffers) : null), [buffers]);
  const [path, setPath] = useState("");
  const [failure, setFailure] = useState<string | null>(null);
  const [alpha, setAlpha] = useState<number | null>(null);
  useEffect(() => {
    let live = true;
    // After the mesh is there, as it reads the client's lists; not found, the picture's own alpha decides.
    modelsApi.alpha(archiveId, entry, opened.reader).then((a) => live && setAlpha(a), () => undefined);
    return () => void (live = false);
  }, [archiveId, entry, opened.reader]);
  const toast = useApp((s) => s.toast);
  const id = info.modelId;
  const frames = info.morph?.frameCount ?? 0;

  useEffect(() => {
    let cancelled = false;
    if (frames > 1) return; // the clip bar shows its frames
    api
      .modelFrame(id, null)
      .then((b) => !cancelled && setBuffers(b))
      .catch((e) => !cancelled && setFailure(errorMessage(e)));
    return () => {
      cancelled = true;
    };
  }, [id, frames]);
  const frameSeconds = info.morph && info.morph.frameMilliseconds > 0 ? info.morph.frameMilliseconds / 1000 : FRAME;
  const drawn = useRef<number | null>(null); // the frame on screen: `frame` can be a draw behind it
  const drawFrame = async (at: number) => {
    const f = frameAt(at, frames, frameSeconds);
    if (f !== drawn.current) {
      await modelsApi.frame(id, f);
      setBuffers(await api.modelFrame(id, null));
      drawn.current = f;
      setFrame(f);
    }
    return frames * frameSeconds;
  };

  useEffect(() => {
    let cancelled = false;
    void Promise.all(info.textures.map((t, slot) => (t.resolved ? api.modelTexture(id, slot).catch(() => null) : Promise.resolve(null)))).then(
      (list) => !cancelled && setTextures(list),
    );
    return () => {
      cancelled = true;
    };
  }, [id, info.textures]);

  // Only a key for this page, not one typed in a field or the side tree.
  const pane = useRef<HTMLDivElement | null>(null);
  const front = useFront();
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (front() && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "i" && forView(e.target, pane.current)) {
        e.preventDefault();
        setBox((b) => !b);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const copy = async () => {
    try {
      const text = await modelsApi.text(archiveId, entry, opened.reader, frame);
      await navigator.clipboard.writeText(text);
      toast("ok", `Copied ${text.split("\n").length} lines`);
    } catch (e) {
      toast("error", `Not copied: ${errorMessage(e)}`);
    }
  };
  // The file's document changed what it shows (a step, a preview, an undo): the same view draws it, where it looks.
  // One drawing at a time, and the newest last: one that ends late never leaves an earlier mesh on screen.
  const reshow = useMemo(
    () =>
      latestOnly(async () => {
        try {
          setInfo(await meshDocApi.reshow(id));
          setBuffers(await api.modelFrame(id, null));
          drawn.current = null; // the mesh on screen is the document's first frame, whatever frame was drawn before
          setFailure(null);
        } catch (e) {
          setFailure(errorMessage(e));
        }
      }),
    [id],
  );
  const retexture = async (e: FormEvent) => {
    e.preventDefault();
    try {
      const next = await modelsApi.texture(id, path);
      setInfo({ ...next, schemaId: info.schemaId, layout: info.layout });
    } catch (err) {
      toast("error", errorMessage(err), "message");
    }
  };

  return (
    <div ref={pane} className="@container flex h-full min-h-0 flex-col">
      <div className="media-header">
        <div className="media-file">
          <Box size={20} strokeWidth={1.6} />
          <div>
            <div className="flex items-center gap-2 text-2xs text-text-2">
              <Badge>{info.schemaId}</Badge> <span className="truncate" title={info.layout}>{info.layout}</span>
            </div>
            <span className="media-title" title={info.title} data-selectable>{info.title}</span>
          </div>
        </div>
        <div className="ml-auto flex flex-wrap items-center gap-2">
          {readerChoice}
          <select aria-label="Camera" className="h-7 rounded-sm border border-line-strong bg-bg-2 px-1 text-sm text-text-0" value={camera} onChange={(e) => setCamera(e.target.value as Camera)}>
            <option value="outside">Outside</option>
            <option value="first">First person</option>
            <option value="third">Third person</option>
          </select>
          <IconButton icon={turnLock ? Lock : Unlock} label={turnLock ? "Turn lock on: the view does not turn round" : "Turn lock off"} active={turnLock} disabled={camera !== "outside"} onClick={() => setTurnLock((t) => !t)} />
          <IconButton icon={Grid3x3} label={guides ? "Hide the ground grid and the axes" : "Show the ground grid and the file's axes (X red, Y green, Z blue)"} active={guides} onClick={() => setGuides((g) => !g)} />
          <IconButton icon={Info} label="Box (Ctrl+I)" data-find active={box} onClick={() => setBox((b) => !b)} />
          <Button data-find icon={ClipboardCopy} onClick={() => void copy()}>
            Copy as text
          </Button>
        </div>
      </div>
      {frames > 1 && (
        <div className="media-tools text-xs text-text-2">
          <ClipBar of={String(id)} draw={drawFrame} frame={frameSeconds} words={(at) => `Frame ${frameAt(at, frames, frameSeconds) + 1} of ${frames}`} />
        </div>
      )}
      {/* The view, and beside it what can be done with the file: under the view where the page is narrow. */}
      <div className="flex min-h-0 flex-1 flex-col @min-[640px]:flex-row">
        <div className="relative min-h-[45%] min-w-0 flex-1">
          {failure ? (
            <EmptyState icon={CircleAlert} title="This mesh cannot be shown">
              {failure}
            </EmptyState>
          ) : (
            buffers && <View info={info} alpha={alpha} buffers={buffers} textures={textures} camera={camera} turnLock={turnLock} guides={guides} aim={aim} page={pane} />
          )}
          {!failure && camera === "outside" && (
            <div role="group" aria-label="Look from" className="media-segments absolute top-3 right-3">
              {LOOKS.map((l) => (
                <button key={l.id} type="button" title={l.title} aria-label={l.title} className="h-6 min-w-7 rounded-xs px-1.5 text-xs text-text-1 hover:text-text-0" onClick={() => setAim((was) => ({ to: l.id, n: was.n + 1 }))}>
                  {l.label}
                </button>
              ))}
            </div>
          )}
          {!failure && counts && (
            <div className="studio-hud pointer-events-none absolute right-3 bottom-3 rounded-sm px-2 py-1 font-mono text-2xs text-text-1 tabular" role="status" data-view-counts>
              {counts.vertices.toLocaleString("en-US")} {counts.vertices === 1 ? "vertex" : "vertices"} · {counts.triangles.toLocaleString("en-US")} {counts.triangles === 1 ? "triangle" : "triangles"}{sidesOf(info.bounds) ? ` · ${sidesOf(info.bounds)}` : ""}
            </div>
          )}
          {box && (
            <div className="studio-hud absolute top-3 left-3 max-h-[calc(100%-1.5rem)] max-w-[calc(100%-1.5rem)] overflow-auto rounded-sm px-3 py-2 font-mono text-xs leading-relaxed text-text-1" role="status" data-selectable>
              {boxLines(info).map((l) => (
                <div key={l}>{l}</div>
              ))}
            </div>
          )}
          {camera !== "outside" && (
            <div className="studio-hud pointer-events-none absolute bottom-3 left-3 rounded-sm px-3 py-2 text-xs text-text-1">Drag to look · WASD or arrows to walk · E / Q to rise or descend</div>
          )}
        </div>
        <aside aria-label="This mesh" className="min-h-0 shrink-0 overflow-y-auto border-t border-line bg-bg-0 @max-[639px]:max-h-[45%] @min-[640px]:w-[272px] @min-[640px]:border-t-0 @min-[640px]:border-l @min-[860px]:w-[312px]">
          <form aria-label="Texture" className="border-b border-line px-3 py-2.5 text-xs text-text-2" onSubmit={(e) => void retexture(e)}>
            <label htmlFor="legacy-texture-path" className="mb-2 block text-xs font-semibold text-text-0">Another texture</label>
            <div className="flex items-center gap-1.5">
              <input id="legacy-texture-path" className="studio-input h-7 min-w-0 flex-1 rounded-sm border border-line-strong bg-bg-2 px-2 font-mono text-xs text-text-0" placeholder="Item\DDS\01161.dds" title="Its path in the client, as Item\DDS\01161.dds" value={path} onChange={(e) => setPath(e.target.value)} />
              <Button type="submit" disabled={!path.trim()}>
                Show
              </Button>
            </div>
          </form>
          <MeshFile archiveId={archiveId} entry={entry} reader={opened.reader} byPath={opened.byPath} layout={info.layout} path={info.title} doc={{ holder: tabKey, modelId: id, shown: () => void reshow(), texture: info.meshes[0]?.texture ?? null }} root={pane} />
          {info.notes.length > 0 && (
            <section aria-label="How the client draws it" className="px-3 py-2.5 text-xs text-text-2">
              <h3 className="mb-2 text-xs font-semibold text-text-0">How the client draws it</h3>
              <ul className="space-y-1.5" data-selectable>
                {info.notes.map((n) => (
                  <li key={n}>{n}</li>
                ))}
              </ul>
            </section>
          )}
        </aside>
      </div>
    </div>
  );
}

/** The keys of a walk through the mesh, held while they are down: only for this page, and never while typing. */
function useWalkKeys(page: RefObject<HTMLDivElement | null>, camera: Camera): RefObject<Keys> {
  const front = useFront();
  const keys = useRef<Keys>({ ...NO_KEYS });
  const mode = useRef(camera);
  mode.current = camera;
  useEffect(() => {
    const held = (on: boolean) => (e: KeyboardEvent) => {
      const k = keyOf(e.code);
      if (!k || !front() || mode.current === "outside" || !forView(e.target, page.current) || (e.target as HTMLElement | null)?.closest("input, select, textarea")) return;
      e.preventDefault();
      keys.current = { ...keys.current, [k]: on };
    };
    const press = held(true);
    const release = held(false);
    window.addEventListener("keydown", press);
    window.addEventListener("keyup", release);
    return () => {
      window.removeEventListener("keydown", press);
      window.removeEventListener("keyup", release);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  useEffect(() => {
    if (camera !== "outside") keys.current = { ...NO_KEYS };
  }, [camera]);
  return keys;
}

/** The mesh in the viewer every model is drawn in (components/ModelViewport.tsx), with what a file's view adds: the
 *  ground under the mesh and the file's own axes, looks along them, the turn lock, and a walk in first or third person. */
function View({ info, alpha, buffers, textures, camera, turnLock, guides, aim, page }: { info: ModelInfo; alpha: number | null; buffers: MeshBuffers[]; textures: Texture[]; camera: Camera; turnLock: boolean; guides: boolean; aim: { to: Look; n: number }; page: RefObject<HTMLDivElement | null> }) {
  const bounds = info.bounds;
  const size = bounds ? Math.max(...bounds[1].map((h, i) => h - bounds[0][i]!), 1) : 2;
  // The ground the mesh stands on and the file's own axes (X red, Y green, Z blue, from the file's origin): what a
  // move or a turn typed beside the view is measured against. Drawn only; nothing of the file is read from them.
  const floor = useRef<ViewFloor>({ cell: gridCell(size), cells: GRID_CELLS, at: bounds ? [(bounds[0][0]! + bounds[1][0]!) / 2, bounds[0][1]!, (bounds[0][2]! + bounds[1][2]!) / 2] : [0, 0, 0], axes: size * 0.3 });
  const meshes = useMemo(() => viewMeshes(info, buffers, textures), [info, buffers, textures]);
  const options = useMemo<ViewOptions>(() => ({ wireframe: false, grid: guides, textured: true, doubleSided: info.cullBackFaces !== true }), [guides, info.cullBackFaces]);
  const from = useMemo(() => ({ from: lookFrom(aim.to, size), n: aim.n }), [aim, size]);
  const keys = useWalkKeys(page, camera);
  const walker = useRef<Walker>(startOf(bounds));
  const walk = useMemo<ViewWalk | null>(() => {
    if (camera === "outside") return null;
    const third = camera === "third";
    return {
      mark: size / 30,
      turn: (dx, dy) => void (walker.current = look(walker.current, dx, dy)),
      tick: (seconds) => {
        walker.current = step(walker.current, keys.current, seconds, size / 4);
        const { from, at } = eye(walker.current, third, size / 10);
        return { from, at, body: third ? { at: [walker.current.x, walker.current.y, walker.current.z], yaw: walker.current.yaw } : null };
      },
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [camera, size]);
  return <ModelViewport meshes={meshes} options={options} alphaMode={alpha ?? undefined} fitKey={String(info.modelId)} floor={floor.current} aim={from} turnLock={turnLock} walk={walk} />;
}
