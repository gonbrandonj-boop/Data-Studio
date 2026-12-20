// Portal and NPC rows of an old client's .wld added after the last and the last taken out: the ops the Edit view
// sends are the ones the Rust side takes, they are worded as the Rust side words a refused edit, and a new row offers
// the server map's row.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { ROW_LISTS, labelsOf, opWords, rowChange, type MapEdit } from "../../src/lib/legacy/mapEditApi.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("the row ops are the Rust side's AppendRow and RemoveRow, for portals and NPCs only", () => {
  const rust = read("src-tauri/src/legacy/map_edit.rs");
  assert.match(rust, /\n    AppendRow \{\n        list: String,\n        like: Option<usize>,/);
  assert.match(rust, /\n    RemoveRow \{\n        list: String,\n        row: usize,/);
  const api = read("src/lib/legacy/mapEditApi.ts");
  assert.ok(api.includes('op: "appendRow"; list: string; like: number | null'));
  assert.ok(api.includes('op: "removeRow"; list: string; row: number'));
  assert.deepEqual([...ROW_LISTS], ["portals", "npcs"]);
  assert.match(read("src-tauri/src/legacy/map_edit_rows.rs"), /"portals" => \{[\s\S]*"npcs" => \{/);
});

test("a row op is worded with its list's label", () => {
  const labels = labelsOf({ lists: [{ key: "npcs", label: "NPCs", columns: [] }], names: [] } as unknown as MapEdit);
  assert.equal(opWords({ op: "appendRow", list: "npcs", like: null }, labels), "NPCs: a new row added after the last");
  assert.equal(opWords({ op: "appendRow", list: "npcs", like: 2 }, labels), "NPCs: a new row added after the last, like row 2");
  assert.equal(opWords({ op: "removeRow", list: "npcs", row: 4 }, labels), "Row 4 of NPCs: taken out");
});

test("a row is compared with its own row of the file by its identity, wherever the edits left it", () => {
  // Row 0 of the file was taken out: the file's rows 1 and 2 are rows 0 and 1 now, and an edit added the third.
  const view = { rows: [["0", "2"], ["0", "7"], ["0", "9"]], ids: ["1", "2", "+3.0"], asRead: [["0", "2"], ["0", "3"], null] };
  assert.deepEqual(rowChange(view, 0), { added: false, was: new Map() });
  assert.deepEqual(rowChange(view, 1), { added: false, was: new Map([[1, "3"]]) });
  assert.deepEqual(rowChange(view, 2), { added: true });
  // No identity (the list's rows are no longer followed, or no such row): nothing is claimed.
  assert.equal(rowChange({ ...view, ids: [], asRead: [] }, 1), null);
  assert.equal(rowChange(view, 5), null);
});

test("a value set and a rename say what they took the place of once the first reading has kept it", () => {
  const labels = labelsOf({ lists: [{ key: "place0", label: "Buildings", columns: [{ key: "x", label: "X" }, { key: "z", label: "Z" }] }], names: [{ key: "place0", label: "Buildings" }] } as unknown as MapEdit);
  const moved = { op: "set", list: "place0", row: 2, column: "x", value: "8", also: [{ column: "z", value: "-3" }] } as const;
  assert.equal(opWords(moved, labels), 'Row 2 of Buildings: X "8", Z "-3"');
  assert.equal(opWords({ ...moved, was: ["3", "1"] }, labels), 'Row 2 of Buildings: X "8" (was "3"), Z "-3" (was "1")');
  assert.equal(opWords({ op: "rename", names: "place0", at: 1, name: "shed.smod", was: "barn.smod" }, labels), 'Name 1 of Buildings: renamed "shed.smod" (was "barn.smod")');
});

test("the Edit view adds after the last, takes out only the last, and offers the server map's row", () => {
  const edit = read("src/features/legacy/LegacyMapEdit.tsx");
  assert.match(edit, /\{ op: "appendRow", list, like: picked\.row \}/);
  assert.match(edit, /\{ op: "removeRow", list: current\.key, row: current\.count - 1 \}/);
  assert.match(edit, /mapsApi\.sources\(archiveId, number\)[\s\S]*mapOpens\(sources\)\) setOffer/, "offered only when the map has a server map");
  assert.match(edit, /openMapEditor\(archiveId, number\)/);
});
