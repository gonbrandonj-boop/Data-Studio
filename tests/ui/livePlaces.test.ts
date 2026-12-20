// The placed models kept in step with the rows: which instance draws each row, moves, adds, removals and hidden rows, and
// picking them by a ray (triangles in the instance's frame, a grid over x and z) and their boxes, all in client space.
import { test } from "node:test";
import assert from "node:assert/strict";
import * as THREE from "three";
import { GRASS_MOST, placed, type PlacingDoc } from "../../src/features/servermap/clientModels.ts";
import { Places } from "../../src/features/servermap/livePlaces.ts";
import { boxCorners, clientOf, Grid, hitShape, hitTriangle, inverted, placedBox, shapeOf, throughBox, type Box, type Ray, type Shape } from "../../src/features/servermap/modelPick.ts";

const v = (x: number, y: number, z: number) => ({ x, y, z });
/** A placement at client x, y, z looking along `forward`. */
const at = (x: number, z: number, forward = v(0, 0, 1), y = 0) => ({ position: v(x, y, z), forward, up: v(0, 1, 0) });
type Row = { index: number; placement: ReturnType<typeof at> };
/** A doc whose list k is `lists[k]` (names, rows), and `objects`. */
const docOf = (lists: Record<number, { names: string[]; rows: Row[] }>, objects: { model: string; placement: ReturnType<typeof at> }[] = []): PlacingDoc =>
  ({ placements: Array.from({ length: 7 }, (_, k) => lists[k] ?? { names: [], rows: [] }), objects }) as unknown as PlacingDoc;

/** The triangles of the box `b` (12, both faces need not be listed: the test is two-sided). */
function boxShape(b: Box): Shape {
  const positions: number[] = [];
  for (let c = 0; c < 8; c++) positions.push(b[c & 1 ? 3 : 0], b[c & 2 ? 4 : 1], b[c & 4 ? 5 : 2]);
  const faces = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
  const indices = faces.flatMap(([a, b2, c, d]) => [a!, b2!, c!, a!, c!, d!]);
  return shapeOf([{ positions, indices }])!;
}
const CUBE = boxShape([-1, 0, -1, 1, 2, 1]);
const TREE = "entity\\tree\\oak.3do", BUSH = "entity\\tree\\bush.3do";
const down = (x: number, z: number): Ray => ({ from: v(x, 50, z), way: v(0, -1, 0) });
const rows = (hits: { layer: string; row: number }[]) => hits.map((h) => `${h.layer}#${h.row}`);

/** Four trees at x = 0, 10, 20, 30 (row 2 a bush), three objects, all files read. */
function scene() {
  const trees = { names: ["oak.3DO", "bush.3DO"], rows: [0, 10, 20, 30].map((x, i) => ({ index: i === 2 ? 1 : 0, placement: at(x, 0) })) };
  const objects = [0, 10, 20].map((x) => ({ model: "box.3DO", placement: at(x, 50) }));
  const places = new Places(), first = places.sync(docOf({ 2: trees }, objects));
  for (const f of first.files) places.setShape(f, CUBE);
  first.batches.forEach((b) => places.taken(b)); // as the picture takes them
  return { places, trees, objects, first };
}

test("each row has its instance in its file's batch, by layer; the objects are a layer of their own", () => {
  const { places, first } = scene();
  assert.deepEqual(first.files.sort(), [BUSH, TREE, "entity\\object\\box.3do"].sort());
  const oak = places.batches.get(`${TREE}|tree`)!;
  assert.equal(oak.owners.length, 3);
  assert.deepEqual(oak.owners.map((p) => `${p.layer}#${p.row}`), ["pl:2#0", "pl:2#1", "pl:2#3"]);
  const row3 = places.placeOf("pl:2", 3)!;
  assert.deepEqual([...oak.matrices.slice(row3.slot * 16, row3.slot * 16 + 16)], placed(at(30, 0))!.map(Math.fround));
  assert.equal(places.batches.get("entity\\object\\box.3do|shape")!.owners.length, 3);
  assert.deepEqual(rows(places.pick(down(10, 50))), ["objects#1"]);
  assert.deepEqual(rows(places.pick(down(20, 0))), ["pl:2#2"]);
});

