// A model document's source mesh as the studio sends it (mesh_doc_edit.rs `mesh`, studio-art edit/wire.rs): every
// point, face and corner with its id, in the file's own axes. Read into flat arrays; no React, no three.js.

export type MeshKind = "item" | "character";

export interface SourceMesh {
  /** The document's revision this mesh is of, and its ids number: a selection made under another means nothing here. */
  revision: number;
  ids: number;
  kind: MeshKind;
  /** The bones of a character mesh's palette, and the vertex frames of an item mesh. */
  bones: number;
  frames: number;
  /** Each point: its id, and its place (three numbers a point, the file's axes). */
  pointIds: Uint32Array;
  positions: Float32Array;
  /** A character mesh's points: three bones and three weights each. */
  skinBones: Uint8Array | null;
  skinWeights: Float32Array | null;
  /** Each face: its id, its first corner and how many it has. */
  faceIds: Uint32Array;
  faceFirst: Uint32Array;
  faceCount: Uint32Array;
  /** Each corner: its point (as an index into the points), its UV and its normal. */
  cornerPoint: Uint32Array;
  cornerUv: Float32Array;
  cornerNormal: Float32Array;
  pointIndex: Map<number, number>;
  faceIndex: Map<number, number>;
}

const HEAD = 16 + 28;
const VERSION = 1;

/** Reads what `mesh_doc_mesh` answered. Throws, in words, on bytes that are not that. */
export function readMesh(buf: ArrayBuffer): SourceMesh {
  const no = (what: string) => new Error(`The model's mesh was not understood: ${what}.`);
  if (buf.byteLength < HEAD) throw no("it ends before its counts");
  const v = new DataView(buf);
  const u = (at: number) => v.getUint32(at, true);
  const revision = u(0) + u(4) * 2 ** 32;
  const ids = u(8) + u(12) * 2 ** 32;
  if (u(16) !== VERSION) throw no(`it is in layout ${u(16)}, and this page reads layout ${VERSION}`);
  const skinned = u(20) === 1;
  const [points, faces, corners, bones, frames] = [u(24), u(28), u(32), u(36), u(40)];
  const size = HEAD + points * (skinned ? 32 : 16) + faces * 12 + corners * 24;
  if (buf.byteLength !== size) throw no(`it is ${buf.byteLength} bytes long where its counts say ${size}`);

  const pointIds = new Uint32Array(points), positions = new Float32Array(points * 3), pointIndex = new Map<number, number>();
  let at = HEAD;
  for (let i = 0; i < points; i++, at += 16) {
    pointIds[i] = u(at);
    pointIndex.set(pointIds[i]!, i);
    for (let k = 0; k < 3; k++) positions[i * 3 + k] = v.getFloat32(at + 4 + k * 4, true);
  }
  let skinBones: Uint8Array | null = null, skinWeights: Float32Array | null = null;
  if (skinned) {
    skinBones = new Uint8Array(points * 3);
    skinWeights = new Float32Array(points * 3);
    for (let i = 0; i < points; i++, at += 16)
      for (let k = 0; k < 3; k++) {
        skinBones[i * 3 + k] = v.getUint8(at + k);
        skinWeights[i * 3 + k] = v.getFloat32(at + 4 + k * 4, true);
      }
  }
  const faceIds = new Uint32Array(faces), faceFirst = new Uint32Array(faces), faceCount = new Uint32Array(faces), faceIndex = new Map<number, number>();
  for (let i = 0; i < faces; i++, at += 12) {
    faceIds[i] = u(at);
    faceFirst[i] = u(at + 4);
    faceCount[i] = u(at + 8);
    faceIndex.set(faceIds[i]!, i);
    if (faceCount[i]! < 3 || faceFirst[i]! + faceCount[i]! > corners) throw no(`face ${faceIds[i]} names corners it does not have`);
  }
  const cornerPoint = new Uint32Array(corners), cornerUv = new Float32Array(corners * 2), cornerNormal = new Float32Array(corners * 3);
  for (let i = 0; i < corners; i++, at += 24) {
    const point = pointIndex.get(u(at));
    if (point === undefined) throw no(`a corner names point ${u(at)}, which it does not have`);
    cornerPoint[i] = point;
    for (let k = 0; k < 2; k++) cornerUv[i * 2 + k] = v.getFloat32(at + 4 + k * 4, true);
    for (let k = 0; k < 3; k++) cornerNormal[i * 3 + k] = v.getFloat32(at + 12 + k * 4, true);
  }
  return { revision, ids, kind: skinned ? "character" : "item", bones, frames, pointIds, positions, skinBones, skinWeights, faceIds, faceFirst, faceCount, cornerPoint, cornerUv, cornerNormal, pointIndex, faceIndex };
}

/** What is drawn of a mesh: its faces as triangles of corners, and each edge once. */
export interface Drawn {
  /** Three corners a triangle: a face of more corners is a fan from its first. */
  triangles: Uint32Array;
  /** The face (an index) each triangle is of. */
  triangleFace: Uint32Array;
  /** Two points (indices) an edge, the lower first. */
  edges: Uint32Array;
  /** The faces (indices) beside each edge: one or two, -1 where there is none. */
  edgeFaces: Int32Array;
}

export function drawnOf(m: SourceMesh): Drawn {
  let count = 0;
  for (let f = 0; f < m.faceIds.length; f++) count += m.faceCount[f]! - 2;
  const triangles = new Uint32Array(count * 3), triangleFace = new Uint32Array(count);
  const seen = new Map<number, number>(), edges: number[] = [], edgeFaces: number[] = [];
  const points = m.pointIds.length;
  let t = 0;
  for (let f = 0; f < m.faceIds.length; f++) {
    const first = m.faceFirst[f]!, n = m.faceCount[f]!;
    for (let k = 1; k + 1 < n; k++, t++) {
      triangles.set([first, first + k, first + k + 1], t * 3);
      triangleFace[t] = f;
    }
    for (let k = 0; k < n; k++) {
      const a = m.cornerPoint[first + k]!, b = m.cornerPoint[first + ((k + 1) % n)]!;
      if (a === b) continue;
      const key = Math.min(a, b) * points + Math.max(a, b);
      const at = seen.get(key);
      if (at === undefined) {
        seen.set(key, edges.length / 2);
        edges.push(Math.min(a, b), Math.max(a, b));
        edgeFaces.push(f, -1);
      } else if (edgeFaces[at * 2 + 1] === -1 && edgeFaces[at * 2] !== f) edgeFaces[at * 2 + 1] = f;
    }
  }
  return { triangles, triangleFace, edges: Uint32Array.from(edges), edgeFaces: Int32Array.from(edgeFaces) };
}
