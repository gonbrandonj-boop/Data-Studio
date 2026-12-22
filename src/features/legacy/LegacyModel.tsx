// An old client's mesh: a .3DC, .3DO, .SMOD, .VANI or .DG read as the client reads it, seen from
// outside (turn lock), in first person or in third; its Box, Copy as text, another texture
// and, for a .3DC or .3DO, the client's other readers; what names it, and a new file of it in the other
// layout or scaled (MeshFile). Loaded on first use (route.ts).

import { useEffect, useMemo, useRef, useState, type FormEvent, type ReactNode, type RefObject } from "react";
import "../media.css";
import { Box, CircleAlert, ClipboardCopy, Info, Lock, Unlock } from "lucide-react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { api, errorMessage, type MeshBuffers, type ModelInfo } from "../../lib/api";
import { meshDocApi } from "../../lib/legacy/meshDocApi";
import { latestOnly } from "./meshDoc";
import { modelsApi, type LegacyModel as Opened, type MeshReader } from "../../lib/legacy/modelsApi";
import { useApp } from "../../stores/app";
import { Badge, Button, EmptyState, IconButton } from "../../components/ui/primitives";
import { alphaCut } from "../../components/alphaCut.ts";
import { ClipBar } from "../../components/ClipBar";
import { useFront } from "../../components/paneFocus";
import { FRAME, frameAt } from "../../components/clipTime.ts";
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
    <div ref={pane} className="flex h-full min-h-0 flex-col">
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
          <IconButton icon={Info} label="Box (Ctrl+I)" data-find active={box} onClick={() => setBox((b) => !b)} />
          <Button data-find icon={ClipboardCopy} onClick={() => void copy()}>
            Copy as text
          </Button>
        </div>
      </div>
      <form className="media-tools text-xs text-text-2" onSubmit={(e) => void retexture(e)}>
        <label htmlFor="legacy-texture-path">Another texture</label>
        <input id="legacy-texture-path" className="studio-input h-7 min-w-36 flex-1 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0" placeholder="Its path in the client, as Item\DDS\01161.dds" value={path} onChange={(e) => setPath(e.target.value)} />
        <Button type="submit" disabled={!path.trim()}>
          Show
        </Button>
        {frames > 1 && (
          <ClipBar of={String(id)} draw={drawFrame} frame={frameSeconds} words={(at) => `Frame ${frameAt(at, frames, frameSeconds) + 1} of ${frames}`} />
        )}
      </form>
      <MeshFile archiveId={archiveId} entry={entry} reader={opened.reader} byPath={opened.byPath} layout={info.layout} path={info.title} doc={{ holder: tabKey, modelId: id, shown: () => void reshow() }} root={pane} />
      <div className="relative min-h-0 flex-1">
        {failure ? (
          <EmptyState icon={CircleAlert} title="This mesh cannot be shown">
            {failure}
          </EmptyState>
        ) : (
          buffers && <Scene info={info} alpha={alpha} buffers={buffers} textures={textures} camera={camera} turnLock={turnLock} page={pane} />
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
      {info.notes.length > 0 && (
        <ul className="max-h-24 overflow-auto border-t border-line px-3 py-1.5 text-xs text-text-2">
          {info.notes.map((n) => (
            <li key={n}>{n}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

/** The meshes as three.js draws them: textured where a texture was found, shaded otherwise. */
function build(info: ModelInfo, alpha: number | null, buffers: MeshBuffers[], textures: Texture[]): THREE.Group {
  const group = new THREE.Group();
  buffers.forEach((b, i) => {
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(b.positions, 3));
    if (b.normals) g.setAttribute("normal", new THREE.BufferAttribute(b.normals, 3));
    if (b.uvs) g.setAttribute("uv", new THREE.BufferAttribute(b.uvs, 2));
    g.setIndex(new THREE.BufferAttribute(b.indices, 1));
    if (!b.normals) g.computeVertexNormals();
    const summary = info.meshes[i];
    const t = summary?.texture !== null && summary?.texture !== undefined ? textures[summary.texture] : null;
    const map = t ? new THREE.DataTexture(t.rgba, t.width, t.height, THREE.RGBAFormat) : null;
    if (map) {
      map.colorSpace = THREE.SRGBColorSpace;
      map.flipY = false;
      map.needsUpdate = true;
    }
    const side = info.cullBackFaces === true ? THREE.FrontSide : THREE.DoubleSide;
    const material = summary?.unlit
      ? new THREE.MeshBasicMaterial({ map, side, color: map ? 0xffffff : 0xb8b2a6 })
      : new THREE.MeshStandardMaterial({ map, side, color: map ? 0xffffff : 0xb8b2a6, roughness: 0.85, alphaTest: alphaCut(alpha ?? undefined, Boolean(t?.alpha)) });
    group.add(new THREE.Mesh(g, material));
  });
  return group;
}

function dispose(group: THREE.Group) {
  group.traverse((o) => {
    if (!(o instanceof THREE.Mesh)) return;
    o.geometry.dispose();
    const m = o.material as THREE.MeshStandardMaterial;
    m.map?.dispose();
    m.dispose();
  });
}

function Scene({ info, alpha, buffers, textures, camera, turnLock, page }: { info: ModelInfo; alpha: number | null; buffers: MeshBuffers[]; textures: Texture[]; camera: Camera; turnLock: boolean; page: RefObject<HTMLDivElement | null> }) {
  const front = useFront();
  const host = useRef<HTMLDivElement | null>(null);
  const world = useRef<{ scene: THREE.Scene; view: THREE.PerspectiveCamera; orbit: OrbitControls; marker: THREE.Mesh; group: THREE.Group | null } | null>(null);
  const walker = useRef<Walker>(startOf(info.bounds));
  const keys = useRef<Keys>({ ...NO_KEYS });
  const mode = useRef<Camera>(camera);
  mode.current = camera;
  const bounds = info.bounds;
  const size = bounds ? Math.max(...bounds[1].map((h, i) => h - bounds[0][i]!), 1) : 2;

  // The renderer, scene, cameras and input: made once per mesh pane.
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const renderer = new THREE.WebGLRenderer({ antialias: true });
    renderer.setPixelRatio(window.devicePixelRatio);
    el.appendChild(renderer.domElement);
    const scene = new THREE.Scene();
    scene.background = new THREE.Color(0x0c0c0f);
    scene.add(new THREE.HemisphereLight(0xffffff, 0x404048, 1.6));
    const sun = new THREE.DirectionalLight(0xffffff, 1.4);
    sun.position.set(1, 2, 1.5);
    scene.add(sun);
    const view = new THREE.PerspectiveCamera(50, 1, size / 1000, size * 50);
    const orbit = new OrbitControls(view, renderer.domElement);
    // The cone's tip looks down -z, where a walker with yaw 0 looks.
    const marker = new THREE.Mesh(new THREE.ConeGeometry(size / 80, size / 30, 12).rotateX(-Math.PI / 2), new THREE.MeshBasicMaterial({ color: 0xe2bf76 }));
    scene.add(marker);
    world.current = { scene, view, orbit, marker, group: null };

    const resize = () => {
      const { clientWidth: w, clientHeight: h } = el;
      renderer.setSize(w, h);
      view.aspect = w / Math.max(h, 1);
      view.updateProjectionMatrix();
    };
    const observer = new ResizeObserver(resize);
    observer.observe(el);
    resize();

    let dragging: { x: number; y: number } | null = null;
    const down = (e: PointerEvent) => {
      el.focus({ preventScroll: true }); // keys go to the view the user pointed at, not the tree focused before
      if (mode.current !== "outside") dragging = { x: e.clientX, y: e.clientY };
    };
    const move = (e: PointerEvent) => {
      if (!dragging) return;
      walker.current = look(walker.current, e.clientX - dragging.x, e.clientY - dragging.y);
      dragging = { x: e.clientX, y: e.clientY };
    };
    const up = () => (dragging = null);
    const held = (on: boolean) => (e: KeyboardEvent) => {
      const k = keyOf(e.code);
      if (!k || !front() || mode.current === "outside" || !forView(e.target, page.current) || (e.target as HTMLElement | null)?.closest("input, select, textarea")) return;
      e.preventDefault();
      keys.current = { ...keys.current, [k]: on };
    };
    const press = held(true);
    const release = held(false);
    renderer.domElement.addEventListener("pointerdown", down);
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("keydown", press);
    window.addEventListener("keyup", release);

    let last = performance.now();
    let frameId = requestAnimationFrame(function tick(now) {
      const seconds = Math.min((now - last) / 1000, 0.1);
      last = now;
      if (mode.current === "outside") {
        orbit.update();
      } else {
        walker.current = step(walker.current, keys.current, seconds, size / 4);
        const third = mode.current === "third";
        const { from, at } = eye(walker.current, third, size / 10);
        view.position.set(...from);
        view.lookAt(...at);
        marker.position.set(walker.current.x, walker.current.y, walker.current.z);
        marker.rotation.set(0, walker.current.yaw, 0);
      }
      marker.visible = mode.current === "third";
      renderer.render(scene, view);
      frameId = requestAnimationFrame(tick);
    });
    return () => {
      cancelAnimationFrame(frameId);
      observer.disconnect();
      renderer.domElement.removeEventListener("pointerdown", down);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("keydown", press);
      window.removeEventListener("keyup", release);
      orbit.dispose();
      if (world.current?.group) dispose(world.current.group);
      marker.geometry.dispose();
      (marker.material as THREE.Material).dispose();
      renderer.dispose();
      renderer.domElement.remove();
      world.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // The meshes, again whenever a frame or a texture arrives.
  useEffect(() => {
    const w = world.current;
    if (!w) return;
    if (w.group) {
      w.scene.remove(w.group);
      dispose(w.group);
    }
    w.group = build(info, alpha, buffers, textures);
    w.scene.add(w.group);
  }, [info, alpha, buffers, textures]);

  // Outside: fitted to the box; the turn lock keeps the azimuth where it is.
  useEffect(() => {
    const w = world.current;
    if (!w || camera !== "outside") return;
    const [lo, hi] = bounds ?? [[-1, -1, -1], [1, 1, 1]];
    const centre = new THREE.Vector3((lo[0] + hi[0]) / 2, (lo[1] + hi[1]) / 2, (lo[2] + hi[2]) / 2);
    w.orbit.target.copy(centre);
    w.view.position.copy(centre).add(new THREE.Vector3(size * 0.9, size * 0.6, size * 1.2));
    w.orbit.update();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [camera]);
  useEffect(() => {
    const orbit = world.current?.orbit;
    if (!orbit) return;
    const now = orbit.getAzimuthalAngle();
    orbit.minAzimuthAngle = turnLock ? now : -Infinity;
    orbit.maxAzimuthAngle = turnLock ? now : Infinity;
    orbit.enabled = camera === "outside";
  }, [turnLock, camera]);
  useEffect(() => {
    if (camera !== "outside") keys.current = { ...NO_KEYS };
  }, [camera]);

  return <div ref={host} tabIndex={-1} className="absolute inset-0 outline-none" aria-label="Mesh view" />;
}
