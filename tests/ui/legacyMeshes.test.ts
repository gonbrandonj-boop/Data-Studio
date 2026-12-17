// An old client's mesh viewer: the readers offered by hand, the Box, the walk of first
// and third person, and the commands' keys as the Rust side takes them. The view reaches React, three.js and
// Tauri, so its source is read, not run; the viewer itself is checked in the app.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { crateSource } from "./crateSource.ts";
import { NO_KEYS, boxLines, eye, keyOf, look, readerOfName, readersFor, startOf, step, type Walker } from "../../src/features/legacy/meshView.ts";
import type { ModelInfo } from "../../src/lib/api.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const near = (a: number, b: number) => assert.ok(Math.abs(a - b) < 1e-9, `${a} is not ${b}`);

test("a .3DC or .3DO may be read by any of the client's three character-asset readers; another file by its own", () => {
  assert.deepEqual(readersFor("character"), ["character", "cloth", "item"]);
  assert.deepEqual(readersFor("item"), ["character", "cloth", "item"]);
  assert.deepEqual(readersFor(null), ["character", "cloth", "item"]);
  assert.deepEqual(readersFor("static"), ["static"]);
  assert.equal(readerOfName("EP6 · ALAS_01.3dc"), "character");
  assert.equal(readerOfName("R1_Trade.SMOD"), "static");
  assert.equal(readerOfName("readme.txt"), null);
});

test("the Box gives the counts and the bounding box", () => {
  const mesh = { name: "m", vertices: 3, triangles: 1, texture: null, skinned: false, colors: false, unlit: false, alpha: null, lightmap: null };
  const info = { meshes: [mesh, { ...mesh, vertices: 4, triangles: 2 }], textures: [], joints: 2, morph: null, bounds: [[0, -1, 0], [2, 1, 0.5]] } as unknown as ModelInfo;
  assert.deepEqual(boxLines(info), ["2 meshes, 7 vertices, 3 triangles", "0 textures, 2 bones", "Box 0, -1, 0 to 2, 1, 0.500", "Size 2, 2, 0.500"]);
});

test("first person walks where it looks, turns right with the pointer, and never looks straight up", () => {
  const w: Walker = { x: 0, y: 0, z: 0, yaw: 0, pitch: 0 };
  const ahead = step(w, { ...NO_KEYS, forward: true }, 1, 2);
  assert.deepEqual([ahead.x, ahead.y, ahead.z], [0, 0, -2]);
  const right = step(w, { ...NO_KEYS, right: true, up: true }, 0.5, 2);
  [right.x, right.y, right.z].forEach((v, i) => near(v, [1, 1, 0][i]!));
  const turned = look(w, 100, 0, 0.005 * Math.PI);
  const went = step(turned, { ...NO_KEYS, forward: true }, 1, 1);
  near(went.x, 1);
  near(went.z, 0);
  assert.ok(look(w, 0, -1e6).pitch < Math.PI / 2);
  assert.equal(keyOf("KeyW"), "forward");
  assert.equal(keyOf("ArrowLeft"), "left");
  assert.equal(keyOf("KeyQ"), "down");
  assert.equal(keyOf("KeyX"), null);
});

test("third person looks at the walker from behind and above it; a walk starts at the box's near edge", () => {
  const w: Walker = { x: 1, y: 2, z: 3, yaw: 0, pitch: 0 };
  assert.deepEqual(eye(w, false, 10), { from: [1, 2, 3], at: [1, 2, 2] });
  const third = eye(w, true, 10);
  assert.deepEqual(third.at, [1, 2, 3]);
  assert.deepEqual(third.from, [1, 5, 13]);
  const start = startOf([[-10, 0, -4], [10, 8, 4]]);
  assert.deepEqual([start.x, start.y, start.z], [0, 1.7, 6]);
});

test("the viewer loads on first use and sends what the Rust commands take", () => {
  assert.match(read("src/features/legacy/route.ts"), /export const LegacyModel = lazy\(\(\) => import\("\.\/LegacyModel"\)\);/);
  const api = read("src/lib/legacy/modelsApi.ts");
  const rust = read("src-tauri/src/commands/legacy_models.rs");
  const sent: [string, string[]][] = [
    ["legacy_model_open", ["archiveId", "entry", "reader"]],
    ["legacy_model_alpha", ["archiveId", "entry", "reader"]],
    ["legacy_model_frame", ["modelId", "frame"]],
    ["legacy_model_text", ["archiveId", "entry", "reader", "frame"]],
    ["legacy_model_texture", ["modelId", "path", "slot"]],
  ];
  const snake = (k: string) => k.replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`);
  for (const [command, keys] of sent) {
    assert.ok(api.includes(`("${command}", { ${keys.join(", ")}`) || api.includes(`("${command}", { ${keys.map((k) => (k === "reader" || k === "slot" ? `${k}: ${k} ?? null` : k)).join(", ")} }`), `${command} sends ${keys}`);
    const params = new RegExp(`pub async fn ${command}\\(([^)]*)\\)`).exec(rust)?.[1] ?? "";
    for (const key of keys) assert.ok(new RegExp(`\\b${snake(key)}: `).test(params), `${command} takes ${key}`);
    assert.match(read("src-tauri/src/lib.rs"), new RegExp(`commands::legacy_models::${command},`));
  }
  // The readers' names as serde writes them.
  const reader = /#\[serde\(rename_all = "camelCase"\)\]\s*pub enum Reader \{([^}]*)\}/.exec(crateSource("art", "src/legacy/mod.rs"))?.[1] ?? "";
  const variants = reader.split("\n").map((l) => l.trim()).filter((l) => l && !l.startsWith("//"));
  assert.deepEqual(variants, ["Character,", "Cloth,", "Item,", "Static,", "Morph,", "Dungeon,"]);
});
