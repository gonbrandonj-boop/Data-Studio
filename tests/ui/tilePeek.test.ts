// A texture's own picture on its Files tile (src/features/texture/tilePeek.ts, TilePicture.tsx, peekRules.ts): what
// is asked for and when, what is kept, and what the tile draws.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { TILE_SIDE, TILE_SOLID_ALPHA, fitted, peekOf, tileAlpha, versionOf } from "../../src/features/texture/peekRules.ts";
import { AT_ONCE, KEPT_MOST, tilePeeks } from "../../src/features/texture/tilePeek.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

function answer(width: number, height: number, fill = 255): ArrayBuffer {
  const out = new ArrayBuffer(16 + width * height * 4);
  const head = new DataView(out);
  [width, height, width, height].forEach((n, i) => head.setUint32(i * 4, n, true));
  new Uint8Array(out, 16).fill(fill);
  return out;
}
/** A backend that answers when told to: `asked` in the order of the asks. */
function backend() {
  const asked: number[] = [], open = new Map<number, (a: ArrayBuffer | null) => void>();
  const peeks = tilePeeks((_archive, entry) => new Promise<ArrayBuffer>((resolve, reject) => {
    asked.push(entry);
    open.set(entry, (a) => (a ? resolve(a) : reject(new Error("no picture"))));
  }));
  return { asked, peeks, answer: (entry: number, a: ArrayBuffer | null = answer(2, 2)) => open.get(entry)!(a) };
}
const settle = () => new Promise((r) => setTimeout(r, 0));

test("a tile draws with its alpha only when enough of the picture can be seen", () => {
  const px = (alphas: number[]) => new Uint8ClampedArray(alphas.flatMap((a) => [10, 20, 30, a]));
  assert.equal(tileAlpha(px([255, 255, 255, 255])), true);
  assert.equal(tileAlpha(px([255, 0, 0, 0, 0, 0, 0, 0, 0, 0])), true, "a tenth solid: a cut-out shape");
  assert.equal(tileAlpha(px(new Array(20).fill(0).map((_, i) => (i === 0 ? 255 : 0)))), false, "a twentieth: the alpha is no see-through, the colours are drawn whole");
  assert.equal(tileAlpha(px([TILE_SOLID_ALPHA - 1, TILE_SOLID_ALPHA - 1])), false);
  assert.equal(tileAlpha(px([TILE_SOLID_ALPHA, 0])), true);
  assert.equal(TILE_SIDE, 160);
});

test("a kept picture fits the tile's side: the backend's level may be up to twice as large, a one-level texture whole", () => {
  assert.equal(fitted(null, TILE_SIDE), null);
  const small = peekOf(answer(160, 90))!;
  assert.equal(fitted(small, TILE_SIDE), small, "what fits is left as it is");
  const level = fitted(peekOf(answer(256, 256, 200)), TILE_SIDE)!;
  assert.deepEqual([level.width, level.height, level.fullWidth, level.fullHeight, level.pixels.length], [128, 128, 256, 256, 128 * 128 * 4]);
  assert.ok(level.pixels.every((v) => v === 200), "the mean of equal pixels is the pixel");
  const whole = fitted(peekOf(answer(1024, 3)), TILE_SIDE)!;
  assert.deepEqual([whole.width, whole.height], [128, 1], "halved until it fits; a side never under one");
  // The mean of four, each channel by itself: the colours stay whatever the alpha is.
  const four = { width: 2, height: 2, fullWidth: 2, fullHeight: 2, pixels: new Uint8ClampedArray([0, 0, 0, 0, 100, 0, 0, 0, 0, 200, 0, 0, 0, 0, 40, 255]) };
  assert.deepEqual([...fitted(four, 1)!.pixels], [25, 50, 10, 64]);
});