test("thinned grass has no instance and is never picked; the kept rows are", () => {
  const count = GRASS_MOST * 2 + 1, step = 3; // ceil(count / GRASS_MOST)
  const grass = { names: ["g.3DO"], rows: Array.from({ length: count }, (_, i) => ({ index: 0, placement: at((i % 200) * 4, Math.floor(i / 200) * 4) })) };
  const places = new Places();
  places.sync(docOf({ 3: grass }));
  places.setShape("entity\\grass\\g.3do", CUBE);
  assert.equal(places.batches.get("entity\\grass\\g.3do|grass")!.owners.length, Math.ceil(count / step));
  assert.equal(places.placeOf("pl:3", 1)!.batch, null);
  assert.notEqual(places.placeOf("pl:3", 3)!.batch, null);
  assert.deepEqual(rows(places.pick(down(4, 0))), [], "row 1 is thinned");
  assert.deepEqual(rows(places.pick(down(12, 0))), ["pl:3#3"]);
});

test("a moved row moves its own instance only; the old place is empty, the new one picks it", () => {
  const { places, trees, objects } = scene();
  const moved = { ...trees, rows: trees.rows.map((r, i) => (i === 1 ? { ...r, placement: at(10, 100) } : r)) };
  const { batches, files } = places.sync(docOf({ 2: moved }, objects));
  assert.deepEqual(files, []);
  assert.deepEqual(batches.map((b) => b.key), [`${TREE}|tree`]);
  const p = places.placeOf("pl:2", 1)!;
  assert.deepEqual([batches[0]!.from, batches[0]!.to], [p.slot, p.slot], "one slot to upload");
  assert.deepEqual(rows(places.pick(down(10, 0))), []);
  assert.deepEqual(rows(places.pick(down(10, 100))), ["pl:2#1"]);
  assert.equal(places.sync(docOf({ 2: moved }, objects)).batches.length, 0, "the same doc changes nothing");
});

test("an added row naming a new file is listed to read, picked once its triangles are there", () => {
  const { places, trees, objects } = scene();
  const more = [...objects, { model: "new.3DO", placement: at(40, 50) }];
  const { files } = places.sync(docOf({ 2: trees }, more));
  assert.deepEqual(files, ["entity\\object\\new.3do"]);
  assert.equal(places.corners("objects", 3), null, "not read yet");
  assert.deepEqual(rows(places.pick(down(40, 50))), []);
  places.setShape("entity\\object\\new.3do", CUBE);
  assert.deepEqual(rows(places.pick(down(40, 50))), ["objects#3"]);
});

test("a removed row goes and the later rows shift down with their instances", () => {
  const { places, trees, objects } = scene();
  const fewer = { ...trees, rows: trees.rows.filter((_, i) => i !== 1) };
  const { batches } = places.sync(docOf({ 2: fewer }, objects));
  assert.deepEqual(batches.map((b) => b.key), [`${TREE}|tree`], "the bush's batch is not touched");
  assert.equal(places.batches.get(`${TREE}|tree`)!.owners.length, 2);
  assert.deepEqual(rows(places.pick(down(10, 0))), []);
  assert.deepEqual(rows(places.pick(down(20, 0))), ["pl:2#1"]);
  assert.deepEqual(rows(places.pick(down(30, 0))), ["pl:2#2"]);
  assert.equal(places.placeOf("pl:2", 3), undefined);
  // The objects' last row removed, too.
  places.sync(docOf({ 2: fewer }, objects.slice(0, 2)));
  assert.deepEqual(rows(places.pick(down(20, 50))), []);
});

test("hidden rows are not drawn nor picked, and come back when shown", () => {
  const { places, trees, objects } = scene();
  const doc = docOf({ 2: trees }, objects);
  places.sync(doc, (layer, row) => layer === "pl:2" && row === 0);
  assert.equal(places.placeOf("pl:2", 0)!.batch, null);
  assert.deepEqual(rows(places.pick(down(0, 0))), []);
  assert.ok(places.corners("pl:2", 0), "its box is still known");
  places.sync(doc);
  assert.deepEqual(rows(places.pick(down(0, 0))), ["pl:2#0"]);
});

