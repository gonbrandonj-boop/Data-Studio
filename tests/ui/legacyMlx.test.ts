// An old client's .MLX sets, a mesh into a new file in the other layout or scaled,
// what names a file, and a row's files renamed with it. The rules are run; the pages reach React and Tauri, so
// their sources are read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { NO_RESHAPE, PART_NAMES, addSet, factorsOf, folderOf, otherLayout, partPath, reshapeOf, sameSets, shownSets, usersText, withName, withPart } from "../../src/features/legacy/mlxRules.ts";
import { renameOf, rowFileLines } from "../../src/features/legacy/rowFiles.ts";
import { openOver } from "../../src/features/legacy/changes.ts";
import { menuFor, type MenuContext } from "../../src/features/table/menu.ts";
import type { MlxSet, MlxView, RowFile, RowFiles } from "../../src/lib/legacy/mlxApi.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const snake = (k: string) => k.replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`);
const part = (mesh: string, number: number | null = 1) => ({ texture: "skin.dds", mesh, number });
const sets: MlxSet[] = [{ id: 4, name: "Plate", parts: [part("u.3DC"), part("l.3DC"), part("f.3DC"), part("h.3DC")] }];

test("a part or a name typed changes that set only, and a number keeps the old one unless whole from 0", () => {
  const typed = withPart(sets, 0, 1, "mesh", "l2.3DC");
  assert.equal(typed[0]!.parts[1]!.mesh, "l2.3DC");
  assert.equal(sets[0]!.parts[1]!.mesh, "l.3DC", "the sets typed over are not changed");
  assert.equal(withPart(sets, 0, 2, "number", "7")[0]!.parts[2]!.number, 7);
  for (const bad of ["", "-1", "1.5", "x", "4294967296"]) assert.equal(withPart(sets, 0, 2, "number", bad), sets, bad);
  assert.equal(withName(sets, 0, "Mail")[0]!.name, "Mail");
  assert.ok(sameSets(sets, structuredClone(sets)) && !sameSets(sets, typed));
});

test("a set added takes its place's number, as the reader requires, and the last set's parts; in an empty list, four empty parts of the list's form", () => {
  // mlx.rs `with`: a new set's number is its place in the list, whatever number the set before it has.
  const added = addSet(sets, true);
  assert.deepEqual(added[1], { id: 1, name: "", parts: sets[0]!.parts });
  assert.notEqual(added[1]!.parts[0], sets[0]!.parts[0], "a copy, not the same part");
  assert.deepEqual(addSet([], false)[0], { id: 0, name: "", parts: PART_NAMES.map(() => ({ texture: "", mesh: "", number: null })) });
  assert.equal(addSet([], true)[0]!.parts[0]!.number, 0);
});

test("a tab opened again shows the sets typed in it, over the bytes they were typed over; else the file's", () => {
  const view: MlxView = { title: "Character\\Human\\humf.MLX", form: "MLX2", second: true, words: "", sets, bodies: [], sha256: "new" };
  const typed = { base: "old", sets: withName(sets, 0, "Mail") };
  assert.deepEqual(shownSets(typed, view), typed, "the draft wins, with the hash it was typed over: a save over other bytes is refused");
  assert.deepEqual(shownSets(undefined, view), { base: "new", sets });
  // The page takes both from the rule (a page that took the file's sets would drop what was typed).
  const page = read("src/features/legacy/MlxSets.tsx");
  assert.match(page, /const left = useApp\.getState\(\)\.drafts\[tabKey\] as MlxDraft \| undefined;\s+const shown = shownSets\(left, v\);/);
  assert.match(page, /setSets\(shown\.sets\);\s+setBase\(shown\.base\);/);
});

test("the set list's save and the rename tell the other tabs on the file, as any Replace does; the page keeps itself", () => {
  const page = read("src/features/legacy/MlxSets.tsx");
  const dialog = read("src/features/legacy/RowFilesDialog.tsx");
  assert.doesNotMatch(page + dialog, /replaced: \[\]/);
  assert.match(page, /keepChanges\(kept, tabKey\);\s+await load\(\);/);
  assert.match(dialog, /if \(r\.changes\) keepChanges\(r\.changes\);/);
  assert.match(read("src/lib/legacy/editApi.ts"), /openOver\(tabs\.filter\(\(t\) => t\.key !== own\), view\.archiveId, view\.replaced, pending\)/);
  // The entry the save gives new bytes (the Rust tests pin `replaced`): a tab on it without typing shows it anew, one
  // with typing is asked; the table tab (no asset) is the one that renamed, and shows the new names already.
  const tab = (key: string, entry?: number) => ({ key, archiveId: 1, ...(entry !== undefined && { asset: { type: "model" as const, entry } }) });
  const out = openOver([tab("shown", 7), tab("typed", 7), tab("table"), tab("another file", 8)], 1, [7], { typed: "edits that are not saved" });
  assert.deepEqual([out.reload.map((t) => t.key), out.ask.map((t) => t.key)], [["shown"], ["typed"]]);
});

