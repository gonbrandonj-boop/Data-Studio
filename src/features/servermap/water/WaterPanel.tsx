// The map tab's Water and environment window: what the game loads from the map's files (its water layout and that
// layout's tile size, colour, frame time and frames, the fog's colour, the sky and the two cloud sheets), each change
// an edit of the tab's client draft, and, apart from those, the editor's own preview (useWater.ts), which is saved in
// no file. A setting of one map's water never changes a layout other maps name: the map gets a layout of its own,
// written when the map is saved (src-tauri legacy/map_edit_water.rs). Loaded when it opens (MapPage).

import { useEffect, useRef, useState, type ReactNode } from "react";
import { formatCount } from "../../../lib/format";
import type { MapDraft, MapOp } from "../../../lib/legacy/mapEditApi";
import type { Picture } from "../../../lib/legacy/waterApi.ts";
import { colourHex, type WaterShown } from "../../../lib/legacy/waterOp.ts";
import { Button, Switch, TextInput } from "../../../components/ui/primitives";
import type { WorldDoc } from "../../world/mapModel";
import { Float } from "../../workspace/Floating";
import { useShared } from "../../workspace/shared";
import { fogWhy, setOp, skyOp } from "../atmosphere/atmosphere";
import { NumberCell } from "../atmosphere/NumberCell";
import { TextCell } from "./TextCell";
import {
  colourBytes, colourTyped, cssOf, fogColourOp, frameAdded, frameNamed, frameNameWhy, FRAMES_MOST, GAME_FOG, hexOf, INTERVAL_SPEED, intervalWhy, lastFrameGone, layoutOp, nameAsRead, setWords, SKY_FOLDER,
  stepsARepeat, tileWhy, WATER_FOLDER, WATER_HEIGHT, waterColour, waterSetOp, type FogShown,
} from "./water.ts";
import type { WaterState } from "./useWater";

const SKY = ["Sky dome", "Lower cloud sheet", "Upper cloud sheet"];
const NONE = "";
const selectClass = "h-7 min-w-0 flex-1 rounded-sm border border-line-strong bg-bg-2 px-1 text-xs text-text-0 focus:border-gold/70 focus:outline-none disabled:opacity-50";
/** A thumbnail's side on the screen. */
const THUMB = 40;

export interface WaterPanelProps {
  number: number;
  /** The map's .wld with the tab's edits. */
  doc: WorldDoc;
  draft: MapDraft | null;
  /** The SHA-256 the file was read with. */
  read: string;
  water: WaterState;
  /** One edit of the tab's client draft, in turn after the others; a refusal is said with `about` before it. */
  edit: (next: (d: MapDraft) => MapDraft, about: string) => Promise<boolean>;
  /** The key the workspace's menus open it by. */
  tool?: string;
}

function Section({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-1.5 border-t border-line pt-2">
      <h3 className="text-2xs font-semibold text-text-2" title={hint}>{title}</h3>
      {children}
    </section>
  );
}

/** A picture of the client, small. */
function Thumb({ picture, label }: { picture: Picture | null; label: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = canvas.current, ctx = c?.getContext("2d");
    if (!c || !ctx || !picture) return;
    [c.width, c.height] = [picture.width, picture.height];
    ctx.putImageData(new ImageData(new Uint8ClampedArray(picture.rgba), picture.width, picture.height), 0, 0);
  }, [picture]);
  const style = { width: THUMB, height: THUMB };
  return picture ? <canvas ref={canvas} role="img" aria-label={label} title={label} style={style} className="shrink-0 rounded-sm border border-line bg-bg-0 object-cover" /> : <span role="img" aria-label={`${label}: not in the client`} title={`${label}: not in the client`} style={style} className="grid shrink-0 place-items-center rounded-sm border border-dashed border-line text-2xs text-text-2">none</span>;
}

/** A name of the map, chosen among the client's files; one the client does not have stays listed, and says why. */
function FileSelect({ label, value, files, disabled, none, unknown = "not in the client", onCommit }: { label: string; value: string; files: string[]; disabled: boolean; none: string; unknown?: string; onCommit: (v: string) => void }) {
  const known = files.some((f) => f.toLowerCase() === value.toLowerCase());
  return (
    <select aria-label={label} className={selectClass} disabled={disabled} value={known ? files.find((f) => f.toLowerCase() === value.toLowerCase()) : value} onChange={(e) => e.target.value !== value && onCommit(e.target.value)}>
      <option value={NONE}>{none}</option>
      {value && !known && <option value={value}>{`${value} (${unknown})`}</option>}
      {files.map((f) => <option key={f} value={f}>{f}</option>)}
    </select>
  );
}

