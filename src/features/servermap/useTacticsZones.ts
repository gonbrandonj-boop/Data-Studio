// The zones of the client's world\TacticsZone.zon that lie on this map, on a server map's 3D page: the file is one for
// all the client's maps, and each zone names its map. A zone is a polygon on the ground between two heights; one
// marked restricted refuses attacks there (mapModel `describe`). They are read as the client reads them (mapsApi.open)
// and shown: listed with everything placed (under "Restricted zones"), drawn as their outlines, one chosen and looked
// at. Only a read: the zones are edited on the file's own page.

import { useEffect, useMemo, useState } from "react";
import * as THREE from "three";
import { errorMessage } from "../../lib/api";
import { mapsApi } from "../../lib/legacy/mapsApi";
import { buildLayers, describe, readMapValue, type LayerDef, type MapDoc } from "../world/mapModel";
import type { StageHandle } from "./MapStage";
import { ZONES, zoneLook } from "./shownOnly";

/** The file, as the client's world loader names it. */
const FILE = "world\\TacticsZone.zon";
const NO_LAYERS: LayerDef[] = [];
/** How far over the ground an outline is drawn, so the ground does not cut it. */
const OVER = 0.4;
const CHOSEN = "#ffd166";

type ZonesDoc = Extract<MapDoc, { kind: "tacticsZones" }>;

export function useTacticsZones({ archiveId, number, handle, ready, floor, hidden, files }: {
  archiveId: number | null;
  number: number | null;
  handle: React.RefObject<StageHandle | null>;
  /** The picture is there to draw in. */
  ready: boolean;
  floor?: (x: number, z: number, below: number) => number | null;
  /** The things hidden on the page (`c:zones:<row>`). */
  hidden: ReadonlySet<string>;
  /** Counts the client's files changing: the zones are read again. */
  files: unknown;
}) {
  const [read, setRead] = useState<{ of: string; doc: ZonesDoc } | null>(null), [problem, setProblem] = useState<string | null>(null);
  const of = `${archiveId}`;
  useEffect(() => {
    if (archiveId === null || number === null) return void setRead(null);
    let live = true; // the latest answer wins
    (async () => {
      const [entry] = await mapsApi.files(archiveId, [FILE]);
      if (entry === null || entry === undefined) return null;
      const file = await mapsApi.open(archiveId, entry), doc = file.view.kind === "tacticsZones" ? readMapValue("tacticsZones", file.view.value) : null;
      return doc?.kind === "tacticsZones" ? doc : null;
    })().then(
      (doc) => live && (setRead(doc && { of, doc }), setProblem(null)),
      (e: unknown) => live && (setRead(null), setProblem(`The client's ${FILE} could not be read, so its zones are not listed: ${errorMessage(e)}`)),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [archiveId, number === null, files]);

  const doc = read?.of === of ? read.doc : null;
  /** The zones of this map, each with its row in the file. */
  const layers = useMemo(() => (doc && number !== null ? buildLayers(doc, [], number).filter((l) => l.rows.length > 0) : NO_LAYERS), [doc, number]);
  const [sel, setSel] = useState<number | null>(null);
  useEffect(() => setSel(null), [doc, number]);
  // A zone hidden while it is chosen is let go.
  useEffect(() => {
    if (sel !== null && hidden.has(`c:${ZONES}:${sel}`)) setSel(null);
  }, [sel, hidden]);

  const rows = layers[0]?.rows;
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !ready || !doc || !rows?.length) return;
    const group = new THREE.Group();
    group.scale.set(1, 1, -1); // client space: x, y, -z in the scene
    for (const row of rows) {
      if (hidden.has(`c:${ZONES}:${row}`)) continue;
      const pts = doc.zones[row]!.corners.filter((c) => Number.isFinite(c.x) && Number.isFinite(c.z)), flat: number[] = [];
      for (const c of pts) flat.push(c.x, (floor?.(c.x, c.z, Infinity) ?? c.y) + OVER, c.z);
      const line = new THREE.LineLoop(new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(flat, 3)), new THREE.LineBasicMaterial({ color: row === sel ? CHOSEN : (layers[0]?.color ?? "#d6a052"), depthTest: false, transparent: true, opacity: 0.95 }));
      line.renderOrder = row === sel ? 12 : 10;
      group.add(line);
    }
    stage.scene.add(group);
    stage.draw();
    return () => {
      stage.scene.remove(group);
      group.traverse((o) => o instanceof THREE.LineLoop && (o.geometry.dispose(), (o.material as THREE.Material).dispose()));
      stage.draw();
    };
  }, [handle, ready, doc, rows, layers, hidden, sel, floor]);

  const zone = doc && sel !== null ? doc.zones[sel] : undefined;
  return {
    /** The zones' layer for the list (none when the client has no zone on this map), and why they could not be read. */
    layers,
    problem,
    /** The row of the zone chosen, in the file; its card's values; where it is looked at. */
    sel,
    select: setSel,
    card: useMemo(() => (doc && sel !== null ? describe(doc, { layer: ZONES, row: sel }, []) : null), [doc, sel]),
    look: (row: number) => (doc?.zones[row] ? zoneLook(doc.zones[row]!.corners) : null),
    restricted: zone ? zone.restricted === 1 : false,
  };
}
