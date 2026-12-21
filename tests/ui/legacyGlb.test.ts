import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { menuFor, type MenuContext } from "../../src/features/table/menu.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("one row of an old client's model lists goes to a .glb and back; a read-only list exports only", () => {
  const ctx = (glb: boolean, oneRow: boolean, editable = true): MenuContext => ({
    editable, readOnlyReason: "read-only", growable: true, identity: null, identityReason: null, cellEditable: true, drill: false, pinned: false,
    sorted: false, canRemove: true, removeReason: "", oneRow, record: true, pick: null, model: true, glb,
  });
  const offered = (c: MenuContext) => menuFor("row", c).items.map((i) => i.label).filter((l) => l.includes("model file"));
  assert.deepEqual(offered(ctx(true, true)), ["Export as a model file…", "Replace from a model file…"]);
  assert.deepEqual(offered(ctx(true, true, false)), ["Export as a model file…"]);
  assert.deepEqual(offered(ctx(true, false)), []);
  assert.deepEqual(offered(ctx(false, true)), []);
  assert.match(read("src/features/table/usePick.ts"), /const glb = models && \/\^\(MON\|MLT\|ITM\|ALT\)_\$\/\.test\(info\.schemaId\) && useApp\.getState\(\)\.archives\[info\.archiveId\]\?\.client \?/);
  assert.match(read("src/features/table/usePick.ts"), /const GlbDialog = lazy\(\(\) => import\("\.\.\/legacy\/GlbDialog"\)\);/);
});

test("the commands send the keys the Rust side takes, and are registered", () => {
  const api = read("src/lib/legacy/glbApi.ts");
  for (const [command, keys, module] of [
    ["legacy_glb_export", ["of", "seen", "target", "form"], "glb"],
    ["legacy_glb_replace", ["of", "seen", "source", "three", "base"], "glb_replace"],
  ] as const) {
    const call = new RegExp(`\\("${command}", \\{ ([^}]*) \\}`).exec(api)?.[1] ?? "";
    assert.deepEqual(call.split(", "), keys);
    const params = new RegExp(`pub async fn ${command}\\(([^)]*)\\)`).exec(read(`src-tauri/src/legacy/${module}.rs`))?.[1] ?? "";
    for (const key of keys) assert.match(params, new RegExp(`\\b${key}: `));
    assert.match(read("src-tauri/src/lib.rs"), new RegExp(`legacy::${module}::${command},`));
  }
});

test("what is left out is shown before anything is written, and only the yes sends the dry run's base", () => {
  const ui = read("src/features/legacy/GlbDialog.tsx");
  // Also when nothing is lost: the notes are said first too.
  assert.match(ui, /setOut\(await glbApi\.export\(of, index\(\), null, form\)\)/);
  // Another kind of file is a new dry run, and the choice moves only once it came back.
  assert.match(ui, /setOut\(await glbApi\.export\(of, index\(\), null, next\)\);\s*setForm\(next\);/);
  assert.match(ui, /api\.saveFile\(`Export as a new \.\$\{form\}`, name, \[form\],/);
  assert.equal(ui.match(/save\(/g)?.length, 1, "only the dialog's button exports");
  assert.match(ui, /const dry = await call\(source, false, null\);/);
  assert.equal(ui.match(/made\.dry\.base/g)?.length, 1);
  assert.match(ui, /"Change without these values"/);
  // A .glb that changed is chosen again here, and nothing closes while a change is written.
  assert.match(ui, /attempt\(choose, false\)\}>\s*Choose the file again…/);
  assert.match(ui, /const close = \(\) => writing \|\| onClose\(\);/);
  assert.match(ui, /disabled=\{writing\} onClick=\{close\}/);
  assert.equal(ui.match(/onClose=\{onClose\}/g)?.length, 1, "only while the files are read");
});