test("a part's file is beside its set list, and what names it is said in lines", () => {
  assert.equal(folderOf("Character\\Human\\humf.MLX"), "Character\\Human");
  assert.equal(partPath("Character\\Human\\humf.MLX", "mesh", "a.3DC"), "Character\\Human\\3DC\\a.3DC");
  assert.equal(partPath("Character\\Human\\humf.MLX", "texture", "a.dds"), "Character\\Human\\DDS\\a.dds");
  // Row 111: "none" names what was looked at and what was not.
  assert.deepEqual(usersText([]), ["No .MLT, .ITM, .MON or .MLX of its folder names it. Other files may still use it: cloak profiles (.pc), lists in other folders and the names in the game's own code are not looked at."]);
  assert.deepEqual(usersText([{ words: "humf.MLX set 0 (upper)" }]), ["humf.MLX set 0 (upper)"]);
});

test("only a character mesh changes layout, to the other one; factors are three numbers above 0", () => {
  assert.deepEqual(otherLayout("character", "layout 333 (one weight, 40-byte vertices)"), { from: 333, to: 444 });
  assert.deepEqual(otherLayout("character", "layout 444 (three weights, 48-byte vertices)"), { from: 444, to: 333 });
  assert.equal(otherLayout("cloth", "layout 444 (three weights, 48-byte vertices, no skeleton)"), null);
  assert.equal(otherLayout("item", "layout 333 (one weight, 40-byte vertices)"), null);
  assert.deepEqual(factorsOf(["1", " 2.5 ", "0.5"]), [1, 2.5, 0.5]);
  for (const bad of [["1", "1"], ["1", "1", ""], ["1", "0", "1"], ["1", "-1", "1"], ["1", "x", "1"], ["1", "Infinity", "1"]]) assert.equal(factorsOf(bad), null, bad.join());
});

test("a row's files: one row of a list that has them, names typed sent, and the dialog's lines", () => {
  const ctx = (rowFiles: boolean, oneRow: boolean, editable = true): MenuContext => ({
    editable, readOnlyReason: "Read only", growable: true, identity: null, identityReason: null, cellEditable: true, drill: false, pinned: false,
    sorted: false, canRemove: true, removeReason: "", oneRow, record: true, pick: null, model: false, rowFiles,
  });
  const label = "Rename the row's files…";
  assert.ok(menuFor("row", ctx(true, true)).items.some((i) => i.label === label));
  assert.ok(!menuFor("row", ctx(false, true)).items.some((i) => i.label === label));
  assert.ok(!menuFor("row", ctx(true, false)).items.some((i) => i.label === label));
  assert.deepEqual(menuFor("row", ctx(true, true, false)).absent.find((a) => a.label === label), { label, reason: "Read only" });

  const mesh: RowFile = { named: { at: 0, what: "Mesh", name: "a.3DC", path: "Character\\Human\\3DC\\a.3DC" }, held: true, follow: [0, 1], others: [{ file: "humf.MLX", sets: true, rows: [[0, 0]], words: "humf.MLX set 0 (upper)" }], mask: null };
  const files: RowFiles = { table: "Character\\Human\\humf_upper.MLT", files: [mesh, { ...mesh, named: { at: 0, what: "Texture", name: "a.dds", path: "Character\\Human\\DDS\\a.dds" } }] };
  assert.deepEqual(renameOf(files, [" b.3DC ", "x.dds"]), [["Character\\Human\\3DC\\a.3DC", "b.3DC"], ["Character\\Human\\DDS\\a.dds", "x.dds"]]);
  assert.deepEqual(renameOf(files, ["a.3DC", ""]), []);
  assert.deepEqual(rowFileLines(mesh), [
    "Character\\Human\\3DC\\a.3DC",
    "Rows 0, 1 of this list name it: they all follow the new name.",
    "Also named by humf.MLX set 0 (upper): those keep the old name.",
  ]);
  assert.match(rowFileLines({ ...mesh, held: false, follow: [0], others: [] })[0]!, /is not in this client: there is no file to rename/);
  // The colour mask goes with its texture, and the rows that would lose it are named.
  const mask = { path: "Character\\Human\\DDS\\a_M.dds", others: [{ file: "humf_lower.MLT", sets: false, rows: [[0, 0]] as [number, number][], words: "humf_lower.MLT row 0 (as the colour mask of its texture)" }] };
  assert.deepEqual(rowFileLines({ ...mesh, follow: [0], others: [], mask }).slice(1), [
    "Its colour mask Character\\Human\\DDS\\a_M.dds is renamed with it: the game finds it by the texture's name.",
    "The mask is also used by humf_lower.MLT row 0 (as the colour mask of its texture): there the game finds no mask then.",
  ]);
  // A list the change list holds new is named as not looked at.
  const fresh = { file: "Character\\Human\\humm.MLX", sets: true, rows: [], words: "humm.MLX is new in the change list: not looked at until the list is saved" };
  assert.equal(rowFileLines({ ...mesh, follow: [0], others: [fresh] })[1], fresh.words);
});

