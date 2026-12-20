// The shapes of the client's model files, read once each while a panel that draws them is open: every mesh of a file as
// three.js's geometry, in the model's own space. A file the client does not have, or that does not open, is null. The
// shapes are freed when the panel closes.
import { useEffect, useRef, useState } from "react";
import type * as THREE from "three";
import { api } from "../../../lib/api";
import { mapsApi } from "../../../lib/legacy/mapsApi";
import { modelsApi } from "../../../lib/legacy/modelsApi";
import { shape } from "../clientScene";

export type Shapes = ReadonlyMap<string, THREE.BufferGeometry[] | null>;
/** Files opened at once. */
const AT_ONCE = 4;

async function read(archiveId: number, entry: number): Promise<THREE.BufferGeometry[] | null> {
  const opened = await modelsApi.open(archiveId, entry);
  try {
    const meshes = await api.modelFrame(opened.info.modelId, null);
    return meshes.filter((m) => m.indices.length > 0).map(shape);
  } finally {
    void api.modelClose(opened.info.modelId).catch(() => undefined);
  }
}

/** The shapes of `files` (paths in the client `archiveId`, as the caller keys them); a file not read yet is not in the
 *  map. */
export function useModelShapes(archiveId: number | null, files: readonly string[]): Shapes {
  const [shapes, setShapes] = useState<Shapes>(new Map());
  const made = useRef(new Set<THREE.BufferGeometry>()), asked = useRef(new Set<string>()), done = useRef(new Set<string>());
  const key = files.join("\n");
  // Another client, or the panel closed: the shapes read are another client's files, and are freed.
  useEffect(() => {
    const all = made.current, was = asked.current, read = done.current;
    return () => {
      all.forEach((g) => g.dispose());
      all.clear();
      was.clear();
      read.clear();
      setShapes(new Map());
    };
  }, [archiveId]);
  useEffect(() => {
    if (archiveId === null) return;
    const want = key ? key.split("\n").filter((f) => !asked.current.has(f)) : [];
    if (!want.length) return;
    want.forEach((f) => asked.current.add(f));
    let live = true;
    const put = (file: string, got: THREE.BufferGeometry[] | null) => {
      if (!live) return void got?.forEach((g) => g.dispose());
      done.current.add(file);
      got?.forEach((g) => made.current.add(g));
      setShapes((was) => new Map(was).set(file, got));
    };
    void (async () => {
      const entries = await mapsApi.files(archiveId, want).catch(() => want.map(() => null));
      let next = 0;
      const one = async () => {
        for (let i = next++; i < want.length && live; i = next++) {
          const entry = entries[i];
          put(want[i]!, entry == null ? null : await read(archiveId, entry).catch(() => null));
        }
      };
      await Promise.all(Array.from({ length: AT_ONCE }, one));
    })();
    return () => {
      live = false;
      // What was asked and not answered is asked again if the panel still wants it; what was read is kept.
      want.forEach((f) => done.current.has(f) || asked.current.delete(f));
    };
  }, [archiveId, key]);
  return shapes;
}
