import assert from "node:assert/strict";
import test from "node:test";
import { isInside } from "../../src/features/table/common.ts";

test("a list opened from the editor is inside the record's list, so Back to that list opens the editor again", () => {
  assert.equal(isInside(["npcs", 367, "shop_items"], ["npcs"]), true);
  assert.equal(isInside(["npcs"], ["npcs"]), false, "the list itself: the editor opens again here");
  assert.equal(isInside(["quests"], ["npcs"]), false, "another list: Back no longer comes from the editor");
  assert.equal(isInside(["npcs_other", 1], ["npcs"]), false);
});

test("an NpcQuest.SData opened from a client's archive lists items from that archive's Item\\Item.SData", async () => {
  const { itemSource, sourceWords } = await import("../../src/features/record/goods.ts");
  assert.deepEqual(itemSource({ file: null, archiveId: 3 }), { archive: 3 });
  assert.match(sourceWords({ archive: 3 }), /Item\\Item\.SData of the same client/);
  // A file on disk still goes by its folder.
  assert.deepEqual(itemSource({ file: "C:\\v68\\data\\Npc\\NpcQuest.SData", archiveId: 0 }), { file: "C:\\v68\\data\\Item\\Item.SData" });
});

test("a list inside a record is added to and removed from in the editor, except an NPC's gates, fixed by its kind", async () => {
  const { listGrows, fixedLength } = await import("../../src/features/record/form.ts");
  assert.equal(listGrows({ kind: "tables", growable: true }), true, "destinations, goods, drops");
  assert.equal(listGrows({ kind: "scalars", growable: true }), true, "an NPC's quest ids");
  assert.equal(listGrows({ kind: "tables", growable: false }), false, "a list the file fixes");
  assert.equal(listGrows({ kind: "record", growable: true }), false, "a record has no rows");
  assert.equal(fixedLength("NPCQ", ["gates"]), true);
  assert.equal(fixedLength("NPCQ", ["start_quests"]), false);
  assert.equal(fixedLength("NPCQ", ["shop_items"]), false);
  assert.equal(fixedLength("MONS", ["gates"]), false);
});

test("Back reopens the row the editor showed when it opened the list (Prev and Next move it), and only a last row of a list known by place goes", async () => {
  const { rowInside } = await import("../../src/features/table/common.ts");
  const { removable } = await import("../../src/features/record/form.ts");
  assert.equal(rowInside(["npcs", 412, "shop_items"], ["npcs"]), 412);
  assert.equal(rowInside(["npcs"], ["npcs"]), undefined);
  assert.equal(rowInside(["quests", 3, "x"], ["npcs"]), undefined);
  const byPlace = { identity: { by: "position" as const }, count: 4 };
  assert.equal(removable(byPlace, 3), true);
  assert.equal(removable(byPlace, 1), false, "the rows after it would move");
  assert.equal(removable({ identity: null, count: 4 }, 1), true);
});

test("Open in the table and Back keep where the record editor was scrolled", async () => {
  const { readFileSync } = await import("node:fs");
  const read = (f: string) => readFileSync(new URL(`../../${f}`, import.meta.url), "utf8");
  const editor = read("src/features/record/RecordEditor.tsx"), hook = read("src/features/record/useRecordEditor.tsx");
  assert.match(editor, /p\.navigate\(\[\.\.\.rowPath, \.\.\.path\], scroller\.current\?\.scrollTop\)/, "the scroll goes with the path");
  assert.match(hook, /\{ list: at\.list, index: row, scrollTop \}/, "Back keeps it");
  assert.match(hook, /scrollTop=\{at\.scrollTop\}/, "and gives it to the editor it opens");
  assert.match(editor, /ref=\{scroller\}/);
});

