// The placed models as a document's rows leave them, kept in step with each edit: which instance of which file and group
// draws each row, the instance matrices the picture uploads, and a grid of the drawn instances' boxes to pick them by a
// ray. Pure (no picture): the 3D page's clientScene.ts draws its batches. Rays, boxes and corners are in client space.
//
// What a view sees (`cull`): each drawn instance has a ball around its model's box and stands in a cell of the map
// (VIEW_CELL a side). A view asks every cell once, and only the instances of a cell its edge crosses are asked one
// by one; an instance farther than its group's reach is left out too. The balls, the cells and the view's planes are
// in scene space (client x, y and minus z), as the matrices are.

import { placed, placingLists, type PlacingDoc, type PlacingList, type Placement } from "./clientModels.ts";
import { boxCorners, clientOf, Grid, hitShape, placedBox, type Ray, type Shape, type V3 } from "./modelPick.ts";

/** Numbers of a matrix. */
const MATRIX = 16;
/** A batch's first room, in instances; it doubles when full. */
const FIRST_ROOM = 4;

/** One file's instances in one group: the matrices (scene space, three.js's order) of its `owners`' slots, room for more
 *  after. `from`..`to`: the slots changed since the picture last took them (none when `from` > `to`). `seen`: the slots
 *  the last view saw, the first `shown` of it (`cull`). */
export interface Batch { key: string; file: string; group: string; owners: Place[]; matrices: Float32Array; from: number; to: number; seen: Uint32Array; shown: number }

/** The side of a cell of the map the drawn instances stand in for `cull`, in the game's steps. */
export const VIEW_CELL = 128;
const OUT = 0, CUT = 1, IN = 2;
/** A cell with what stands in it: its corner (scene x and z), the heights its balls reach, and the widest ball's radius
 *  (a ball's middle is in its cell, so it reaches no farther out of it). They grow and are not shrunk while one stands
 *  there. `state`: what the last view saw of it. */
interface Cell { x: number; z: number; lo: number; hi: number; pad: number; n: number; state: number }

/** A view: six planes (a, b, c, d each, the inside where a x + b y + c z + d >= 0, a b c of length 1), where it looks
 *  from, and how far a group's instances are drawn from there (`reach`; not given, or Infinity: however far). In scene
 *  space. `skip`: groups that are not drawn; nothing of them is seen. */
export interface View { planes: ArrayLike<number>; eye: readonly [number, number, number]; reach?: (group: string) => number; skip?: (group: string) => boolean }
/** What a view saw: `shown` of the `total` drawn instances. */
export interface Seen { shown: number; total: number }

function cellState(c: Cell, planes: ArrayLike<number>): number {
  const x0 = c.x - c.pad, x1 = c.x + VIEW_CELL + c.pad, z0 = c.z - c.pad, z1 = c.z + VIEW_CELL + c.pad;
  let state = IN;
  for (let i = 0; i < 24; i += 4) {
    const a = planes[i]!, b = planes[i + 1]!, cz = planes[i + 2]!, d = planes[i + 3]!;
    // The corner farthest along the plane's inside, and the one farthest against it.
    if (a * (a >= 0 ? x1 : x0) + b * (b >= 0 ? c.hi : c.lo) + cz * (cz >= 0 ? z1 : z0) + d < 0) return OUT;
    if (a * (a >= 0 ? x0 : x1) + b * (b >= 0 ? c.lo : c.hi) + cz * (cz >= 0 ? z0 : z1) + d < 0) state = CUT;
  }
  return state;
}

/** A row as last synced: its file, placement (nine numbers: position, forward, up), and the instance drawing it. */
/** A drawn row seen from above: its layer, row and group, the middle of its model's box and half the box's longer side. */
export interface Footprint { layer: string; row: number; group: string; x: number; z: number; r: number }
/** A row drawn with a model that is read: its file, the middle of its box seen from above (client space), the triangles
 *  one of it draws, and its scene matrix (three.js's, column after column). */
export interface DrawnRow { layer: string; row: number; group: string; file: string; x: number; z: number; triangles: number; matrix: number[] }