test("picks are nearest first, at the distance to the first triangle, with the scene's z negated", () => {
  const { places } = scene();
  // Along +z at x = 0, y = 1: the tree at z = 0 (face z = -1), then the object at z = 50 (face z = 49).
  const hits = places.pick({ from: v(0, 1, -20), way: v(0, 0, 2) });
  assert.deepEqual(rows(hits), ["pl:2#0", "objects#0"]);
  assert.ok(Math.abs(hits[0]!.distance - 19) < 1e-6 && Math.abs(hits[1]!.distance - 69) < 1e-6);
  assert.deepEqual(rows(places.pick({ from: v(0, 1, 70), way: v(0, 0, -1) })), ["objects#0", "pl:2#0"]);
  assert.deepEqual(places.pick({ from: v(0, 1, -20), way: v(0, 0, 0) }), [], "no direction, no hits");
});

test("a ray meets a triangle from either face, and misses beside it or behind its start", () => {
  const p = [0, 0, 0, 1, 0, 0, 0, 1, 0];
  assert.equal(hitTriangle(p, 0, 3, 6, [0.2, 0.2, 5], [0, 0, -1]), 5);
  assert.equal(hitTriangle(p, 0, 3, 6, [0.2, 0.2, -5], [0, 0, 2]), 2.5, "the back face");
  assert.equal(hitTriangle(p, 0, 3, 6, [0.8, 0.8, 5], [0, 0, -1]), null, "beside it");
  assert.equal(hitTriangle(p, 0, 3, 6, [0.2, 0.2, 5], [0, 0, 1]), null, "behind");
  assert.equal(hitTriangle(p, 0, 3, 6, [0.2, 0.2, 0], [1, 0, 0]), null, "along its plane");
});

test("a turned instance is met as drawn: a plank along its right turns with its forward", () => {
  const plank = boxShape([-5, 0, -0.1, 5, 1, 0.1]), across: Ray = { from: v(-50, 0.5, 24), way: v(1, 0, 0) };
  // Looking along +x, its right is the client's -z: it spans z 15..25 at x = 10.
  const turned = clientOf(placed(at(10, 20, v(1, 0, 0)))!);
  assert.ok(Math.abs(hitShape(plank, turned, across)! - 59.9) < 1e-6);
  assert.equal(hitShape(plank, clientOf(placed(at(10, 20))!), across), null, "unturned it spans x 5..15 at z = 20");
  const corners = boxCorners(plank.box, turned).map(({ x, y, z }) => [x, y, z].map((n) => Math.round(n * 1000) / 1000 + 0).join(","));
  const want = [];
  for (const x of [9.9, 10.1]) for (const y of [0, 1]) for (const z of [15, 25]) want.push([x, y, z].join(","));
  assert.deepEqual(corners.sort(), want.sort());
});

test("the inverse of a placed matrix is three.js's", () => {
  const m = clientOf(placed({ position: v(3, 4, 5), forward: v(1, 2, 3), up: v(0.2, 1, 0) })!);
  const mine = inverted(m)!, theirs = new THREE.Matrix4().fromArray(m).invert().toArray();
  mine.forEach((x, i) => assert.ok(Math.abs(x - theirs[i]!) < 1e-9));
});

/** A seeded random number in [0, 1). */
function seeded(seed: number) {
  return () => ((seed = (seed * 1103515245 + 12345) % 2 ** 31), seed / 2 ** 31);
}

test("the grid gives every box a ray passes through, as a loop over all does", () => {
  const rnd = seeded(7), grid = new Grid<number>(), boxes: Box[] = [];
  for (let i = 0; i < 2000; i++) {
    const x = rnd() * 1000 - 100, y = rnd() * 50, z = rnd() * 1000 - 100, s = rnd() * (i % 50 === 0 ? 300 : 6);
    boxes.push([x, y, z, x + s, y + s, z + s]);
    grid.put(i, boxes[i]!);
  }
  for (let i = 0; i < 2000; i += 7) grid.drop(i);
  for (let r = 0; r < 300; r++) {
    const ray: Ray = { from: v(rnd() * 1200 - 200, rnd() * 100, rnd() * 1200 - 200), way: v(rnd() - 0.5, r % 3 === 0 ? 0 : rnd() - 0.5, r % 10 === 0 ? 0 : rnd() - 0.5) };
    const got = grid.along(ray), o = [ray.from.x, ray.from.y, ray.from.z], d = [ray.way.x, ray.way.y, ray.way.z];
    boxes.forEach((b, i) => i % 7 !== 0 && throughBox(b, o, d) && assert.ok(got.has(i), `ray ${r} box ${i}`));
  }
});

