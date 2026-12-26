// The right drawer: Properties, References, Changes and Problems of what is in front. Its rules are pure
// (src/features/drawer/rules.ts); how the pages use them is read from their source.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  DRAWER_TABS,
  isDrawerKey,
  DRAWER_WIDTH,
  drawerFromKept,
  drawerToKeep,
  firstFields,
  fitsDrawer,
  goTo,
  isOpen,
  refsOut,
  subjectOf,
  tabByKey,
  type DrawerState,
} from "../../src/features/drawer/rules.ts";
import { MIN_AREA } from "../../src/components/panes.ts";
import { TABLE_NAMED, focusOn } from "../../src/lib/recordRules.ts";

const read = (path: string) => readFileSync(path, "utf8");
const column = (key: string, more: object = {}) => ({ key, step: key, ty: "ushort", kind: "integer" as const, editable: true, note: "", fixedLen: null, ...more });
const cell = (text: string, more: object = {}) => ({ text, kind: "integer" as const, absent: false, editable: true, ...more });

test("the drawer has four tabs, and the arrow keys go round them", () => {
  assert.deepEqual([...DRAWER_TABS], ["properties", "references", "changes", "problems"]);
  assert.equal(tabByKey("properties", "ArrowRight"), "references");
  assert.equal(tabByKey("problems", "ArrowRight"), "properties");
  assert.equal(tabByKey("properties", "ArrowLeft"), "problems");
  assert.equal(tabByKey("changes", "Home"), "properties");
  assert.equal(tabByKey("changes", "End"), "problems");
  assert.equal(tabByKey("changes", "Enter"), null, "any other key is the tab's own");
});

test("what was chosen is kept between runs, and anything else read back is the plain drawer", () => {
  const chosen: DrawerState = { open: true, tab: "changes" };
  assert.deepEqual(drawerFromKept(drawerToKeep(chosen)), chosen);
  assert.deepEqual(drawerFromKept(drawerToKeep({ open: false, tab: "problems" })), { open: false, tab: "problems" });
  const plain: DrawerState = { open: null, tab: "properties" };
  for (const bad of [null, "", "{", "[]", '{"v":1,"open":"yes","tab":"changes"}', '{"v":1,"open":true,"tab":"nothing"}', '{"v":2,"open":true,"tab":"changes"}'])
    assert.deepEqual(drawerFromKept(bad), plain, String(bad));
});

test("until the user chooses, a client's page shows its file details and a table has the whole width", () => {
  assert.equal(isOpen({ open: null, tab: "properties" }, "client"), true, "as the inspector was");
  assert.equal(isOpen({ open: null, tab: "properties" }, "table"), false, "the document area first");
  assert.equal(isOpen({ open: true, tab: "properties" }, "table"), true);
  assert.equal(isOpen({ open: false, tab: "properties" }, "client"), false);
  assert.equal(isOpen({ open: true, tab: "properties" }, "none"), false, "Home and Settings have nothing to show there");
});

test("what the drawer is about follows the tab in front", () => {
  assert.equal(subjectOf(undefined, true), "none");
  assert.equal(subjectOf({ kind: "dashboard" }, true), "none");
  assert.equal(subjectOf({ kind: "settings" }, true), "none");
  assert.equal(subjectOf({ kind: "archive", archiveId: 3 }, true), "client");
  assert.equal(subjectOf({ kind: "archive", archiveId: 3 }, false), "none", "a client's Server, Databases and Effects pages have their own");
  assert.equal(subjectOf({ kind: "table", tableId: 5 }, false), "table");
  assert.equal(subjectOf({ kind: "table" }, false), "none", "a table tab still opening");
  assert.equal(subjectOf({ kind: "asset" }, false), "none");
});

test("the drawer never takes an area's room: beside two tabs it needs a wider window", () => {
  assert.equal(fitsDrawer(700, 1), true, "one area: as the inspector, in any window");
  assert.equal(fitsDrawer(2 * MIN_AREA + DRAWER_WIDTH, 2), true);
  assert.equal(fitsDrawer(2 * MIN_AREA + DRAWER_WIDTH - 1, 2), false);
  // 1480 wide shows two tabs without the drawer; a 1920 window holds all three.
  assert.equal(fitsDrawer(1480 - 228 - 8, 2), false);
  assert.equal(fitsDrawer(1920 - 228 - 8, 2), true);
});