export interface Place {
  layer: string;
  row: number;
  group: string;
  file: string;
  /** The row's placement as last synced; `at`: its numbers, kept for a drawn row only (null for a thinned one, whose
   *  placement is told by `src` alone so that a sync does not read every grass row). */
  src: Placement;
  /** The ball around its model's box as it is placed (scene space): its middle and radius; `br` < 0 when it has none
   *  (its file is not read, or its box is not finite), and it is then seen by every view. `cell`: where it stands. */
  bx: number;
  by: number;
  bz: number;
  br: number;
  cell: Cell | null;
  at: number[] | null;
  /** Its scene matrix (`placed`); undefined until asked after a change, null when it draws nothing. */
  matrix: number[] | null | undefined;
  batch: Batch | null;
  slot: number;
  /** The last sync wants it drawn: it names a file, is not thinned and not hidden. */
  shown: boolean;
}

/** The scene matrix of a row in place of `placed`'s: null draws nothing there, undefined leaves the row to `placed`. A
 *  moving building's is its motion's (anim/maniMotion.ts). */
export type Poser = (layer: string, row: number, placement: Placement) => number[] | null | undefined;

/** A row the ray passes through: `distance` along it, in the game's units, to the first triangle it meets. */
export interface Hit { layer: string; row: number; distance: number }

/** What a sync changed: the batches to draw again, and the files that gained a batch (to read when they are new). */
export interface Synced { batches: Batch[]; files: string[] }

const numbersOf = (p: Placement) => [p.position.x, p.position.y, p.position.z, p.forward.x, p.forward.y, p.forward.z, p.up.x, p.up.y, p.up.z];
const eq = (a: number, b: number) => a === b || (a !== a && b !== b); // NaN is its own
/** `at` holds `p`'s numbers: compared without making them, as every row is each sync. */
const holds = (at: number[], { position: o, forward: f, up: u }: Placement) =>
  eq(at[0]!, o.x) && eq(at[1]!, o.y) && eq(at[2]!, o.z) && eq(at[3]!, f.x) && eq(at[4]!, f.y) && eq(at[5]!, f.z) && eq(at[6]!, u.x) && eq(at[7]!, u.y) && eq(at[8]!, u.z);
const matrixOf = (p: Place, poser: Poser | null) => {
  if (p.matrix !== undefined) return p.matrix;
  const posed = poser?.(p.layer, p.row, p.src);
  if (posed !== undefined) return (p.matrix = posed);
  const [x, y, z, fx, fy, fz, ux, uy, uz] = (p.at ?? numbersOf(p.src)) as [number, number, number, number, number, number, number, number, number];
  return (p.matrix = placed({ position: { x, y, z }, forward: { x: fx, y: fy, z: fz }, up: { x: ux, y: uy, z: uz } }));
};

export class Places {
  readonly batches = new Map<string, Batch>();
  private layers = new Map<string, Place[]>();
  private shapes = new Map<string, Shape | null>();
  private grid = new Grid<Place>();
  private cells = new Map<number, Cell>();
  /** Counts every change of what is drawn or where (an instance joining, leaving, moving, or its file read): a view that
   *  saw this count before has nothing to ask again. */
  version = 0;
  private changed = new Set<Batch>();
  private fresh: string[] = [];
  /** Each list's arrays and the `hidden` of the last sync: a list whose arrays and `hidden` are the same ones again is
   *  passed over (a doc is changed by replacing what changes, as React state is). */
  private last = new Map<string, { sources: readonly unknown[]; hidden: unknown }>();
  /** Asked for each row's matrix before `placed` is; set it before the first sync. */
  poser: Poser | null = null;

  /** The instances follow `doc`: moved rows move, added rows join their file's batch, removed rows leave theirs (later
   *  rows shift down). `hidden`: rows not drawn; pass the same function while it gives the same answers, so that the
   *  lists the edit left alone are passed over. */
  sync(doc: PlacingDoc, hidden?: (layer: string, row: number) => boolean): Synced {
    const lists = placingLists(doc), named = new Set(lists.map((l) => l.layer));
    for (const list of lists) this.syncList(list, hidden);
    // A layer the map no longer has (a rule taken away, or undone): its rows leave the picture.
    for (const [layer, places] of this.layers) {
      if (named.has(layer)) continue;
      for (const p of places) this.leave(p);
      this.layers.delete(layer);
      this.last.delete(layer);
    }
    return this.changes();
  }

