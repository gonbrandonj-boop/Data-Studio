// Read-only viewers for models, animations and effects. Geometry is decoded and converted in Rust; textures and effect
// meshes are found the way the client finds them, across every open archive.

import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Box, Camera, ChevronDown, ChevronRight, CircleAlert, ExternalLink, Eye, EyeOff, Film, Maximize, PanelRightClose, PanelRightOpen, Pencil, Sparkles } from "lucide-react";
import "./media.css";
import { api, errorMessage, type MeshBuffers, type ModelInfo, type RefView } from "../lib/api";
import { baseName, formatCount } from "../lib/format";
import { useKept } from "../lib/useKept";
import { useApp } from "../stores/app";
import { meshDocApi } from "../lib/legacy/meshDocApi";
import { stageApi, type ClientPart, type ClientRow, type ClientTarget } from "../lib/legacy/stageApi";
import { Badge, Button, EmptyState, IconButton, TextInput, cx } from "../components/ui/primitives";
import { ModelViewport, type ViewOptions, type ViewportHandle } from "../components/ModelViewport";
import { ClipBar } from "../components/ClipBar";
import { FRAME } from "../components/clipTime.ts";
import RowModel from "./legacy/RowModel";
import { MeshEdit } from "./legacy/MeshEdit";
import type { DrawnRow } from "./legacy/IconFromModel";
import { ViewPng } from "./legacy/ViewPng";
import { CaptureRoom } from "./record/CaptureRoom";
import { drawsAnew, editableFiles, latestOnly, meshesOf } from "./legacy/meshDoc";
import { BodyBar, isWorn, useTextures, viewMeshes } from "./modelParts";

/** An old client's row in a model tab: its parts and the clips that move them. */
type Moves = Pick<ClientTarget, "archiveId" | "parts" | "clips" | "worn">;

const EffectInspect = lazy(() => import("./effectInspect/EffectInspect"));
const EffectEditor = lazy(() => import("./effectEdit/EffectEditor"));

/** A table row's model in a tab. `alpha`: the row's alpha byte; `parts`: what it draws from its client; `look`: of a worn
 *  item, and the body it opens on; `client`: the row itself, asked for again on another body. */
export function ModelViewer({ tabKey, archiveId, alpha, look, parts, client }: { tabKey: string; archiveId: number; alpha?: number; look?: ClientTarget["look"]; parts: ClientPart[]; client?: ClientRow }) {
  const [info, setInfo] = useState<ModelInfo | null>(null);
  const [moves, setMoves] = useState<Moves>();
  const [body, setBody] = useKept(`${tabKey}:body`, look?.[1]);
  const [error, setError] = useState<string | null>(null);
  const setAssetDoc = useApp((s) => s.setAssetDoc);

  useEffect(() => {
    let cancelled = false;
    const close = (id: number) => void api.modelClose(id).catch(() => undefined);
    // An old client's row on a body other than the one its parts are for (or one that refused it) is asked again.
    const again = client && body && (!parts.length || JSON.stringify(body) !== JSON.stringify(look?.[1]));
    let row: Moves = { archiveId, parts, clips: client?.clips ?? [], worn: client?.worn ?? false };
    (again ? stageApi.target(client.tableId, client.list, client.row, [], body).then((t) => stageApi.open((row = t))) : stageApi.open({ archiveId, parts }))
      .then((i) => {
        if (cancelled) return close(i.modelId);
        const old = useApp.getState().assetDocs[tabKey];
        if (old !== undefined && old !== i.modelId) close(old);
        setInfo(i);
        setMoves(row);
        setError(null);
        setAssetDoc(tabKey, i.modelId);
      })
      .catch((e) => !cancelled && setError(errorMessage(e)));
    return () => {
      cancelled = true;
    };
  }, [archiveId, look, body, parts, client, tabKey, setAssetDoc]);

  const view = error ? (
    <EmptyState icon={CircleAlert} title="This entry cannot be shown">
      {error}
    </EmptyState>
  ) : info ? (
    <Viewer key={info.modelId} info={info} tabKey={tabKey} alpha={alpha} moves={moves} row={client && moves && { tableId: client.tableId, list: client.list, row: client.row, look: look?.[0], parts: moves.parts }} />
  ) : (
    <div className="p-6 text-sm text-text-2">Decoding…</div>
  );
  const worn = look && body && isWorn(look[0]);
  if (!worn) return view;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <BodyBar body={body} raceOnly={look[0].kind === "mount"} onChange={setBody} />
      <div className="min-h-0 flex-1">{view}</div>
    </div>
  );
}

