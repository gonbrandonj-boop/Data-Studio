// A document whose look at the change list failed (list_look.rs, ListUnchecked.tsx): held fixed in the source, since
// a panel is not run here. What each line is for is said beside it.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");

test("a failed look at the change list is kept in the document, shown with Look again, and blocks adding to the list", () => {
  for (const doc of ["mesh_doc", "clip_doc", "paint_doc"]) {
    const rust = read(`src-tauri/src/legacy/${doc}.rs`);
    // The failure is kept and the next look that works takes it away.
    // A clip and a picture tell the two apart first, and a look says either.
    if (doc === "mesh_doc") assert.match(rust, /Ok\(moved\) => Ok\(d\.unchecked\.take\(\)\.is_some\(\) \|\| moved\),/, doc);
    else {
      assert.match(rust, /Ok\(moved\) => Ok\(\(moved, d\.unchecked\.take\(\)\.is_some\(\)\)\),/, doc);
      assert.match(rust, /look_found\(state, id\)\.map\(\|\(moved, again\)\| moved \|\| again\)/, doc);
    }
    assert.match(rust, /d\.unchecked = Some\(super::list_look::unchecked\(&d\.title, &e\.message\)\);\s+Err\(e\)/, doc);
    // A stage looks again first, and adds nothing when that fails.
    assert.match(rust, /if let Some\(title\) = unchecked\s+&& let Err\(e\) = look\(state, id\)\s+\{\s+return Err\(refuse\(super::list_look::not_staged\(&title, &e\.message\)\)\);/, doc);
    // A view that asks gets the document either way.
    assert.match(rust, /let moved = look_said\(state, doc_id\);\s+Ok\(\(answer\(state, doc_id\)\?, moved\)\)/, doc);
  }
  const panel = read("src/features/legacy/ListUnchecked.tsx");
  assert.match(panel, /if \(!why\) return null;/);
  assert.match(panel, /await meshDocApi\.look\(archiveId\);/);
  assert.match(panel, /<Button type="button" disabled=\{busy \|\| looking\} onClick=\{\(\) => void again\(\)\}>Look again<\/Button>/);
  for (const [file, name] of [["MeshEdit.tsx", "view"], ["ClipEdit.tsx", "doc"], ["edit3d/PaintAside.tsx", "doc"]] as const) {
    const page = read(`src/features/legacy/${file}`);
    assert.ok(page.includes(`<ListUnchecked why={${name}.unchecked} archiveId={${name}.archiveId}`), file);
    assert.ok(page.includes(`!${name}.changed || ${name}.stale || !!${name}.unchecked}`), file);
  }
});