test("the commands send the keys the Rust side takes, and are registered", () => {
  const api = read("src/lib/legacy/mlxApi.ts");
  const rust = read("src-tauri/src/legacy/convert.rs") + read("src-tauri/src/legacy/row_files.rs");
  const sent: [string, string[], string][] = [
    ["legacy_mlx_open", ["archiveId", "entry"], "convert"],
    ["legacy_mlx_target", ["archiveId", "entry", "set", "body", "sets"], "convert"],
    ["legacy_mlx_save", ["archiveId", "seen", "entry", "base", "sets"], "convert"],
    ["legacy_file_users", ["archiveId", "path"], "convert"],
    ["legacy_mesh_save_as", ["archiveId", "entry", "reader", "target", "to", "factors", "reshape"], "convert"],
    ["legacy_row_files", ["tableId", "row"], "row_files"],
    ["legacy_rename_row_files", ["tableId", "row", "seen", "names", "confirm"], "row_files"],
  ];
  for (const [command, keys, module] of sent) {
    const call = new RegExp(`\\("${command}", \\{ ([^}]*) \\}`).exec(api)?.[1] ?? "";
    assert.deepEqual(call.split(", ").map((k) => k.split(":")[0]), keys, `${command} sends ${keys}`);
    const params = new RegExp(`pub async fn ${command}\\(([\\s\\S]*?)\\) -> `).exec(rust)?.[1] ?? "";
    for (const key of keys) assert.ok(new RegExp(`\\b${snake(key)}: `).test(params), `${command} takes ${key}`);
    assert.match(read("src-tauri/src/lib.rs"), new RegExp(`legacy::${module}::${command},`));
  }
});

test("an .MLX opens its own page, loaded on first use; a mesh page has the new-file bar; the table has the rename", () => {
  assert.match(read("src/features/assets.ts"), /"legacy-dg", "legacy-mlx", "legacy-ani"\]/);
  // Through the old client's mesh route, whose chunk loads on first use: the startup chunk holds no route of its own.
  assert.match(read("src/features/AssetTab.tsx"), /\|\| isLegacyMlx\(title\)\)\)/);
  assert.match(read("src/features/legacy/LegacyModel.tsx"), /return isLegacyMlx\(title\) \? <MlxSets \{\.\.\.p\} \/> : <MeshPage \{\.\.\.p\} \/>;/);
  assert.match(read("src/features/legacy/route.ts"), /export const LegacyModel = lazy\(\(\) => import\("\.\/LegacyModel"\)\);/);
  const page = read("src/features/legacy/MlxSets.tsx");
  // What is typed stays with the tab, is asked about on close, and saves over the bytes it was typed over.
  assert.match(page, /setPending\(tabKey, dirty \? UNSAVED : null\)/);
  assert.match(page, /setDraft\(tabKey, typed\.current, UNSAVED\)/);
  assert.match(page, /mlxApi\.save\(archiveId, seen, entry, base, sets\)/);
  assert.match(page, /mlxApi\.target\(archiveId, entry, at, body, dirty \? sets : null\)/);
  assert.match(read("src/features/legacy/LegacyModel.tsx"), /<MeshFile archiveId=\{archiveId\} entry=\{entry\} reader=\{opened\.reader\} byPath=\{opened\.byPath\} layout=\{info\.layout\} path=\{info\.title\} doc=\{\{ holder: tabKey, modelId: id, shown: \(\) => void reshow\(\), texture: info\.meshes\[0\]\?\.texture \?\? null \}\} root=\{pane\} \/>/);
  // The rename's dialog is in the pickers' layer, loaded on first use, only on an old client's .MLT, .ITM or .MON rows.
  const pick = read("src/features/table/usePick.ts");
  assert.match(pick, /const RowFilesDialog = lazy\(\(\) => import\("\.\.\/legacy\/RowFilesDialog"\)\);/);
  assert.match(pick, /const rowFiles = models && \/\^\(MLT\|ITM\|MON\)_\$\/\.test\(info\.schemaId\) && useApp\.getState\(\)\.archives\[info\.archiveId\]\?\.client \? setRenaming : null;/);
  // While the rename dialog loads, the busy dialog names no picker.
  assert.match(pick, /"aria-label": "Loading the dialog" \}\);/);
  assert.match(pick, /createElement\(Suspense, \{ fallback: LOADING \}, picker \|\| renamer \|\| model \|\| dropped\)/);
  assert.match(pick, /const MODEL_LISTS[^\n]*MLT_: "entries", ITM_: "entries"/);
  const editor = read("src/features/TableEditor.tsx");
  assert.match(editor, /rowFiles: pk\.rowFiles,/);
  assert.ok(editor.split("\n").length <= 421, "TableEditor stays within 420 lines");
  // A yes is asked before a file another row or set names is renamed.
  assert.match(read("src/features/legacy/RowFilesDialog.tsx"), /if \(r\.asked\) return void \(question = r\.asked\);/);
});

