// [Studio | Game] in the old-client map page's 3D view, from the game view both map pages load from
// src/features/gameview. The words and the picture's rules are run;
// the screens reach React, three.js and Tauri, so their wiring is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import * as THREE from "three";
import { askAgainIn, fileBlocked, fileNote, gameViewBlocked, still } from "../../src/features/gameview/gameView.ts";
import { seeThrough } from "../../src/features/gameview/seeThrough.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const SHARED = ["gameView.ts", "useGameView.ts", "GameViewSwitch.tsx", "GameViewBar.tsx", "PlacementCard.tsx", "GameViewWords.tsx", "seeThrough.ts", "flyCamera.ts", "flyOrbit.ts", "MapSwitch.tsx"];

test("both map pages load the game view from src/features/gameview; none of it is left in servermap", () => {
  const shared = readdirSync(new URL("../../src/features/gameview/", import.meta.url));
  for (const file of SHARED) assert.ok(shared.includes(file), file);
  const servermap = readdirSync(new URL("../../src/features/servermap/", import.meta.url));
  for (const file of SHARED) assert.ok(!servermap.includes(file), `servermap/${file}`);
  const page = read("src/features/legacy/LegacyMap3D.tsx");
  assert.doesNotMatch(page, /from "\.\.\/servermap\//, "the old-client page needs nothing of servermap");
  for (const file of ["MapPage.tsx", "MapStage.tsx", "MapTab.tsx"]) assert.match(read(`src/features/servermap/${file}`), /from "\.\.\/gameview\//, file);
});

test("the old-client page's 3D view has [Studio | Game] on the file's own client, its map from the file", () => {
  // The 3D view of a .wld is the page's own, with the game view in it, loaded on first use.
  const map = read("src/features/legacy/LegacyMap.tsx");
  assert.match(map, /const LegacyMap3D = lazy\(\(\) => import\("\.\/LegacyMap3D"\)\);/);
  assert.match(map, /<LegacyMap3D archiveId=\{archiveId\} entry=\{entry\} /);
  const page = read("src/features/legacy/LegacyMap3D.tsx");
  // The map and its client come from the file (game_view_file), the source is a legacy client's whatever project is open.
  assert.match(page, /useNoGameView\(map !== null\)/);
  assert.match(page, /useGameView\(game, map \?\? 0, box, stage, side, \{ archiveId, entry \}, edits\)/);
  assert.match(page, /<GameViewSwitch game=\{game\} why=\{why\} onGame=\{setChosen\} \/>/);
  for (const part of [/<GameViewBar /, /<PlacementCard /, /<GameViewWords /, /hoverLabel\(gv\.hit[,)]/]) assert.match(page, part);
  // The start sends the file, which the backend reads its client and map from.
  assert.match(read("src/features/gameview/useGameView.ts"), /api\.gameViewStart\(number, revision, x, z, file, n\.edits\)/);
  assert.match(read("src/lib/api.ts"), /invoke<GameViewFileView>\("game_view_file", \{ archiveId, entry \}\)/);
  // Asked by the page (useGameFile), which also offers Game when the studio cannot read the file.
  assert.match(read("src/features/gameview/GameViewSwitch.tsx"), /api\.gameViewFile\(archiveId, entry\)/);
  assert.match(read("src-tauri/src/lib.rs"), /game_view_cmd::game_view_start,\s+game_view_cmd::game_view_file,/);
});

test("Game is greyed with the file's own reason first, then the tool's", () => {
  const notInClient = "The game view draws an old client's own maps: this file is not in an open client. Open it from its client to see the game draw it.";
  assert.equal(fileBlocked({ why: notInClient }, "The 3D view did not start on this PC: the Output panel says why."), notInClient);
  assert.equal(fileBlocked({ map: 3 }, "The 3D view did not start on this PC: the Output panel says why."), "The 3D view did not start on this PC: the Output panel says why.");
  assert.equal(fileBlocked({ map: 3 }, null), null);
  assert.equal(fileBlocked(null, null), null, "not known yet: the start refuses in words itself");
  assert.equal(gameViewBlocked("public"), null);
  // The words are the backend's.
  const words = read("src-tauri/src/game_view/mod.rs");
  for (const said of ["The game reads a map only as world", "which the game does not read"]) assert.ok(words.includes(said), said);
  // A map under data\ is drawn: the studio's own view finds it there.
  assert.ok(!words.includes("under its folder data"));
});

test("the editor and the 3D view are never on together, and the editor's Save writes only the change list", () => {
  // Edit shows LegacyMapEdit in place of the 3D view, which goes with its tool (useGameView stops it when the box goes).
  const map = read("src/features/legacy/LegacyMap.tsx");
  assert.ok(map.indexOf('if (current === "edit" && edits)') < map.indexOf('else if (current === "3d" && doc.kind === "world")'));
  // Its Save stages the file in the change list (data.sah and data.saf untouched); the client's save stops a tool that
  // holds them first (game_view::save_client, its Rust tests).
  const save = read("src-tauri/src/legacy/map_edit.rs");
  // (with the label files a named box taken out re-points, as one change: map_edit_labels.rs)
  // (each staged copy read again, before the list names it and through the list; a map's own water layout the
  // client does not hold yet is added with it, as the same change: map_edit_water.rs)
  // (what the staging did to the list is kept, so Undo can step back over the save: map_edit_steps.rs)
  assert.match(save, /let staged = stage_files_swap\(state, id, parts, added, Some\(&reads_back\)\);/);
  assert.match(read("src-tauri/src/commands/legacy_edit.rs"), /game_view::save_client\(/);
});

test("a click on the game's picture is one that did not drag the camera", () => {
  assert.equal(still({ x: 10, y: 10 }, { clientX: 13, clientY: 10 }), true);
  assert.equal(still({ x: 10, y: 10 }, { clientX: 14, clientY: 13 }), false);
  assert.match(read("src/features/servermap/useDrag.ts"), /import \{ STILL \} from "\.\.\/gameview\/gameView(\.ts)?";/);
});

test("in Game the 3D view clears to nothing and draws its ground into depth only, its water not at all; undone after", () => {
  let alpha = 1;
  const renderer = { getClearAlpha: () => alpha, setClearAlpha: (a: number) => void (alpha = a) };
  const ground = new THREE.Mesh(new THREE.BufferGeometry(), new THREE.MeshStandardMaterial());
  const water = new THREE.Mesh(new THREE.BufferGeometry(), new THREE.MeshStandardMaterial());
  const undo = seeThrough(renderer, ground, [water, null]);
  const material = ground.material as THREE.Material;
  assert.deepEqual([alpha, material.colorWrite, ground.renderOrder, water.visible], [0, false, -1, false]);
  undo();
  assert.deepEqual([alpha, material.colorWrite, ground.renderOrder, water.visible], [1, true, 0, true]);
  // A water plane switched off stays off; no ground (a dungeon) is no ground.
  water.visible = false;
  seeThrough(renderer, null, [water])();
  assert.equal(water.visible, false);
  const viewport = read("src/components/TerrainViewport.tsx");
  assert.match(viewport, /new THREE\.WebGLRenderer\(\{ antialias: true, alpha: true \}\)/);
  assert.match(viewport, /modeRef\.current === "game" \? seeThrough\(renderer, state\.ground, \[state\.water\]\) : null;/);
  assert.match(viewport, /drawnRef\.current\?\.\(camera\.position, camera\.getWorldDirection\(ahead\)\);/);
  // The box is the game's only where the page has a game view in it.
  assert.match(read("src/features/world/map3d.tsx"), /data-game-box=\{game \? "" : undefined\}/);
});

test("with Game on, the page says the game draws the client as saved, in the backend's words", () => {
  const note = "The game draws map 3 as the client holds it: the change list's copy of world\\3.wld, which the studio draws, shows in the game once the client is saved.";
  // Beside a tool that does not draw the page's edits (`draws` false), once its start answered.
  assert.equal(fileNote({ map: 3, note, drawn: null }, false), note);
  assert.equal(fileNote({ map: 3, note, drawn: null }, null), null, "Studio draws the change list's copy itself");
  assert.equal(fileNote({ map: 3, note: null, drawn: null }, false), null);
  assert.equal(fileNote({ why: "no" }, false), null);
  assert.equal(fileNote(null, false), null);
  const page = read("src/features/legacy/LegacyMap3D.tsx");
  assert.match(page, /const note = fileNote\(file, gv\.draws\);/);
  assert.match(page, /\{note && <p role="note"/);
  assert.ok(read("src-tauri/src/game_view/mod.rs").includes("shows in the game once the client is saved."));
});

test("the file's answer is asked again while its client is being saved, so Game is not left greyed", () => {
  assert.equal(askAgainIn({ code: "conflict", message: "The client is being saved right now: press Start again once it is saved." }), 2000);
  assert.equal(askAgainIn({ code: "unsupported", message: "this file is not in an open client" }), null);
  assert.equal(askAgainIn(new Error("x")), null);
  const hook = read("src/features/gameview/GameViewSwitch.tsx");
  assert.match(hook, /const again = askAgainIn\(e\);/);
  assert.match(hook, /setTimeout\(\(\) => setAsk\(\(n\) => n \+ 1\), again\)/);
});

test("a world file the studio cannot read still has Game, with the studio's words beside it", () => {
  const map = read("src/features/legacy/LegacyMap.tsx");
  // The file's answer is asked before the page's own early returns, and a map the studio cannot read goes to the 3D view.
  assert.ok(map.indexOf("useGameFile(archiveId, entry") < map.indexOf("if (error)"));
  assert.match(map, /if \(unread && gameFile && "map" in gameFile\)/);
  assert.match(map, /<LegacyMap3D archiveId=\{archiveId\} entry=\{entry\} file=\{gameFile\} side=\{NO_FIELD\} doc=\{NOTHING\} [^>]*unread=\{unread\}/);
  const page = read("src/features/legacy/LegacyMap3D.tsx");
  assert.match(page, /\{unread && \(/);
  // With nothing of its own to frame, the 3D view frames the field the game shows.
  assert.match(page, /field: fieldBounds\(side\)/);
  assert.match(read("src/components/TerrainViewport.tsx"), /if \(box\.isEmpty\(\) && fieldRef\.current\)/);
});

test("the Time switch and slider work in every light, and the slider turns Time on", () => {
  const bar = read("src/features/gameview/GameViewBar.tsx");
  assert.doesNotMatch(bar, /Modern and Ultra only/, "the renderer lights every look by the time");
  const time = bar.slice(bar.indexOf("<Switch on={look.minute"), bar.indexOf("</span>", bar.indexOf('aria-label="Time of day"')));
  assert.doesNotMatch(time, /disabled=/, "neither the switch nor the slider is greyed");
  assert.match(time, /onChange=\{\(e\) => set\(\{ minute: Number\(e\.target\.value\) \}\)\}/);
});
