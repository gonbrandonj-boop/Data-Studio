// The ground's palette on the Terrain panel: the client's eight slots, each with its texture's picture, its tile size,
// how much of the field has a coverage texture for it, and whether it is drawn and may be painted; a slot is given a
// texture of the client's Terrain\detail folder (added or replaced), its tile size changed, or its texture taken out.
// Below it, what the paint tool does with the chosen slot: paint, erase or smooth its coverage at an opacity, only on
// the slopes and heights asked for, over the whole map at once; the slot's coverage shown in place of the ground; and
// the ground baked to a picture. The client draws slots 1 to 8 and no more (FORMAT_SPEC.md): no ninth is offered.

import { useEffect, useMemo, useRef, useState } from "react";
import { Eye, EyeOff, Lock, Unlock } from "lucide-react";
import { errorMessage } from "../../../lib/api";
import { coverApi, SLOTS, type SlotLayer } from "../../../lib/legacy/coverApi.ts";
import { folderOf } from "../../../lib/legacy/mapEditApi";
import type { GroundSlot } from "../../../lib/legacy/mapsApi";
import { legacyApi } from "../../../lib/legacy/openApi";
import { Button, cx, Switch } from "../../../components/ui/primitives";
import type { CoverGround } from "../coverGround";
import { tilesWith } from "./cover";
import type { TerrainSettings, useTerrain } from "./useTerrain";

type Picture = GroundSlot["picture"];
type Layers = SlotLayer[];
/** The game's repeat for a slot that names none (legacy_map_draw.rs DEFAULT_TILE). */
const DEFAULT_TILE = 8;
const tileOf = (l: Layers[number] | undefined) => (l && l.tileSize > 0 ? l.tileSize : DEFAULT_TILE);
/** Where the client keeps the detail textures a slot names (legacy_map_draw.rs `detail_entry`). */
const DETAIL_FOLDERS = ["Terrain\\detail", "data\\Terrain\\detail"];
/** The sides a bake is offered at, in pixels. */
const BAKES = [512, 1024, 2048];

/** Each slot's picture as the client draws the texture the slot names with the tab's edits; null where it draws none.
 *  The 3D ground is given the same pictures and tile sizes, so a slot's new texture is seen at once. */
export function useSlotPictures(archiveId: number, layers: Layers, cover: CoverGround | null, draw: () => void): { pictures: Picture[]; problem: string | null } {
  const names = layers.slice(0, SLOTS).map((l) => l.texture), key = names.join("|");
  const [read, setRead] = useState<{ archiveId: number; key: string; pictures: Picture[] } | null>(null);
  const mine = read !== null && read.archiveId === archiveId && read.key === key; // never another client's pictures
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    coverApi.details(archiveId, names).then(
      (r) => live && (setRead({ archiveId, key, pictures: r.pictures }), setProblem(null)),
      (e: unknown) => live && setProblem(`The slots' textures cannot be read: ${errorMessage(e)}`),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [archiveId, key]);
  const shown = useRef(new WeakMap<CoverGround, string[]>());
  const tiles = layers.slice(0, SLOTS).map(tileOf).join("|");
  useEffect(() => {
    if (!cover || !read || !mine) return;
    const was = shown.current.get(cover) ?? [], now: string[] = [];
    let changed = false;
    for (let i = 0; i < SLOTS; i++) {
      const picture = read.pictures[i] ?? null, tile = tileOf(layers[i]);
      now.push(`${archiveId}|${names[i] ?? ""}|${tile}|${picture ? 1 : 0}`);
      if (was[i] === now[i]) continue;
      cover.slot(i, picture, tile, true);
      changed = true;
    }
    if (changed) cover.regrid(); // once for all the slots given
    shown.current.set(cover, now);
    draw();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cover, read, mine, tiles]);
  return { pictures: read && mine ? read.pictures : [], problem };
}

/** A slot's texture, small. */
export function SlotPicture({ picture }: { picture: Picture | undefined }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = ref.current, g = c?.getContext("2d");
    if (!c || !g) return;
    g.clearRect(0, 0, c.width, c.height);
    if (!picture) return;
    const source = document.createElement("canvas");
    [source.width, source.height] = [picture.width, picture.height];
    source.getContext("2d")?.putImageData(new ImageData(new Uint8ClampedArray(picture.rgba), picture.width, picture.height), 0, 0);
    g.drawImage(source, 0, 0, c.width, c.height);
  }, [picture]);
  return <canvas ref={ref} width={40} height={40} aria-hidden className="size-10 shrink-0 rounded-xs border border-line bg-bg-3" />;
}