test("a row's references are its columns that name another record: the raw number, and the name when it is known", () => {
  const columns = [column("name", { kind: "utf8", ty: "string" }), column("drop_item", { refers: "item", title: "Drop" }), column("next_quest", { refers: "quest" }), column("level")];
  const cells = [cell("Wolf", { kind: "utf8" }), cell("1003", { label: "Long Sword", labelState: "ok" }), cell("0"), cell("12")];
  assert.deepEqual(refsOut(columns, cells), [
    { key: "drop_item", name: "Drop (drop_item)", target: "item", value: "1003", label: "Long Sword" },
    { key: "next_quest", name: "next_quest", target: "quest", value: "0", label: null },
  ]);
  assert.deepEqual(refsOut(columns, cells.slice(0, 1)), [], "a row read with other columns gives none, not a wrong one");
});

test("Properties shows the identity first, then the fields that matter for this kind of row, never a list or raw bytes", () => {
  const columns = [
    column("name", { kind: "utf8" }),
    column("key"),
    column("shop_items", { kind: "list" }),
    column("fixed_record", { kind: "fixed" }),
    column("level", { place: 2 }),
    column("attack", { place: 1 }),
    column("unused"),
  ];
  assert.deepEqual(firstFields(columns, "key", 3), [1, 5, 4], "the key, then by their place");
  assert.deepEqual(firstFields(columns, null, 10), [5, 4, 0, 1, 6], "placed ones first, the rest as they stand");
  assert.deepEqual(firstFields(columns, "gone", 2), [5, 4]);
});

test("a click on a change or a problem selects its row only while the list is about the table as it is", () => {
  let now = 4;
  const focus = goTo(["items", 7, "level"], () => now === 4);
  assert.deepEqual({ path: focus?.path, key: focus?.key, row: focus?.row, field: focus?.field }, { path: ["items"], key: 7, row: 7, field: "level" });
  assert.equal(goTo(["items", 7], () => true)?.field, undefined, "a problem of the whole row names no field");
  assert.equal(focus?.valid?.(), true);
  now = 5;
  assert.equal(focus?.valid?.(), false, "the table changed: the number may be another row's");
  assert.equal(goTo(["items"], () => true), null, "a problem of the whole list names no row");
  assert.equal(goTo([], () => true), null);
  const inner = goTo(["npcs", 3, "shop_items", 2, "type"], () => true);
  assert.deepEqual([inner?.path, inner?.row, inner?.field], [["npcs", 3, "shop_items"], 2, "type"], "a row of a list inside a record");
});