  /** The rows of `layer` are asked their matrices again (the poser's answers changed): each moves, goes or comes back. */
  repose(layer: string): Synced {
    for (const p of this.layers.get(layer) ?? []) {
      p.matrix = undefined;
      this.draw(p, true);
    }
    return this.changes();
  }

  private changes(): Synced {
    const out = { batches: [...this.changed], files: this.fresh };
    this.changed = new Set();
    this.fresh = [];
    return out;
  }

  /** `p` is drawn as it is wanted now: in its file's batch with its matrix, or in none. */
  private draw(p: Place, moved: boolean): void {
    const m = p.shown ? matrixOf(p, this.poser) : null;
    if (!m) this.leave(p);
    else if (!p.batch) this.join(p, this.batchFor(p.file, p.group), m);
    else if (moved) this.write(p, m);
  }

  /** `file`'s triangles have been read (null: it is missing or does not read): its drawn instances can be picked. Gives
   *  its batches. */
  setShape(file: string, shape: Shape | null): Batch[] {
    this.shapes.set(file, shape);
    const mine = [...this.batches.values()].filter((b) => b.file === file);
    for (const b of mine) for (const p of b.owners) this.regrid(p);
    return mine;
  }

  /** The drawn rows `ray` passes through, nearest first. `skip`: groups not drawn. */
  pick(ray: Ray, skip?: (group: string) => boolean): Hit[] {
    const length = Math.hypot(ray.way.x, ray.way.y, ray.way.z), out: Hit[] = [];
    if (!(length > 0) || ![ray.from.x, ray.from.y, ray.from.z].every(Number.isFinite)) return out;
    for (const p of this.grid.along(ray)) {
      const shape = this.shapes.get(p.file), m = p.matrix;
      if (!p.batch || !shape || !m || skip?.(p.group)) continue;
      const t = hitShape(shape, clientOf(m), ray);
      if (t !== null) out.push({ layer: p.layer, row: p.row, distance: t * length });
    }
    return out.sort((a, b) => a.distance - b.distance);
  }

  /** What `view` sees: each batch's `seen` slots (its first `shown`), in the order of the slots. An instance is seen
   *  when its ball meets the six planes' inside and is within its group's reach of the eye; one with no ball is seen. */
  cull(view: View): Seen {
    const { planes, eye, reach, skip } = view;
    for (const c of this.cells.values()) c.state = cellState(c, planes);
    let shown = 0, total = 0;
    for (const b of this.batches.values()) {
      const n = b.owners.length, far = reach?.(b.group) ?? Infinity, near = far !== Infinity;
      total += n;
      if (skip?.(b.group)) {
        b.shown = 0;
        continue;
      }
      if (b.seen.length < n) b.seen = new Uint32Array(b.matrices.length / MATRIX);
      let k = 0;
      for (let i = 0; i < n; i++) {
        const p = b.owners[i]!, c = p.cell;
        if (c) {
          if (c.state === OUT) continue;
          if (near && Math.hypot(p.bx - eye[0], p.by - eye[1], p.bz - eye[2]) - p.br > far) continue;
          if (c.state === CUT && !this.ballIn(p, planes)) continue;
        }
        b.seen[k++] = i;
      }
      b.shown = k;
      shown += k;
    }
    return { shown, total };
  }

  private ballIn(p: Place, planes: ArrayLike<number>): boolean {
    for (let i = 0; i < 24; i += 4) if (planes[i]! * p.bx + planes[i + 1]! * p.by + planes[i + 2]! * p.bz + planes[i + 3]! < -p.br) return false;
    return true;
  }

  /** The eight corners of the box around row's model as it is placed now; null when its file has no triangles read, or
   *  its placement gives no direction. A hidden or thinned row still has its box when its file has been read. */
  corners(layer: string, row: number): V3[] | null {
    const p = this.layers.get(layer)?.[row], shape = p && this.shapes.get(p.file), m = p && matrixOf(p, this.poser);
    return shape && m ? boxCorners(shape.box, clientOf(m)) : null;
  }