/** One setting of the layout handed on as an edit; false when there is no layout to set it in. `then` is told
 *  whether the edit was kept, once that is known. */
type Put = (change: Partial<WaterShown>, about: string, then?: (kept: boolean) => void) => boolean;
/** An edit of the tab handed on; the answer is whether it was kept. */
type Commit = (op: MapOp, about: string) => Promise<boolean>;

/** The layout's frames in order: each named in place, the last taken away, one added after the last. Each is one
 *  edit of the tab. */
function Frames({ frames, pictures, off, put, say }: { frames: string[]; pictures: (Picture | null)[] | null; off: boolean; put: Put; say: (why: string | null) => void }) {
  const [next, setNext] = useState("");
  const kept = (name: string) => {
    const no = frameNameWhy(name);
    say(no ? `"${name}" is not kept: ${no}.` : null);
    return !no;
  };
  const add = () => {
    if (frames.length >= FRAMES_MOST) return say(`A layout holds at most ${formatCount(FRAMES_MOST)} frames: none was added.`);
    // The name leaves the field only once its frame is kept: a refused one stays to be put right.
    const name = next;
    if (kept(name)) put({ frames: frameAdded(frames, name) }, "The frame was not added: ", (ok) => ok && setNext((now) => (now === name ? "" : now)));
  };
  return (
    <>
      <ol className="flex max-h-56 flex-col gap-1 overflow-y-auto pr-1" aria-label="The water's frames">
        {frames.map((name, i) => (
          <li key={i} className="flex items-center gap-2">
            <span className="w-5 shrink-0 text-right font-mono text-text-2">{i + 1}</span>
            <Thumb picture={pictures?.[i] ?? null} label={`Frame ${i + 1}: ${nameAsRead(name) || "no texture"}`} />
            <TextCell label={`Texture of frame ${i + 1}`} value={name} disabled={off} placeholder="(no texture)" onCommit={(v) => kept(v) && put({ frames: frameNamed(frames, i, v) }, `Frame ${i + 1} was not named again: `)} />
            {nameAsRead(name) !== name && <span className="shrink-0 text-2xs text-text-2" title="The game reads the last three characters of a frame's name as dds, whatever is written">read as {nameAsRead(name)}</span>}
            {i === frames.length - 1 && (
              <Button className="h-7 px-2 text-xs" disabled={off} title="Takes the last frame out of the layout; the frames before it stay as they are" onClick={() => (say(null), put({ frames: lastFrameGone(frames) }, "The last frame was not taken away: "))}>
                Take away
              </Button>
            )}
          </li>
        ))}
      </ol>
      <div className="flex items-center gap-2">
        <TextInput aria-label="Texture of a new frame" title="Texture of a new frame" value={next} disabled={off} spellCheck={false} placeholder="texture.dds" className="h-7 min-w-0 flex-1 font-mono text-xs" onChange={(e) => setNext(e.target.value)} onKeyDown={(e) => e.key === "Enter" && next !== "" && add()} />
        <Button className="h-7 px-2 text-xs" disabled={off || next === ""} title="Adds a frame with this texture after the layout's last; no frame before it moves" onClick={add}>
          Add after the last
        </Button>
      </div>
    </>
  );
}