test("picks through the grid are the rows a loop over every instance finds, after moves, adds and removals", () => {
  const rnd = seeded(11), shapes = new Map([[TREE, CUBE], [BUSH, boxShape([-3, 0, -0.5, 3, 4, 0.5])]]);
  const row = (): Row => ({ index: rnd() < 0.5 ? 0 : 1, placement: at(rnd() * 400, rnd() * 400, v(rnd() - 0.5, 0, rnd() - 0.5), rnd() * 5) });
  let list = { names: ["oak.3DO", "bush.3DO"], rows: Array.from({ length: 400 }, row) };
  const places = new Places();
  const hidden = (layer: string, r: number) => r % 13 === 0;
  const check = () => {
    for (let r = 0; r < 150; r++) {
      const ray: Ray = { from: v(rnd() * 400, 30, rnd() * 400), way: v(rnd() - 0.5, -rnd(), rnd() - 0.5) };
      const brute = list.rows.flatMap((w, i) => {
        const m = placed(w.placement), shape = shapes.get(w.index === 0 ? TREE : BUSH)!;
        const t = m && !hidden("pl:2", i) ? hitShape(shape, clientOf(m), ray) : null;
        return t === null ? [] : [`pl:2#${i}`];
      });
      assert.deepEqual(rows(places.pick(ray)).sort(), brute.sort(), `ray ${r}`);
    }
  };
  places.sync(docOf({ 2: list }), hidden);
  shapes.forEach((s, f) => places.setShape(f, s));
  check();
  for (let step = 0; step < 30; step++) {
    const k = Math.floor(rnd() * list.rows.length), rows2 = [...list.rows];
    if (step % 3 === 0) rows2.splice(k, 1);
    else if (step % 3 === 1) rows2.push(row());
    else rows2[k] = row();
    list = { ...list, rows: rows2 };
    places.sync(docOf({ 2: list }), hidden);
  }
  check();
});

test("the box around a turned box holds all its corners", () => {
  const m = clientOf(placed(at(5, 5, v(1, 0, 1)))!), b: Box = [-2, 0, -1, 2, 3, 1], around = placedBox(b, m);
  for (const c of boxCorners(b, m)) [c.x, c.y, c.z].forEach((n, a) => assert.ok(n >= around[a]! - 1e-9 && n <= around[a + 3]! + 1e-9));
});

// ---- what a view sees ----

/** The six planes of a camera, as `Places.cull` takes them: the inside where a x + b y + c z + d >= 0. */
function planesOf(camera: THREE.Camera): Float64Array {
  camera.updateMatrixWorld(true);
  const f = new THREE.Frustum().setFromProjectionMatrix(new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse));
  return Float64Array.from(f.planes.flatMap((p) => [p.normal.x, p.normal.y, p.normal.z, p.constant]));
}
/** The slots a view must see, the slow way: every instance's ball against every plane, and its distance. */
function bruteSeen(places: Places, key: string, planes: Float64Array, eye: readonly number[], far: number, shapes: Map<string, Shape>): number[] {
  const b = places.batches.get(key)!, out: number[] = [];
  b.owners.forEach((p, slot) => {
    const box = placedBox(shapes.get(p.file)!.box, clientOf(p.matrix!));
    const x = (box[0] + box[3]) / 2, y = (box[1] + box[4]) / 2, z = -(box[2] + box[5]) / 2, r = Math.hypot(box[3] - box[0], box[4] - box[1], box[5] - box[2]) / 2;
    for (let i = 0; i < 24; i += 4) if (planes[i]! * x + planes[i + 1]! * y + planes[i + 2]! * z + planes[i + 3]! < -r) return;
    if (Math.hypot(x - eye[0]!, y - eye[1]!, z - eye[2]!) - r > far) return;
    out.push(slot);
  });
  return out;
}