test("the drawer stands where the inspector stood, opens from the top row and from the keyboard, and keeps the tab chosen", () => {
  const app = read("src/App.tsx");
  assert.match(app, /\{drawer && place !== "left" && \(\s+<Suspense [^\n]+\s+<Drawer subject=\{subject\} \/>/);
  // At the left it comes before the areas in the page too: Tab goes through it in the order it is seen.
  assert.match(app, /\{drawer && place === "left" && \(\s+<Suspense fallback=\{null\}>\s+<Drawer subject=\{subject\} \/>\s+<\/Suspense>\s+\)\}\s+<div className="min-h-0 min-w-0 flex-1 bg-bg-0">\s+<Workspace /);
  assert.doesNotMatch(read("src/features/drawer/Drawer.tsx"), /order-first/, "its place in the page is its place on screen");
  assert.doesNotMatch(app, /<Inspector \/>/, "one right column, not two");
  assert.match(app, /const subject = mapInFront \? "none" : subjectOf\(front, showInspector\);/, "a map keeps the whole window");
  assert.match(app, /if \(!isDrawerKey\(e\) \|\| e\.defaultPrevented \|\| e\.getModifierState\("AltGraph"\)\) return;/, "Ctrl+Alt+B, never AltGr");
  const store = read("src/stores/app.ts");
  assert.match(store, /drawer: drawerFromKept\(keptDrawer\(\)\),/);
  assert.match(store, /localStorage\.setItem\(DRAWER_KEY, drawerToKeep\(s\.drawer\)\);/);
  const shell = read("src/components/Shell.tsx");
  assert.match(shell, /const on = shown \|\| noRoom;/, "switched on and without room is still on");
  assert.match(shell, /aria-pressed=\{on\}/);
  assert.doesNotMatch(shell, /Hide details/, "one name: aria-pressed says on or off");
  assert.match(shell, /Ctrl\+Alt\+B/);
  const drawer = read("src/features/drawer/Drawer.tsx");
  assert.match(drawer, /role="tablist" aria-label="Details of what is in front"/);
  assert.match(drawer, /role="tabpanel"/);
  assert.match(drawer, /tabByKey\(tab, e\.key\)/);
  assert.match(drawer, /<Inspector embedded \/>/, "a client's file details are the Properties of its page");
});

test("the table in front tells the drawer its selection, and takes the row a click there asks for", () => {
  const table = read("src/features/TableEditor.tsx");
  assert.match(table, /useApp\.getState\(\)\.selectRows\(tableId, \{/);
  assert.match(table, /return \(\) => useApp\.getState\(\)\.selectRows\(tableId, null\);/, "a closed table leaves none behind");
  for (const panel of ["ChangesPanel", "ProblemsPanel"]) {
    const source = read(`src/features/drawer/${panel}.tsx`);
    assert.match(source, /focusTable\(tableId, /, `${panel} goes to the row through the store, as the link check does`);
    assert.match(source, /RENEW_DELAY/, `${panel} reads again a moment after the table changed, not at every key`);
  }
  assert.match(read("src/features/drawer/ProblemsPanel.tsx"), /api\.tableValidate\(tableId\)/);
  assert.match(read("src/features/drawer/ChangesPanel.tsx"), /api\.tableChanges\(tableId, 0, SHOWN\)/);
  assert.match(read("src/features/drawer/ChangesPanel.tsx"), /unsavedTabs\(/, "every document with unsaved work, as Save all lists them");
});

test("Reset layout puts the areas, the drawer and the rail back as at the first run, from any tab's menu", () => {
  const store = read("src/stores/app.ts");
  assert.match(store, /resetWorkspace: \(\) => set\(\{ layout: fromKept\(null\), drawer: drawerFromKept\(null\), rail: railFromKept\(null\), placing: placingFromKept\(null\) \}\),/);
  assert.deepEqual(drawerFromKept(null), { open: null, tab: "properties" });
  const menu = read("src/components/TabMenu.tsx");
  assert.match(menu, /\{ action: "reset" as const, label: "Reset layout", group: 3 \},\n  \];/, "not behind a condition");
  assert.match(menu, /const s = useApp\.getState\(\);[\s\S]*else if \(act === "reset"\) s\.resetWorkspace\(\);/);
});

test("Ctrl+Alt+B is the key that types B, once a press", () => {
  const key = (more: Partial<Parameters<typeof isDrawerKey>[0]> = {}) => ({ ctrlKey: true, altKey: true, shiftKey: false, metaKey: false, isComposing: false, repeat: false, key: "b", code: "KeyB", ...more });
  assert.equal(isDrawerKey(key()), true);
  assert.equal(isDrawerKey(key({ repeat: true })), false, "a held key does not open and close it");
  assert.equal(isDrawerKey(key({ altKey: false })), false, "Ctrl+B is the rail's");
  assert.equal(isDrawerKey(key({ isComposing: true })), false);
  assert.equal(isDrawerKey(key({ key: "x", code: "KeyB" })), false, "Dvorak: the key in B's place types X");
  assert.equal(isDrawerKey(key({ key: "b", code: "KeyN" })), true, "Dvorak: the key that types B");
});

test("the table tells the drawer only what is of the list shown, and a row on its way is said to be read", () => {
  const editor = read("src/features/TableEditor.tsx");
  assert.match(editor, /const settled = !!head && stepsEqual\(head\.path, path\) && known\.columns === head\.columns;/);
  assert.match(editor, /const picked = sel && isList && settled \? row\(sel\.active\.row\) : undefined;/);
  assert.match(editor, /row: picked, columns: known\.columns, identityField: known\.identityField \}\);/);
  for (const panel of ["PropertiesPanel", "ReferencesPanel"]) assert.match(read(`src/features/drawer/${panel}.tsx`), /rows === 1 && !row \? \(\s+<p role="status"[^>]*>Reading the row…<\/p>/);
  // What is recorded of a list is of the table's own lists, not of a list inside a row.
  assert.match(read("src/features/drawer/ReferencesPanel.tsx"), /selection\?\.list\.length === 1 \? info\.lists\.find/);
  assert.match(read("src/features/drawer/PropertiesPanel.tsx"), /info\.archiveId \? "the client's files" : "not recorded"/);
});

test("a reference is followed only to a table that lists such rows, and the row is asked for by its own key", () => {
  // The labels are Quick edit's (src/lib/legacy/quick.ts): a label that is not there would find no table.
  const quick = readFileSync("src/lib/legacy/quick.ts", "utf8");
  for (const label of new Set(Object.values(TABLE_NAMED))) assert.ok(quick.includes(`["${label}", `), label);
  assert.equal(TABLE_NAMED.item, "Items");
  assert.equal(TABLE_NAMED.quest, TABLE_NAMED.npc, "both are in NpcQuest");
  for (const none of ["meshFile", "textureFile", "action", "map", "message", "grade", "costume"] as const) assert.equal(TABLE_NAMED[none], undefined, none);

  const head = (identity: unknown) => ({ identity, columns: [{ key: "Key" }, { key: "name" }] }) as never;
  const row = (key: string) => ({ index: 7, name: "Long Sword", cells: [{ text: key }, { text: "Long Sword" }] }) as never;
  assert.deepEqual(focusOn("items", head({ by: "unique", field: "key" }), row("257")), { path: ["items"], key: "257", row: 7 });
  assert.deepEqual(focusOn("monsters", head({ by: "position" }), row("x")), { path: ["monsters"], key: 7, row: 7 }, "a list whose rows keep their place: by place");
  assert.deepEqual(focusOn("monsters", head(null), row("x")), { path: ["monsters"], key: 7, row: 7 });
  assert.equal(focusOn("items", head({ by: "unique", field: "key" }), row("2,5")), null, "a key that means something else in a filter is not asked for");
});

test("Go to reads what the value names from Rust, looks in this table first, and writes nothing", () => {
  const follow = readFileSync("src/features/drawer/followRef.ts", "utf8");
  assert.match(follow, /api\.tableRefTarget\(tableId, row, ref\.key\)/);
  assert.ok(follow.indexOf("if (await showNamed(tableId, named)) return;") < follow.indexOf("await openRecord("), "this table first");
  const open = readFileSync("src/lib/openRecord.ts", "utf8");
  for (const source of [follow, open]) assert.doesNotMatch(source, /tableSet|tableSetRef|tableSave/);
  assert.match(open, /api\.tableRowNamed\(tableId, named\.target, named\.key\)/);
  const panel = readFileSync("src/features/drawer/ReferencesPanel.tsx", "utf8");
  assert.match(panel, /followRef\(tableId, \[\.\.\.selection\.list, row\.step\], r\)/);
  assert.match(panel, /TABLE_NAMED\[r\.target\] && \(/);
  const api = readFileSync("src/lib/api.ts", "utf8");
  assert.match(api, /"table_ref_target", \{ tableId, row, column \}/);
  assert.match(api, /"table_row_named", \{ tableId, target, key \}/);
  const lib = readFileSync("src-tauri/src/lib.rs", "utf8");
  assert.match(lib, /tables::table_ref_target,/);
  assert.match(lib, /tables::table_row_named,/);
});
