// The collision view of a field (collision.ts): the collision meshes of the placed models, drawn where the rows stand,
// with the files that hold none (the game walks through their rows) listed to fly to.
import { useEffect, useMemo, useState } from "react";
import * as THREE from "three";
import { errorMessage } from "../../../lib/api";
import { formatCount } from "../../../lib/format";
import { mapsApi } from "../../../lib/legacy/mapsApi";
import { modelsApi } from "../../../lib/legacy/modelsApi";
import { useKept } from "../../../lib/useKept";
import type { DrawnRow } from "../livePlaces";
import { drawn, type Drawn } from "../walls/overlay";
import { byFile, collides, collisionFacts, merged, type Read } from "./collision";
import { flyTo, useDrawn, type ProofProps } from "./shared";

/** Files asked for in one call. */
const AT_ONCE = 256;
const COLOUR = 0xff4fd8;
const baseName = (file: string) => file.slice(Math.max(file.lastIndexOf("\\"), file.lastIndexOf("/")) + 1);

/** The collision meshes of `files`' rows, each file one instanced mesh of lines and one faint fill. */
function draw(files: ReadonlyMap<string, DrawnRow[]>, read: ReadonlyMap<string, Read>, through: boolean): Drawn {
  const out = drawn(), meshes: THREE.InstancedMesh[] = [];
  const lines = new THREE.MeshBasicMaterial({ color: COLOUR, wireframe: true, transparent: true, opacity: 0.9, depthTest: !through, depthWrite: false });
  const fill = new THREE.MeshBasicMaterial({ color: COLOUR, transparent: true, opacity: 0.18, depthTest: !through, depthWrite: false, side: THREE.DoubleSide });
  for (const [file, rows] of files) {
    const got = read.get(file), solid = got && got.problem === null ? merged(got.meshes) : null;
    if (!solid) continue;
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute("position", new THREE.BufferAttribute(solid.positions, 3));
    geometry.setIndex(new THREE.BufferAttribute(solid.indices, 1));
    for (const material of [fill, lines]) {
      const mesh = new THREE.InstancedMesh(geometry, material, rows.length);
      rows.forEach((r, i) => mesh.instanceMatrix.array.set(r.matrix, i * 16));
      mesh.instanceMatrix.needsUpdate = true;
      mesh.frustumCulled = false;
      mesh.renderOrder = 30;
      (meshes.push(mesh), out.group.add(mesh));
    }
  }
  return { group: out.group, dispose: () => (meshes.forEach((m) => m.dispose()), out.dispose(), lines.dispose(), fill.dispose()) };
}

export default function CollisionPanel(p: ProofProps) {
  const archiveId = p.map.archiveId ?? null, { placed, doc, floor } = p;
  const [read, setRead] = useState<ReadonlyMap<string, Read>>(new Map());
  const [again, setAgain] = useState(0), [problem, setProblem] = useState<string | null>(null);
  const [through, setThrough] = useKept<boolean>("server-maps:collision-through", true);
  // The models are read behind the map: the rows drawn now are taken when the map changes, and when asked again.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const files = useMemo(() => byFile((placed?.() ?? []).filter(collides)), [placed, doc, again]);
  useEffect(() => {
    if (archiveId === null) return;
    const want = [...files.keys()].filter((f) => !read.has(f)).slice(0, AT_ONCE);
    if (!want.length) return;
    let live = true;
    (async () => {
      const entries = await mapsApi.files(archiveId, want);
      const have = want.flatMap((f, i) => (entries[i] != null ? [[f, entries[i]] as const] : []));
      const got = have.length ? await modelsApi.collision(archiveId, have.map(([, e]) => e)) : [];
      if (!live) return;
      setProblem(null);
      setRead((was) => {
        const next = new Map(was);
        for (const f of want) next.set(f, { meshes: [], problem: "the client has no such file" });
        have.forEach(([f], i) => next.set(f, got[i] ?? { meshes: [], problem: "it was not answered" }));
        return next;
      });
    })().catch((e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [archiveId, files, read]);
  const facts = useMemo(() => collisionFacts(files, read), [files, read]);
  useDrawn(p.handle, useMemo(() => (files.size ? () => draw(files, read, through) : null), [files, read, through]));
  if (!placed || archiveId === null) return <p role="status" className="text-2xs text-text-2">The client's map is not open: its placed models and their collision meshes are the client's files.</p>;
  if (floor && !floor.field) return <p role="status" className="text-2xs text-text-2">A dungeon's collision is its layout's: World, Dungeon floors, Collision picture draws it.</p>;
  return (
    <div className="flex flex-col gap-1.5">
      <p role="status">
        {facts.waiting > 0 ? `Reading the collision of ${formatCount(facts.waiting)} files... ` : ""}
        {facts.rows
          ? `${formatCount(facts.rows)} placed rows of ${formatCount(facts.files)} files have a collision mesh: ${formatCount(facts.triangles)} triangles the game collides with and never draws.`
          : facts.waiting ? "" : files.size ? "No placed model drawn here holds a collision mesh." : "No placed static model is drawn yet."}
      </p>
      <div className="flex flex-wrap items-center gap-3">
        <label className="flex items-center gap-1">
          <input type="checkbox" checked={through} onChange={(e) => setThrough(e.target.checked)} />
          Seen through the models
        </label>
        <button type="button" className="rounded-sm border border-line px-2 py-0.5 hover:bg-bg-3" onClick={() => setAgain((n) => n + 1)} title="Take the rows the picture draws now: models go on being read after the map opens">
          Read again
        </button>
      </div>
      {problem && <p role="alert" className="text-2xs text-err">The collision meshes cannot be read: {problem}</p>}
      {facts.unread.length > 0 && <p role="note" className="text-2xs text-warn">{formatCount(facts.unread.length)} files gave none because they do not read: {baseName(facts.unread[0]!.file)}: {facts.unread[0]!.why}</p>}
      {facts.none.length > 0 && (
        <>
          <p className="text-2xs">{formatCount(facts.none.length)} files placed here hold no collision mesh: a character walks through their {formatCount(facts.none.reduce((n, f) => n + f.rows, 0))} rows.</p>
          <ul aria-label="Files with no collision mesh" className="max-h-36 overflow-y-auto">
            {facts.none.slice(0, 60).map((f) => {
              const first = files.get(f.file)?.[0];
              return (
                <li key={f.file}>
                  <button type="button" className="w-full rounded-sm px-1 text-left hover:bg-bg-3" title={`${f.file}: fly to its first row`} onClick={() => first && flyTo(p, first.x, first.z, 24)}>
                    {baseName(f.file)}: {formatCount(f.rows)} {f.rows === 1 ? "row" : "rows"}
                  </button>
                </li>
              );
            })}
          </ul>
        </>
      )}
      <p className="text-2xs text-text-2">
        Drawn: the collision meshes of the static models (.SMOD) on the lists the game collides with: buildings, shapes, trees and the two VAni lists. Not drawn: the ground, which is what a character stands on; grass and the objects (ladders), which are never collided; a .VANI, whose collision mesh the game does not read; a model that is hidden or not read yet.
      </p>
    </div>
  );
}
