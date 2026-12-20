// The starred assets of the world editor's library (workspace/favorites.ts): read from a store that may hold anything,
// starred and unstarred by kind and name whatever the case, and never more than are kept. The rules are run; the
// panel reaches Tauri and WebGL, so its wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { FAVORITES_KEY, favoriteKey, MOST_FAVORITES, MOST_LENGTH, parseFavorites, starredIn, toggleFavorite } from "../../src/features/workspace/favorites.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("an asset is known by its kind and name, whatever the case", () => {
  assert.equal(favoriteKey("buildings", "Sub\\Stone_A.smod"), "buildings:sub\\stone_a.smod");
  assert.equal(favoriteKey("buildings", "STONE_A.SMOD"), favoriteKey("buildings", "stone_a.smod"));
  // The same file of VAni is two kinds' (library.ts): each has its own star.
  assert.ok(favoriteKey("vani3", "a.vani") !== favoriteKey("vani0", "a.vani"));
  assert.equal(FAVORITES_KEY, "studio.world.favorites");
});

test("the store may hold anything: only stars are read, each once, and no more than are kept", () => {
  for (const text of [null, "", "{", "null", "7", '"buildings:a.smod"', '{"0":"buildings:a.smod"}']) assert.deepEqual(parseFavorites(text), [], String(text));
  const long = `trees:${"x".repeat(MOST_LENGTH)}`;
  const text = JSON.stringify(["buildings:a.smod", 5, null, ["trees:b.smod"], { key: "trees:c.smod" }, "no kind", ":no kind", "kind only:", "", long, "Buildings:A.SMOD", "effects:3", "sounds:sub\\wind.wav"]);
  assert.deepEqual(parseFavorites(text), ["buildings:a.smod", "effects:3", "sounds:sub\\wind.wav"]);
  // As long as is kept: read.
  const most = `trees:${"x".repeat(MOST_LENGTH - 6)}`;
  assert.deepEqual(parseFavorites(JSON.stringify([most])), [most]);
  const many = Array.from({ length: MOST_FAVORITES + 50 }, (_, i) => `trees:t${i}.smod`);
  const kept = parseFavorites(JSON.stringify(many));
  assert.equal(kept.length, MOST_FAVORITES);
  assert.deepEqual(kept, many.slice(0, MOST_FAVORITES));
});

test("a star is set and taken away, a refused one changes nothing, and what is written is read back the same", () => {
  const a = favoriteKey("buildings", "A.smod"), b = favoriteKey("trees", "b.smod");
  const one = toggleFavorite([], a)!;
  assert.deepEqual(one, ["buildings:a.smod"]);
  const two = toggleFavorite(one, b)!;
  assert.deepEqual(two, [a, b]);
  assert.deepEqual(one, [a], "the list given is not changed");
  assert.deepEqual(toggleFavorite(two, a), [b]);
  assert.deepEqual(parseFavorites(JSON.stringify(two)), two);
  assert.deepEqual([starredIn(two, "buildings"), starredIn(two, "trees"), starredIn(two, "tree"), starredIn(two, "music")], [1, 1, 0, 0]);
  // No room for one more: refused; one already starred is still taken away.
  const full = Array.from({ length: MOST_FAVORITES }, (_, i) => `trees:t${i}.smod`);
  assert.equal(toggleFavorite(full, a), null);
  assert.equal(toggleFavorite(full, "trees:t0.smod")!.length, MOST_FAVORITES - 1);
  // What would not be read back is not kept.
  assert.equal(toggleFavorite([], `trees:${"x".repeat(MOST_LENGTH)}`), null);
  assert.equal(toggleFavorite([], "no kind"), null);
  assert.equal(toggleFavorite([], "Trees:B.smod"), null);
});

test("the panel docks as the whole library, this map's assets or the favorites, and stars every item in each", () => {
  const panel = read("src/features/servermap/library/PlacePanel.tsx");
  assert.ok(/dock\?: Dock;/.test(panel) && /type Dock = "all" \| "here" \| "favorites" \| "recent";/.test(panel));
  // Docked: always open, and no button of its own.
  assert.ok(/const open = docked \|\| opened;/.test(panel) && /if \(docked\)\s+return \(/.test(panel));
  // This map's assets are the "on this map" filter, which the dock leaves no switch for.
  assert.ok(/here: here \|\| p\.dock === "here"/.test(panel) && /p\.dock !== "here" && <Switch on=\{here\}/.test(panel));
  assert.ok(/starred\.has\(favoriteKey\(kind\.id, i\.name\)\)/.test(panel));
  const tile = read("src/features/servermap/library/ItemTile.tsx");
  assert.ok(/aria-pressed=\{starred\}/.test(tile) && /`Remove \$\{item\.label\} from favorites` : `Add \$\{item\.label\} to favorites`/.test(tile));
  // A star that is not kept is said.
  assert.ok(/const said = starToggled\(/.test(panel) && /if \(said\) p\.say\(said\)/.test(panel));
  // Each docked panel has its own hands on the view: one item is chosen at a time, and one drop places once.
  const place = read("src/features/servermap/library/usePlace.ts");
  assert.ok(/chosenIn\?\.\(null\)/.test(place) && /dragged = null;\s+void place\(/.test(place));
});