/** `edit`: an effect whose values can be edited has a button for it in the place of "Read-only". */
function Header({ info, extra, edit }: { info: ModelInfo; extra: [string, string][]; edit?: ReactNode }) {
  const Icon = info.view === "effect" ? Sparkles : info.view === "animation" ? Film : Box;
  return (
    <div className="media-header">
      <div className="media-file">
        <Icon size={20} strokeWidth={1.6} />
        <div>
          <span className="text-2xs text-text-2">{info.view === "effect" ? "Effect" : info.view === "animation" ? "Animation" : "Model"}</span>
          <span className="media-title" title={info.title} data-selectable>{baseName(info.title)}</span>
        </div>
      </div>
      {[["Schema", info.schemaId], ["Kind", info.kind], ...extra].map(([label, value]) => (
        <div key={label} className="media-stat">
          <span className="text-2xs text-text-3">{label}</span>
          <span className="font-mono text-2xs text-text-0 tabular">{value}</span>
        </div>
      ))}
      {edit ?? (
        <Badge tone="info" title="Decoded with the client's checks; this window does not edit it">
          Read-only
        </Badge>
      )}
    </div>
  );
}

/** The view for `info`; an old client's effect (legacy/LegacyEffect) is shown with it too. `tabKey`: its tab, which keeps
 *  an effect's edits; without one it is not edited. `alpha`: the alpha byte of the row that draws the model.
 *  `sequence`: the sequence an effect's preview opens on. */
/** What a clip's tab adds to its player (LegacyClip): `panel` above the clip's facts; `drawn` moves when the clip
 *  itself changed; `at` hears the time shown, in seconds; `bone` is drawn with a larger mark; `badge` takes the
 *  place of "Read-only" once the clip has steps. */
export interface ClipSlot { panel: ReactNode; drawn: unknown; at: (seconds: number) => void; bone: number | null; badge?: ReactNode }

export function Viewer({ info, tabKey, alpha, moves, sequence, clip, row }: { info: ModelInfo; tabKey?: string; alpha?: number; moves?: Moves; sequence?: number; clip?: ClipSlot; row?: DrawnRow }) {
  if (info.view === "animation") return <AnimationView info={info} clip={clip} />;
  if (info.view === "effect" && info.effect?.kind !== "threeDe") return <EffectView info={info} tabKey={tabKey} startSequence={sequence} />;
  return <MeshView info={info} tabKey={tabKey} alpha={alpha} moves={moves} row={row} />;
}

// ---- models and 3DE meshes -----------------------------------------------------------------------------------------