test("a view sees exactly the instances whose ball meets it, after moves, additions and removals too", () => {
  let seed = 7;
  const rnd = () => ((seed = (seed * 1664525 + 1013904223) >>> 0), seed / 2 ** 32);
  const shapes = new Map<string, Shape>([[TREE, boxShape([-2, 0, -2, 2, 9, 2])], [BUSH, boxShape([-40, -3, -25, 40, 30, 25])]]);
  const row = (): Row => ({ index: rnd() < 0.8 ? 0 : 1, placement: at(rnd() * 2048, rnd() * 2048, v(rnd() - 0.5, 0, rnd() - 0.5), rnd() * 120 - 20) });
  let list = { names: ["oak.3DO", "bush.3DO"], rows: Array.from({ length: 6000 }, row) };
  const places = new Places();
  places.sync(docOf({ 2: list }));
  shapes.forEach((s, f) => places.setShape(f, s));
  const camera = new THREE.PerspectiveCamera(50, 1.7, 1, 6000), flat = new THREE.OrthographicCamera(-300, 300, 200, -200, 1, 5000);
  let cut = 0, none = 0, all = 0;
  const check = (views: number) => {
    for (let n = 0; n < views; n++) {
      const eye = n % 5 === 4 ? flat : camera, far = n % 3 === 0 ? 150 + rnd() * 600 : Infinity;
      // From above the whole map, from inside it looking along the ground, and from outside looking away.
      if (n % 7 === 0) (eye.position.set(1024, 2500, -1024), eye.lookAt(1024, 0, -1024));
      else if (n % 7 === 1) (eye.position.set(-900, 60, 900), eye.lookAt(-5000, 0, 5000));
      else (eye.position.set(rnd() * 2048, 10 + rnd() * 300, -rnd() * 2048), eye.lookAt(rnd() * 2048, rnd() * 60, -rnd() * 2048));
      const planes = planesOf(eye), at3 = [eye.position.x, eye.position.y, eye.position.z] as const;
      const seen = places.cull({ planes, eye: at3, reach: (group) => (group === "tree" ? far : Infinity) });
      let shown = 0, total = 0;
      for (const [key, b] of places.batches) {
        const want = bruteSeen(places, key, planes, at3, far, shapes);
        assert.deepEqual([...b.seen.subarray(0, b.shown)], want, `view ${n}, ${key}`);
        shown += b.shown;
        total += b.owners.length;
      }
      assert.deepEqual(seen, { shown, total });
      if (shown === 0) none++;
      else if (shown === total) all++;
      else cut++;
    }
  };
  check(70);
  for (let step = 0; step < 300; step++) {
    const k = Math.floor(rnd() * list.rows.length), rows2 = [...list.rows];
    if (step % 3 === 0) rows2.splice(k, 1);
    else if (step % 3 === 1) rows2.push(row());
    else rows2[k] = row();
    list = { ...list, rows: rows2 };
    places.sync(docOf({ 2: list }));
  }
  check(70);
  assert.ok(cut > 60 && none > 0 && all > 0, `views that saw a part ${cut}, nothing ${none}, everything ${all}`);
});

test("a view counts every drawn instance, sees none of a group that is not drawn, and all of one with no ball", () => {
  const { places } = scene();
  const camera = new THREE.PerspectiveCamera(50, 1, 1, 500);
  camera.position.set(10, 40, 30);
  camera.lookAt(10, 0, 0); // the trees at z 0 are in it, the objects at z 50 (scene z -50) behind it
  const view = { planes: planesOf(camera), eye: [10, 40, 30] as const };
  assert.deepEqual(places.cull(view), { shown: 4, total: 7 });
  assert.deepEqual(places.cull({ ...view, skip: (group) => group === "tree" }), { shown: 0, total: 7 });
  // A file that is not read has no box: its instances are in every view's count (the picture draws none of them yet).
  const more = new Places();
  more.sync(docOf({ 2: { names: ["oak.3DO"], rows: [{ index: 0, placement: at(5000, 5000) }] } }));
  assert.deepEqual(more.cull(view), { shown: 1, total: 1 });
  // What changes what is drawn is counted, so a view knows to ask again; asking changes nothing.
  const before = places.version;
  places.cull(view);
  assert.equal(places.version, before);
  places.sync(docOf({ 2: { names: ["oak.3DO"], rows: [{ index: 0, placement: at(3, 3) }] } }));
  assert.ok(places.version > before);
});