/** The client's detail textures a slot can name, by file name. */
async function detailFiles(archiveId: number): Promise<string[]> {
  const nodes = await legacyApi.tree(archiveId);
  const at = DETAIL_FOLDERS.map((f) => folderOf(nodes, f)).find((f) => f !== null) ?? null;
  if (at === null) return [];
  const rows = await legacyApi.folder(archiveId, at);
  return rows.filter((r) => !r.mark && /\.dds$/i.test(r.name)).map((r) => r.name).sort((a, b) => a.localeCompare(b));
}

/** `file` as a slot names it: the map's own slots name a texture by its file's name with another ending (the client
 *  reads the .dds of that name), so a new one is named the way the map's others are. */
function namedAs(file: string, layers: Layers): string {
  const like = layers.find((l) => l.texture.includes("."))?.texture, ending = like ? like.slice(like.lastIndexOf(".") + 1) : "tga";
  return `${file.slice(0, file.lastIndexOf("."))}.${ending}`;
}

const flipped = (list: readonly boolean[], k: number) => Array.from({ length: SLOTS }, (_, i) => (i === k ? !list[i] : !!list[i]));

function Pick({ archiveId, onPick, onClose }: { archiveId: number; onPick: (file: string) => void; onClose: () => void }) {
  const [files, setFiles] = useState<string[] | null>(null), [find, setFind] = useState(""), [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    detailFiles(archiveId).then((f) => live && setFiles(f), (e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [archiveId]);
  const fits = (files ?? []).filter((f) => f.toLowerCase().includes(find.trim().toLowerCase()));
  return (
    <div role="group" aria-label="The client's detail textures" className="flex flex-col gap-1 rounded-xs border border-line p-1">
      <div className="flex items-center gap-1">
        <input autoFocus type="search" value={find} onChange={(e) => setFind(e.target.value)} placeholder="Find a texture" aria-label="Find a texture" className="h-6 min-w-0 flex-1 rounded-xs border border-line bg-bg-2 px-1" />
        <Button tone="ghost" onClick={onClose}>Cancel</Button>
      </div>
      {problem && <p role="alert" className="text-warn">The client's Terrain\detail folder cannot be listed: {problem}</p>}
      {files && !files.length && <p role="status">This client has no Terrain\detail folder with textures: a slot has nothing to name.</p>}
      <ul className="max-h-36 overflow-y-auto">
        {fits.map((f) => (
          <li key={f}>
            <button type="button" onClick={() => onPick(f)} className="w-full truncate rounded-xs px-1 text-left font-mono text-2xs hover:bg-bg-3">{f}</button>
          </li>
        ))}
      </ul>
      {files && <p role="status" className="text-text-2">{fits.length} of {files.length} textures of Terrain\detail</p>}
    </div>
  );
}

/** A slot's tile size, typed: kept on Enter or on leaving the field. */
function Tile({ value, keep }: { value: number; keep: (tile: number) => void }) {
  const [text, setText] = useState<string | null>(null);
  const done = () => {
    const tile = Number(text);
    if (text !== null && Number.isFinite(tile) && tile > 0 && tile !== value) keep(tile);
    setText(null);
  };
  return (
    <label className="flex items-center gap-1" title="The game units one repeat of the texture covers">
      Tile size
      <input type="number" min={0.25} step={0.5} value={text ?? value} aria-label="Tile size" onChange={(e) => setText(e.target.value)} onBlur={done} onKeyDown={(e) => (e.key === "Enter" ? done() : e.key === "Escape" && setText(null))} className="h-6 w-16 rounded-xs border border-line bg-bg-2 px-1 font-mono" />
    </label>
  );
}

function Limits({ label, on, low, high, unit, set }: { label: string; on: boolean; low: number; high: number; unit: string; set: (on: boolean, low: number, high: number) => void }) {
  const field = (which: string, value: number, keep: (v: number) => void) => (
    <input type="number" step={1} value={value} disabled={!on} aria-label={`${label}: ${which}`} onChange={(e) => Number.isFinite(e.target.valueAsNumber) && keep(e.target.valueAsNumber)} className="h-6 w-16 rounded-xs border border-line bg-bg-2 px-1 font-mono disabled:opacity-40" />
  );
  return (
    <div className="flex flex-wrap items-center gap-1">
      <Switch on={on} onChange={(v) => set(v, low, high)}>{label}</Switch>
      {field("from", low, (v) => set(on, v, high))}
      <span>to</span>
      {field("to", high, (v) => set(on, low, v))}
      <span className="text-text-2">{unit}</span>
    </div>
  );
}

export interface PaletteProps {
  t: ReturnType<typeof useTerrain>;
  layers: Layers;
  pictures: Picture[];
  archiveId: number;
  /** The tab's edits so far: the counts of the slot grid are worked out again when it changes. */
  edits: number;
  /** The page is a .wld file's own, which reads no coverage: only the map's tab paints it. */
  fileOnly: boolean;
}

export function LayerPalette({ t, layers, pictures, archiveId, edits, fileOnly }: PaletteProps) {
  const s = t.s, cover = t.cover, chosen = s.slot;
  const [picking, setPicking] = useState<number | null>(null);
  const [bakeSide, setBakeSide] = useState(1024), [lit, setLit] = useState(true), [baking, setBaking] = useState(false);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const named = useMemo(() => t.named(), [edits, chosen, t.tool, t.groundTick]);
  const tiles = cover ? cover.field.n * cover.field.n : 0;
  const name = (k: number) => `Slot ${k + 1}${layers[k]?.texture ? `: ${layers[k]!.texture}` : ""}`;
  /** Whether slot `k` can be given a texture now: it has a record, or it is the next to add. */
  const settable = (k: number) => k <= layers.length;
  const layer = layers[chosen], hasTexture = !!layer?.texture, files = cover ? tilesWith(cover.field, chosen) : 0;
  const set = (part: Partial<TerrainSettings>) => t.set(part);
  const modes: [TerrainSettings["paintAs"], string, string][] = [
    ["paint", "Paint", "Brings the slot's coverage to the opacity under the brush"],
    ["erase", "Erase", "Takes the opacity's share of the slot's coverage away"],
    ["smooth", "Smooth", "Evens the slot's coverage out"],
    ["grid", "Slot grid", "Sets the map's own slot grid: which slots the game draws in each 32-unit patch"],
  ];
  const bake = async () => {
    setBaking(true);
    await t.bake(bakeSide, lit).finally(() => setBaking(false));
  };
  return (
    <div role="group" aria-label="Ground slots" className="flex flex-col gap-1">
      <ul role="radiogroup" aria-label="Ground slot" className="flex flex-col gap-0.5">
        {Array.from({ length: SLOTS }, (_, k) => {
          const l = layers[k], on = chosen === k, with_ = cover ? tilesWith(cover.field, k) : 0;
          return (
            <li key={k} className={cx("flex items-center gap-1 rounded-xs border p-0.5", on ? "border-gold" : "border-transparent")}>
              <button type="button" role="radio" aria-checked={on} aria-label={name(k)} title={l?.texture ? name(k) : `Slot ${k + 1} has no texture`} onClick={() => set({ slot: k })} className="flex min-w-0 flex-1 items-center gap-2 text-left">
                <SlotPicture picture={pictures[k]} />
                <span className="flex min-w-0 flex-col">
                  <span className="truncate">{k + 1}. {l?.texture || "no texture"}</span>
                  <span className="truncate text-2xs text-text-2">
                    {l?.texture ? `every ${tileOf(l)} units` : settable(k) ? "empty" : `add slot ${layers.length + 1} first`}
                    {cover && l?.texture ? `, coverage on ${with_} of ${tiles} tile${tiles === 1 ? "" : "s"}` : ""}
                  </span>
                </span>
              </button>
              {cover && (
                <button type="button" aria-pressed={!!s.hidden[k]} aria-label={`Hide slot ${k + 1}`} title={s.hidden[k] ? "Hidden in the 3D view: click to draw it" : "Drawn in the 3D view: click to hide it"} onClick={() => set({ hidden: flipped(s.hidden, k) })} className="rounded-xs p-1 hover:bg-bg-3">
                  {s.hidden[k] ? <EyeOff aria-hidden className="size-3.5 text-warn" /> : <Eye aria-hidden className="size-3.5" />}
                </button>
              )}
              <button type="button" aria-pressed={!!s.locked[k]} aria-label={`Lock slot ${k + 1}`} title={s.locked[k] ? "Locked: no stroke changes this slot. Click to unlock" : "Click to lock: no stroke changes this slot"} onClick={() => set({ locked: flipped(s.locked, k) })} className="rounded-xs p-1 hover:bg-bg-3">
                {s.locked[k] ? <Lock aria-hidden className="size-3.5 text-gold" /> : <Unlock aria-hidden className="size-3.5" />}
              </button>
            </li>
          );
        })}
      </ul>
      <p className="text-2xs text-text-2">The client draws ground slots 1 to 8: there is no ninth to add.</p>
      <div className="flex flex-wrap items-center gap-1">
        <Button disabled={!settable(chosen)} title={settable(chosen) ? "A texture of the client's Terrain\\detail folder" : `Slots are added in order: slot ${layers.length + 1} is the next`} onClick={() => setPicking(chosen)}>
          {hasTexture ? "Replace texture…" : "Add texture…"}
        </Button>
        {hasTexture && <Tile key={`${chosen}:${tileOf(layer)}`} value={tileOf(layer)} keep={(tile) => void t.setLayer(chosen, layer!.texture, tile)} />}
        {hasTexture && (
          <Button tone="ghost" title="Takes the slot's texture out. Refused while samples of the slot grid still name the slot, or it is the field's only one" onClick={() => void t.clearLayer(chosen)}>
            Take out
          </Button>
        )}
      </div>
      {hasTexture && <p role="status" className="text-2xs text-text-2">{name(chosen)} is named by {named[chosen]!.toLocaleString()} samples of the slot grid.</p>}
      {picking !== null && (
        <Pick archiveId={archiveId} onClose={() => setPicking(null)} onPick={(file) => (setPicking(null), void t.setLayer(picking, namedAs(file, layers), tileOf(layers[picking])))} />
      )}
      {t.tool === "paint" && (
        <>
          <div role="radiogroup" aria-label="Paint as" className="flex flex-wrap gap-0.5">
            {modes.map(([k, label, title]) => {
              const off = k !== "grid" && !files;
              return (
                <button key={k} type="button" role="radio" aria-checked={(t.coverPaint ? s.paintAs : "grid") === k} disabled={off} title={title} onClick={() => set({ paintAs: k })} className={cx("h-6 rounded-xs px-2 disabled:opacity-30", (t.coverPaint ? s.paintAs : "grid") === k ? "bg-gold text-gold-ink" : "bg-bg-2 hover:bg-bg-3")}>
                  {label}
                </button>
              );
            })}
          </div>
          {!files && fileOnly && (
            <p role="note" className="text-warn">
              This page reads the map file alone, so only its slot grid can be painted here: which slots the game draws in each 32-unit patch. A slot's coverage texture, which gives it its soft edges, is painted on the map's own tab.
            </p>
          )}
          {!files && !fileOnly && (
            <p role="note" className="text-warn">
              {cover ? `The client has no coverage texture for slot ${chosen + 1} on this field` : "The client has no coverage textures for this field"} (world\Field\&lt;map&gt;\&lt;map&gt;_&lt;row&gt;&lt;column&gt;_A&lt;slot&gt;.dds), and the studio makes none: only the map's slot grid can be painted here. The game then draws the slot whole in every 32-unit patch whose even samples name it, with no soft edge.
            </p>
          )}
          {t.coverPaint && (
            <>
              <label className="flex items-center gap-2">
                <span className="w-16 shrink-0">Opacity</span>
                <input type="range" min={0.05} max={1} step={0.05} value={s.opacity} aria-label="Opacity" onChange={(e) => set({ opacity: Number(e.target.value) })} className="w-28" />
                <span className="font-mono tabular">{Math.round(s.opacity * 100)}% ({Math.round(s.opacity * 255)} of 255)</span>
              </label>
              {s.paintAs === "paint" && <Switch on={s.above} onChange={(above) => set({ above })} title="A paint also takes the slots the game draws over this one away by as much, so it shows">Clear the slots above</Switch>}
            </>
          )}
          <Limits label="Only on slopes" on={s.bySlope} low={s.slopeLow} high={s.slopeHigh} unit="degrees" set={(bySlope, slopeLow, slopeHigh) => set({ bySlope, slopeLow, slopeHigh })} />
          <Limits label="Only at heights" on={s.byHeight} low={s.heightLow} high={s.heightHigh} unit="game units" set={(byHeight, heightLow, heightHigh) => set({ byHeight, heightLow, heightHigh })} />
          {t.coverPaint && (
            <div className="flex flex-wrap items-center gap-1">
              <Button disabled={!s.bySlope && !s.byHeight} title="Works the brush over the whole map wherever the slope and height fit, as one edit" onClick={t.fillCover}>Fill the map where they fit</Button>
            </div>
          )}
        </>
      )}
      {cover && (
        <>
          <div className="flex flex-wrap items-center gap-2">
            <Switch on={s.seeCover} onChange={(seeCover) => set({ seeCover })} title="Dark blue: none. Yellow: whole. Red: patches where the game does not draw the slot, as the slot grid does not name it there">Show the slot's coverage</Switch>
            <Switch on={s.shade} onChange={(shade) => set({ shade })} title="The game lights the ground with its baked light texture alone; this also shades it by its shape, as it is while a shaping brush is chosen">Shade by shape</Switch>
          </div>
          <div className="flex flex-wrap items-center gap-1">
            <select aria-label="Baked picture's side" value={bakeSide} onChange={(e) => setBakeSide(Number(e.target.value))} className="h-6 rounded-xs border border-line bg-bg-2 px-1">
              {BAKES.map((b) => <option key={b} value={b}>{b} pixels</option>)}
            </select>
            <Switch on={lit} onChange={setLit} title="Multiplied by the field's light textures, as the game draws it">With the light</Switch>
            <Button disabled={baking} title="The whole ground as the game blends it, as one PNG; its rows run from the map's low z, as the client's coverage textures do. Hidden slots are left out" onClick={() => void bake()}>{baking ? "Baking…" : "Bake to a picture…"}</Button>
          </div>
        </>
      )}
    </div>
  );
}