/** `tabKey`: the tab, which holds the documents of the row's item meshes while they are edited here. */
function MeshView({ info, tabKey, alpha, moves, row }: { info: ModelInfo; tabKey?: string; alpha?: number; moves?: Moves; row?: DrawnRow }) {
  const isEffect = info.view === "effect";
  // A row's model is in a tab named "client · row": the icon capture names the row as its tab does.
  const tabTitle = useApp((s) => (row && tabKey ? s.tabs.find((t) => t.key === tabKey)?.title : undefined));
  const cut = tabTitle ? tabTitle.indexOf(" · ") : -1;
  const rowName = tabTitle && cut >= 0 && tabTitle.slice(cut + 3) !== baseName(info.title) ? tabTitle.slice(cut + 3) : null;
  const [buffers, setBuffers] = useState<MeshBuffers[] | null>(null);
  const { textures } = useTextures(info);
  const [failure, setFailure] = useState<string | null>(null);
  const [hidden, setHidden] = useState<ReadonlySet<number>>(new Set());
  const [inspect, setInspect] = useState(true);
  const [capturing, setCapturing] = useState(false);
  const [query, setQuery] = useState("");
  const partFilter = query.trim().toLowerCase();
  const [selected, setSelected] = useState<number | null>(null);
  const [options, setOptions] = useState<ViewOptions>({
    wireframe: false,
    grid: true,
    textured: true,
    doubleSided: isEffect || info.cullBackFaces !== true,
  });
  // 3DE: a mesh clock in keyframe units, evaluated by the backend as the client does (30 keys a second, looping here).
  const maxKey = info.effectFrames && info.effectFrames.length > 1 ? Math.max(...info.effectFrames) : 0;
  const animated = maxKey > 0;
  const clips = moves?.clips ?? [];
  const moved = clips.length > 0; // by the clips of its row
  const viewport = useRef<ViewportHandle | null>(null);
  const takePng = useCallback((side: number, margin: number) => viewport.current?.picture(side, margin) ?? null, []);
  const pane = useRef<HTMLDivElement | null>(null);
  // The row's item meshes (.3DO) are edited here, one at a time: each through its file's document, which the file's
  // own tab shows too. A click on one of its parts chooses it.
  const names = useMemo(() => info.meshes.map((m) => m.name), [info.meshes]);
  const files = useMemo(() => (tabKey && moves ? editableFiles(moves.parts) : []), [tabKey, moves]);
  const [chosen, setChosen] = useKept(`${tabKey}:edited-file`, 0);
  const file = files[Math.min(chosen, files.length - 1)];
  const edited = useMemo(() => new Set(file ? meshesOf(names, file) : []), [names, file]);
  const [bounds, setBounds] = useState(info.bounds);
  const [redrawn, setRedrawn] = useState(0); // moves when a document changed what the clip's pose is made of
  // A document changed what it shows: the same view draws it. Under a clip its time is posed again; else the parts
  // are read again as they stand. One drawing at a time, and the newest last.
  const reshow = useMemo(
    () =>
      latestOnly(async () => {
        if (!moves) return;
        if (moved) return setRedrawn((n) => n + 1); // the clip bar poses the parts, reading each through its document
        try {
          setBounds((await meshDocApi.reshowParts(info.modelId, moves.archiveId, moves.parts)).bounds);
          setBuffers(await api.modelFrame(info.modelId, null));
          setFailure(null);
        } catch (e) {
          setFailure(errorMessage(e));
        }
      }),
    [info.modelId, moves, moved],
  );

  const show = async (clock: number | null) => {
    try {
      const b = await api.modelFrame(info.modelId, clock);
      setBuffers(b);
      setFailure(b.length === 0 && info.meshes.length > 0 ? "no mesh could be decoded" : null);
    } catch (e) {
      setFailure(errorMessage(e));
      throw e;
    }
  };
  useEffect(() => {
    // A clip bar shows a moving one. A row with item meshes is read again as their documents stand: one of them
    // may have changed while this tab was not shown.
    if (!animated && !moved) void (files.length ? reshow() : show(null).catch(() => undefined));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [info.modelId]);
  // Another view (the file's own tab beside this one) changed a document of this client: its file may be one of
  // this row's parts, whichever of them is chosen below. Each revision is drawn once, here or by the panel.
  useEffect(() => {
    if (!files.length || !moves) return;
    const heard = meshDocApi.onChanged((e) => {
      if (e.archiveId === moves.archiveId && drawsAnew(info.modelId, e.docId, e.revision)) void reshow();
    });
    return () => void heard.then((off) => off());
  }, [files.length, moves, info.modelId, reshow]);
  const draw = async (at: number) => {
    await show(at > 0 ? at / FRAME : null);
    return (maxKey + 1) * FRAME;
  };

  const meshes = useMemo(() => viewMeshes(info, buffers ?? [], textures), [info, buffers, textures]);

  const totals = info.meshes.reduce((a, m) => [a[0]! + m.vertices, a[1]! + m.triangles], [0, 0]);
  const extra: [string, string][] = [
    ["Meshes", String(info.meshes.length)],
    ["Vertices", formatCount(totals[0]!)],
    ["Triangles", formatCount(totals[1]!)],
  ];
  if (info.joints) extra.push(["Bones", String(info.joints)]);

  return (
    <div ref={pane} className="flex h-full min-h-0 flex-col">
      <Header info={info} extra={extra} edit={file ? <Badge tone="info" title="Its .3DO item meshes are edited in the inspector: steps shown here at once, undone, added to the client's change list">Item meshes editable</Badge> : undefined} />
      <div className="media-tools" role="group" aria-label="Model display">
        {(
          [
            ["textured", "Textured"],
            ["wireframe", "Wireframe"],
            ["doubleSided", "Both sides"],
            ["grid", "Grid"],
          ] as [keyof ViewOptions, string][]
        ).map(([k, label]) => (
          <button
            key={k}
            type="button"
            aria-pressed={options[k]}
            className="flex h-7 items-center gap-2 rounded-sm border border-line bg-bg-1 px-2 text-xs text-text-2 hover:border-line-strong aria-pressed:bg-bg-2 aria-pressed:text-text-0"
            onClick={() => setOptions({ ...options, [k]: !options[k] })}
          >
            <span aria-hidden="true" className={cx("size-1.5 rounded-full", options[k] ? "bg-gold" : "bg-line-strong")} />
            {label}
          </button>
        ))}
        {animated && (
          <>
            <div className="mx-1 h-4 w-px bg-line-strong" />
            <ClipBar
              of={String(info.modelId)}
              draw={draw}
              frame={FRAME}
              words={(at) => `key ${Math.min(at / FRAME, maxKey).toFixed(1)} of ${maxKey}`}
            />
          </>
        )}
        <div className="flex-1" />
        {row && moves && <IconButton icon={Camera} label="Capture icon from model" data-model-capture aria-haspopup="dialog" onClick={() => setCapturing(true)} />}
        {/* The icon capture's room, over the window, of the model as it is drawn here (its steps and its pose among it). */}
        {capturing && row && moves && meshes.length > 0 && <CaptureRoom meshes={meshes} name={rowName ?? baseName(info.title)} file={rowName ? baseName(info.title) : null} archiveId={moves.archiveId} row={row} onClose={() => setCapturing(false)} alpha={alpha} hidden={hidden} doubleSided={options.doubleSided} />}
        <ViewPng title={info.title} take={takePng} />
        <IconButton icon={Maximize} label="Fit (double-click)" onClick={() => viewport.current?.fit()} />
        <IconButton icon={inspect ? PanelRightClose : PanelRightOpen} label={inspect ? "Hide model inspector" : "Show model inspector"} aria-expanded={inspect} onClick={() => { setSelected(null); setInspect(!inspect); }} />
      </div>
      {moved && <RowModel key={info.modelId} modelId={info.modelId} clips={clips} pose={(clip, at) => stageApi.pose(info.modelId, moves!, clips[clip]!, at)} onFrame={(_, b) => setBuffers(b)} drawn={redrawn} />}
      <div className="flex min-h-0 flex-1">
        <div className="relative min-w-0 flex-1">
          <ModelViewport meshes={meshes} options={options} handle={viewport} hidden={hidden} selected={selected} alphaMode={alpha} fitKey={`${info.modelId}:${buffers ? "ready" : "loading"}`} />
          {failure && (
            <div className="absolute inset-x-0 top-4 mx-auto w-fit rounded-md border border-err/40 bg-bg-1 px-3 py-2 text-xs text-err">{failure}</div>
          )}
          {!buffers && <div className="absolute inset-0 flex items-center justify-center text-sm text-text-2">Decoding…</div>}
          <div className="studio-hud pointer-events-none absolute bottom-3 left-3 max-w-[calc(100%-1.5rem)] rounded-sm px-3 py-1.5 text-2xs text-text-1">
            Drag to orbit · Right-drag to pan · Scroll to zoom
          </div>
        </div>
        <aside className={cx("media-inspector", !inspect && "hidden")} aria-label="Model inspector">
          <div className="media-caption">
            Parts
            <span className="font-mono text-2xs font-normal text-text-2">{info.meshes.length - hidden.size} / {info.meshes.length} visible</span>
          </div>
          <section>
            {info.meshes.length > 5 && (
              <TextInput type="search" className="mb-2 w-full" placeholder="Filter parts" aria-label="Filter parts" value={query} onChange={(e) => setQuery(e.target.value)} />
            )}
            {hidden.size > 0 && (
              <button type="button" className="mb-2 text-xs text-gold hover:underline" onClick={() => setHidden(new Set())}>Show all parts</button>
            )}
            {partFilter && !info.meshes.some((m) => m.name.toLowerCase().includes(partFilter)) && <p className="text-xs text-text-2">No matching parts.</p>}
            <ul className="flex flex-col">
              {info.meshes.map((m, i) => !partFilter || m.name.toLowerCase().includes(partFilter) ? (
                <li
                  key={i}
                  className={cx("flex items-center gap-2 rounded-sm px-1.5 py-1 text-xs", selected === i ? "bg-gold/10" : "hover:bg-bg-3")}
                  onFocus={() => setSelected(i)}
                  onBlur={() => setSelected(null)}
                  onMouseEnter={() => setSelected(i)}
                  onMouseLeave={() => setSelected(null)}
                >
                  <button
                    type="button"
                    aria-label={hidden.has(i) ? `Show ${m.name}` : `Hide ${m.name}`}
                    className="grid size-6 shrink-0 place-items-center rounded-xs text-text-2 hover:bg-bg-3 hover:text-text-0"
                    onClick={() => {
                      const next = new Set(hidden);
                      if (next.has(i)) next.delete(i);
                      else next.add(i);
                      setHidden(next);
                    }}
                  >
                    {hidden.has(i) ? <EyeOff size={13} /> : <Eye size={13} />}
                  </button>
                  {files.some((f) => meshesOf(names, f).includes(i)) ? (
                    <button
                      type="button"
                      aria-pressed={edited.has(i)}
                      className={cx("flex min-w-0 flex-1 items-center gap-1 truncate text-left font-mono hover:underline", hidden.has(i) ? "text-text-3" : "text-text-0")}
                      title={edited.has(i) ? `${m.name}: edited below` : `${m.name}: click to edit this file below`}
                      onClick={() => setChosen(Math.max(0, files.findIndex((f) => meshesOf(names, f).includes(i))))}
                    >
                      {edited.has(i) && <Pencil size={11} className="shrink-0 text-gold" aria-hidden="true" />}
                      <span className="truncate">{m.name}</span>
                    </button>
                  ) : (
                    <span className={cx("min-w-0 flex-1 truncate font-mono", hidden.has(i) ? "text-text-3" : "text-text-0")} title={m.name}>
                      {m.name}
                    </span>
                  )}
                  <span className="font-mono text-2xs text-text-3 tabular">
                    {formatCount(m.vertices)}v · {formatCount(m.triangles)}t
                  </span>
                  {m.texture !== null && info.textures[m.texture] && (
                    <span className={cx("h-1.5 w-1.5 rounded-full", info.textures[m.texture]?.resolved ? "bg-ok" : "bg-warn")} title={info.textures[m.texture]?.resolved ? "Texture found" : "Texture missing in the open archives"} />
                  )}
                </li>
              ) : null)}
            </ul>
            <p className="mt-3 text-2xs text-text-2">Right-handed view. The Z axis mirrors the client’s left-handed space.</p>
          </section>
          {tabKey && moves && file && (
            <section aria-label="Edit an item mesh">
              <h3 className="mb-1 text-2xs font-medium text-text-3">Edit an item mesh</h3>
              {files.length > 1 ? (
                <select aria-label="The file edited" className="h-7 w-full rounded-sm border border-line-strong bg-bg-2 px-1 font-mono text-xs text-text-0" value={files.indexOf(file)} onChange={(e) => setChosen(Number(e.target.value))}>
                  {files.map((f, i) => (
                    <option key={f} value={i}>{baseName(f)}</option>
                  ))}
                </select>
              ) : (
                <div className="truncate font-mono text-xs text-text-0" title={file}>{baseName(file)}</div>
              )}
              <MeshEdit key={file} archiveId={moves.archiveId} file={{ path: file }} holder={tabKey} modelId={info.modelId} shown={() => void reshow()} root={pane} texture={info.meshes[[...edited][0] ?? -1]?.texture ?? null} />
            </section>
          )}
          {info.textures.length > 0 && <Refs title="Textures" refs={info.textures} kind="texture" />}
          {bounds && (
            <section>
              <h3 className="mb-2 text-2xs font-medium text-text-3">Bounds (client space)</h3>
              <div className="font-mono text-2xs text-text-1">
                min {bounds[0].map((v) => v.toFixed(3)).join(", ")}
                <br />
                max {bounds[1].map((v) => v.toFixed(3)).join(", ")}
              </div>
            </section>
          )}
          {info.cullBackFaces === null && !isEffect && (
            <p className="text-2xs leading-relaxed text-text-3">
              Whether the client culls back faces of this model depends on the map list that places it, not the file: "Both
              sides" is on. Buildings and objects are culled in game; trees and grass are not.
            </p>
          )}
          {info.notes.length > 0 && (
            <section>
              <h3 className="mb-2 text-2xs font-medium text-text-3">Notes</h3>
              <ul className="flex flex-col gap-1.5 text-xs leading-relaxed text-text-2">
                {info.notes.map((n) => (
                  <li key={n}>{n}</li>
                ))}
              </ul>
            </section>
          )}
          {isEffect && info.effect && <RawTree value={info.effect} />}
        </aside>
      </div>
    </div>
  );
}

function Refs({ title, refs, kind }: { title: string; refs: RefView[]; kind: "texture" | "effect" }) {
  const openAsset = useApp((s) => s.openAsset);
  const found = refs.filter((r) => r.resolved).length;
  return (
    <section>
      <h3 className="mb-2 flex items-center justify-between text-2xs font-medium text-text-3">
        {title}
        <span className="text-text-2">
          {found} of {refs.length} found
        </span>
      </h3>
      <ul className="flex flex-col gap-1">
        {refs.map((r, i) => (
          <li key={`${r.name}${i}`} className="flex items-start gap-2 text-xs">
            <span className={cx("mt-1 h-1.5 w-1.5 shrink-0 rounded-full", r.resolved ? "bg-ok" : r.problem ? "bg-err" : "bg-warn")} />
            <div className="min-w-0 flex-1">
              <div className="truncate font-mono text-text-0" title={r.path ?? r.name}>
                {r.name || "(empty)"}
              </div>
              <div className="truncate text-2xs text-text-3">
                {r.resolved
                  ? `→ ${r.entryName}`
                  : r.problem
                    ? `refused by the client: ${r.problem}`
                    : kind === "effect"
                      ? "not in any open archive (the game draws billboards instead)"
                      : "not in any open archive (the game draws it untextured)"}
              </div>
            </div>
            {r.resolved && (
              <IconButton
                icon={ExternalLink}
                label="Open"
                // A file the model uses, reached from the model: a look (stores/app.ts `Tab.preview`).
                onClick={() => r.resolved && openAsset(kind, r.resolved.archiveId, r.resolved.entry, r.entryName ?? r.name, undefined, true)}
              />
            )}
          </li>
        ))}
      </ul>
      {found < refs.length && (
        <p className="mt-2 text-2xs leading-relaxed text-text-3">
          References are looked up in the open archives only, as the client looks them up in its own files.
        </p>
      )}
    </section>
  );
}

// ---- animations ----------------------------------------------------------------------------------------------------

function AnimationView({ info, clip }: { info: ModelInfo; clip?: ClipSlot }) {
  const a = info.animation!;
  const [overlay, setOverlay] = useState<Float32Array | null>(null);
  const viewport = useRef<ViewportHandle | null>(null);
  const duration = Math.max(a.durationSeconds, 0);

  const toSegments = (parents: Int32Array, positions: Float32Array) => {
      const segs: number[] = [];
      let extent = 0;
      for (let i = 0; i < parents.length; i++) for (let k = 0; k < 3; k++) extent = Math.max(extent, Math.abs(positions[i * 3 + k]!));
      const cross = Math.max(extent * 0.015, 1e-3);
      for (let i = 0; i < parents.length; i++) {
        const p = parents[i]!;
        const [x, y, z] = [positions[i * 3]!, positions[i * 3 + 1]!, positions[i * 3 + 2]!];
        if (p >= 0 && p < parents.length) segs.push(positions[p * 3]!, positions[p * 3 + 1]!, positions[p * 3 + 2]!, x, y, z);
        segs.push(x - cross, y, z, x + cross, y, z, x, y - cross, z, x, y + cross, z);
        // The bone a key is being typed for: a mark four times the size, on all three axes.
        if (i === clip?.bone) segs.push(x - cross * 4, y, z, x + cross * 4, y, z, x, y - cross * 4, z, x, y + cross * 4, z, x, y, z - cross * 4, x, y, z + cross * 4);
      }
      return new Float32Array(segs);
  };
  const draw = async (at: number) => {
    const { parents, positions } = await api.modelPose(info.modelId, at);
    setOverlay(toSegments(parents, positions));
    clip?.at(at);
    return duration;
  };

  const options: ViewOptions = { wireframe: false, grid: true, textured: false, doubleSided: true };
  return (
    <div className="flex h-full min-h-0 flex-col">
      <Header info={info} extra={[["Bones", String(a.bones)], ["Length", `${duration.toFixed(2)} s`], ["Frames", `${a.firstFrame}..${a.lastFrame}`]]} edit={clip?.badge} />
      <div className="media-tools">
        <ClipBar of={String(info.modelId)} draw={draw} drawn={clip ? `${String(clip.drawn)}:${clip.bone}` : undefined} words={(at) => `${at.toFixed(2)} s · frame ${(at * a.fps).toFixed(1)}`} />
        <div className="flex-1" />
        <IconButton icon={Maximize} label="Fit" onClick={() => viewport.current?.fit()} />
      </div>
      <div className="flex min-h-0 flex-1">
        <div className="relative min-w-0 flex-1">
          <ModelViewport meshes={[]} options={options} handle={viewport} overlay={overlay} fitKey={overlay ? `${info.modelId}:ready` : `${info.modelId}:loading`} />
          <div className="studio-hud pointer-events-none absolute bottom-3 left-3 max-w-[calc(100%-1.5rem)] rounded-sm px-3 py-1.5 text-2xs text-text-1">
            Bone positions sampled as the client samples ({a.fps} frames a second, slerp between rotation keys) · lines join each bone to its parent
          </div>
        </div>
        <aside className="media-inspector" aria-label="Animation inspector">
          {clip?.panel}
          <div className="media-caption">Animation</div>
          <dl className="grid grid-cols-[120px_1fr] gap-x-2 gap-y-1 p-4 text-xs">
            {(
              [
                ["Bones", a.bones],
                ["Rotation keys", formatCount(a.rotationKeys)],
                ["Position keys", formatCount(a.translationKeys)],
                ["Key offset", a.keyOffset],
                ["First frame", a.firstFrame],
                ["Last frame", a.lastFrame],
              ] as [string, string | number][]
            ).map(([k, v]) => (
              <div key={k} className="contents">
                <dt className="text-text-2">{k}</dt>
                <dd className="font-mono text-text-0">{v}</dd>
              </div>
            ))}
          </dl>
          <p className="leading-relaxed text-text-3">
            Which mesh a clip animates comes from the character tables (MON/ALT): opened by itself, the
            clip is shown as its skeleton.
          </p>
        </aside>
      </div>
    </div>
  );
}

// ---- effects (EFT, SEFF) -------------------------------------------------------------------------------------------

type Rec = Record<string, unknown>;
const str = (v: unknown): string => (v === null || v === undefined ? "—" : typeof v === "object" && v && "text" in v ? String((v as Rec).text) : String(v));

function EffectView({ info, tabKey, startSequence }: { info: ModelInfo; tabKey?: string; startSequence?: number }) {
  const [editing, setEditing] = useKept(`${tabKey}:edit`, tabKey !== undefined && useApp.getState().drafts[tabKey] !== undefined);
  const e = info.effect as Rec;
  const records = (e.records as Rec[] | undefined) ?? [];
  const sequences = (e.sequences as Rec[] | undefined) ?? [];
  const groups = (e.groups as Rec[] | undefined) ?? [];
  const extra: [string, string][] =
    info.effect?.kind === "effect"
      ? [
          ["Signature", str(e.signature)],
          ["Records", String(records.length)],
          ["Sequences", String(sequences.length)],
          ["Warnings", String(e.warningCount ?? 0)],
        ]
      : [
          ["Groups", String(groups.length)],
          ["Warnings", String(e.warningCount ?? 0)],
        ];
  // A .Seff holds no values of its own.
  const editable = tabKey !== undefined && info.effect?.kind === "effect";
  if (editable && editing)
    return (
      <div className="flex h-full min-h-0 flex-col">
        <Header info={info} extra={extra} edit={<Badge tone="gold">Editing</Badge>} />
        <div className="min-h-0 flex-1">
          <Suspense fallback={null}>
            <EffectEditor info={info} tabKey={tabKey} onDone={() => setEditing(false)} />
          </Suspense>
        </div>
      </div>
    );
  const edit = editable ? (
    <Button icon={Pencil} onClick={() => setEditing(true)}>
      Edit
    </Button>
  ) : undefined;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <Header info={info} extra={extra} edit={edit} />
      <div className="flex min-h-0 flex-1">
        <div className="min-w-0 flex-1 overflow-auto p-4">
          {info.effect?.kind === "effect" ? (
            <>
              <Suspense fallback={null}>
                <EffectInspect info={info} start={startSequence} />
              </Suspense>
              {sequences.length > 0 && (
                <>
                  <h3 className="mt-5 mb-2 text-2xs font-medium text-text-3">Sequences</h3>
                  <ul className="flex flex-col gap-1 text-xs">
                    {sequences.map((s, i) => (
                      <li key={i} className="font-mono text-text-1">
                        {str(s.line)}
                        {/* The file's count of warnings above takes these in: each is said where it belongs. */}
                        {((s.warnings as { code: string; message: string }[] | undefined) ?? []).map((w) => (
                          <div key={w.code} className="font-sans text-2xs text-warn">
                            Warning: {w.message}
                          </div>
                        ))}
                      </li>
                    ))}
                  </ul>
                </>
              )}
            </>
          ) : (
            <>
              <h3 className="mb-2 text-2xs font-medium text-text-3">Groups</h3>
              <ul className="flex flex-col gap-2 text-xs">
                {groups.map((g, i) => (
                  <li key={i} className="rounded-sm border border-line bg-bg-1 p-2">
                    <div className="font-mono text-text-0">
                      slot {str(g.slot)} · id {str(g.id)}
                      {g.weaponEnchant ? <span className="ml-2 text-text-2">weapon enchant {JSON.stringify(g.weaponEnchant)}</span> : null}
                    </div>
                    <ul className="mt-1 flex flex-col gap-0.5">
                      {((g.emitters as Rec[] | undefined) ?? []).map((em, k) => (
                        <li key={k} className="font-mono text-2xs text-text-2">
                          {str(em.line)}
                        </li>
                      ))}
                    </ul>
                  </li>
                ))}
              </ul>
            </>
          )}
        </div>
        <aside className="media-inspector" aria-label="Effect inspector">
          <div className="media-caption">Effect</div>
          {info.textures.length > 0 && <Refs title="Textures" refs={info.textures} kind="texture" />}
          {info.meshRefs.length > 0 && <Refs title="Meshes (3DE)" refs={info.meshRefs} kind="effect" />}
          <RawTree value={info.effect} />
        </aside>
      </div>
    </div>
  );
}

