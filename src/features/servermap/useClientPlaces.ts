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
import { useMove3D, type Move3DProps } from "../legacy/useMove3D";
import { shownLayers } from "./tools/selection";
import { rowsKept } from "./tools/manyValues";
import type { StageHandle } from "./MapStage";

const NONE_HIDDEN: ReadonlySet<string> = new Set();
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

/** The chosen place's own marks (its white dot, its box or its sound's rings), which follow it at every move of a drag:
 *  two objects made once and given their points again, so a move makes no material and no shader. */
function chosenMarks() {
  const group = new THREE.Group();
  group.scale.set(1, 1, -1);
  const lines = new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicMaterial({ color: 0xffffff, depthTest: false, transparent: true, opacity: 0.9 }));
  const dot = new THREE.Points(new THREE.BufferGeometry(), new THREE.PointsMaterial({ color: 0xffffff, size: 11, sizeAttenuation: false, depthTest: false, transparent: true }));
  lines.renderOrder = 10;
  dot.renderOrder = 11;
  group.add(lines, dot);
  const give = (o: THREE.LineSegments | THREE.Points, positions: Float32Array | undefined) => {
    o.geometry.dispose();
    o.geometry = new THREE.BufferGeometry();
    if (positions) o.geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
    o.visible = !!positions;
  };
  return {
    group,
    show: (markers: TerrainMarkers[], segments: TerrainLines[]) => (give(dot, markers[0]?.positions), give(lines, segments[0]?.positions)),
    dispose: () => (lines.geometry.dispose(), lines.material.dispose(), dot.geometry.dispose(), dot.material.dispose()),
  };
}

/** `archiveId`: the page's client (null: none open); `ground`: what its ground was read from, read again when it
 *  changes; `ready`: the stage shows the map; `floor`: the ground or floor under a place, for End. */
