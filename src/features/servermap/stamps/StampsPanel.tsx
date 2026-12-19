// The Stamps panel of a map's 3D page: what is chosen (clicked, or a box marked with Select) saved as a stamp of both
// halves, the client's stamps with their pictures, one put down by dragging it onto the map or in the middle of the view,
// turned by quarter turns and linked or not; the copies on this map that stay linked, each with its own changes; and a
// .glb or .obj made into a model of the client. Loaded when the 3D page has a map.

import { useEffect, useState, type RefObject } from "react";
import { Boxes, Link2, RotateCw, Trash2, Upload, X } from "lucide-react";
import type { ServerMapView } from "../../../lib/api";
import type { LinkedCopy, Stamp } from "../../../lib/legacy/stampsApi";
import type { MapRef } from "../../../lib/legacy/worldApi";
import { Button, IconButton, Switch, TextInput } from "../../../components/ui/primitives";
import type { WorldDoc } from "../../world/mapModel";
import type { ClientMap } from "../legacyGround";
import type { Layer } from "../shapes";
import type { Aimed } from "../useDrag";
import type { StageHandle } from "../MapStage";
import { mainBox } from "../splitViews.ts";
import { Float } from "../../workspace/Floating";
import { useShared } from "../../workspace/shared";
import { groundUnder } from "../tools/groundHit";
import { LINK_RULE, type OwnChange } from "./linkedRows";
import { stampPicture } from "./stampPicture";
import type { Body, Spot } from "./stampRows";
import { useStamps, type StampArgs } from "./useStamps";

/** What a stamp dragged onto the map carries. */
const DRAGGED = "application/x-studio-stamp";
const LISTS = ["Buildings", "Shapes", "Trees", "Grass"];

export interface StampsPanelProps {
  map: MapRef;
  view: ServerMapView | null;
  layers: Layer[];
  ground: ClientMap | null;
  doc: WorldDoc | null;
  read: string;
  handle: RefObject<StageHandle | null>;
  canvas: () => HTMLCanvasElement | null | undefined;
  aim: (x: { clientX: number; clientY: number; target: EventTarget | null }) => Aimed | null;
  tools: Pick<StampArgs, "picks" | "choose" | "ready" | "write">;
  say: (words: string) => void;
  announce: (words: string) => void;
  /** The key the workspace's menus open it by: its body is then a floating window, and its own button is not drawn. */
  tool?: string;
}

/** What is put down next: a stamp, or a model just imported. */
type Held = { stamp: Stamp; body: Body } | { stamp: null; body: Body; name: string };

function Copy({ copy, stamp, s }: { copy: LinkedCopy; stamp: Stamp | undefined; s: ReturnType<typeof useStamps> }) {
  const [own, setOwn] = useState<{ broken: string | null; changes: OwnChange[] } | null>(null);
  const behind = !!stamp && !copy.cut && stamp.version > copy.version;
  return (
    <li className="flex flex-col gap-1 border-t border-line pt-1">
      <div className="flex flex-wrap items-center gap-1">
        <span className="font-medium text-text-0">{stamp?.name ?? `Stamp ${copy.stamp} (taken out)`}</span>
        <span className={copy.cut ? "text-warn" : "text-text-2"}>{copy.cut ? `cut: ${copy.cut}` : `version ${copy.version}${behind ? ` of ${stamp.version}` : ""}`}</span>
      </div>
      <div className="flex flex-wrap gap-1">
        <Button onClick={() => s.select(copy)} title="Chooses the copy's rows on the map">Select</Button>
        <Button onClick={() => void s.changesOf(copy).then(setOwn)} title="The values this copy changed from what it was put down with">Own changes</Button>
        {stamp && !copy.cut && <Button onClick={() => void s.toStamp(copy, stamp)} title="Saves the stamp again as this copy is now: every other linked copy follows it">Make the stamp like this</Button>}
        {behind && <Button onClick={() => void s.followAll([copy])}>Bring up to date</Button>}
        <IconButton icon={X} label="Take the copy off the list: its rows stay on the map" onClick={() => void s.unlink(copy)} />
      </div>
      {own && (
        <ul className="ml-2 text-2xs text-text-1" aria-label="Its own changes">
          {own.broken && <li className="text-warn">{own.broken}</li>}
          {!own.broken && own.changes.length === 0 && <li>None: it is as it was put down</li>}
          {own.changes.slice(0, 40).map((c, i) => (
            <li key={i}>{`${c.what}: ${c.key} ${c.base} → ${c.now}`}</li>
          ))}
          {own.changes.length > 40 && <li>{`and ${own.changes.length - 40} more`}</li>}
        </ul>
      )}
    </li>
  );
}

