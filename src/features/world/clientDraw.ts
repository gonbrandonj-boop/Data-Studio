// What the .wld page's studio view draws of an old client's map besides its heights (Map3DView): the ground with its slots'
// textures, the models its placement lists name and its NPCs with their models, as the server map page draws them
// (servermap/clientScene.ts, crowd.ts). Loaded with the 3D view only.

import { useEffect, useMemo, useRef, useState, type RefObject } from "react";
import * as THREE from "three";
import { errorMessage } from "../../lib/api";
import { mapsApi } from "../../lib/legacy/mapsApi";
import type { TerrainHandle } from "../../components/TerrainViewport";
import { groundMaterial, groupsIn, placeModels } from "../servermap/clientScene";
import { Crowd } from "../servermap/crowd";
import type { TerrainData, WorldDoc } from "./mapModel";

/** The open client's `.wld` at `entry` of `archiveId`. */
export interface ClientFile { archiveId: number; entry: number }

/** Frees all it was given. */
function owner() {
  const made = new Set<{ dispose: () => void }>();
  return { own: <T extends { dispose: () => void }>(x: T) => (made.add(x), x), free: () => (made.forEach((x) => x.dispose()), made.clear()) };
}

/** `doc`: the map; its models are read when the file or Load again changes, so a move does not read them again. `shown`: the studio view is the one shown. */
export function useClientDrawing(client: ClientFile | undefined, terrain: TerrainData | null, doc: WorldDoc, handle: RefObject<TerrainHandle | null>, shown: boolean) {
  const [look, setLook] = useState<THREE.Material | null>(null);
  const [groundMissing, setGroundMissing] = useState<string[]>([]);
  const [modelsMissing, setModelsMissing] = useState<string[]>([]);
  const [loading, setLoading] = useState<{ done: number; total: number } | null>(null);
  const [grassOn, setGrassOn] = useState(true);
  const [again, setAgain] = useState(0);
  const latest = useRef(doc);
  latest.current = doc;
  const extra = useMemo(() => new THREE.Group(), []);
  const groupOf = useMemo(() => groupsIn(extra), [extra]);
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

  // The models, then the NPCs with theirs.
  useEffect(() => {
    if (!client) return;
    const { own, free } = owner(), stop = new AbortController(), missing: string[] = [];
    const miss = (f: string, why?: unknown) => (missing.push(why === undefined ? f : `${f}: ${errorMessage(why)}`), setModelsMissing([...missing]));
    const draw = () => handle.current?.draw();
    const eye = new THREE.Vector3(), crowd = new Crowd(eye), doc = latest.current;
    extra.add(crowd.group);
    extra.userData.beforeRender = (camera: THREE.Camera) => (eye.copy(camera.position), crowd.update(on.current));
    void (async () => {
      await placeModels(client.archiveId, doc, groupOf, own, miss, stop.signal, (done, total) => (setLoading({ done, total }), draw()));
      const npcs = doc.npcs.map((n) => ({ key: (n.type << 16) | n.id, at: [n.position.x, n.position.y, n.position.z] as [number, number, number], angle: 0, npc: true }));
      const said = await crowd.load(client.archiveId, [], npcs, own, stop.signal, draw);
      said.problems.forEach((p) => miss(p));
    })()
      .catch((e: unknown) => stop.signal.aborted || miss("the models", e))
      .finally(() => !stop.signal.aborted && (setLoading(null), draw()));
    return () => {
      stop.abort();
      crowd.dispose();
      extra.userData.beforeRender = undefined;
      for (const g of [...extra.children]) g.clear();
      free();
      setModelsMissing([]);
      setLoading(null);
    };
  }, [client?.archiveId, client?.entry, extra, groupOf, handle, again]);

  useEffect(() => {
    groupOf("grass").visible = grassOn;
    extra.visible = shown;
    handle.current?.draw();
  }, [grassOn, shown, groupOf, extra, handle]);

  return {
    look,
    extra: client ? extra : null,
    loading,
    missing: useMemo(() => [...groundMissing, ...modelsMissing], [groundMissing, modelsMissing]),
    grassOn,
    turnGrass: () => setGrassOn(!grassOn),
    again: () => setAgain(again + 1),
  };
}
