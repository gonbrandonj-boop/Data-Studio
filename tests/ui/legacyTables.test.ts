// An old client's tables and character lists open in the table editor, from the client tree and from the disk. The screens
// and the store reach React and Tauri, so their source is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { LEGACY_TABLES, opensAsLegacyTable, picksNames } from "../../src/lib/legacyTables.ts";
import { crateSource } from "./crateSource.ts";
import { savedIntoClient } from "../../src/lib/legacy/clientSaved.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("the eight legacy table kinds are the registry's, each by its own extension", () => {
  const registry = crateSource("formats", "src/registry.rs");
  const exts: Record<string, string> = { "legacy-sdata": "sdata", "legacy-mon": "mon", "legacy-itm": "itm", "legacy-mlt": "mlt", "legacy-alt": "alt", "legacy-pc": "pc", "legacy-ctl": "ctl", "legacy-dat": "dat" };
  assert.deepEqual(LEGACY_TABLES, Object.keys(exts));
  for (const [id, ext] of Object.entries(exts)) {
    assert.ok(new RegExp(`"${id}",[^\\n]*&\\["${ext}"\\]`).test(registry), id);
    // A .dat is a table only as the client's emblem list, under cloak\emblem.
    const folder = ext === "dat" ? "cloak\\Emblem" : "Data";
    assert.ok(opensAsLegacyTable(id, `${folder}\\x.${ext.toUpperCase()}`), ext);
  }
});
test("the client tree opens them in the table editor", () => {
  assert.match(read("src/features/legacy/ClientTree.tsx"), /openClientFile\(archiveId, item\.row\);/);
  const opener = read("src/features/legacy/openFile.ts");
  assert.match(opener, /noViewer\(row\.name, editorHint\(row\.formatId, row\.name\)\)/);
  assert.match(opener, /openEntryEditor\(archiveId, row\.index, row\.formatId, row\.name\)/);
});

test("a save of a client's table says it is in that client's change list, and when the client gets it", () => {
  assert.equal(
    savedIntoClient("Item\\Item.SData", "368 B"),
    "Saved Item.SData in the client's change list (368 B, verified by decoding it again). data.sah and data.saf get it when you save the list.",
  );
  // Its words load only when a table is saved, outside the startup chunk.
  // An extracted folder has no data.sah: its save names the folder's files.
  assert.equal(
    savedIntoClient("Item\\Item.SData", "368 B", [], [], true),
    "Saved Item.SData in the client's change list (368 B, verified by decoding it again). The folder's files get it when you save the list.",
  );
  assert.match(read("src/features/table/savedWords.ts"), /const folder = !isArchivePath\(useApp\.getState\(\)\.archives\[info\.archiveId\]\?\.path \?\? "data\.sah"\);/);
  assert.match(read("src/features/table/savedWords.ts"), /if \(!info\.file\) return \[tone, savedIntoClient\(info\.title, bytes, result\.files, warnings, folder\) \+ warningText\(warnings, already\)\];/);
});

test("a save that stages a table with its text files names every file of the one change", () => {
  const title = "BinarySData\\DBMonsterData.SData";
  const all = ["DBMonsterData.SData", "DBMonsterText_USA.SData", "DBMonsterText_GER.SData"];
  assert.equal(
    savedIntoClient(title, "9 KB", all),
    "Saved DBMonsterData.SData, DBMonsterText_USA.SData and DBMonsterText_GER.SData in the client's change list as one change, which one Undo takes back (9 KB, verified by decoding it again). data.sah and data.saf get them when you save the list.",
  );
  assert.equal(
    savedIntoClient(title, "1 KB", all.slice(0, 2)),
    "Saved DBMonsterData.SData and DBMonsterText_USA.SData in the client's change list as one change, which one Undo takes back (1 KB, verified by decoding it again). data.sah and data.saf get them when you save the list.",
  );
  // Only the text file changed: the save names it, not the table's data file.
  assert.equal(
    savedIntoClient(title, "1 KB", ["DBMonsterText_USA.SData"]),
    "Saved DBMonsterText_USA.SData in the client's change list (1 KB, verified by decoding it again). data.sah and data.saf get it when you save the list.",
  );
  assert.match(read("src/lib/api.ts"), /export interface StageResult \{[^}]*files\?: string\[\];/);
});

test("an Undo that takes back earlier changes its group took the place of says so first", () => {
  const changes = read("src/features/legacy/ClientChanges.tsx");
  assert.match(changes, /onClick=\{\(\) => undo\(r\)\}/, "every row's Undo goes through the ask");
  assert.match(changes, /if \(!r\.also\) return run\(\);/, "a row with nothing more to take back undoes at once");
  assert.match(changes, /askConfirm\(\{ title: "Undo this change and what it holds\?", text: `Undo takes back every file saved with this change as one change, and \$\{r\.also\}\.`, yes: "Undo them all", onYes: run \}\);/);
});

test("a grouped row's Undo says the changes saved as one go with it", () => {
  const changes = read("src/features/legacy/ClientChanges.tsx");
  assert.doesNotMatch(changes, /the others stay/, "a grouped row's Undo takes the others too");
  assert.match(changes, /title="Take this change out of the list, with every change saved as one with it"/);
});

test("a .dat opens as a table only as the client's emblem list, under cloak\\emblem", () => {
  const bs = String.fromCharCode(92);
  const at = (p: string) => p.replaceAll("/", bs);
  assert.equal(opensAsLegacyTable("legacy-dat", at("cloak/Emblem/EmblemList.dat")), true);
  assert.equal(opensAsLegacyTable("legacy-dat", at("data/cloak/emblem/EmblemBack.DAT")), true);
  assert.equal(opensAsLegacyTable("legacy-dat", at("Interface/Setting.dat")), false);
  assert.equal(opensAsLegacyTable("legacy-dat", at("Emblem/EmblemList.dat")), false);
  assert.equal(opensAsLegacyTable("legacy-pc", at("Cloth/cloak.pc")), true);
  assert.equal(opensAsLegacyTable("legacy-cur", at("Cursor/01.cur")), false);
});

test("a number is picked by name where the client's own files or tables have the names", () => {
  const s = { archives: { 1: {}, 2: { client: {} } } };
  for (const refers of ["item", "monster", "npc", "quest", "playerSkill", "npcSkill", "set"] as const) {
    assert.equal(picksNames(s, { archiveId: 2, schemaId: "NPCQ" }, refers), true, refers);
    assert.equal(picksNames(s, { archiveId: 0, schemaId: "NPCQ" }, refers), false, `${refers} in a file on disk`);
  }
  for (const refers of ["costume", "map", "message", "grade"] as const) assert.equal(picksNames(s, { archiveId: 2, schemaId: "NPCQ" }, refers), false, refers);
  assert.equal(picksNames(s, { archiveId: 0, schemaId: "vMAP" }, "npc"), true);
  assert.equal(picksNames(s, { archiveId: 0, schemaId: "MLT_" }, "meshFile"), true);
});
