// A bounding volume hierarchy over a model's triangles, built once per shape and kept: a ray meets the few triangles in
// the boxes it crosses, not every triangle. Pure typed arrays. Each triangle is still tested by `hitTriangle` with the
// same numbers (the vertices are copied into doubles, which is exact), so the nearest hit is the one a test of every
// triangle gives: the boxes only decide which triangles are skipped, and they are grown past rounding.

/** The most triangles in a leaf. */
const LEAF = 4;
/** Node boxes are grown by this much (times the model's size plus one): a triangle the ray meets is never lost to rounding. */
const GROW = 1e-6;

/** A built hierarchy: node n has the box `box[6n..6n+5]` (least x, y, z, most x, y, z). A leaf (`count[n] > 0`) holds
 *  the triangles `first[n] ..< first[n] + count[n]` of `tris`; an inner node has its left child at n + 1 and its right
 *  one at `first[n]`. `tris` is nine numbers a triangle (three vertices), in leaf order. */
export interface Bvh { box: Float64Array; first: Int32Array; count: Int32Array; tris: Float64Array; nodes: number; triangles: number }

/** The triangles of `parts` (as `Shape.parts`) in a hierarchy; null when there are none. */
export function buildBvh(parts: { positions: ArrayLike<number>; indices: ArrayLike<number> }[]): Bvh | null {
  // Gather every whole, finite triangle (a triangle with a missing or non-finite vertex can never be hit).
  const gathered: number[] = [];
  for (const { positions, indices } of parts)
    for (let i = 0; i + 2 < indices.length; i += 3) {
      const at = [indices[i]! * 3, indices[i + 1]! * 3, indices[i + 2]! * 3], tri: number[] = [];
      for (const a of at) for (let k = 0; k < 3; k++) tri.push(positions[a + k] as number);
      if (tri.every(Number.isFinite)) gathered.push(...tri);
    }
  const n = gathered.length / 9;
  if (n === 0) return null;
  const src = Float64Array.from(gathered), cen = new Float64Array(n * 3), lo = new Float64Array(n * 3), hi = new Float64Array(n * 3);
  let scale = 0;
  for (let t = 0; t < n; t++)
    for (let a = 0; a < 3; a++) {
      const x = src[t * 9 + a]!, y = src[t * 9 + 3 + a]!, z = src[t * 9 + 6 + a]!;
      lo[t * 3 + a] = Math.min(x, y, z);
      hi[t * 3 + a] = Math.max(x, y, z);
      cen[t * 3 + a] = lo[t * 3 + a]! + hi[t * 3 + a]!;
      scale = Math.max(scale, Math.abs(x), Math.abs(y), Math.abs(z));
    }
  const grow = GROW * (1 + scale);
  const order = new Int32Array(n);
  for (let i = 0; i < n; i++) order[i] = i;
  const most = 2 * Math.ceil(n / LEAF) + 2 * Math.ceil(Math.log2(n + 1)) + 4;
  let box = new Float64Array(most * 6), first = new Int32Array(most), count = new Int32Array(most), nodes = 0;
  const grown = () => {
    const m = box.length / 6 * 2;
    const b = new Float64Array(m * 6), f = new Int32Array(m), c = new Int32Array(m);
    b.set(box); f.set(first); c.set(count);
    box = b; first = f; count = c;
  };
  // Depth first, the left child straight after its parent; an explicit stack, so a deep model cannot overflow the call stack.
  const stack: [number, number, number][] = [[0, n, -1]]; // a range of `order`, and the parent whose right child it is
  while (stack.length) {
    const [s, e, parent] = stack.pop()!;
    const id = nodes++;
    if (id >= box.length / 6) grown();
    if (parent >= 0) first[parent] = id;
    const b = box.subarray(id * 6, id * 6 + 6), cmin = [Infinity, Infinity, Infinity], cmax = [-Infinity, -Infinity, -Infinity];
    b.set([Infinity, Infinity, Infinity, -Infinity, -Infinity, -Infinity]);
    for (let i = s; i < e; i++) {
      const t = order[i]!;
      for (let a = 0; a < 3; a++) {
        b[a] = Math.min(b[a]!, lo[t * 3 + a]!);
        b[a + 3] = Math.max(b[a + 3]!, hi[t * 3 + a]!);
        cmin[a] = Math.min(cmin[a]!, cen[t * 3 + a]!);
        cmax[a] = Math.max(cmax[a]!, cen[t * 3 + a]!);
      }
    }
    for (let a = 0; a < 3; a++) ((b[a] = b[a]! - grow), (b[a + 3] = b[a + 3]! + grow));
    let axis = 0;
    for (let a = 1; a < 3; a++) if (cmax[a]! - cmin[a]! > cmax[axis]! - cmin[axis]!) axis = a;
    if (e - s <= LEAF || !(cmax[axis]! > cmin[axis]!)) {
      // A leaf (or triangles all about one point, which no split would part).
      first[id] = s;
      count[id] = e - s;
      continue;
    }
    // Median split along the widest axis of the centres.
    const part = Array.from(order.subarray(s, e)).sort((p, q) => cen[p * 3 + axis]! - cen[q * 3 + axis]!);
    order.set(part, s);
    const mid = (s + e) >> 1;
    count[id] = 0;
    stack.push([mid, e, id], [s, mid, -1]); // the left one is popped first, so it lands at id + 1
  }
  const tris = new Float64Array(n * 9);
  for (let i = 0; i < n; i++) tris.set(src.subarray(order[i]! * 9, order[i]! * 9 + 9), i * 9);
  return { box: box.slice(0, nodes * 6), first: first.slice(0, nodes), count: count.slice(0, nodes), tris, nodes, triangles: n };
}