test("an item mesh's edit is read from its boxes: empty changes nothing, and an edit of nothing is none", () => {
  assert.deepEqual(reshapeOf(NO_RESHAPE), { why: "Type a move, a turn or a UV change first" });
  assert.deepEqual(reshapeOf({ ...NO_RESHAPE, turned: ["0", " 0 ", ""], uvScaled: ["1", "1.0"] }), { why: "Type a move, a turn or a UV change first" });
  assert.deepEqual(reshapeOf({ ...NO_RESHAPE, turned: ["", "", "90"], moved: ["1.5", "", "-2"] }), {
    edit: { turned: [0, 0, 90], moved: [1.5, 0, -2], flipU: false, flipV: false, uvScaled: [1, 1], uvMoved: [0, 0] },
  });
  assert.deepEqual(reshapeOf({ ...NO_RESHAPE, flipV: true }), { edit: { turned: [0, 0, 0], moved: [0, 0, 0], flipU: false, flipV: true, uvScaled: [1, 1], uvMoved: [0, 0] } });
  assert.deepEqual(reshapeOf({ ...NO_RESHAPE, uvScaled: ["2", ""], uvMoved: ["", "0.5"] }), { edit: { turned: [0, 0, 0], moved: [0, 0, 0], flipU: false, flipV: false, uvScaled: [2, 1], uvMoved: [0, 0.5] } });
  assert.deepEqual(reshapeOf({ ...NO_RESHAPE, moved: ["a", "", ""] }), { why: "Move needs numbers" });
  assert.deepEqual(reshapeOf({ ...NO_RESHAPE, turned: ["Infinity", "", ""] }), { why: "Turn needs numbers" });
  assert.deepEqual(reshapeOf({ ...NO_RESHAPE, uvScaled: ["0", ""] }), { why: "A UV scale of 0 would put the whole picture on one line" });
});