  /** Every row the picture draws a model for, seen from above (client space): the middle of the box around it and half
   *  that box's longer side. A row that is hidden or thinned, or whose file is not read, is not among them. */
  footprints(): Footprint[] {
    const out: Footprint[] = [];
    for (const places of this.layers.values())
      for (const p of places) {
        const shape = p?.batch ? this.shapes.get(p.file) : null, m = p?.matrix;
        if (!shape || !m) continue;
        const b = placedBox(shape.box, clientOf(m));
        out.push({ layer: p.layer, row: p.row, group: p.group, x: (b[0] + b[3]) / 2, z: (b[2] + b[5]) / 2, r: Math.max(b[3] - b[0], b[5] - b[2]) / 2 });
      }
    return out;
  }

  /** Every row the picture draws a model for (as `footprints`), with what drawing it costs and where it stands. */
  drawnRows(): DrawnRow[] {
    const out: DrawnRow[] = [], sizes = new Map<Shape, number>();
    const size = (s: Shape) => sizes.get(s) ?? (sizes.set(s, s.parts.reduce((n, part) => n + Math.floor(part.indices.length / 3), 0)), sizes.get(s)!);
    for (const places of this.layers.values())
      for (const p of places) {
        const shape = p?.batch ? this.shapes.get(p.file) : null, m = p?.matrix;
        if (!shape || !m) continue;
        const b = placedBox(shape.box, clientOf(m));
        out.push({ layer: p.layer, row: p.row, group: p.group, file: p.file, x: (b[0] + b[3]) / 2, z: (b[2] + b[5]) / 2, triangles: size(shape), matrix: m });
      }
    return out;
  }

  /** How many rows of `group` the picture holds now: those in a batch whose file `read` says has parts to draw. A row
   *  that is hidden, thinned, names no file, or is given no matrix is in none. */
  drawn(group: string, read: (file: string) => boolean): number {
    let n = 0;
    for (const b of this.batches.values()) if (b.group === group && read(b.file)) n += b.owners.length;
    return n;
  }

  /** The place of a row as last synced (tests and the picture's checks). */
  placeOf(layer: string, row: number): Place | undefined {
    return this.layers.get(layer)?.[row];
  }

  private syncList(list: PlacingList, hidden?: (layer: string, row: number) => boolean): void {
    const was = this.last.get(list.layer), places = this.layers.get(list.layer) ?? [];
    if (was && was.hidden === hidden && was.sources.length === list.sources.length && was.sources.every((s, k) => s === list.sources[k])) return;
    this.last.set(list.layer, { sources: list.sources, hidden });
    this.layers.set(list.layer, places);
    if (list.count === places.length - 1) this.takeOutRemoved(list, places);
    for (let i = 0; i < list.count; i++) {
      const file = list.file(i), placement = list.placement(i), kept = list.kept(i);
      const p = (places[i] ??= { layer: list.layer, row: i, group: list.group, file, src: placement, bx: 0, by: 0, bz: 0, br: -1, cell: null, at: null, matrix: undefined, batch: null, slot: -1, shown: false });
      p.row = i;
      const moved = kept ? !p.at || !holds(p.at, placement) : p.src !== placement || p.at !== null;
      if (moved) ((p.src = placement), (p.at = kept ? numbersOf(placement) : null), (p.matrix = undefined));
      if (p.file !== file || p.group !== list.group) (this.leave(p), (p.file = file), (p.group = list.group));
      p.shown = file !== "" && kept && !hidden?.(list.layer, i);
      this.draw(p, moved);
    }
    for (let i = list.count; i < places.length; i++) this.leave(places[i]!);
    places.length = list.count;
  }

  /** One row taken out of the middle: when every later row is the one after it before, its place goes and the later
   *  ones move down with their instances, so they are not all rewritten. */
  private takeOutRemoved(list: PlacingList, places: Place[]): void {
    const was = (p: Place, i: number) => p.file === list.file(i) && (p.at ? holds(p.at, list.placement(i)) : p.src === list.placement(i));
    let gone = 0;
    while (gone < list.count && was(places[gone]!, gone)) gone++;
    if (gone === list.count) return; // the last row went: the sync drops it
    for (let i = gone; i < list.count; i++) if (!was(places[i + 1]!, i)) return;
    this.leave(places[gone]!);
    places.splice(gone, 1);
  }