function Water({ p, off, commit }: { p: WaterPanelProps; off: boolean; commit: Commit }) {
  const { water: w, doc } = p, { named, info, settings } = w;
  const [why, setWhy] = useState<string | null>(null);
  if (!w.field) return <p>A dungeon's file names no water layout, and the game draws no water in one.</p>;
  const pending = named.origin !== null, shared = info?.sharedBy ?? [], own = pending || !!info?.own;
  // A setting of the layout that is the map's own already: written into it, with no copy made.
  const again = pending && named.origin?.toLowerCase() === named.name.toLowerCase();
  const to = pending ? named.name : (info?.to ?? "");
  // One setting, with every setting the tab's edits made before it, as one edit.
  const put: Put = (change, about, then) => {
    if (!settings || !named.name || !to) return false;
    void commit(waterSetOp(named, to, settings, change), about).then(then);
    return true;
  };
  const setTile = (tile: number) => {
    const no = tileWhy(tile);
    setWhy(no ? `${tile} is not kept: ${no}.` : null);
    return !no && put({ tile }, "The water's tile size was not changed: ");
  };
  const setColour = (text: string) => {
    const color = colourTyped(text);
    setWhy(color === null ? `"${text}" is not kept: a colour is typed as its four bytes, two hex digits each.` : null);
    // The colour the layout holds, typed another way, is kept as it is: nothing is refused.
    if (color !== null && color === settings?.color) return true;
    return color !== null && put({ color }, "The water's colour was not changed: ");
  };
  const setTime = (interval: number) => {
    const no = intervalWhy(interval);
    setWhy(no ? `${interval} is not kept: ${no}.` : null);
    return !no && put({ interval }, "The water's frame time was not changed: ");
  };
  const colour = settings ? waterColour(settings.color) : null;
  const each = w.tile ? stepsARepeat(doc.extent, w.tile) : 0;
  return (
    <>
      <label className="flex items-center gap-2">
        <span className="w-20 shrink-0">Layout</span>
        <FileSelect label="Water layout" value={named.name} files={info?.layouts ?? []} disabled={off || !info} none="(no water)" unknown={pending && !again ? "made when the map is saved" : undefined} onCommit={(name) => commit(layoutOp(name), "The water layout was not changed: ")} />
      </label>
      {!named.name && <p className="text-text-2">This map names no water layout: the game draws no water on it.</p>}
      {named.name && (
        <p data-selectable role="status">
          {again
            ? `${named.name} is this map's own layout: when the map is saved it is given ${setWords(named)}, and nothing else in it is changed. No other map names it.`
            : pending
            ? `${named.name} is this map's own layout, made when the map is saved: a copy of ${named.origin} with ${setWords(named)}. ${named.origin} itself is not changed${shared.length ? `, and the ${formatCount(shared.length)} other map${shared.length === 1 ? "" : "s"} that name it keep it` : ""}.`
            : !info
              ? w.reading ? "Reading the layout…" : ""
              : own
                ? `${named.name} is this map's own layout${info.staged ? ", in the change list" : ""}: no other map names it.`
                : shared.length
                  ? `${formatCount(shared.length)} other map${shared.length === 1 ? "" : "s"} name${shared.length === 1 ? "s" : ""} ${named.name} too: ${shared.join(", ")}.`
                  : `No other map names ${named.name}, but it is not this map's own by its name.`}
        </p>
      )}
      {w.problem && <p role="alert" className="text-danger">{w.problem}</p>}
      {info?.problem && <p role="alert" className="text-danger">{info.problem}.</p>}
      {named.name && info && !info.problem && settings && (
        <>
          <label className="flex items-center gap-2">
            <span className="w-20 shrink-0">Tile size</span>
            <NumberCell label="Water tile size" value={w.tile} disabled={off || !to} onCommit={setTile} className="h-7 w-24 font-mono text-xs" />
            <span className="text-text-2">steps</span>
          </label>
          {each > 0 && <p className="text-2xs text-text-2">One repeat of the texture covers {each.toFixed(2)} steps on this map.</p>}
          <div className="flex items-center gap-2">
            <span className="w-20 shrink-0" title="The colour's four bytes as the file holds them, the lowest first. Read as one number they are 0xAARRGGBB, which the game gives each corner of the water as its diffuse colour (Episode 6's Game.exe, 0x5d70e2, as water.ts cites it): blue, green, red, then how solid the water is.">Colour</span>
            {colour && <span role="img" aria-label="Water colour" className="h-5 w-8 shrink-0 rounded-sm border border-line" style={{ background: cssOf(colour.rgb), opacity: Math.max(0.15, colour.alpha) }} />}
            <TextCell label="Water colour, its four bytes as the file holds them" value={colourBytes(settings.color)} disabled={off || !to} onCommit={setColour} className="h-7 w-28 font-mono text-xs" />
            <span className="font-mono text-text-2" data-selectable>{colour ? `${colourHex(settings.color)}, ${Math.round(colour.alpha * 100)}% solid` : ""}</span>
          </div>
          <label className="flex items-center gap-2">
            <span className="w-20 shrink-0">Frame time</span>
            <NumberCell label="Water frame time" value={settings.interval} disabled={off || !to} onCommit={setTime} className="h-7 w-24 font-mono text-xs" />
            <span className="text-text-2">{`a frame is shown ${(Math.max(1, settings.interval) / INTERVAL_SPEED).toFixed(1)} ms`}</span>
          </label>
          <div className="flex items-center gap-2">
            <span className="w-20 shrink-0">Frames</span>
            <span data-selectable>{formatCount(settings.frames.length)}</span>
          </div>
          <Frames frames={settings.frames} pictures={w.frames} off={off || !to} put={put} say={setWhy} />
          {why && <p role="alert" className="text-warn">{why}</p>}
          <p className="text-2xs text-text-2">
            {own
              ? `A setting here is written into ${to}, this map's own: only the bytes of what is set, when the map is saved.`
              : `A setting here is never written into ${named.name}: the map gets a layout of its own, ${to}, a copy with only what is set here changed, and names it instead. Both are saved as one change.`}
            {" "}A frame's texture is a file of the client's {WATER_FOLDER} folder, and the game reads the last three characters of its name as dds. A frame time of 0 or less and a name that fills all 256 bytes of its place are not written: what the game does with them is not known.
          </p>
        </>
      )}
      <div className="flex items-center gap-2">
        <span className="w-20 shrink-0">Height</span>
        <span className="font-mono" data-selectable>{WATER_HEIGHT}</span>
        <span className="text-text-2">fixed by the game</span>
      </div>
      <p className="text-2xs text-text-2">The game draws every map's water at height 0: no file holds a height, so there is none to set. What is under water is the ground below 0, which the Terrain window shapes.</p>
    </>
  );
}