test("the item mesh's edit is a new file only, offered for the reader that keeps frames with vertices", () => {
  const page = readFileSync("src/features/legacy/MeshFile.tsx", "utf8");
  // A .3DO or .3DC read as the mesh it is has a document (meshDoc.test.ts); one read as an item mesh by hand has this form.
  assert.match(page, /const documented = byPath === "item" \|\| byPath === "character";/);
  assert.match(page, /\{documented && reader === byPath && doc \? \(\s+<MeshEdit [^\n]+\s+\) : reader === "item" && \(\s+<form aria-label="Move, turn and UVs"/);
  assert.match(page, /if \("edit" in reshape\) void saveAs\(\{ reshape: reshape\.edit \}, "_edited"\);/);
  assert.match(page, /disabled=\{"why" in reshape\}/);
  const api = readFileSync("src/lib/legacy/mlxApi.ts", "utf8");
  assert.match(api, /reshape: "reshape" in change \? change\.reshape : null/);
  const rust = readFileSync("crates/studio-art/src/legacy/reshape.rs", "utf8");
  assert.match(rust, /read\(Reader::Item, &out, false, 0\)\.map_err/, "what is made is read again before it is given");
});

// docs/REDESIGN.md, D18: the mesh stands on a ground of round cells, with the file's axes, and both can be hidden.
test("a mesh's view has a ground grid of round cells at least twice the mesh, and the file's axes", async () => {
  const { GRID_CELLS, gridCell } = await import("../../src/features/legacy/viewGuides.ts");
  for (const size of [0.03, 0.9, 1, 2.4, 7, 10, 48, 512, 9000]) {
    const cell = gridCell(size);
    assert.ok(cell * GRID_CELLS >= size * 2 * (1 - 1e-9), `${size}: the grid holds the mesh twice`);
    assert.ok(cell * GRID_CELLS <= size * 5.1, `${size}: and is not far larger`);
    const lead = cell / 10 ** Math.floor(Math.log10(cell) + 1e-9);
    assert.ok([1, 2, 5].some((m) => Math.abs(lead - m) < 1e-6), `${size}: a cell of ${cell} is 1, 2 or 5 times a power of ten`);
  }
  assert.equal(gridCell(10), 1);
  const page = readFileSync("src/features/legacy/LegacyModel.tsx", "utf8");
  // The file's view says where its ground and axes are; the viewer every model is drawn in draws them and leaves them there.
  const viewer = readFileSync("src/components/ModelViewport.tsx", "utf8");
  assert.match(page, /cell: gridCell\(size\), cells: GRID_CELLS,/);
  assert.match(viewer, /new THREE\.GridHelper\(floor\.cell \* floor\.cells, floor\.cells,/);
  assert.match(page, /at: bounds \? \[\(bounds\[0\]\[0\]! \+ bounds\[1\]\[0\]!\) \/ 2, bounds\[0\]\[1\]!,/, "under the mesh, at its lowest point");
  assert.match(viewer, /grid\.position\.set\(\.\.\.floor\.at\);/);
  assert.match(page, /axes: size \* 0\.3 \}/);
  assert.match(viewer, /new THREE\.AxesHelper\(floor \? floor\.axes : 1\)/);
  assert.match(viewer, /if \(!floor\) \{\s+\/\/ Grid at the model's feet, scaled to it\./, "a fit of the camera leaves a file's ground and axes where they are");
  assert.match(page, /grid: guides,/);
  assert.match(viewer, /c\.grid\.visible = options\.grid;\s+c\.axes\.visible = options\.grid;/);
});

test("a mesh's view is looked at along the file's axes, and says what the mesh counts", async () => {
  const { LOOKS, lookFrom, countsOf, sidesOf } = await import("../../src/features/legacy/viewGuides.ts");
  assert.deepEqual(LOOKS.map((l) => l.id), ["fit", "x", "y", "z"]);
  assert.ok(LOOKS.every((l) => !/front|side|back/i.test(l.title)), "named by axis: the file does not say which way is front");
  const [x, y, z] = [lookFrom("x", 10), lookFrom("y", 10), lookFrom("z", 10)];
  assert.deepEqual(x, [16, 0, 0]);
  assert.deepEqual(z, [0, 0, 16]);
  assert.equal(y[0], 0);
  assert.equal(y[1], 16);
  assert.ok(y[2] > 0 && y[2] < 0.1, "from above, a hair off the axis so the orbit keeps a bearing");
  assert.deepEqual(lookFrom("fit", 10), [9, 6, 12]);
  const part = (v: number, t: number) => ({ positions: new Float32Array(v * 3), indices: new Uint32Array(t * 3) });
  assert.deepEqual(countsOf([part(8, 12), part(4, 2)]), { vertices: 12, triangles: 14 });
  assert.deepEqual(countsOf([]), { vertices: 0, triangles: 0 });
  assert.equal(sidesOf([[0, -1, 0.5], [1.234, 1, 0.75]]), "1.23 × 2 × 0.25");
  assert.equal(sidesOf(null), null);
  const page = readFileSync("src/features/legacy/LegacyModel.tsx", "utf8");
  assert.match(page, /role="group" aria-label="Look from"/);
  assert.match(page, /from: lookFrom\(aim\.to, size\), n: aim\.n/);
  assert.match(readFileSync("src/components/ModelViewport.tsx", "utf8"), /c\.controls\.minAzimuthAngle = -Infinity;\s+c\.controls\.maxAzimuthAngle = Infinity;[\s\S]{0,420}holdTurn\(c\.controls, locked\.current\);/, "a look is taken under the turn lock, which then holds the new bearing");
});