  /** The picture has taken `b`'s changed slots. */
  taken(b: Batch): void {
    b.from = 1;
    b.to = 0;
  }

  private batchFor(file: string, group: string): Batch {
    const key = `${file}|${group}`;
    let b = this.batches.get(key);
    if (!b) {
      b = { key, file, group, owners: [], matrices: new Float32Array(FIRST_ROOM * MATRIX), from: 1, to: 0, seen: new Uint32Array(FIRST_ROOM), shown: 0 };
      this.batches.set(key, b);
      this.fresh.push(file);
    }
    return b;
  }

  private join(p: Place, b: Batch, m: number[]): void {
    if ((b.owners.length + 1) * MATRIX > b.matrices.length) {
      const more = new Float32Array(b.matrices.length * 2);
      more.set(b.matrices);
      b.matrices = more;
    }
    p.batch = b;
    p.slot = b.owners.length;
    b.owners.push(p);
    this.write(p, m);
  }

  /** `p` draws nothing: the last instance of its batch takes its slot. */
  private leave(p: Place): void {
    const b = p.batch;
    if (!b) return;
    const last = b.owners.pop()!;
    if (last !== p) {
      b.owners[p.slot] = last;
      last.slot = p.slot;
      b.matrices.copyWithin(p.slot * MATRIX, b.owners.length * MATRIX, (b.owners.length + 1) * MATRIX);
      this.dirty(b, p.slot);
    }
    this.changed.add(b);
    p.batch = null;
    p.slot = -1;
    this.grid.drop(p);
    this.stand(p, null);
    this.version++;
  }

  private write(p: Place, m: number[]): void {
    p.batch!.matrices.set(m, p.slot * MATRIX);
    this.dirty(p.batch!, p.slot);
    this.regrid(p);
  }

  private dirty(b: Batch, slot: number): void {
    if (b.from > b.to) b.from = b.to = slot;
    else ((b.from = Math.min(b.from, slot)), (b.to = Math.max(b.to, slot)));
    this.changed.add(b);
    this.version++;
  }

  private regrid(p: Place): void {
    const shape = this.shapes.get(p.file), m = p.matrix, box = p.batch && shape && m ? placedBox(shape.box, clientOf(m)) : null;
    if (box) this.grid.put(p, box);
    else this.grid.drop(p);
    this.stand(p, box);
    this.version++;
  }

  /** `p`'s ball is the one around `box` (client space), and it stands in the cell its middle is in; null: it has none. */
  private stand(p: Place, box: readonly number[] | null): void {
    const [x0, y0, z0, x1, y1, z1] = (box ?? []) as [number, number, number, number, number, number];
    const r = box ? Math.hypot(x1 - x0, y1 - y0, z1 - z0) / 2 : -1, x = (x0 + x1) / 2, y = (y0 + y1) / 2, z = -(z0 + z1) / 2;
    const has = r >= 0 && Number.isFinite(r) && Number.isFinite(x) && Number.isFinite(y) && Number.isFinite(z);
    const kx = Math.floor(x / VIEW_CELL), kz = Math.floor(z / VIEW_CELL), was = p.cell;
    // A map is far inside 2^15 cells a side; a ball farther out than that stands in no cell and is always seen.
    const key = has && Math.abs(kx) < 32768 && Math.abs(kz) < 32768 ? (kx + 32768) * 65536 + (kz + 32768) : null;
    let cell = key === null ? null : (this.cells.get(key) ?? null);
    if (key !== null && !cell) this.cells.set(key, (cell = { x: kx * VIEW_CELL, z: kz * VIEW_CELL, lo: Infinity, hi: -Infinity, pad: 0, n: 0, state: IN }));
    if (was !== cell) {
      if (was && --was.n === 0) this.cells.delete((was.x / VIEW_CELL + 32768) * 65536 + (was.z / VIEW_CELL + 32768));
      if (cell) cell.n++;
      p.cell = cell;
    }
    if (!cell) return void (p.br = -1);
    [p.bx, p.by, p.bz, p.br] = [x, y, z, r];
    cell.lo = Math.min(cell.lo, y - r);
    cell.hi = Math.max(cell.hi, y + r);
    cell.pad = Math.max(cell.pad, r);
  }
}
