// The Content Browser's preview of one model of the client: the model itself, turned and zoomed with the mouse, its
// frames played when it is a moving model (a .VANI's stored frames, as the client's viewer shows them), and each of its
// textures as a picture. It opens the file as the client's own model page does (modelsApi.open) and closes it when
// another is shown. Loaded when a preview is first asked for.

import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, errorMessage, type MeshBuffers, type ModelInfo } from "../../../lib/api";
import { modelsApi } from "../../../lib/legacy/modelsApi";
import { ClipBar } from "../../../components/ClipBar";
import { FRAME, frameAt } from "../../../components/clipTime.ts";
import { ModelViewport, type ViewOptions, type ViewTexture } from "../../../components/ModelViewport";
import { useTextures, viewMeshes } from "../../modelParts";
import { formatCount } from "../../../lib/format";
import { keptAt, middleOf } from "./previewFrames";

const OPTIONS: ViewOptions = { wireframe: false, grid: true, textured: true, doubleSided: true };
/** A texture's picture in the list, and enlarged by a click, in pixels (its longer side). */
const SMALL = 64, LARGE = 256;

/** One texture drawn small: the whole picture scaled, never the full pixels kept on screen. */
function TexturePicture({ texture, size }: { texture: ViewTexture; size: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const long = Math.max(texture.width, texture.height, 1), w = Math.max(1, Math.round((texture.width / long) * size)), h = Math.max(1, Math.round((texture.height / long) * size));
  useEffect(() => {
    let live = true;
    const pixels = new ImageData(new Uint8ClampedArray(texture.rgba), texture.width, texture.height);
    void createImageBitmap(pixels, { resizeWidth: w, resizeHeight: h, resizeQuality: "medium" }).then((bitmap) => {
      const c = ref.current?.getContext("2d");
      if (live && c) (c.clearRect(0, 0, w, h), c.drawImage(bitmap, 0, 0));
      bitmap.close();
    }, () => undefined);
    return () => void (live = false);
  }, [texture, w, h]);
  return <canvas ref={ref} width={w} height={h} aria-hidden className="rounded-xs border border-line bg-[repeating-conic-gradient(var(--color-bg-3)_0_25%,var(--color-bg-1)_0_50%)] bg-[length:12px_12px]" />;
}

export default function AssetPreview({ archiveId, entry, label, children }: { archiveId: number; entry: number; label: string; /** Shown first beside the picture: what the item is, and what is done with it. */ children?: ReactNode }) {
  const [info, setInfo] = useState<ModelInfo | null>(null), [buffers, setBuffers] = useState<MeshBuffers[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null), [large, setLarge] = useState<number | null>(null);
  useEffect(() => {
    let live = true, id: number | null = null;
    setInfo(null);
    setBuffers(null);
    setProblem(null);
    setLarge(null);
    modelsApi.open(archiveId, entry).then(async (o) => {
      id = o.info.modelId;
      if (!live) return void api.modelClose(id).catch(() => undefined);
      const first = await api.modelFrame(id, null);
      if (live) (setInfo(o.info), setBuffers(first));
    }).catch((e: unknown) => live && setProblem(errorMessage(e)));
    return () => {
      live = false;
      if (id !== null) void api.modelClose(id).catch(() => undefined);
    };
  }, [archiveId, entry]);

  const { of, textures } = useTextures(info);
  /** A moving model is shown where its first frame was, unless its travel is asked for (previewFrames.ts). */
  const [inView, setInView] = useState(true);
  const home = useRef<{ of: ModelInfo; at: [number, number, number] | null } | null>(null);
  const shownBuffers = useMemo(() => {
    if (!info || !buffers) return null;
    // The first frame read for this model is its home.
    if (home.current?.of !== info) home.current = { of: info, at: middleOf(buffers) };
    return inView && home.current.at ? keptAt(buffers, home.current.at) : buffers;
  }, [info, buffers, inView]);
  const meshes = useMemo(() => (info && shownBuffers ? viewMeshes(info, shownBuffers as MeshBuffers[], of === info ? textures : {}) : []), [info, shownBuffers, of, textures]);
  const frames = info?.morph?.frameCount ?? 0, frameSeconds = info?.morph && info.morph.frameMilliseconds > 0 ? info.morph.frameMilliseconds / 1000 : FRAME;
  const drawn = useRef<number | null>(null);
  useEffect(() => void (drawn.current = null), [info]);
  /** The model at time `at` of its frames: the stored frame of that time, read from the file. */
  const drawFrame = async (at: number, live: () => boolean) => {
    const id = info?.modelId, f = frameAt(at, frames, frameSeconds);
    if (id !== undefined && f !== drawn.current) {
      await modelsApi.frame(id, f);
      const next = await api.modelFrame(id, null);
      if (live()) (setBuffers(next), (drawn.current = f));
    }
    return frames * frameSeconds;
  };
  const triangles = buffers?.reduce((n, b) => n + b.indices.length / 3, 0) ?? 0;

  if (problem)
    return (
      <div className="flex min-h-0 flex-1 flex-col gap-1.5 overflow-y-auto">
        {children}
        <p role="note" className="text-xs text-warn">{label} could not be opened: {problem}</p>
      </div>
    );
  return (
    <div className="flex min-h-0 flex-1 gap-2" aria-label={`Preview of ${label}`} role="group">
      {/* The picture beside what is known of it: the dock is wide and low. */}
      <div className="flex min-h-0 w-[14.5rem] shrink-0 flex-col gap-1">
        <div className="relative min-h-32 flex-1 overflow-hidden rounded-xs border border-line">
          {info && buffers ? <ModelViewport meshes={meshes} options={OPTIONS} fitKey={`${archiveId}:${entry}`} /> : <p className="p-2 text-2xs text-text-2">Opening {label}…</p>}
        </div>
        {info && frames > 1 && (
          <div title={`${frames} stored frames, ${Math.round(frameSeconds * 1000)} ms each`} className="flex flex-wrap items-center gap-x-2">
            <ClipBar of={`${archiveId}:${entry}`} draw={drawFrame} frame={frameSeconds} />
            <label className="flex items-center gap-1 text-2xs text-text-2" title="A moving model's frames carry it over the map. Kept in view, each frame is shown where the first one was, so its own movement is seen; off, it travels as the file has it and may leave the picture">
              <input type="checkbox" checked={inView} onChange={(e) => setInView(e.target.checked)} />
              Keep it in view
            </label>
          </div>
        )}
      </div>
      <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-1.5 overflow-x-hidden overflow-y-auto">
      {children}
      {info && (
        <p className="text-2xs text-text-2">
          {formatCount(info.meshes.length)} {info.meshes.length === 1 ? "part" : "parts"}, {formatCount(triangles)} triangles{frames > 1 ? `, ${frames} frames` : ", it does not move"}. Drag turns it; the wheel zooms.
        </p>
      )}
      {info && info.textures.length > 0 && (
        <ul aria-label="Its textures" className="flex flex-wrap gap-1.5">
          {info.textures.map((t, slot) => {
            const picture = of === info ? textures[slot] : undefined, big = large === slot;
            return (
              <li key={slot} className="flex flex-col items-start gap-0.5">
                {picture ? (
                  <button type="button" aria-pressed={big} title={`${t.name}: ${picture.width} × ${picture.height}${picture.alpha ? ", with see-through parts" : ""}. Click to ${big ? "make it small" : "enlarge it"}`} onClick={() => setLarge(big ? null : slot)}>
                    <TexturePicture texture={picture} size={big ? LARGE : SMALL} />
                  </button>
                ) : (
                  <span className="grid size-16 place-items-center rounded-xs border border-line text-center text-2xs text-warn" title={t.problem ?? undefined}>{t.resolved ? "…" : "not in the client"}</span>
                )}
                <span className="max-w-24 truncate text-2xs text-text-2" title={t.name}>{t.name}</span>
              </li>
            );
          })}
        </ul>
      )}
      </div>
    </div>
  );
}
