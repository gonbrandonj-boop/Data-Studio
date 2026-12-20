// A map's atmosphere and sound (servermap/atmosphere): the tab's edits drawn over the fog, sky, music and sound rows,
// what is heard where the camera is, and where a name is looked for. The rules are run; the panel and the audio reach
// React, Web Audio and Tauri, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { readMapValue, type V3, type WorldDoc } from "../../src/features/world/mapModel.ts";
import { KINDS } from "../../src/features/servermap/library/library.ts";
import { atmosphereOf, clientAt, fogWhy, loudness, musicAt, MOST_SOUNDS, NO_MUSIC, over, pathsOf, setOp, skyOp, soundZoneAt, soundsAt } from "../../src/features/servermap/atmosphere/atmosphere.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const v = (x: number, y: number, z: number): V3 => ({ x, y, z });

function doc(): WorldDoc {
  return {
    ...(readMapValue("world", {}) as WorldDoc),
    fogStart: 100,
    fogEnd: 400,
    skyClouds: ["dome", "low", ""],
    musicAssets: ["field.wav", "town.wav"],
    musicZones: [
      { asset: NO_MUSIC, minimum: v(0, 0, 0), maximum: v(100, 10, 100), angle: 0, originalValue: 0 },
      { asset: 1, minimum: v(0, 0, 0), maximum: v(50, 10, 50), angle: 0, originalValue: 0 },
    ],
    soundAssets: ["bird.wav", "wind.wav"],
    soundZones: [{ minimum: v(200, 0, 200), maximum: v(220, 5, 220), sounds: [1, 9] }],
    sounds: [{ asset: 0, center: v(10, 0, 10), radius: 1 }, { asset: 1, center: v(15, 0, 10), radius: 2 }],
  };
}

test("the tab's edits are drawn over the fog, the sky, a zone's music and box and a sound's file and radius, in order", () => {
  const d = doc();
  assert.equal(atmosphereOf(d, []), d);
  const ops = [setOp("fog", 0, "end", 350.5), skyOp(2, "stars"), setOp("music", 1, "file", 0), setOp("music", 0, "maxX", 20), setOp("sounds", 1, "radius", 3), setOp("sounds", 0, "file", 1), setOp("soundZones", 0, "minY", -1), setOp("fog", 0, "end", 300)];
  const out = atmosphereOf(d, ops);
  assert.equal(out.fogEnd, 300);
  assert.equal(out.fogStart, 100);
  assert.deepEqual(out.skyClouds, ["dome", "low", "stars"]);
  assert.equal(out.musicZones[1]!.asset, 0);
  assert.equal(out.musicZones[0]!.maximum.x, 20);
  assert.equal(out.sounds[1]!.radius, 3);
  assert.equal(out.sounds[0]!.asset, 1);
  assert.equal(out.soundZones[0]!.minimum.y, -1);
  assert.equal(d.fogEnd, 400, "the document read is not changed");
  // A row the file does not have, and a value that is no number, draw nothing.
  assert.equal(atmosphereOf(d, [setOp("music", 7, "file", 0), { op: "set", list: "fog", row: 0, column: "end", value: "x" }]).fogEnd, 400);
});

test("music plays over the first zone that names some, seen from above; a turned box turns about its minimum corner", () => {
  const d = doc();
  assert.equal(musicAt(d, v(25, 500, 25)), "town.wav", "the camera's height is not asked");
  assert.equal(musicAt(d, v(75, 0, 75)), null, "the zone that names no music plays none");
  const turned = { minimum: v(0, 0, 0), maximum: v(10, 1, 2), angle: Math.PI / 2 };
  // Turned a quarter: its width runs along -z from the corner.
  assert.equal(over(turned, v(1, 0, -5)), true);
  assert.equal(over(turned, v(5, 0, 1)), false);
});

test("a sound zone picks among the names it has; an index outside the list names none", () => {
  assert.deepEqual(soundZoneAt(doc(), v(210, 0, 210)), { row: 0, names: ["wind.wav"] });
  assert.equal(soundZoneAt(doc(), v(0, 0, 0)), null);
});

test("an ambient sound is heard within radius x 20, louder nearer, the loudest first and at most eight", () => {
  const s = { center: v(0, 0, 0), radius: 2 };
  assert.equal(loudness(s, v(0, 0, 0)), 1);
  assert.equal(loudness(s, v(20, 0, 0)), 0.5);
  assert.equal(loudness(s, v(40, 0, 0)), 0);
  assert.equal(loudness({ center: v(0, 0, 0), radius: 0 }, v(0, 0, 0)), 0);
  const heard = soundsAt(doc(), v(14, 0, 10));
  assert.deepEqual(heard.map((h) => [h.row, h.name]), [[1, "wind.wav"], [0, "bird.wav"]]);
  const many = { ...doc(), sounds: Array.from({ length: 12 }, () => ({ asset: 0, center: v(0, 0, 0), radius: 1 })) };
  assert.equal(soundsAt(many, v(0, 0, 0)).length, MOST_SOUNDS);
});

test("a name is looked for where the clients keep it, music in Sound\\Music and a sound in Sound\\Back first; the camera's z is negated", () => {
  assert.deepEqual(pathsOf("bgm_frt01.wav", true), ["Sound\\Music\\bgm_frt01.wav", "Sound\\Back\\bgm_frt01.wav", "Sound\\bgm_frt01.wav", "bgm_frt01.wav"]);
  assert.deepEqual(pathsOf("a/b.wav", false), ["Sound\\Back\\a\\b.wav", "Sound\\a\\b.wav", "a\\b.wav"]);
  // The Place panel offers each from the same folder.
  assert.deepEqual(["music", "sounds"].map((id) => KINDS.find((k) => k.id === id)?.folder), ["Sound\\Music", "Sound\\Back"]);
  assert.deepEqual(clientAt(v(1, 2, 3)), v(1, 2, -3));
});

test("a fog the game would not draw as the map's says why", () => {
  assert.equal(fogWhy(100, 400), null);
  assert.match(fogWhy(400, 100)!, /not before/);
  assert.match(fogWhy(-1, 100)!, /below 0/);
  assert.match(fogWhy(Number.NaN, 100)!, /not a number/);
});

test("the page loads the panel and the audio only when used, Hear the map is off at first, and the stage draws the map's fog", () => {
  const page = read("src/features/servermap/MapPage.tsx");
  assert.match(page, /lazy\(\(\) => import\("\.\/atmosphere\/AtmospherePanel"\)\)/);
  assert.match(page, /lazy\(\(\) => import\("\.\/atmosphere\/HearTheMap"\)\)/);
  assert.doesNotMatch(page, /from "\.\/atmosphere\/(HearTheMap|AtmospherePanel)"/);
  assert.match(page, /name="Hear the map"/);
  assert.match(page, /heard\.current\?\.\(at\[0\]\)/);
  assert.match(read("src/features/servermap/atmosphere/useAtmosphere.ts"), /const \[hear, setHear\] = useState\(false\)/);
  assert.match(read("src/features/servermap/MapStage.tsx"), /stage\.mapFog \? stage\.mapFog\[0\] : CLEAR/);
  const panel = read("src/features/servermap/atmosphere/AtmospherePanel.tsx");
  assert.match(panel, /editInTurn\(key, store, add, call\)/);
  assert.match(panel, /No old client's files hold seasons/);
  const hear = read("src/features/servermap/atmosphere/HearTheMap.tsx");
  assert.match(hear, /api\.soundOpen\(archiveId, entry\)/);
  assert.match(hear, /void api\.soundClose\(info\.soundId\)/);
  assert.match(hear, /void ctx\.close\(\)/);
});
