// The clip tab's document on the page (useClipDoc.ts, ClipEdit.tsx): held fixed in the source, since a hook is not
// run here. What each line is for is said beside it.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");

test("a clip tab that is shown again has its document and steps again, and a closed tab keeps nothing", () => {
  const hook = read("src/features/legacy/useClipDoc.ts");
  // Kept by the tab and the clip: a tab that is not shown is unmounted.
  assert.match(hook, /const \[wanted, setWanted\] = useHeld\(clipDocKey\(holder, `\$\{archiveId\}:\$\{entry\}`\), false\);/);
  // Unmounting drops what the page shows, never the backend's document: its holder keeps it.
  assert.doesNotMatch(hook, /clipDocApi\.release/);
  const docs = read("src/stores/assetDocs.ts");
  assert.match(docs, /const clips = clipDocKey\(key, ""\);\s+for \(const k of \[\.\.\.held\.keys\(\)\]\) if \(k\.startsWith\(clips\)\) held\.delete\(k\);/);
  assert.match(docs, /if \(inBackend\) void clipDocApi\.release\(key\)/);
});

test("an older answer never lands after a newer one, and a hidden clip hears of its client's change list", () => {
  const hook = read("src/features/legacy/useClipDoc.ts");
  assert.match(hook, /if \(last && last\.docId === next\.docId && next\.revision < last\.revision\) return;/);
  assert.match(hook, /void clipDocApi\.onChanged\(noted\);[^}]*watchMeshDocs\(\);/);
  assert.match(read("src/features/legacy/edit3d/usePaint.ts"), /void paintDocApi\.onChanged\(noted\);[^}]*watchMeshDocs\(\);/);
  // The one look has the client's models, clips and pictures look (mesh_doc.rs `mesh_doc_look`).
  const look = read("src-tauri/src/legacy/mesh_doc.rs");
  assert.match(look, /super::clip_doc::look_all\(&app, archive_id\)\.await\?;\s+super::paint_doc::look_all\(&app, archive_id\)\.await\?;/);
});

test("a refused step keeps what was typed, a made one clears only what was sent, and no old word hides a new one", () => {
  const panel = read("src/features/legacy/ClipEdit.tsx");
  assert.match(panel, /const sent = typed\.current;\s+void edit\.step\(step\)\.then\(\(ok\) => ok && sent === typed\.current && made\(\)\);/);
  assert.match(panel, /const then = \(what: \(\) => void\) => \(\) => \(setRefused\(null\), what\(\)\);/);
  for (const action of ["undo", "redo", "stage", "saveAs", "startOver"]) assert.match(panel, new RegExp(`onClick=\\{then\\(edit\\.${action}\\)\\}`));
});

test("the bar's time stays inside a clip that was made shorter under it", () => {
  assert.match(read("src/components/ClipBar.tsx"), /if \(to > long\) return step\(long\);/);
});

test("an icon is made only for the row the model was opened for", () => {
  const dialog = read("src/features/legacy/IconFromModel.tsx");
  assert.match(dialog, /const now = await stageApi\.target\(row\.tableId, row\.list, row\.row, \[\]\);\s+if \(modelOf\(now\.look\?\.\[0\], now\.parts\) !== modelOf\(row\.look, row\.parts\)\)/);
});

test("steps a stopped studio left are offered in the panel, brought back only when asked and discarded only after a question", () => {
  const offer = read("src/features/legacy/KeptOffer.tsx");
  // Not brought back onto another file, nor into a document that has steps of its own.
  assert.match(offer, /disabled=\{busy \|\| !k\.fits \|\| own\} onClick=\{\(\) => bringBack\(k\.file\)\}/);
  assert.match(offer, /askConfirm\(\{\s+title: `Discard the kept \$\{steps\}\?`,[\s\S]*?onYes: \(\) => discard\(k\.file\),/);
  assert.match(offer, /\{unkept && <span role="status" className="text-warn">\{unkept\}<\/span>\}/);
  // A clip's tab asks whether anything was left before it has a document, and opens one to say so.
  const hook = read("src/features/legacy/useClipDoc.ts");
  assert.match(hook, /if \(wanted \|\| leftAsked\.current === of\) return;\s+let gone = false;\s+clipDocApi\.left\(archiveId, entry\)\.then\(\(n\) => \{\s+if \(gone\) return;\s+leftAsked\.current = of;\s+if \(n > 0\) setWanted\(true\);/);
  assert.match(read("src/features/legacy/ClipEdit.tsx"), /<KeptOffer kept=\{doc\.kept\} unkept=\{doc\.unkept\} own=\{doc\.steps\.length > 0\}/);
  assert.match(read("src/features/legacy/edit3d/PaintAside.tsx"), /<KeptOffer kept=\{doc\.kept\} unkept=\{doc\.unkept\} own=\{doc\.steps > 0\}/);
  // The backend takes a name only when the document was told of it (step_keep.rs `told`).
  assert.match(read("src-tauri/src/legacy/step_keep.rs"), /match \(&keeper\.dir, known\.iter\(\)\.any\(\|f\| f\.file == file\)\) \{\s+\(Some\(dir\), true\) => Ok\(dir\.join\(file\)\),/);
});