/** Every decoded field, as stored, for values whose meaning is unknown (shown raw, never guessed). */
function RawTree({ value }: { value: unknown }) {
  const [open, setOpen] = useState(false);
  return (
    <section>
      <button type="button" className="flex items-center gap-1 text-2xs font-medium text-text-3 hover:text-text-1" onClick={() => setOpen((o) => !o)}>
        {open ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
        Decoded fields
      </button>
      {open && <Node value={value} depth={0} />}
    </section>
  );
}

function Node({ value, depth, name }: { value: unknown; depth: number; name?: string }) {
  const [open, setOpen] = useState(depth < 1);
  const isObj = value !== null && typeof value === "object";
  const keyLabel = name !== undefined && <span className="text-text-2">{name}: </span>;
  if (!isObj)
    return (
      <div className="font-mono text-2xs break-all text-text-0" style={{ paddingLeft: depth * 10 }}>
        {keyLabel}
        {value === null ? <span className="text-text-3">null</span> : JSON.stringify(value)}
      </div>
    );
  const entries = Array.isArray(value) ? value.map((v, i) => [String(i), v] as const) : Object.entries(value as Rec);
  return (
    <div style={{ paddingLeft: depth * 10 }}>
      <button type="button" className="flex items-center gap-1 font-mono text-2xs text-text-1 hover:text-gold" onClick={() => setOpen((o) => !o)}>
        {open ? <ChevronDown size={10} /> : <ChevronRight size={10} />}
        {keyLabel}
        <span className="text-text-3">{Array.isArray(value) ? `[${entries.length}]` : `{${entries.length}}`}</span>
      </button>
      {open && entries.slice(0, 500).map(([k, v]) => <Node key={k} name={k} value={v} depth={1} />)}
      {open && entries.length > 500 && <div className="pl-3 text-2xs text-text-3">… {entries.length - 500} more</div>}
    </div>
  );
}

