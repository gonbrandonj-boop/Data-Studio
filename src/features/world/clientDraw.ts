// What the .wld page's studio view draws of an old client's map besides its heights (Map3DView): the ground with its slots'
// textures, the models its placement lists name and its NPCs with their models, as the server map page draws them
// (servermap/clientScene.ts, crowd.ts). Loaded with the 3D view only.

import { useEffect, useMemo, useRef, useState, type RefObject } from "react";
import * as THREE from "three";
import { errorMessage } from "../../lib/api";
import { mapsApi } from "../../lib/legacy/mapsApi";
import type { TerrainHandle } from "../../components/TerrainViewport";
import { groundMaterial, groupsIn, owner, placeModels } from "../servermap/clientScene";
import { Crowd } from "../servermap/crowd";
import type { TerrainData, WorldDoc } from "./mapModel";

/** The open client's `.wld` at `entry` of `archiveId`. */
export interface ClientFile { archiveId: number; entry: number }

/** `doc`: the map; its models are read when the file or Load again changes, so a move does not read them again, and its
 *  NPCs' when their rows change too. `shown`: the studio view is the one shown. */
export function useClientDrawing(client: ClientFile | undefined, terrain: TerrainData | null, doc: WorldDoc, handle: RefObject<TerrainHandle | null>, shown: boolean) {
  const [look, setLook] = useState<THREE.Material | null>(null);
  const [groundMissing, setGroundMissing] = useState<string[]>([]);
  const [modelsMissing, setModelsMissing] = useState<string[]>([]);
  const [npcsMissing, setNpcsMissing] = useState<string[]>([]);
  const [loading, setLoading] = useState<{ done: number; total: number } | null>(null);
  const [grassOn, setGrassOn] = useState(true);
  const [again, setAgain] = useState(0);
  const latest = useRef(doc);
  latest.current = doc;
  // The placed models in a group of their own, so drawing them again leaves the NPCs be.
  const [extra, placed] = useMemo(() => {
    const p = new THREE.Group();
    return [new THREE.Group().add(p), p] as const;
  }, []);
  const groupOf = useMemo(() => groupsIn(placed), [placed]);
  const on = useRef(shown);
  on.current = shown;

  // The ground's textures.
  useEffect(() => {
    if (!client || !terrain) return;
    let live = true;
    const { own, free } = owner();
    mapsApi.groundTextures(client.archiveId, client.entry).then(
      (t) => {
        if (!live) return;
        setLook(own(groundMaterial(t, terrain.materials, terrain.side, false, own)));
        setGroundMissing(t.missing);
      },
      (e: unknown) => live && setGroundMissing([`The ground's textures: ${errorMessage(e)}`]),
    );
    return () => ((live = false), setLook(null), free());
  }, [client?.archiveId, client?.entry, terrain, again]);

  // The placed models.
  useEffect(() => {
    if (!client) return;
    const { own, free } = owner(), stop = new AbortController(), missing: string[] = [];
    const miss = (f: string, why?: unknown) => (missing.push(why === undefined ? f : `${f}: ${errorMessage(why)}`), setModelsMissing([...missing]));
    void placeModels(client.archiveId, latest.current, groupOf, own, miss, stop.signal, (done, total) => (setLoading({ done, total }), handle.current?.draw()))
      .catch((e: unknown) => stop.signal.aborted || miss("the models", e))
      .finally(() => !stop.signal.aborted && (setLoading(null), handle.current?.draw()));
    return () => {
      stop.abort();
      for (const g of [...placed.children]) g.clear();
      free();
      setModelsMissing([]);
      setLoading(null);
    };
  }, [client?.archiveId, client?.entry, placed, groupOf, handle, again]);

  // The NPCs with their models, drawn again when their rows change.
  const npcRows = doc.npcs.map((n) => `${n.type}:${n.id}:${n.position.x}:${n.position.y}:${n.position.z}`).join(";");
  useEffect(() => {
    if (!client) return;
    const { own, free } = owner(), stop = new AbortController();
    const draw = () => handle.current?.draw();
    const eye = new THREE.Vector3(), crowd = new Crowd(eye);
    extra.add(crowd.group);
    extra.userData.beforeRender = (camera: THREE.Camera) => (eye.copy(camera.position), crowd.update(on.current));
    const npcs = latest.current.npcs.map((n) => ({ key: (n.type << 16) | n.id, at: [n.position.x, n.position.y, n.position.z] as [number, number, number], angle: 0, npc: true }));
    crowd
      .load(client.archiveId, [], npcs, own, stop.signal, draw)
      .then((said) => !stop.signal.aborted && setNpcsMissing(said.problems), (e: unknown) => stop.signal.aborted || setNpcsMissing([`the NPCs' models: ${errorMessage(e)}`]))
      .finally(() => !stop.signal.aborted && draw());
    return () => {
      stop.abort();
      crowd.dispose();
      extra.userData.beforeRender = undefined;
      free();
      setNpcsMissing([]);
      draw();
    };
  }, [client?.archiveId, client?.entry, extra, handle, again, npcRows]);

  useEffect(() => {
    groupOf("grass").visible = grassOn;
    extra.visible = shown;
    handle.current?.draw();
  }, [grassOn, shown, groupOf, extra, handle]);

  return {
    look,
    extra: client ? extra : null,
    loading,
    missing: useMemo(() => [...groundMissing, ...modelsMissing, ...npcsMissing], [groundMissing, modelsMissing, npcsMissing]),
    grassOn,
    turnGrass: () => setGrassOn(!grassOn),
    again: () => setAgain(again + 1),
  };
}
