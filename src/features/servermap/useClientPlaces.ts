// The client half of a server map's page: the page's client's world\<n>.wld, its places drawn over the server's shapes
// as the .wld page's 3D view marks them, selected, moved and turned with the same handles (useMove3D). Each move is an
// edit in the .wld's own tab's edit list, the one its Edit view saves into the client's change list: that tab opens
// behind the page at the first edit, so closing it asks about them and Save all saves them through its Edit view.

import { useEffect, useMemo, useRef, useState, type MouseEvent, type RefObject } from "react";
import * as THREE from "three";
import { errorMessage } from "../../lib/api";
import { mapsApi, type LegacyMap } from "../../lib/legacy/mapsApi";
import type { MapDraft } from "../../lib/legacy/mapEditApi";
import { useKept } from "../../lib/useKept";
import { useApp } from "../../stores/app";
import type { TerrainLines, TerrainMarkers } from "../../components/TerrainViewport";
import { buildLayers, describe, readMapValue, type MapSel, type WorldDoc } from "../world/mapModel";
import { linesOf, markersOf } from "../world/marks3d";
import { withMoves } from "../legacy/move3d";
import { keepWorldTab, worldTabKey } from "../legacy/openMap";
import { shownIn } from "../legacy/shown3d";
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
 *  changes; `ready`: the stage shows the map. */
export function useClientPlaces({ archiveId, number, ground, handle, ready }: { archiveId: number | null; number: number | null; ground: string; handle: RefObject<StageHandle | null>; ready: boolean }) {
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
  const tabKey = useApp((s) => (read && archiveId !== null ? worldTabKey(s.tabs, archiveId, read.entry) : undefined));
  const draft = useApp((s) => (tabKey ? (s.drafts[tabKey] as MapDraft | undefined) : undefined));
  // The tab's moves drawn over the file, while they are on this reading of it (as LegacyMap draws them).
  const doc = useMemo(() => (!file || (draft?.base && draft.base !== read?.file.sha256) ? file : withMoves(file, draft?.ops ?? [])), [file, draft, read]);
  const lists = useMemo(() => read?.file.view.placementLists ?? [], [read]);
  const layers = useMemo(() => buildLayers(doc, lists, null), [doc, lists]);
  const [on, setOn] = useKept("server-maps:client", true);
  const first = useMemo(() => shownIn("studio", layers, {}), [layers]);
  const visible = useMemo(() => (on ? first : Object.fromEntries(layers.map((l) => [l.id, false]))), [on, first, layers]);
  const count = layers.reduce((n, l) => n + (first[l.id] ? l.total : 0), 0);

  const [sel, setSel] = useState<MapSel | null>(null);
  const chosen = useRef<MapSel | null>(null);
  const mv = useMove3D({
    archiveId: archiveId ?? 0, entry: read?.entry ?? 0, tabKey, editable: !!file, read: read?.file.sha256 ?? "",
    file: file ?? NOTHING, doc: doc ?? NOTHING, layers, visible, selection: sel, stage: handle,
    onSelect: (s) => ((chosen.current = s), setSel(s)),
    onEdit: () => read && archiveId !== null && keepWorldTab(archiveId, read.entry, read.file.title),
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
    problem,
    on,
    count,
    turn: () => (setOn(!on), setSel(null)),
    sel,
    deselect: () => setSel(null),
    described: sel && doc ? describe(doc, sel, lists) : null,
    mv,
    /** A click: true when it selected a client place (the server's row is then let go). */
    pick: (x: MouseEvent<HTMLDivElement>, down: { x: number; y: number }) => {
      if (!on || !file) return false;
      chosen.current = null;
      mv.pick(x, down);
      return chosen.current !== null;
    },
  };
}