/** Where along o + t d the box at node `n` is entered (t >= 0), or Infinity when the ray misses it. */
function enters(bvh: Bvh, n: number, o: ArrayLike<number>, d: ArrayLike<number>): number {
  let enter = 0, leave = Infinity;
  for (let a = 0; a < 3; a++) {
    const lo = bvh.box[n * 6 + a]!, hi = bvh.box[n * 6 + a + 3]!;
    if (d[a] === 0) {
      if (o[a]! < lo || o[a]! > hi) return Infinity;
      continue;
    }
    const t1 = (lo - o[a]!) / d[a]!, t2 = (hi - o[a]!) / d[a]!;
    enter = Math.max(enter, Math.min(t1, t2));
    leave = Math.min(leave, Math.max(t1, t2));
    if (enter > leave) return Infinity;
  }
  return enter;
}

const todo = new Int32Array(256);

/** The nearest hit of the hierarchy, tested with `hitTriangle`'s arithmetic; null when none. */
export function nearestHit(
  bvh: Bvh,
  o: ArrayLike<number>,
  d: ArrayLike<number>,
  hitTriangle: (p: ArrayLike<number>, a: number, b: number, c: number, o: ArrayLike<number>, d: ArrayLike<number>) => number | null,
): number | null {
  let best = Infinity, top = 0;
  if (enters(bvh, 0, o, d) === Infinity) return null;
  todo[top++] = 0;
  while (top > 0) {
    const n = todo[--top]!, at = enters(bvh, n, o, d);
    // A box the ray misses is passed by, and one entered past the nearest hit so far (ties are kept: the same value
    // either way). The miss is asked for itself: before the first hit `best` is Infinity, and Infinity > Infinity is not.
    if (at === Infinity || at > best) continue;
    const c = bvh.count[n]!;
    if (c > 0) {
      const f = bvh.first[n]!;
      for (let i = f; i < f + c; i++) {
        const t = hitTriangle(bvh.tris, i * 9, i * 9 + 3, i * 9 + 6, o, d);
        if (t !== null && t < best) best = t;
      }
    } else {
      const l = n + 1, r = bvh.first[n]!;
      // Push the farther child first, so the nearer is taken first.
      if (enters(bvh, l, o, d) <= enters(bvh, r, o, d)) ((todo[top++] = r), (todo[top++] = l));
      else ((todo[top++] = l), (todo[top++] = r));
    }
  }
  return best === Infinity ? null : best;
}
