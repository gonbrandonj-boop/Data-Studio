// Names beside the numbers of a table are read behind its rows. The screens reach React and Tauri, so their source is
// read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";

const read = (path: string) => readFileSync(new URL(`../../src/features/${path}`, import.meta.url), "utf8");
const code = (text: string) => text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/.*$/gm, "");

test("every act on rows by their places says the names they were found by", () => {
  const acts = { tableCopy: 1, tableCopyRecords: 1, tablePaste: 1, tablePasteRecords: 1, tableClear: 2, tableRows: 3, tableFind: 1, tableExport: 1 };
  const said = Object.fromEntries(Object.keys(acts).map((act) => [act, 0]));
  for (const file of readdirSync(new URL("../../src/features/", import.meta.url), { recursive: true, encoding: "utf8" }).map((f) => f.replaceAll("\\", "/")).filter((f) => /\.tsx?$/.test(f)))
    for (const m of code(read(file)).matchAll(/\bapi\.(\w+)\((.*)$/gm))
      if (m[1]! in acts) {
        assert.match(m[2]!, /\b(names|a\.names\(\)|by)\)/, `${file}: ${m[1]}`);
        said[m[1]!]!++;
      }
  assert.deepEqual(said, acts);
});

test("every page shown without its names has them read behind it", () => {
  assert.match(read("table/useGrid.ts"), /if \(raw\.namesLate\) void readNames\(tableId\);/);
  assert.match(read("servermap/MapPage.tsx"), /if \(view\.namesLate\) void readNames\(tableId\);/);
  assert.match(read("record/RecordEditor.tsx"), /if \(head\.namesLate && \(await readNames\(tableId\)\) && live\) setReread/);
});