/** A colour picked: shown while the picker is dragged, and handed on once, when the picker is left with another
 *  colour than the map's (the browser's `change`, which React's own onChange is not). */
function ColourCell({ label, hex, disabled, onCommit }: { label: string; hex: number | null; disabled: boolean; onCommit: (hex: number) => void }) {
  const [picked, setPicked] = useState<string | null>(null);
  const field = useRef<HTMLInputElement>(null), state = useRef({ hex, onCommit });
  state.current = { hex, onCommit };
  // The map's colour again once an edit has ended: a colour that was refused does not stay in the swatch.
  useEffect(() => {
    if (!disabled) setPicked(null);
  }, [hex, disabled]);
  useEffect(() => {
    const el = field.current;
    if (!el) return;
    const done = () => {
      const v = hexOf(el.value);
      if (v !== null && v !== state.current.hex) state.current.onCommit(v);
      else setPicked(null);
    };
    el.addEventListener("change", done);
    return () => el.removeEventListener("change", done);
  }, []);
  return <input ref={field} type="color" aria-label={label} disabled={disabled || hex === null} value={picked ?? cssOf(hex ?? 0)} className="h-7 w-10 shrink-0 cursor-pointer rounded-sm border border-line-strong bg-bg-2 disabled:opacity-50" onChange={(e) => setPicked(e.target.value)} />;
}