test("a client's Tables and folder pages come back where they were scrolled, and its NPCs are drawn from that client", async () => {
  const { readFileSync } = await import("node:fs");
  const read = (f: string) => readFileSync(new URL(`../../${f}`, import.meta.url), "utf8");
  const home = read("src/features/legacy/LegacyHome.tsx");
  assert.match(home, /keep=\{`\$\{archiveId\} tables`\}/);
  assert.match(home, /keep=\{`\$\{archiveId\} folder`\}/);
  assert.match(home, /SCROLLS\.set\(keep, e\.currentTarget\.scrollTop\)/);
  assert.match(read("src/features/record/RecordStage.tsx"), /\^\(ITEM\|MONS\|NPCQ\|/);
});

test("Page keeps scrolling back for 2 s at most, and stops at a key, a wheel or a click; its children still fill it", async () => {
  const { readFileSync } = await import("node:fs");
  const home = readFileSync(new URL("../../src/features/legacy/LegacyHome.tsx", import.meta.url), "utf8");
  assert.match(home, /setTimeout\(stop, RESTORE_MS\)/);
  assert.match(home, /const RESTORE_MS = 2000;/);
  assert.match(home, /window\.addEventListener\("keydown", stop, \{ once: true \}\)/);
  assert.match(home, /window\.removeEventListener\("keydown", stop\)/);
  assert.match(home, /clearTimeout\(late\)/);
  // h-full children (ClientFolder's list, EmptyState) resolve against a wrapper whose height is definite once flexed.
  assert.match(home, /cx\("flex min-h-0 flex-1 flex-col overflow-y-auto", !flush && "p-4"\)/, "flexed; a flush page has no margin");
  assert.match(home, /<div className="shrink-0 grow">\{children\}<\/div>/);
});

test("a client's tab left from Tables (or Client folder) opens on it again, scrolled back as its tables are read", async () => {
  const { firstBeside, useShownBeside } = await import("../../src/features/legacy/shownRoots.ts");
  assert.equal(firstBeside(7, 0), "tables", "a client opens on its tables");
  assert.equal(firstBeside(7, 1), null, "one with a cut-off save on its files, which tell it");
  for (const left of [null, "folder", "tables"] as const) {
    useShownBeside.setState({ 7: left });
    assert.equal(firstBeside(7, 1), left, "a tab left opens on the view it showed");
  }
  useShownBeside.setState({}, true);
  const home = (await import("node:fs")).readFileSync(new URL("../../src/features/legacy/LegacyHome.tsx", import.meta.url), "utf8");
  assert.ok(home.includes("useShownBeside.setState({ [archiveId]: beside })"), "and keeps it as it changes");
  // A client read again later (Refresh, a set put back) can have a cut-off save it had not: its files tell that too.
  const { newCutOff } = await import("../../src/features/legacy/shownRoots.ts");
  const cut = (...at: number[]) => at.map((atMs) => ({ name: "a", atMs }));
  assert.deepEqual([newCutOff(cut(), cut()), newCutOff(cut(1), cut(1)), newCutOff(cut(1, 2), cut(1)), newCutOff(cut(1), undefined)], [false, false, false, false], "nothing new: the view stays");
  assert.deepEqual([newCutOff(undefined, cut(1)), newCutOff(cut(), cut(1)), newCutOff(cut(1), cut(1, 2))], [true, true, true]);
  assert.match(home, /if \(newCutOff\(looked\.current, cutOff\)\) setBeside\(null\);\s*looked\.current = cutOff;/);
  assert.match(home, /new ResizeObserver\(\(\) => \{[\s\S]{0,120}clearTimeout\(late\);\s*late = window\.setTimeout\(stop, RESTORE_MS\)/, "the wait counts from the last growth");
});

test("Tables says all the files page says of the client, and fills the inspector from a table pointed at or reached by the keys", async () => {
  const read = async (p: string) => (await import("node:fs")).readFileSync(new URL(`../../src/features/legacy/${p}`, import.meta.url), "utf8");
  const notes = /function FilesNotes[\s\S]*?\n}\n/.exec(await read("LegacyHome.tsx"))![0];
  for (const said of ["note", "client.baseTaken", "leftOutText(client)", "HELD", "changes.leftovers"]) assert.ok(notes.includes(said), said);
  const tables = await read("ClientTables.tsx");
  assert.match(tables, /onMouseEnter=\{\(\) => inspect\(archiveId, table\.entry\)\}[^>]* onFocus=\{\(\) => inspect\(archiveId, table\.entry\)\}/);
});