export default function StampsPanel(p: StampsPanelProps) {
  const [open, setOpen] = useShared(p.tool, false);
  const [name, setName] = useState("");
  const [anyMonster, setAnyMonster] = useState(false);
  const [held, setHeld] = useState<Held | null>(null);
  const [turn, setTurn] = useState(0);
  const [linked, setLinked] = useState(true);
  const [list, setList] = useState(0);
  const s = useStamps({ map: p.map, view: p.view, layers: p.layers, floor: p.ground?.floor ?? null, doc: p.doc, read: p.read, ...p.tools, say: p.say, announce: p.announce });

  const marked = (b: Body): Body => ({ ...b, server: b.server.map((r) => (r.list === "monster_areas" && anyMonster ? { ...r, anyMonster: true } : r)) });
  const save = (id: number | null) => {
    const stamp = id === null ? null : s.stamps.find((x) => x.id === id);
    void s.save(name || stamp?.name || "", id, marked, stampPicture);
  };

  const putDown = (at: Spot, h = held) => {
    if (!h) return p.say("Choose a stamp first");
    if (!h.stamp) return void s.drop(h.body, at, turn, null, `${h.name} put down`);
    // The stamp as it is now: it may have been saved again since it was chosen.
    const stamp = s.stamps.find((x) => x.id === h.stamp!.id), body = stamp && s.newest(stamp);
    if (!stamp || !body) return p.say("That stamp is not there any more");
    void s.drop(body, at, turn, linked ? stamp : null, `Stamp "${stamp.name}" put down`);
  };
  const groundAt = (x: { clientX: number; clientY: number }) => {
    const c = p.canvas(), aimed = c && p.aim({ clientX: x.clientX, clientY: x.clientY, target: c });
    return aimed && p.ground ? groundUnder(aimed, p.ground) : null;
  };
  const inMiddle = () => {
    const c = p.canvas(), r = c && mainBox(c);
    const at = r && groundAt({ clientX: r.left + r.width / 2, clientY: r.top + r.height / 2 });
    if (!at) return p.say("The middle of the view is not on the ground: look at the ground first");
    putDown(at);
  };

  // A stamp dragged from the list onto the map goes where it is let go.
  useEffect(() => {
    const c = p.canvas();
    if (!c) return;
    const over = (x: DragEvent) => x.dataTransfer?.types.includes(DRAGGED) && x.preventDefault();
    const dropped = (x: DragEvent) => {
      const id = Number(x.dataTransfer?.getData(DRAGGED));
      const stamp = s.stamps.find((t) => t.id === id), body = stamp && s.newest(stamp);
      if (!stamp || !body) return;
      x.preventDefault();
      const at = groundAt(x);
      if (!at) return p.say("Let the stamp go over the ground");
      setHeld({ stamp, body });
      putDown(at, { stamp, body });
    };
    c.addEventListener("dragover", over);
    c.addEventListener("drop", dropped);
    return () => (c.removeEventListener("dragover", over), c.removeEventListener("drop", dropped));
  });

  const importModel = async () => {
    const body = await s.importModel(list);
    const row = body?.client[0];
    if (body && row) setHeld({ stamp: null, body, name: row.name });
  };

  // Opened by the workspace's menus, it is the window alone: closed, nothing.
  if (!open)
    return p.tool ? null : (
      <Button icon={Boxes} onClick={() => setOpen(true)} title="Save what is chosen as a stamp of both halves, put stamps down, and import a model">
        {s.behind.length ? `Stamps (${s.behind.length} behind)` : "Stamps"}
      </Button>
    );
  return (
    <Float tool={p.tool} title="Stamps">
      {/* A window scrolls and is closed by its own bar. */}
      <section aria-label="Stamps" className={p.tool ? "flex w-80 flex-col gap-2 p-2 text-xs text-text-1" : "flex max-h-[70vh] w-80 flex-col gap-2 overflow-y-auto rounded-md border border-line bg-bg-0/95 p-2 text-xs text-text-1"}>
        {!p.tool && (
          <header className="flex items-center justify-between">
            <h2 className="text-sm font-medium text-text-0">Stamps</h2>
            <IconButton icon={X} label="Close the stamps" onClick={() => setOpen(false)} />
          </header>
        )}

        <div className="flex flex-col gap-1" role="group" aria-label="Save what is chosen">
          <TextInput value={name} onChange={(x) => setName(x.target.value)} placeholder="The stamp's name" maxLength={80} aria-label="The stamp's name" />
          <Switch on={anyMonster} onChange={setAnyMonster} title="Each time it is put down, a monster area gets one of its own monsters, chosen at random, with all of their count">
            Random monster of the area's kinds
          </Switch>
          <div className="flex flex-wrap gap-1">
            <Button tone="primary" onClick={() => save(null)} title={`Saves the ${p.tools.picks.length} things chosen, with their other halves, as a new stamp`}>
              Save as stamp ({p.tools.picks.length})
            </Button>
            {held?.stamp && (
              <Button onClick={() => save(held.stamp!.id)} title="What is chosen becomes the stamp's next version: its linked copies follow it">
                Save over "{held.stamp.name}"
              </Button>
            )}
          </div>
        </div>

        <ul aria-label="The client's stamps" className="grid grid-cols-3 gap-1">
          {s.stamps.map((t) => (
            <li key={t.id}>
              <button
                type="button"
                draggable
                onDragStart={(x) => x.dataTransfer.setData(DRAGGED, String(t.id))}
                onClick={() => {
                  const body = s.newest(t);
                  if (body) setHeld({ stamp: t, body });
                }}
                aria-pressed={held?.stamp?.id === t.id}
                title={`${t.name}, version ${t.version}: click to choose it, or drag it onto the map`}
                className={`flex w-full flex-col items-center gap-0.5 rounded-sm border p-1 ${held?.stamp?.id === t.id ? "border-gold" : "border-line"}`}
              >
                {t.picture ? <img src={t.picture} alt="" className="h-16 w-16" /> : <Boxes className="h-16 w-16 text-text-3" aria-hidden />}
                <span className="w-full truncate text-center">{t.name}</span>
              </button>
            </li>
          ))}
          {s.stamps.length === 0 && <li className="col-span-3 text-text-2">No stamps yet: choose things on the map and save them.</li>}
        </ul>

        {held && (
          <div className="flex flex-col gap-1 rounded-sm border border-line p-1" role="group" aria-label="Put it down">
            <span className="text-text-0">{held.stamp ? held.stamp.name : held.name}</span>
            <div className="flex flex-wrap items-center gap-1">
              <Button icon={RotateCw} onClick={() => setTurn((turn + 1) % 4)} title="Turns it a quarter, clockwise seen from above">
                {turn * 90}°
              </Button>
              {held.stamp && (
                <Switch on={linked} onChange={setLinked} title="A linked copy follows the stamp when it is saved again, but for its own changes">
                  <Link2 className="inline h-3 w-3" aria-hidden /> Linked
                </Switch>
              )}
              <Button onClick={inMiddle} title="Puts it down on the ground in the middle of the view; a stamp can also be dragged onto the map">
                Put down in the middle
              </Button>
              {held.stamp && (
                <IconButton
                  icon={Trash2}
                  label="Take this stamp out of the client's stamps"
                  onClick={() => window.confirm(`Take the stamp "${held.stamp!.name}" out? It cannot be brought back. Copies on the maps stay, no longer following it.`) && void s.remove(held.stamp!).then(() => setHeld(null))}
                />
              )}
            </div>
          </div>
        )}

        <div className="flex flex-col gap-1" role="group" aria-label="Linked copies on this map">
          <h3 className="font-medium text-text-0">Linked copies here</h3>
          <p className="text-2xs text-text-2">{LINK_RULE}</p>
          {s.behind.length > 0 && <Button onClick={() => void s.followAll()}>Bring {s.behind.length} up to their stamp</Button>}
          <ul>
            {s.copies.map((c) => (
              <Copy key={c.id} copy={c} stamp={s.stamps.find((t) => t.id === c.stamp)} s={s} />
            ))}
            {s.copies.length === 0 && <li className="text-text-2">None on this map.</li>}
          </ul>
        </div>

        <div className="flex flex-col gap-1" role="group" aria-label="Import a model">
          <h3 className="font-medium text-text-0">A model onto the map</h3>
          <p className="text-2xs text-text-2">
            A .glb, or an .obj with its .mtl and pictures beside it: its parts become one mesh and their pictures one, packed side by side (a picture
            tiled up to 4 times each way is repeated into it). Read by the studio's importer and checked against the game's limits. It becomes a .smod and a .dds in the client's change list, ready to put down.
          </p>
          <div className="flex flex-wrap items-center gap-1">
            <select value={list} onChange={(x) => setList(Number(x.target.value))} aria-label="The placement list" className="h-7 rounded-sm border border-line-strong bg-bg-2 px-1 text-text-0">
              {LISTS.map((l, i) => (
                <option key={l} value={i}>{l}</option>
              ))}
            </select>
            <Button icon={Upload} onClick={() => void importModel()}>Import a .glb or .obj</Button>
          </div>
        </div>
      </section>
    </Float>
  );
}