function Loaded({ p, off, commit }: { p: WaterPanelProps; off: boolean; commit: Commit }) {
  const { doc, water: w } = p, skies = w.info?.skies ?? [];
  const hex = w.fogColour;
  // Until the client answers, the names the file was read with stand.
  const held = doc.skyClouds.length > 0 && w.info?.skyNames !== false;
  const stored = fogWhy(doc.fogStart, doc.fogEnd);
  return (
    <>
      <label className="flex items-center gap-2">
        <span className="w-28 shrink-0">Fog colour</span>
        <ColourCell label="Fog colour" hex={hex} disabled={off} onCommit={(v) => commit(fogColourOp(v), "The fog's colour was not changed: ")} />
        <span className="font-mono" data-selectable>{hex === null ? "none in the file" : `${(hex >> 16) & 0xff}, ${(hex >> 8) & 0xff}, ${hex & 0xff}`}</span>
      </label>
      <p className="text-2xs text-text-2">The third of the file's three colours: Episode 6's game fogs the map in it. The first two ({doc.colors.slice(0, 2).map((c) => `${c.x}, ${c.y}, ${c.z}`).join(" and ")}) are read by the game and used by nothing it draws, so they are shown and not edited. Episode 8 takes its colours from the map's .env.</p>
      {!held && <p data-selectable>This dungeon's file holds no sky names (they would follow its fog, and none is ever added to a file), so it names no sky.</p>}
      {held && doc.skyClouds.map((name, i) => (
        <label key={i} className="flex items-center gap-2">
          <span className="w-28 shrink-0">{SKY[i] ?? `Sky ${i + 1}`}</span>
          <FileSelect label={SKY[i] ?? `Sky ${i + 1}`} value={name} files={skies} disabled={off || !w.info} none="(none)" onCommit={(v) => commit(skyOp(i, v), "The sky was not changed: ")} />
          <Thumb picture={w.sky?.[i] ?? null} label={name || "none"} />
        </label>
      ))}
      {held && <p className="text-2xs text-text-2">Each is a file of the client's {SKY_FOLDER} folder. Without a dome the game draws no sky; the cloud sheets hang at heights 1000 and 1100.</p>}
      <div className="flex items-center gap-2">
        <span className="w-28 shrink-0">Fog in the file</span>
        <NumberCell label="Fog start in the file" value={doc.fogStart} disabled={off} onCommit={(v) => void commit(setOp("fog", 0, "start", v), "The fog's start was not changed: ")} />
        <span>to</span>
        <NumberCell label="Fog end in the file" value={doc.fogEnd} disabled={off} onCommit={(v) => void commit(setOp("fog", 0, "end", v), "The fog's end was not changed: ")} />
      </div>
      <p className="text-2xs text-text-2">
        The file holds these two distances, and Episode 6's game reads them and uses neither: how far its fog starts and ends is the player's own setting (150 to 200, 200 to 300 or 200 to 400 steps), the same on every map. They are written as typed{stored ? `; as they are, they are no fog (${stored})` : ""}.
      </p>
    </>
  );
}

function Preview({ w }: { w: WaterState }) {
  const { shown, set } = w;
  return (
    <>
      <Switch on={shown.water} onChange={(on) => set({ water: on })} title="Draws the map's water in the Studio picture, or leaves it out to see the ground under it">Show the water</Switch>
      <Switch on={shown.animate} onChange={(on) => set({ animate: on })} title="Shows the layout's frames in turn, each for half its interval as the game does; off: its first frame">Play the water's frames</Switch>
      <Switch on={shown.sky} onChange={(on) => set({ sky: on })} title="Draws the map's sky dome and cloud sheets around the camera in the Studio picture">Draw the sky and clouds</Switch>
      <label className="flex items-center gap-2">
        <span className="w-28 shrink-0">Fog drawn</span>
        <select aria-label="Fog drawn" className={selectClass} value={shown.fog} onChange={(e) => set({ fog: e.target.value as FogShown })}>
          <option value="off">None: the whole map is seen</option>
          {GAME_FOG.map((g) => <option key={g.key} value={g.key}>{g.label}</option>)}
          <option value="file">The file's own two distances</option>
        </select>
      </label>
      {shown.fog !== "off" && !w.fog && <p role="note" className="text-warn">The file's two distances are no fog, so none is drawn.</p>}
      <p className="text-2xs text-text-2">
        The fog is measured from the camera, in the map's fog colour: walk on the ground to see it as a player does. The sky's dome is drawn on a plain half sphere, the cloud sheets stay over the camera and the empty picture past the map's edge takes the fog's colour: those three are this preview's own doing. The Game picture has its own light and time of day.
      </p>
    </>
  );
}

export default function WaterPanel(p: WaterPanelProps) {
  const [open] = useShared(p.tool, false);
  const [busy, setBusy] = useState(0);
  if (!open) return null;
  const stale = !!p.draft?.base && p.draft.base !== p.read;
  const commit: Commit = (op, about) => {
    setBusy((n) => n + 1);
    return p.edit((d) => ({ ...d, ops: [...d.ops, op] }), about).then(
      (kept) => kept,
      () => false,
    ).finally(() => setBusy((n) => n - 1));
  };
  const off = busy > 0 || stale, missing = p.water.missing;
  return (
    <Float tool={p.tool} title={`Water and environment · world\\${p.number}.wld`}>
      <div className="flex w-96 flex-col gap-2 p-2 text-xs text-text-1">
        {stale && <p role="note" className="text-warn">The tab's edits began on another reading of this file: nothing is edited here until they are saved or taken back.</p>}
        <Section title="Water · loaded by the game" hint={`The layout is a file of the client's ${WATER_FOLDER} folder, named by the map`}>
          <Water p={p} off={off} commit={commit} />
        </Section>
        <Section title="Fog, sky and clouds · loaded by the game">
          <Loaded p={p} off={off} commit={commit} />
        </Section>
        <Section title="Preview · the editor's own, saved in no file">
          <Preview w={p.water} />
        </Section>
        {missing.length > 0 && (
          <Section title={`Not drawn (${formatCount(missing.length)})`}>
            <ul className="list-disc pl-4 text-2xs text-warn" data-selectable>
              {missing.map((m) => <li key={m}>{m}</li>)}
            </ul>
          </Section>
        )}
      </div>
    </Float>
  );
}
