// The Shelf's rules (src/features/shelf/rules.ts) and the places that lead to it.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { countSaid, emptySaid, itemTableOf, type OpenTable } from "../../src/features/shelf/rules.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const t = (tableId: number, archiveId: number, title: string, file = false): OpenTable => ({ key: `table:${tableId}`, tableId, archiveId, title, file });

test("the Shelf shows the item table of the client in front, and never another client's in its place", () => {
  const open = [t(1, 7, "Monster\\Monster.SData"), t(2, 8, "Item\\Item.SData"), t(3, 7, "Item\\Item.SData"), t(4, 7, "Item\\Item.SData")];
  assert.equal(itemTableOf(open, 7)?.tableId, 3, "its own, the first in the tabs' order");
  assert.equal(itemTableOf(open, 8)?.tableId, 2);
  assert.equal(itemTableOf(open, 9), null, "a client whose items are not open has none: another's are not shown for it");
  assert.equal(itemTableOf(open, null), null);
  assert.equal(itemTableOf([t(5, 7, "Item.SData", true)], 7), null, "a table file of the disk is no client's");
  assert.equal(itemTableOf([t(6, 7, "data\\DBItemData.SData")], 7)?.tableId, 6, "Episode 8's item table by its own name");
  assert.match(emptySaid(null, null), /open a client first/);
  assert.match(emptySaid(7, "Aurora"), /^The Shelf shows the items of Aurora as pictures\. Its item table is not open\.$/);
});

test("the count says what is shown, and of how many while some are not read yet", () => {
  assert.equal(countSaid(1, 1, false), "1 item");
  assert.equal(countSaid(254, 254, false), "254 items");
  assert.equal(countSaid(240, 16949, true), "240 shown of 16,949 rows");
});

test("the Shelf is a tab of the dock, a rail entry and a command; its pictures are of the client it names", () => {
  assert.match(read("src/components/Shell.tsx"), /\(\["jobs", "logs", "said", "shelf"\] as const\)\.map/);
  assert.match(read("src/components/frame/railGo.ts"), /if \(id === "shelf"\) return s\.setBottom\(!\(s\.bottomOpen && s\.bottomTab === "shelf"\), "shelf"\);/);
  assert.match(read("src/features/commands.ts"), /"view\.shelf": \(\) => toggleBottom\("shelf"\),/);
  const shelf = read("src/features/shelf/Shelf.tsx");
  assert.match(shelf, /useClientIcons\(table \? client : null\);/);
  assert.match(shelf, /<IconSprite cell=\{r\.icon\} size=\{32\} label="" from=\{table\.archiveId\} quiet showInitial \/>/, "never the atlases of whatever table is in front");
  assert.doesNotMatch(shelf, /api\.(?!tableView\b)\w+\(/, "its only call reads rows");
  // Found by review: rows read from one client's table stood under the next client's name until its own were read.
  assert.match(shelf, /const got = read && read\.tableId === tableId \? read : null;/, "rows are drawn only for the table they were read from");
  assert.match(shelf, /const last = pressed && pressed\.tableId === tableId \? pressed\.index : null;/);
  const sprites = read("src/features/table/IconSprite.tsx");
  assert.match(sprites, /if \(left > 0\) return void users\.set\(from, left\);/, "a client's pictures are let go only when the last place showing them closes");
  assert.match(sprites, /for \(const cache of named\.values\(\)\) cache\.retryFailed\(\);/);
  assert.match(read("src/features/lineup/LineupLayer.tsx"), /<IconSprite cell=\{r\.icon\} size=\{32\} label=\{name\} from=\{info\?\.archiveId\} quiet showInitial \/>/, "the Lineup's strip too: never the pictures of the editor that drew last");
  assert.match(read("src/features/lineup/LineupLayer.tsx"), /got\[i\] && got\[i\]!\.row\.index === index \? got\[i\]! : null/, "a slot is not drawn from the row it held before");
  const sprite = read("src/features/table/IconSprite.tsx");
  assert.match(sprite, /const cache = p\.from === undefined \? atlases : namedOf\(p\.from\);/, "without `from` an icon is drawn as before");
  assert.match(sprite, /invoke<ArrayBuffer>\("legacy_icon_atlas", \{ archiveId: from, file, fallback \}\)/);
});
