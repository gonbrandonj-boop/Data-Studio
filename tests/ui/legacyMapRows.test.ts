// Portal and NPC rows of an old client's .wld added after the last and the last taken out: the ops the Edit view
// sends are the ones the Rust side takes, they are worded as the Rust side words a refused edit, and a new row offers
// the server map's row.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { ROW_LISTS, labelsOf, opWords, type MapEdit } from "../../src/lib/legacy/mapEditApi.ts";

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

test("the Edit view adds after the last, takes out only the last, and offers the server map's row", () => {
  const edit = read("src/features/legacy/LegacyMapEdit.tsx");
  assert.match(edit, /\{ op: "appendRow", list, like: picked\.row \}/);
  assert.match(edit, /\{ op: "removeRow", list: current\.key, row: current\.count - 1 \}/);
  assert.match(edit, /mapsApi\.sources\(archiveId, number\)[\s\S]*mapOpens\(sources\)\) setOffer/, "offered only when the map has a server map");
  assert.match(edit, /openMapEditor\(archiveId, number\)/);
});
