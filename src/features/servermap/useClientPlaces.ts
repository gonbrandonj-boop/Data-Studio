// The client half of a server map's page: the page's client's world\<n>.wld, its places drawn over the server's shapes
// as the .wld page's 3D view marks them, selected, moved and turned with the same handles (useMove3D). Each move is an
// edit kept in the map tab's own draft (clientKey), the one its Client map view shows too; the tab's Save stages them
// with the server map (clientHalf.ts), and closing the tab asks about them.
// Each kind has its own switch (clientKinds.ts); the place chosen has a card (ClientCard), where its position and yaw
// are typed when it moves here.

import { useEffect, useMemo, useRef, useState, type MouseEvent, type RefObject } from "react";
import * as THREE from "three";
import { errorMessage } from "../../lib/api";
import { mapsApi, type LegacyMap } from "../../lib/legacy/mapsApi";
import type { MapDraft } from "../../lib/legacy/mapEditApi";
import { useKept } from "../../lib/useKept";
import { useApp } from "../../stores/app";
import type { TerrainLines, TerrainMarkers } from "../../components/TerrainViewport";
import { buildLayers, readMapValue, type MapSel, type WorldDoc } from "../world/mapModel";
import type { Floor } from "../legacy/move3d";
import { linesOf, markersOf } from "../world/marks3d";
import { placeOf, withMoves } from "../legacy/move3d";
import { atmosphereOf } from "./atmosphere/atmosphere";
import { clientKey } from "../../lib/drafts";
import { cardOf, CLIENT_KEPT, clientShown, clientSwitches, keptAfter, lookOf } from "./clientKinds";
import { useMove3D } from "../legacy/useMove3D";
import type { StageHandle } from "./MapStage";

/** No world file read: nothing of the client's is drawn. */
const NOTHING = readMapValue("world", {}) as WorldDoc;

/** The marks as the .wld page's 3D view draws them (TerrainViewport), in client space: x, y, -z in the scene. */
function drawMarks(markers: TerrainMarkers[], lines: TerrainLines[]) {
  const group = new THREE.Group();
  group.scale.set(1, 1, -1);
  for (const l of lines) {
    const g = new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(l.positions, 3));
    const seg = new THREE.LineSegments(g, new THREE.LineBasicMaterial({ color: l.color, depthTest: false, transparent: true, opacity: 0.9 }));
    seg.renderOrder = 10;
    group.add(seg);
  }
  for (const m of markers) {
    const g = new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(m.positions, 3));
    const dots = new THREE.Points(g, new THREE.PointsMaterial({ color: m.color, size: m.size ?? 5, sizeAttenuation: false, depthTest: false, transparent: true }));
    dots.renderOrder = 11;
    group.add(dots);
  }
  const dispose = () =>
    group.traverse((o) => {
      if (o instanceof THREE.LineSegments || o instanceof THREE.Points) (o.geometry.dispose(), (o.material as THREE.Material).dispose());
    });
  return { group, dispose };
}

/** `archiveId`: the page's client (null: none open); `ground`: what its ground was read from, read again when it
 *  changes; `ready`: the stage shows the map; `floor`: the ground or floor under a place, for End. */
