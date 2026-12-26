// What the Files, Texts and Maps tabs of "What uses this" may claim (src/features/uses/besideRules.ts): a list is
// called whole only when everything was read, a missing file or text is counted, and a list without a server's
// maps is never the whole answer for a record a server's map may place.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { FILE_STATE, MODEL_STATE, filesSaid, languageName, mapKind, mapsSaid, namedBySaid, pickedRow, rowLine, serverSaid, textsSaid, throughSaid } from "../../src/features/uses/besideRules.ts";

test("a record's files are all there, partly there, or not the whole answer", () => {
  assert.equal(filesSaid({ filesFound: 3, missing: 0, complete: true }, 3), "It names 3 files, all of them in the client.");
  assert.equal(filesSaid({ filesFound: 1, missing: 1, complete: true }, 1), "It names 1 file, 1 is not in the client.");
  assert.match(filesSaid({ filesFound: 400, missing: 2, complete: true }, 300), /^It names 400 files, 2 are not in the client\. The first 300 are listed\.$/);
  // "None" is the whole answer only when every table was read and every model's list was found.
  assert.match(filesSaid({ filesFound: 0, missing: 0, complete: true }, 0), /Every table was read\.$/);
  assert.match(filesSaid({ filesFound: 0, missing: 0, complete: false }, 0), /in what was read\. That is not the whole answer/);
  assert.match(filesSaid({ filesFound: 2, missing: 0, complete: false }, 2), /That is not the whole answer/);
});

test("every state of a file and of a model has a word that says what it claims", () => {
  for (const s of Object.values(FILE_STATE)) assert.ok(s.word && s.says.length > 20);
  for (const s of Object.values(MODEL_STATE)) assert.ok(s.word && s.says.length > 20);
  assert.equal(FILE_STATE.missing.tone, "err");
  assert.equal(FILE_STATE.added.word, "in the change list");
  assert.match(FILE_STATE.added.says, /not in the client's files until that list is saved/);
  assert.match(MODEL_STATE.notIndexed.says, /nothing is known/);
  assert.equal(throughSaid([]), "its own row");
  assert.equal(throughSaid(["model 3 of A", "row 1 of B"]), "through model 3 of A, then row 1 of B");
});

test("the rows that name a file are none only when every table was read", () => {
  assert.match(namedBySaid(0, 0, true), /^No row of this client names it .* Every table was read\.$/);
  assert.match(namedBySaid(0, 0, false), /in what was read\. That is not the whole answer/);
  assert.equal(namedBySaid(1, 1, true), "1 row names it.");
  assert.equal(namedBySaid(500, 300, true), "500 rows name it. The first 300 are listed.");
});

test("a text that a read language lacks is counted, and an unread file is said", () => {
  assert.equal(textsSaid({ found: 2, missing: 0, unread: [] }, 2), "2 text fields. No language that was read lacks one.");
  assert.equal(textsSaid({ found: 2, missing: 3, unread: [] }, 2), "2 text fields. 3 texts are missing in a language that was read.");
  assert.match(textsSaid({ found: 0, missing: 0, unread: [{ title: "x", why: "cut short" }] }, 0), /no text in what was read\. 1 file could not be read: its texts are not known\./);
  assert.equal(languageName(""), "the table's own");
  assert.equal(languageName("GER"), "GER");
});

test("a list of maps without a server's maps is never called whole for what a server places", () => {
  const none = { linked: false, why: null, maps: 0 };
  const linked = { linked: true, why: null, maps: 4 };
  // A monster is placed by a server's maps alone.
  assert.match(mapsSaid({ found: 0, worlds: 9, server: none, unread: [] }, "monster"), /^No map places it in what was read\. A server's own maps are not known: no server folder is linked/);
  assert.match(mapsSaid({ found: 0, worlds: 9, server: linked, unread: [] }, "monster"), /^No map places it\. 4 server maps were read/);
  // An NPC is placed by the client's world files too: how many were read is said.
  assert.match(mapsSaid({ found: 2, worlds: 9, server: none, unread: [] }, "npc"), /^2 maps name it\. 9 world files of the client were read\. A server's own maps are not known/);
  // A map that could not be read stands between the list and the whole answer.
  assert.match(mapsSaid({ found: 0, worlds: 9, server: linked, unread: [{ title: "1.svmap", why: "cut" }] }, "npc"), /^No map places it in what was read\..* Not read, and named below: 1\.$/);
  // No rule places an item on a map: said, and nothing is claimed.
  assert.match(mapsSaid({ found: 0, worlds: 9, server: linked, unread: [] }, "item"), /^No map names a record of this kind/);
  assert.match(serverSaid({ linked: false, why: "The folder is gone.", maps: 2 }), /^2 server maps inside the client were read\. A server's own maps are not known: The folder is gone\.$/);
  assert.equal(mapKind({ title: "a", kind: "world", archiveId: 1, entry: 3, formatId: null }), "client map");
  assert.equal(mapKind({ title: "a", kind: "server", archiveId: null, entry: null, formatId: null }), "server map (linked folder)");
});

test("a line opens the exact row: the row that names a file, and the record a model picks", () => {
  assert.deepEqual(rowLine({ table: 2, path: ["items", 7] }), { table: 2, path: ["items", 7], key: null, held: null, name: null, why: "", files: [], filesFound: 0 });
  const model = { table: 0, path: ["items", 7], source: "Item\\01.ITM", model: 4, state: "found" as const, catalog: 3, list: "entries", row: 4 };
  assert.deepEqual(pickedRow(model)?.path, ["entries", 4]);
  assert.equal(pickedRow(model)?.table, 3);
  assert.equal(pickedRow({ ...model, state: "missing", row: null }), null);
  assert.equal(pickedRow({ ...model, state: "notIndexed", catalog: null, row: null }), null);
});

test("the window shows the three tabs and a file's own window from its three doors", () => {
  const layer = readFileSync("src/features/uses/UsesLayer.tsx", "utf8");
  for (const tab of ['["files", "Files"]', '["texts", "Texts"]', '["maps", "Maps"]']) assert.ok(layer.includes(tab), tab);
  // The file's window is shown for its own ask: under the record's ask it was never shown for a file alone.
  assert.match(readFileSync("src/App.tsx", "utf8"), /\{fileAsked && \(\s+<Suspense fallback=\{null\}>\s+<FileUsesLayer \/>/);
  assert.ok(readFileSync("src/features/legacy/ClientTree.tsx", "utf8").includes("askFileUses(archiveId, onlyFile.row.index, onlyFile.row.name)"));
  assert.ok(readFileSync("src/features/findMore.ts", "utf8").includes("uses: () => askFileUses(f.archiveId, f.index, f.name)"));
  // A map is opened to be looked at: the tab offers no edit of it.
  const more = readFileSync("src/features/uses/More.tsx", "utf8");
  assert.ok(more.includes("It is shown, not changed."));
  assert.ok(!/tableSet|tableRemoveRows|replaceEntry/.test(more));
});