test("a version is the client's index and the numbers of the changes that wait: a list read again as it was is the same one", () => {
  assert.equal(versionOf("abc", []), "abc:");
  assert.equal(versionOf("abc", []), versionOf("abc", []), "the list read again, as empty as before, reads no picture twice");
  // Before the list is read the bytes pictured may be ones that wait: never the same version as "nothing waits".
  assert.notEqual(versionOf("abc", undefined), versionOf("abc", []));
  assert.equal(versionOf("abc", [{ id: 4 }, { id: 9 }]), "abc:4.9");
  assert.equal(versionOf("abc", [{ id: 4 }, { id: 9 }].map((r) => ({ ...r }))), "abc:4.9", "another object with the same changes");
  assert.notEqual(versionOf("abc", [{ id: 4 }, { id: 10 }]), versionOf("abc", [{ id: 4 }, { id: 9 }]), "a file replaced again is a change with a new number");
  assert.notEqual(versionOf("abd", []), versionOf("abc", []));
  // The backend's side of that rule: a second change of one file takes the first one's place under the new number.
  assert.match(read("src-tauri/src/legacy/changes.rs"), /\.partition\(\|s\| s\.lost\.is_none\(\) && pointless\(&s\.change\)\);[\s\S]{0,400}list\.changes\.push\(Staged \{\n\s+id,/);
});

test("a few are read at once: the tiles of a turn in their order, a later turn first, and a tile that is gone is not read", async () => {
  const b = backend();
  const tiles = [1, 2, 3, 4, 5, 6, 7].map((entry) => b.peeks.ask(9, "v", entry));
  assert.deepEqual(b.asked, [], "nothing before the turn is over: its tiles are ordered first");
  await settle();
  assert.deepEqual(b.asked, [1, 2, 3, 4], "four at once, the upper tiles first");
  assert.deepEqual(b.peeks.counts(), { kept: 7, drawn: 0, waiting: 3, running: AT_ONCE });
  for (const entry of [20, 21]) b.peeks.ask(9, "v", entry); // scrolled: two more came into view
  tiles[5]!.leave(); // entry 6 scrolled away before its turn
  tiles[5]!.leave(); // told twice: counted once
  await settle();
  b.answer(1);
  await settle();
  assert.deepEqual(b.asked, [1, 2, 3, 4, 20], "the later turn goes first, its first tile first");
  b.answer(2); b.answer(3);
  await settle();
  assert.deepEqual(b.asked, [1, 2, 3, 4, 20, 21, 5], "then the ones that waited, in their order; the one that left is passed over");
  assert.equal((await tiles[0]!.picture)?.width, 2);
  assert.equal(b.peeks.counts().kept, 8, "and it is not kept as if it had been read");
  assert.equal(b.peeks.had(9, "v", 1)?.width, 2, "a read picture is there at once for a tile that comes back");
  assert.equal(b.peeks.had(9, "v", 6), null);
  // A tile that left in the turn it was asked in is not read either.
  b.peeks.ask(9, "v", 30).leave();
  await settle();
  assert.equal(b.asked.includes(30), false);
  // Asked again, the one that left is read after all.
  const again = b.peeks.ask(9, "v", 6);
  for (const e of [4, 20, 21, 5, 7]) { b.answer(e); await settle(); }
  b.answer(6);
  assert.equal((await again.picture)?.height, 2);
});

test("one picture is read once for every tile that asks, and stays while two tiles wait", async () => {
  const b = backend();
  for (const e of [1, 2, 3, 4]) b.peeks.ask(9, "v", e); // the four that run
  const first = b.peeks.ask(9, "v", 8), second = b.peeks.ask(9, "v", 8);
  assert.equal(first.picture, second.picture);
  await settle();
  first.leave();
  assert.equal(b.peeks.counts().waiting, 1, "the other tile still waits for it");
  second.leave();
  assert.equal(b.peeks.counts().waiting, 0);
});

test("what cannot be drawn is null, forgotten, gives its turn up, and is asked again; another version or client reads anew", async () => {
  const b = backend();
  const bad = b.peeks.ask(9, "v", 1);
  await settle();
  b.answer(1, null);
  assert.equal(await bad.picture, null);
  await settle();
  assert.deepEqual(b.peeks.counts(), { kept: 0, drawn: 0, waiting: 0, running: 0 });
  const short = b.peeks.ask(9, "v", 1);
  await settle();
  b.answer(1, new ArrayBuffer(8));
  assert.equal(await short.picture, null, "an answer that is no picture draws nothing");
  await settle();
  const good = b.peeks.ask(9, "v", 1);
  await settle();
  b.answer(1);
  assert.equal((await good.picture)?.width, 2);
  const kept = b.peeks.ask(9, "v", 1);
  assert.equal(kept.picture, good.picture, "kept: not read twice");
  await settle();
  assert.equal(b.asked.length, 3);
  b.peeks.ask(9, "v2", 1);
  b.peeks.ask(10, "v", 1);
  await settle();
  assert.equal(b.asked.length, 5, "the version and the client are part of what a picture is of");
  // An answer that is no buffer at all, and a read that throws at once: each is no picture, and neither holds a turn.
  const odd = tilePeeks(((_a: number, e: number) => { if (e === 2) throw new Error("at once"); return Promise.resolve("words"); }) as never);
  assert.equal(await odd.ask(1, "v", 1).picture, null);
  assert.equal(await odd.ask(1, "v", 2).picture, null);
  await settle();
  assert.equal(odd.counts().running, 0);
});

test("the oldest pictures are forgotten past the count, the read ones with them", async () => {
  const peeks = tilePeeks(() => Promise.resolve(answer(1, 1)));
  for (let e = 0; e < KEPT_MOST + 30; e++) await peeks.ask(1, "v", e).picture;
  await settle();
  assert.deepEqual([peeks.counts().kept, peeks.counts().drawn], [KEPT_MOST, KEPT_MOST]);
  assert.equal(peeks.had(1, "v", 0), null);
  assert.equal(peeks.had(1, "v", KEPT_MOST + 29)?.width, 1);
});

test("the tile: a texture shows itself over its kind's mark, by the client's index and the changes that wait in it", () => {
  const tree = read("src/features/legacy/ClientTree.tsx");
  assert.match(tree, /: item\.row\.category === "texture"\n[^\n]+\n\s+\? <TilePicture archiveId=\{of\.archiveId\} sha=\{of\.sha\} entry=\{item\.row\.index\}><SheetMark family=\{familyOfFile\(item\.row\.category, name\)\} sign=\{sheetSign\(item\.row\.category, name\)\} \/><\/TilePicture>/);
  assert.match(tree, /offsets: !archive\.client\?\.folder, of: \{ archiveId, sha \} \};/);
  const tile = read("src/features/texture/TilePicture.tsx");
  assert.match(tile, /const peeks = tilePeeks\(\(archiveId, entry\) => api\.texturePeek\(archiveId, entry, TILE_SIDE\)\);/, "the backend's own small picture: nothing is opened or kept there");
  assert.match(tile, /const rows = useChanges\(\(s\) => s\[archiveId\]\?\.rows\);\n\s+const version = versionOf\(sha, rows\);/, "by what the list holds, never by which object it is: a list read again as it was throws no picture away");
  assert.match(tile, /return \(\) => \{\n\s+live = false;\n\s+leave\(\);\n\s+\};/, "a tile scrolled away gives its turn up");
  assert.match(tile, /const peek = \(got\?\.of === of \? got\.peek : null\) \?\? peeks\.had\(archiveId, version, entry\);/, "a kept picture is drawn at once");
  assert.match(tile, /useLayoutEffect\(\(\) => \{\n\s+const c = canvas\.current;/, "sized and drawn before it is painted");
  assert.match(tile, /if \(!peek\) return <>\{children\}<\/>;/, "the kind's mark until the picture is read, and where it cannot be drawn");
  assert.match(tile, /data\.data\.set\(drawnPixels\(peek\.pixels, tileAlpha\(peek\.pixels\)\)\);/);
  assert.match(tile, /role="img" aria-label=\{`\$\{peek\.fullWidth\} × \$\{peek\.fullHeight\}`\}/, "its size alone: the tile says the name");
  assert.match(read("src/features/texture/tilePeek.ts"), /\.then\(\(a\) => fitted\(peekOf\(a\), TILE_SIDE\)\)\.catch\(\(\) => null\);/, "kept at the tile's size; a throw in the answer is no picture");
  assert.match(read("src/styles/studio.css"), /\.files-tile-picture \{[^}]*max-height: 85px;[^}]*object-fit: contain;/, "whole, never stretched, inside the art");
});