export function useClientPlaces({ tableId, archiveId, number, ground, handle, ready, floor, snap }: { snap?: boolean; tableId: number; archiveId: number | null; number: number | null; ground: string; handle: RefObject<StageHandle | null>; ready: boolean; floor?: Floor }) {
  const [read, setRead] = useState<{ entry: number; file: LegacyMap } | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    if (archiveId === null || number === null) return void setRead(null);
    let live = true; // the latest answer wins
    (async () => {
      const entry = await mapsApi.world(archiveId, number);
      return entry === null ? null : { entry, file: await mapsApi.open(archiveId, entry) };
    })().then(
      (r) => live && (setRead(r), setProblem(null)),
      (e: unknown) => live && (setRead(null), setProblem(`The client's world\\${number}.wld could not be read, so its places are not shown: ${errorMessage(e)}`)),
    );
    return () => void (live = false);
  }, [archiveId, number, ground]);

  const file = useMemo(() => (read?.file.view.kind === "world" ? (readMapValue("world", read.file.view.value) as WorldDoc | null) : null), [read]);
  const tabKey = read && archiveId !== null ? clientKey(tableId) : undefined;
  const draft = useApp((s) => (tabKey ? (s.drafts[tabKey] as MapDraft | undefined) : undefined));
  // The tab's moves, and its atmosphere and sound edits (zone boxes, files, radii), drawn over the file, while they are on this reading of it (as LegacyMap draws them).
  const doc = useMemo(() => (!file || (draft?.base && draft.base !== read?.file.sha256) ? file : withMoves(atmosphereOf(file, draft?.ops ?? []), draft?.ops ?? [])), [file, draft, read]);
  const lists = useMemo(() => read?.file.view.placementLists ?? [], [read]);
  const layers = useMemo(() => buildLayers(doc, lists, null), [doc, lists]);
  const [on, setOn] = useKept("server-maps:client", true);
  const [kept, setKept] = useKept<Record<string, boolean>>(CLIENT_KEPT, {});
  const kinds = useMemo(() => clientShown(layers, kept), [layers, kept]);
  const visible = useMemo(() => (on ? kinds : Object.fromEntries(layers.map((l) => [l.id, false]))), [on, kinds, layers]);
  const count = layers.reduce((n, l) => n + (kinds[l.id] ? l.total : 0), 0);

  const [sel, setSel] = useState<MapSel | null>(null);
  // A new reading of the file keeps the place chosen only while its row is the same (clientKinds.ts `keptAfter`).
  // Compared with the page as it showed the row, so the page's own moves, once saved, keep it.
  const seen = useRef<{ file: WorldDoc; doc: WorldDoc } | null>(null);
  useEffect(() => {
    const was = seen.current;
    seen.current = file && doc ? { file, doc } : null;
    if (!file || !doc) setSel(null);
    else if (was && was.file !== file) setSel((s) => s && keptAfter(s, was.doc, doc));
  }, [file, doc]);
  const chosen = useRef<MapSel | null>(null);
  const mv = useMove3D({
    archiveId: archiveId ?? 0, entry: read?.entry ?? 0, tabKey, editable: !!file, read: read?.file.sha256 ?? "",
    file: file ?? NOTHING, doc: doc ?? NOTHING, layers, visible, selection: sel, stage: handle,
    onSelect: (s) => ((chosen.current = s), setSel(s)),
    snap, floor,
  });

  const marks = useMemo(() => {
    const shown = layers.filter((l) => visible[l.id]);
    return { markers: markersOf(mv.doc, shown, sel, null), lines: linesOf(mv.doc, shown, sel) };
  }, [layers, visible, mv.doc, sel]);
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !ready || !file) return;
    const drawn = drawMarks(marks.markers, marks.lines);
    stage.scene.add(drawn.group);
    stage.draw();
    return () => (stage.scene.remove(drawn.group), drawn.dispose(), stage.draw());
  }, [handle, ready, file, marks]);

  return {
    /** The .wld read, its entry and title; null without one. */
    read,
    /** The file as read, and with the tab's edits drawn over it; null without one. */
    file,
    doc: mv.doc,
    /** The tab's edits of the client's map. */
    draft,
    problem,
    on,
    count,
    /** The kinds of the client's places, and which are shown (the tool row's choosing). */
    layers,
    visible,
    turn: () => (setOn(!on), setSel(null)),
    /** A switch for each kind of the client's places, with its count. */
    switches: on ? clientSwitches(layers, kinds) : [],
    /** Turns kind `id`; its place chosen is let go when it goes. */
    flip: (id: string) => {
      setKept({ ...kept, [id]: !kinds[id] });
      if (kinds[id] && sel?.layer === id) setSel(null);
    },
    sel,
    deselect: () => setSel(null),
    /** Selects place `s` where it is (a place just added), without looking at it. */
    choose: (s: MapSel) => setSel(s),
    /** Selects place `s` and looks at it (a problem's row). */
    select: (s: MapSel) => {
      setSel(s);
      const at = doc && lookOf(doc, s);
      if (at) handle.current?.goTo(at.at.x, at.at.y, at.at.z, at.size);
    },
    /** What the card of the place chosen says (ClientCard). */
    card: sel && doc ? cardOf(doc, sel, layers, lists) : null,
    /** The place chosen as the tab's edits leave it, when it moves here: its card's numbers are typed (ClientCard). */
    place: sel && mv.movable ? placeOf(mv.doc, sel) : null,
    /** Looks at the place chosen. */
    look: () => {
      const at = sel && doc && lookOf(doc, sel);
      if (at) handle.current?.goTo(at.at.x, at.at.y, at.at.z, at.size);
    },
    /** Where the selected place is, in the game's steps; null with none. */
    at: () => (sel && doc && lookOf(doc, sel)?.at) || null,
    mv,
    /** A click: true when it selected a client place (the server's row is then let go). `boxes`: the client's boxes under
     *  it (portals, zones, named boxes) are taken too; the page says so only where no server shape is under it, since the
     *  server's things are taken first. */
    pick: (x: MouseEvent<HTMLDivElement>, down: { x: number; y: number }, boxes = false) => {
      if (!on || !file) return false;
      chosen.current = null;
      mv.pick(x, down, boxes);
      return chosen.current !== null;
    },
  };
}
