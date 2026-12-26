// The views a model is inspected in: a file's mesh, a row's model and the record editor's stage are drawn by one
// viewer, which is made anew when the graphics card takes its drawing away. The screens reach React, three.js and
// Tauri, so their wiring is read; the rule of the remake is run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { MOST_REMAKES, NO_REMAKES, REMAKES_FORGOTTEN_MS, afterLoss } from "../../src/components/viewRemake.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const FILE = "src/features/legacy/LegacyModel.tsx";
const ROW = "src/features/ModelViewer.tsx";
const STAGE = "src/features/record/RecordStage.tsx";
const VIEWER = "src/components/ModelViewport.tsx";

test("a file's mesh, a row's model and the record's stage are drawn by the one viewer, and none has a renderer of its own", () => {
  for (const path of [FILE, ROW, STAGE]) {
    assert.match(read(path), /<ModelViewport\s/, path);
    assert.doesNotMatch(read(path), /new THREE\.WebGLRenderer|from "three"|OrbitControls/, `${path} draws nothing itself`);
  }
  // Both routes turn what the studio answers into the viewer's meshes with the same function.
  assert.match(read(FILE), /const meshes = useMemo\(\(\) => viewMeshes\(info, buffers, textures\), \[info, buffers, textures\]\);/);
  assert.match(read(ROW), /const meshes = useMemo\(\(\) => viewMeshes\(info, buffers \?\? \[\], textures\), \[info, buffers, textures\]\);/);
});

test("what a file's view has that a row's has not is asked of the viewer, not drawn beside it", () => {
  const file = read(FILE);
  assert.match(file, /<ModelViewport meshes=\{meshes\} options=\{options\} alphaMode=\{alpha \?\? undefined\} fitKey=\{String\(info\.modelId\)\} floor=\{floor\.current\} aim=\{from\} turnLock=\{turnLock\} walk=\{walk\} \/>/);
  // A walk is the file view's own numbers (how fast, how far behind) handed over as one object; outside, there is none.
  assert.match(file, /if \(camera === "outside"\) return null;/);
  assert.match(file, /walker\.current = step\(walker\.current, keys\.current, seconds, size \/ 4\);/);
  assert.match(file, /body: third \? \{ at: \[walker\.current\.x, walker\.current\.y, walker\.current\.z\], yaw: walker\.current\.yaw \} : null/);
  const viewer = read(VIEWER);
  assert.match(viewer, /c\.controls\.enabled = !walk;/);
  assert.match(viewer, /onDoubleClick=\{walk \? undefined : fit\}/, "a double click does not throw a walker out of the mesh");
  // The camera stays where the user put it when the file's document draws a step: it is fitted once per model.
  assert.match(viewer, /if \(fitKey === undefined\) fit\(\);/);
});

test("a view that lost its drawing is made anew with what it showed, from where it looked", () => {
  const viewer = read(VIEWER);
  assert.match(viewer, /renderer\.domElement\.addEventListener\("webglcontextlost", onLost\);/);
  assert.match(viewer, /if \(closing\) return; \/\/ this view's own end/, "the view's own end is no loss to recover from");
  assert.match(viewer, /closing = true;\s+looked\.current = \{ position: camera\.position\.clone\(\), target: controls\.target\.clone\(\) \};/);
  // Everything drawn is put into the new renderer: the meshes, the lines, how they look, what is hidden.
  for (const deps of ["[meshes, era]", "[overlay, era]", "[apart, meshes, era]", "[options, selected, alphaMode, dimRest, era]", "[hidden, era]", "[turning, era]"]) assert.ok(viewer.includes(`}, ${deps});`), deps);
  assert.match(viewer, /const prev = shown\.current\?\.era === era \? shown\.current\.meshes : null;/, "a new renderer holds nothing of the old one's meshes");
  assert.match(viewer, /c\.controls\.target\.copy\(was\.target\);\s+c\.camera\.position\.copy\(was\.position\);/);
});

test("a drawing lost again and again is not remade for ever: the view says so and waits", () => {
  let r = NO_REMAKES;
  const seen: boolean[] = [];
  for (let i = 0; i < MOST_REMAKES + 2; i++) {
    const { next, anew } = afterLoss(r, 1_000 + i * 100);
    seen.push(anew);
    r = next;
  }
  assert.deepEqual(seen, [true, true, true, false, false]);
  // A view that drew undisturbed for a while starts counting anew.
  const later = afterLoss(r, r.since + REMAKES_FORGOTTEN_MS + 1);
  assert.deepEqual(later, { next: { count: 1, since: r.since + REMAKES_FORGOTTEN_MS + 1 }, anew: true });
  assert.equal(afterLoss(r, r.since + REMAKES_FORGOTTEN_MS).anew, false, "not a moment earlier");
  assert.match(read(VIEWER), /if \(anew\) setEra\(\(n\) => n \+ 1\);\s+else setLost\(true\);/);
  assert.match(read(VIEWER), /Nothing of the model was changed\./);
});

test("an answer that comes after its view is gone is thrown away, and a model it opened is closed", () => {
  // A tab closed, another row picked, a project switched: each ends the effect that asked.
  assert.match(read(ROW), /\.then\(\(i\) => \{\s+if \(cancelled\) return close\(i\.modelId\);/);
  assert.match(read(FILE), /\.then\(\(o\) => \{\s+if \(cancelled\) return void api\.modelClose\(o\.info\.modelId\)\.catch\(\(\) => undefined\);/);
  const stage = read(STAGE);
  assert.match(stage, /const buffers = live \? await api\.modelFrame\(info\.modelId, null\) : \[\];\s+if \(!live\) return drop\(opened\);/);
  assert.match(stage, /\(t\) => live && \(setNoModel\(null\), setTarget\(/);
  // A file's mesh pane belongs to one opened model: another model is another pane, with nothing of the old one's.
  assert.match(read(FILE), /<MeshPane key=\{opened\.info\.modelId\} /);
});
