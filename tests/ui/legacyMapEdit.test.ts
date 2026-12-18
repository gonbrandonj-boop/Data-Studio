// An old client's .wld and TacticsZone.zon edited: the Edit view loads on first use and only for a
// client's file in a tab; what it sends is what the Rust commands take; a name opens the file the client would read,
// found in the Client folder's tree by its folder and name in any case. A tab's edits reach the file
// one at a time, in order, and one asked as the view closes is there when it opens again. An edit the file as it is
// now refused stays listed, through later answers and a save.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { UNSAVED, editInTurn, entryNamed, folderOf, foldersUnder, inTurn, keptAfter, markOf, onBase, type MapDraft, type MapEdit, type MapOp } from "../../src/lib/legacy/mapEditApi.ts";
import type { ClientRow, FolderNode } from "../../src/lib/legacy/openApi.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

const node = (parent: number | null, name: string): FolderNode => ({ parent, name, nameBytes: null, folders: 0, files: 0, first: 0 }) as FolderNode;
const nodes = [node(null, "Data"), node(0, "Entity"), node(1, "Tree"), node(1, "Building"), node(3, "Old")];
const row = (index: number, name: string) => ({ index, name }) as ClientRow;
const rows: Record<number, ClientRow[]> = { 2: [row(7, "Pine.SMOD")], 4: [row(9, "hut.smod")] };
const load = { tree: async () => nodes, folder: async (f: number) => rows[f] ?? [] };

test("a name opens the entry of its folder and file, in any case, through folders the name holds", async () => {
  assert.equal(folderOf(nodes, "entity\\TREE"), 2);
  assert.equal(folderOf(nodes, "Entity\\Shape"), null);
  assert.equal((await entryNamed(load, "Entity\\Tree", "pine.smod"))?.index, 7);
  assert.equal((await entryNamed(load, "Entity\\Building", "Old\\HUT.smod"))?.index, 9);
  assert.equal((await entryNamed(load, "Entity\\Building", "Old/hut.smod"))?.index, 9);
  assert.equal(await entryNamed(load, "Entity\\Tree", "oak.smod"), null);
  // Add offers the files of the folders below a list's folder too, named as the name holds them.
  assert.deepEqual(foldersUnder(nodes, 3), [{ index: 3, path: "" }, { index: 4, path: "Old" }]);
  assert.deepEqual(foldersUnder(nodes, 1).map((f) => f.path), ["", "Tree", "Building", "Building\\Old"]);
});