export function useClientPlaces({ tableId, archiveId, number, ground, handle, ready, floor, snap, hidden = NONE_HIDDEN, locked = NONE_HIDDEN, handles }: { /** The handles' tool, directions, grid, angle step, surface moving and model picking (useMove3D). */ handles?: Pick<Move3DProps, "tool" | "local" | "grid" | "step" | "surface" | "handles" | "models">; /** The places not drawn and those not picked, by their keys (tools/selection.ts `pickKey`). */ hidden?: ReadonlySet<string>; locked?: ReadonlySet<string>; snap?: boolean; tableId: number; archiveId: number | null; number: number | null; ground: string; handle: RefObject<StageHandle | null>; ready: boolean; floor?: Floor }) {
  const [read, setRead] = useState<{ entry: number; file: LegacyMap } | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  useEffect(() => {
    if (archiveId === null || number === null) return void (setRead(null), setProblem(null));
    let live = true; // the latest answer wins
    (async () => {
      const entry = await mapsApi.world(archiveId, number);
      return entry === null ? null : { entry, file: await mapsApi.open(archiveId, entry) };
    })().then(
      // A map the studio shows and does not edit says so once here; an edit of it is refused in the same words.
      (r) => live && (setRead(r), setProblem(r?.file.readOnly ? `The client's world\\${number}.wld is shown and not edited: ${r.file.readOnly}` : null)),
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
  const allLayers = useMemo(() => buildLayers(doc, lists, null), [doc, lists]);
  // A hidden place is not drawn, not picked and not chosen by a rule: its row is out of its layer here.
  const layers = useMemo(() => shownLayers(allLayers, hidden), [allLayers, hidden]);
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
    snap, floor, ...handles,
    pickable: locked.size ? (s) => !locked.has(`c:${s.layer}:${s.row}`) : null,
  });
  // A place hidden while it is chosen is let go.
  useEffect(() => {
    if (sel && hidden.has(`c:${sel.layer}:${sel.row}`)) setSel(null);
  }, [sel, hidden]);

  // Every place's marks are made from the tab's edits, not from a drag's showing of them: a drag moves one place, and
  // that one is drawn apart (`chosen` below), so a move of the pointer does not make the marks of the whole map again.
  // While it is dragged the place is left out of its layer's marks, which are made once as the drag begins.
  const base = doc ?? NOTHING, dragged = mv.ghosted ? sel : null;
  const marks = useMemo(() => {
    const shown = layers.filter((l) => visible[l.id]);
    return { markers: markersOf(base, shown, null, null, dragged), lines: linesOf(base, shown, null, dragged) };
  }, [layers, visible, base, dragged]);
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !ready || !file) return;
    const drawn = drawMarks(marks.markers, marks.lines);
    stage.scene.add(drawn.group);
    stage.draw();
    return () => (stage.scene.remove(drawn.group), drawn.dispose(), stage.draw());
  }, [handle, ready, file, marks]);
  const chosenNow = useMemo(() => ({ markers: markersOf(mv.doc, [], sel, null), lines: linesOf(mv.doc, [], sel) }), [mv.doc, sel]);
  const chosenDrawn = useRef<ReturnType<typeof chosenMarks> | null>(null);
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !ready || !file) return;
    const drawn = (chosenDrawn.current = chosenMarks());
    stage.scene.add(drawn.group);
    return () => (stage.scene.remove(drawn.group), drawn.dispose(), (chosenDrawn.current = null), stage.draw());
  }, [handle, ready, file]);
  useEffect(() => {
    chosenDrawn.current?.show(chosenNow.markers, chosenNow.lines);
    handle.current?.draw();
  }, [handle, ready, file, chosenNow]);

  // What the card is given is the same object until the place or the map changes: the card is not drawn again when
  // the page is (a pointer moving over the picture).
  const movable = mv.movable, shownDoc = mv.doc, known = rowsKept(draft?.ops ?? []);
  const card = useMemo(() => (sel && doc ? cardOf(doc, sel, layers, lists) : null), [sel, doc, layers, lists]);
  // Typed only where the handles move it.
  const place = useMemo(() => (sel && movable ? placeOf(shownDoc, sel) : null), [sel, movable, shownDoc]);
  const saved = useMemo(() => (sel && file && movable && known ? placeOf(file, sel) : null), [sel, file, movable, known]);

  return {
    /** The .wld read, its entry and title; null without one. */
    read,
    /** The file as read, and with the tab's edits drawn over it; null without one. */
    file,
    doc: base,
    /** `doc` as the picture shows it: with the place a drag is moving where the drag has it. It changes at every move
     *  of the pointer, so only what must follow the drag reads it (the placed models; the chosen place's numbers). */
    shown: mv.doc,
    /** The tab's edits of the client's map. */
    draft,
    problem,
    on,
    count,
    /** The kinds of the client's places, and which are shown (the tool row's choosing). */
    layers,
    /** The same with the hidden rows in them (the list of everything placed shows those too), and the client's
     *  placement lists: what its loader does with each. */
    allLayers,
    lists,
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
    card,
    /** The place chosen as the tab's edits leave it, when it moves here: its card's numbers are typed (ClientCard). */
    place,
    /** The same place as the file holds it, as it was read: what a field of the card puts back. Not known by the
     *  row's number once a row was added or taken out (`whyNotSaved`). */
    saved,
    whyNotSaved: sel && movable && !known ? "Rows were added or taken out since the file was read, so this row's saved values are not known by its number: no field is put back until the map is saved." : null,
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
     *  server's things are taken first. `byModel`: a place is taken by its model's triangles too; the page says no where
     *  a mark of the server's (an NPC, a portal, a ladder) is under the pointer, which is taken first. */
    pick: (x: MouseEvent<HTMLDivElement>, down: { x: number; y: number }, boxes = false, byModel = true) => {
      if (!on || !file) return false;
      chosen.current = null;
      mv.pick(x, down, boxes, byModel);
      return chosen.current !== null;
    },
  };
}
