// The pieces of the map's dungeon (the .DG its .wld names, below World\Dungeon), on a server map's 3D page: read as
// the dungeon builder holds them, with its kept edits (dungeonApi), and listed with everything placed under "Dungeon
// geometry". One chosen there has its box drawn and is looked at; its values are shown. Only a read: a piece is moved,
// turned, copied and taken out in the dungeon builder (dungeon/DungeonPanel.tsx), and the list follows what it keeps.

import { useEffect, useMemo, useState } from "react";
import * as THREE from "three";
import { errorMessage } from "../../lib/api";
import { dungeonApi, type DungeonPiece } from "../../lib/legacy/dungeonApi";
import { mapsApi } from "../../lib/legacy/mapsApi";
import type { LayerDef } from "../world/mapModel";
import { pieceMid as mid, pieceName, piecesLayer, pieceValues } from "./shownOnly";
import { dungeonDraftOf } from "./dungeon/dungeon";
import type { StageHandle } from "./MapStage";

/** Said on the window when the dungeon builder kept or saved its edits: the pieces are read again. */
export const DUNGEON_KEPT = "studio:dungeon-kept";
const CHOSEN = 0xffd166;
const NO_LAYERS: LayerDef[] = [];

export function useDungeonPieces({ archiveId, layout, handle, ready, files }: {
  archiveId: number | null;
  /** The .DG the map's .wld names; empty for a field. */
  layout: string;
  handle: React.RefObject<StageHandle | null>;
  ready: boolean;
  /** Counts the client's files changing: the pieces are read again. */
  files: unknown;
}) {
  const dg = layout ? `World\\Dungeon\\${layout}` : "";
  const [read, setRead] = useState<{ of: string; pieces: DungeonPiece[] } | null>(null), [problem, setProblem] = useState<string | null>(null);
  const [kept, setKept] = useState(0), of = `${archiveId}|${dg}`;
  useEffect(() => {
    const again = () => setKept((n) => n + 1);
    window.addEventListener(DUNGEON_KEPT, again);
    return () => window.removeEventListener(DUNGEON_KEPT, again);
  }, []);
  useEffect(() => {
    if (archiveId === null || !dg) return void (setRead(null), setProblem(null));
    let live = true; // the latest answer wins
    (async () => {
      const [entry] = await mapsApi.files(archiveId, [dg]);
      if (entry === null || entry === undefined) return null;
      // With the builder's kept edits; edits that no longer fit the file are the builder's to say, and are left out here.
      const d = dungeonDraftOf((await dungeonApi.draft(archiveId, dg)).draft);
      const view = await dungeonApi.edit(archiveId, entry, d.name ?? dg, d.base, d.ops).catch(() => dungeonApi.edit(archiveId, entry, dg, null, []));
      return view.pieces;
    })().then(
      (pieces) => live && (setRead(pieces && { of, pieces }), setProblem(null)),
      (e: unknown) => live && (setRead(null), setProblem(`The dungeon ${dg} could not be read, so its pieces are not listed: ${errorMessage(e)}`)),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [archiveId, dg, files, kept]);

  const pieces = read?.of === of ? read.pieces : null;
  const layers = useMemo(() => (pieces?.length ? [piecesLayer(pieces)] : NO_LAYERS), [pieces]);
  const [sel, setSel] = useState<number | null>(null);
  useEffect(() => setSel(null), [pieces]);
  const piece = pieces && sel !== null ? (pieces[sel] ?? null) : null;

  // The chosen piece's box, over everything. In the scene, z is the map's -z.
  useEffect(() => {
    const stage = handle.current;
    if (!stage || !ready || !piece) return;
    const box = new THREE.Box3(new THREE.Vector3(piece.min[0], piece.min[1], -piece.max[2]), new THREE.Vector3(piece.max[0], piece.max[1], -piece.min[2]));
    const helper = new THREE.Box3Helper(box, new THREE.Color(CHOSEN));
    (helper.material as THREE.LineBasicMaterial).depthTest = false;
    helper.renderOrder = 12;
    stage.scene.add(helper);
    stage.draw();
    return () => (stage.scene.remove(helper), helper.geometry.dispose(), (helper.material as THREE.Material).dispose(), stage.draw());
  }, [handle, ready, piece]);

  return {
    layers,
    problem,
    sel,
    select: setSel,
    /** The chosen piece: its name and its values. */
    card: useMemo(() => (piece ? { title: pieceName(piece), values: pieceValues(piece) } : null), [piece]),
    /** Where piece `row` is looked at: the middle of its box and how wide it is. */
    look: (row: number) => {
      const p = pieces?.[row];
      return p ? { at: { x: mid(p, 0), y: mid(p, 1), z: mid(p, 2) }, size: Math.max(8, p.max[0] - p.min[0], p.max[2] - p.min[2]) } : null;
    },
  };
}