test("the Edit view loads on first use, only for a client's world, timeline or zone file in a tab", () => {
  const map = read("src/features/legacy/LegacyMap.tsx");
  assert.match(map, /const LegacyMapEdit = lazy\(\(\) => import\("\.\/LegacyMapEdit"\)\);/);
  assert.match(map, /const edits = kind === "world" \|\| kind === "tacticsZones" \|\| kind === "environmentPhases";/);
  assert.match(read("src/features/AssetTab.tsx"), /<LegacyMap tabKey=\{tabKey\} archiveId=\{archiveId\} entry=\{entry\} \/>/);
  const edit = read("src/features/legacy/LegacyMapEdit.tsx");
  assert.match(edit, /openClientFile\(archiveId, row\)/, "the Client folder's own open path");
  assert.match(edit, /setDraft\(tabKey, d, markOf\(d\)\)/, "the tab keeps each answer's edits, also when the view closes");
  assert.match(edit, /return \(\) => \{\s*commitNow\.current\(\);/, "a value being typed when the view closes is kept");
  assert.match(edit, /counted\(editInTurn\(tabKey, store, \(d\) => onBase\(next\(d\), shownView\.current\?\.base \?\? null\), call, labelsOf\(shownView\.current\)\)\)/, "edits in turn");
  assert.match(edit, /This tab's edits are kept/, "edits that no longer apply stay kept, with a choice");
  assert.doesNotMatch(edit, /were dropped/, "returning to the view never drops the list");
  assert.equal(edit.match(/counted\(\s*inTurn\(tabKey,/g)?.length, 4, "the first read, Save, Heights out and the error screen's Drop in turn");
  assert.doesNotMatch(edit, /invoke\(/, "through mapEditApi only");
});

test("the edits and saves send what the Rust commands take", () => {
  const api = read("src/lib/legacy/mapEditApi.ts");
  const rust = read("src-tauri/src/legacy/map_edit.rs");
  const commands: [string, string, string[]][] = [
    ["legacy_map_edit", "{ archiveId, entry, name, base, ops, list }", ["archive_id: u64", "entry: usize", "name: Option<String>", "base: Option<String>", "ops: Vec<Op>", "list: Option<String>"]],
    ["legacy_map_save", "{ archiveId, entry, name, seen, base, ops, target }", ["name: String", "seen: String", "base: String", "ops: Vec<Op>", "target: Option<PathBuf>"]],
    ["legacy_map_heights_out", "{ archiveId, entry, name, base, ops, target }", ["name: String", "base: String", "ops: Vec<Op>", "target: PathBuf"]],
  ];
  for (const [command, sent, taken] of commands) {
    assert.ok(api.includes(`("${command}", ${sent})`), `${command} sends ${sent}`);
    const params = new RegExp(`pub async fn ${command}\\(([^)]*)\\)`).exec(rust)?.[1] ?? "";
    for (const key of taken) assert.ok(params.includes(key), `${command} takes ${key}`);
    assert.match(read("src-tauri/src/lib.rs"), new RegExp(`legacy::map_edit::${command},`));
  }
  for (const op of ["Set", "Rename", "Add", "Delete", "Heights"]) {
    assert.match(rust, new RegExp(`\\n    ${op} \\{`), `Op::${op}`);
    assert.ok(api.includes(`op: "${op.toLowerCase()}"`), `MapOp ${op.toLowerCase()}`);
  }
  assert.match(rust, /#\[serde\(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase"\)\]/);
});

/** A tab's kept draft, and a call that answers each edit list as applied; the first answer waits until `release`. */
function tab() {
  let kept: MapDraft = { base: "b", seen: "s", ops: [], list: "place0" };
  const calls: MapDraft[] = [];
  let release!: () => void;
  const gate = new Promise<void>((r) => (release = r));
  const call = async (d: MapDraft) => {
    calls.push(d);
    if (calls.length === 1) await gate;
    if (d.ops.some((o) => o.op === "set" && o.value === "x")) throw new Error("Edit 2 was refused: x is not a number");
    return { base: d.base ?? "b", seen: "s", ops: d.ops } as MapEdit;
  };
  const store = { get: () => kept, set: (d: MapDraft) => void (kept = d) };
  return { store, calls, call, release, kept: () => kept };
}

const typed = (value: string): MapOp => ({ op: "set", list: "place0", row: 0, column: "x", value });

test("a slow edit, then a click on another list: the value is kept and the order holds", async () => {
  const t = tab();
  const blur = editInTurn("t1", t.store, (d) => ({ ...d, ops: [...d.ops, typed("5.5")] }), t.call);
  const click = editInTurn("t1", t.store, (d) => ({ ...d, list: "place2" }), t.call);
  const refused = editInTurn("t1", t.store, (d) => ({ ...d, ops: [...d.ops, typed("x")] }), t.call);
  const next = editInTurn("t1", t.store, (d) => ({ ...d, ops: [...d.ops, typed("7")] }), t.call);
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(t.calls.length, 1, "the click waits for the edit before it");
  t.release();
  await Promise.all([blur, click, next]);
  await assert.rejects(refused, /Edit 2 was refused/);
  assert.deepEqual(
    t.calls.map((c) => [c.ops.map((o) => (o.op === "set" ? o.value : o.op)), c.list]),
    [[["5.5"], "place0"], [["5.5"], "place2"], [["5.5", "x"], "place2"], [["5.5", "7"], "place2"]],
  );
  assert.deepEqual(t.kept(), { base: "b", seen: "s", ops: [typed("5.5"), typed("7")], list: "place2" });
});

test("Enter, then leaving the view: the edit is there when the view opens again", async () => {
  const t = tab();
  void editInTurn("t2", t.store, (d) => ({ ...d, ops: [...d.ops, typed("5.5")] }), t.call);
  // The view closed; the one opening again reads what the tab keeps in turn, after the edit.
  const opened = inTurn("t2", async () => t.store.get());
  t.release();
  assert.deepEqual((await opened).ops, [typed("5.5")]);
});

test("an edit the file as it is now refused stays listed, through later answers and a save, until dropped", async () => {
  const refused = [{ op: typed("7"), why: "Edit 1 (X of row 1 of Buildings) was not applied: that row no longer holds what it held." }];
  const fresh = keptAfter({ base: null, seen: "s", ops: [typed("7"), typed("5")], list: "place0" }, { base: "n", seen: "s", ops: [typed("5")], refused } as MapEdit);
  assert.deepEqual(fresh, { base: "n", seen: "s", ops: [typed("5")], list: "place0", refused });
  assert.equal(markOf(fresh), UNSAVED);
  // A later edit in turn, on the new base: its answer refuses nothing, and the refused edit is still listed.
  let kept: MapDraft = { ...fresh, ops: [] };
  const store = { get: () => kept, set: (d: MapDraft) => void (kept = d) };
  const answer = async (d: MapDraft) => ({ base: d.base ?? "n", seen: "s", ops: d.ops }) as MapEdit;
  await editInTurn("t3", store, (d) => ({ ...d, ops: [typed("6")] }), answer);
  assert.deepEqual(kept.refused, refused);
  assert.equal(markOf({ ...kept, ops: [] }), UNSAVED);
  await editInTurn("t3", store, (d) => ({ ...d, ops: [], refused: [] }), answer);
  assert.equal(markOf(kept), null);
  const page = read("src/features/legacy/LegacyMapEdit.tsx");
  assert.match(page, /store\.set\(\{ \.\.\.d, base: null, seen: null, ops: \[\] \}\)/, "a save keeps them listed");
  assert.match(page, /setNotApplied\(d\.refused \?\? \[\]\)/, "the view lists them");
});

test("an edit made on the view goes with the base of the reading the view shows, never with none", async () => {
  // The first edit of a tab, and the first after a save: the tab keeps no base yet.
  let kept: MapDraft = { base: null, seen: null, ops: [], list: "place0" };
  const sent: (string | null)[] = [];
  const store = { get: () => kept, set: (d: MapDraft) => void (kept = d) };
  const answer = async (d: MapDraft) => (sent.push(d.base), { base: d.base ?? "now", seen: "s", ops: d.ops }) as MapEdit;
  await editInTurn("t4", store, (d) => onBase({ ...d, ops: [typed("7")] }, "shown"), answer);
  await editInTurn("t4", store, (d) => onBase({ ...d, ops: [...d.ops, typed("8")] }, "other"), answer);
  assert.deepEqual(sent, ["shown", "shown"], "the view's reading first, then the tab's own base");
  const page = read("src/features/legacy/LegacyMapEdit.tsx");
  assert.match(page, /editInTurn\(tabKey, store, \(d\) => onBase\(next\(d\), shownView\.current\?\.base \?\? null\), call, labelsOf\(shownView\.current\)\)/, "every edit of the view goes through it");
  // Fix 3: the stuck screen lists what its "Drop the edits" also drops.
  const stuck = page.slice(page.indexOf("if (stuck)"), page.indexOf("if (!view) return <div"));
  assert.match(stuck, /\{listed\}/);
});

test("an edit refused because the file changed under it stays listed with its value, and the screens show it", async () => {
  let kept: MapDraft = { base: "old", seen: "s", ops: [typed("5")], list: "place0" };
  const store = { get: () => kept, set: (d: MapDraft) => void (kept = d) };
  const labels = { list: (k: string) => (k === "place0" ? "Buildings" : k), column: (_l: string, c: string) => c.toUpperCase() };
  // The tab's own save (or another tab) changed the file before the edit's turn came.
  const changed = async (): Promise<MapEdit> => Promise.reject({ code: "conflict", message: "0.wld changed since its edits began." });
  await assert.rejects(editInTurn("t5", store, (d) => ({ ...d, ops: [...d.ops, typed("7.25")] }), changed, labels), { code: "conflict" });
  assert.deepEqual(kept.ops, [typed("5")], "the kept edits as they were");
  assert.deepEqual(kept.refused?.map((r) => r.op), [typed("7.25")]);
  assert.match(kept.refused?.[0]?.why ?? "", /^Row 0 of Buildings: X "7\.25"\. Not applied: 0\.wld changed since its edits began\./);
  assert.equal(markOf(kept), UNSAVED);
  // A value the client would not read is still only refused, as before: nothing new is listed.
  const bad = async (): Promise<MapEdit> => Promise.reject({ code: "refused", message: "Edit 2 was refused: x is not a number" });
  await assert.rejects(editInTurn("t5", store, (d) => ({ ...d, ops: [...d.ops, typed("x")] }), bad));
  assert.equal(kept.refused?.length, 1);
  const page = read("src/features/legacy/LegacyMapEdit.tsx");
  const stuck = page.slice(page.indexOf("if (stuck)"), page.indexOf("if (!view) return <div"));
  assert.match(stuck, /\{listed && <p[^>]*>“Drop the edits” drops these too\.<\/p>\}/, "visible words, not only a title");
  const error = page.slice(page.indexOf("if (error)"), page.indexOf("if (stuck)"));
  assert.match(error, /\{listed\}/, "the error screen lists them");
  assert.match(error, /Drop them/, "and offers Drop");
});
