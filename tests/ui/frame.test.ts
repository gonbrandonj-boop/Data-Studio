// The window's frame as Direction D v31 has it (src/components/frame): the rail's entries and which one is lit, the
// client the frame speaks of, Slim, the studio's mark, and the title line's parts. The design's own measurements are
// in docs/REDESIGN.md, section 0.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { RAIL, RAIL_TABLE, activeClientOf, railCurrent, railTableOf, railWhy, type RailItem } from "../../src/components/frame/rail.ts";
import { SLIM_KEPT, slimFromKept } from "../../src/components/frame/frame.ts";
import { COMMANDS, MENUS } from "../../src/features/commandRules.ts";

const read = (path: string) => readFileSync(path, "utf8");
const items = RAIL.filter((r): r is RailItem => r !== null);

test("the rail lists the design's pages that this studio has, in the design's order, one rule between the two groups", () => {
  assert.deepEqual(RAIL.map((r) => r?.label ?? "|"), ["Home", "Clients", "Files", "|", "Items", "Monsters", "Assets", "Tables", "Records", "|", "Lineup", "Shelf"]);
  // The design's entries are all here; nothing else is.
  for (const absent of ["Workshop"]) assert.ok(!items.some((i) => i.label === absent), absent);
  assert.equal(new Set(items.map((i) => i.id)).size, items.length);
  for (const i of items) assert.ok(i.title.length > 12, `${i.id} says what a press does`);
  // Each has its drawn mark, and the marks are the design's nine.
  const marks = read("src/components/frame/RailMark.tsx");
  for (const i of items) if (i.mark !== "records") assert.match(marks, new RegExp(`\\n  ${i.mark}: `), i.mark);
  // Records alone is drawn with an icon of the icon set, as the design draws it: an open book.
  assert.match(read("src/components/Shell.tsx"), /item\.mark === "records" \? <BookOpenText className="rail-mark"/);
  assert.deepEqual(RAIL_TABLE, { items: "Items", monsters: "Monsters" });
});

test("an entry that speaks of a client is off with none open, and says why", () => {
  assert.deepEqual(items.filter((i) => i.needsClient).map((i) => i.id), ["files", "items", "monsters", "assets", "tables", "lineup", "shelf"]);
  for (const i of items) {
    assert.equal(railWhy(i, "EP5"), null, `${i.id} with a client`);
    const why = railWhy(i, null);
    if (i.needsClient) assert.match(why!, /open one first/);
    else assert.equal(why, null, `${i.id} always does something`);
  }
});

test("the lit entry is the page in front: Home, a client's page, or its item and monster table", () => {
  assert.equal(railCurrent(undefined), null);
  assert.equal(railCurrent({ kind: "dashboard" }), "home");
  assert.equal(railCurrent({ kind: "archive" }), "clients");
  // The page a client's tab names "Files" (LegacyHome.tsx PAGE_NAME) is the one with no page beside it.
  assert.equal(railCurrent({ kind: "archive", root: "client", beside: null }), "files");
  assert.equal(railCurrent({ kind: "archive", root: "client", beside: "tables" }), "tables");
  assert.equal(railCurrent({ kind: "archive", root: "client", beside: "maps" }), "clients");
  assert.equal(railCurrent({ kind: "archive", root: "client", beside: "folder" }), "clients", "the folder beside data.sah is not its files");
  // The server folder and the databases are the client's too, not its files.
  assert.equal(railCurrent({ kind: "archive", root: "server", beside: "folder" }), "clients");
  assert.equal(railCurrent({ kind: "archive", root: "databases", beside: "tables" }), "clients");
  assert.equal(railCurrent({ kind: "table", table: "Items" }), "items");
  assert.equal(railCurrent({ kind: "table", table: "Monsters" }), "monsters");
  assert.equal(railCurrent({ kind: "table", table: null }), null, "another table lights none");
  for (const kind of ["settings", "asset", "legacyfile", "scene", "design"]) assert.equal(railCurrent({ kind }), null, kind);
  assert.equal(railCurrent({ kind: "asset", model: true }), "assets", "a model in its editor is the design's Assets");
  assert.equal(railCurrent({ kind: "asset", model: false }), null, "a picture or a sound is not");
});

test("a table is the rail's Items or Monsters by its file's name, in an older client and in Episode 8", () => {
  assert.equal(railTableOf("Item\\Item.SData"), "Items");
  assert.equal(railTableOf("item/item.sdata"), "Items");
  assert.equal(railTableOf("BinarySData\\DBItemData.SData"), "Items");
  assert.equal(railTableOf("Monster\\Monster.SData"), "Monsters");
  assert.equal(railTableOf("DBMonsterData.SData"), "Monsters");
  for (const other of ["Item\\SetItem.SData", "Monster\\NpcSkill.SData", "Monster\\monster.MON", "Cash.SData", ""]) assert.equal(railTableOf(other), null, other);
});

test("the client the frame speaks of: the one in front, else the last one that was while it is still open, else the first", () => {
  assert.equal(activeClientOf(2, 1, [1, 2]), 2);
  assert.equal(activeClientOf(null, 1, [2, 1]), 1);
  assert.equal(activeClientOf(null, 3, [2, 1]), 2, "the last one was closed");
  assert.equal(activeClientOf(null, null, [5]), 5);
  assert.equal(activeClientOf(null, null, []), null);
  assert.equal(activeClientOf(null, 4, []), null);
});

test("Slim is its own kept word; anything else is the rail with its labels", () => {
  assert.equal(SLIM_KEPT, "studio.slim");
  assert.equal(slimFromKept("on"), true);
  for (const v of [null, "", "off", "ON", "true", '{"v":1}']) assert.equal(slimFromKept(v), false, String(v));
});

test("the studio's mark is the program's own icon, byte for byte, at both sizes", () => {
  const sha = (path: string) => createHash("sha256").update(readFileSync(path)).digest("hex");
  assert.equal(sha("src/assets/brand/brand-128.png"), sha("src-tauri/icons/128x128.png"));
  assert.equal(sha("src/assets/brand/brand-3d.png"), sha("src-tauri/icons/icon.png"));
  const brand = read("src/components/Brand.tsx");
  assert.match(brand, /import small from "\.\.\/assets\/brand\/brand-128\.png";/);
  assert.match(brand, /import large from "\.\.\/assets\/brand\/brand-3d\.png";/);
});

test("the title line holds the mark, the menus, the client, the tabs and the tools, in the design's order", () => {
  const line = read("src/components/TitleLine.tsx");
  const order = ["<StudioMark size={34} />", "<MenuBar />", "<ClientChip />", "<TopRow />", "<OpenMenu />", "<DocumentsMenu />", "data-drag />", "<Travel />", "<FindButton />", "<QuickEdit />", "<WorkspaceMenu />", "<SaveAll />", "<ReviewAllButton />", "data-window"];
  const at = order.map((part) => line.indexOf(part));
  for (const [i, part] of order.entries()) assert.ok(at[i]! > 0, `${part} is in the title line`);
  assert.deepEqual([...at].sort((a, b) => a - b), at, "in that order");
  assert.match(line, /<header className="studio-title flex shrink-0 items-center" onMouseDown=\{dragWindow\}>/, "its empty room drags the window");
  assert.match(line, /onClick=\{\(\) => askShell\("about"\)\}/, "the mark opens About, as the design's does");
  // The buttons that run a command run the command itself: one name, one reason when it is off.
  for (const id of ["go.back", "go.forward", "review.all"]) {
    assert.match(line, new RegExp(`runCommand\\("${id}"\\)`), id);
    assert.ok(COMMANDS.some((c) => c.id === id), `${id} is a command`);
  }
});

test("the menus hang from one button: the seven in a column, the chosen one's commands beside it, Find under both", () => {
  const bar = read("src/components/MenuBar.tsx");
  assert.deepEqual([...MENUS], ["File", "Edit", "View", "Go", "Tools", "Window", "Help"]);
  for (const menu of MENUS) assert.match(bar, new RegExp(`\\b${menu}: [A-Z]\\w+`), `${menu} has its icon`);
  assert.match(bar, /aria-label="Menu"[^>]*aria-haspopup="menu" aria-expanded=\{open !== null\}/);
  assert.match(bar, /role="menubar" aria-label="Menus" aria-orientation="vertical"/);
  assert.match(bar, /<MenuList menu=\{open\} onRun=\{run\} className="app-menu-list" \/>/, "every command of the menu, none left out");
  assert.match(bar, /onClick=\{\(\) => \(close\(false\), askShell\("find"\)\)\}/);
  assert.match(bar, /if \(e\.key === "Escape"\) return void \(e\.preventDefault\(\), e\.stopPropagation\(\), close\(true\)\);/, "Escape puts the keyboard back where it was");
  // The small menus of the line draw the same commands with the same list.
  const small = read("src/components/frame/TitleMenu.tsx");
  assert.match(small, /<MenuList menu=\{menu\} only=\{only\} onRun=\{\(c: CommandFound\) => \(close\(\), void c\.run\(\)\)\} \/>/);
  const open = /const OPEN = \[([^\]]+)\] as const;/.exec(small)![1]!.split(",").map((s) => s.trim().replaceAll('"', ""));
  assert.deepEqual(open, ["open.client", "open.folder", "open.table", "open.picture", "scene.new", "scene.open"]);
  for (const id of open) assert.equal(COMMANDS.find((c) => c.id === id)?.menu, "File", id);
  assert.match(small, /commands\("View", close\)/, "Workspace is View's commands, all of them");
});

test("the frame's measures are the design's: a title line of 48, a rail of 69, Slim 43, a bottom bar of 35", () => {
  const css = read("src/styles/studio.css");
  assert.match(css, /\.studio-title \{\s+height: 48px;/);
  assert.match(css, /\.studio-rail \{[^}]*width: 69px;/);
  assert.match(css, /\.studio-rail\[data-slim\] \{ width: 43px;/);
  assert.match(css, /\.studio-baseline \{ height: 34px;/, "34 and the line over it");
  assert.match(css, /\.studio-tabs \[role=tab\] \{[^}]*height: 42px;/);
  assert.match(css, /\.studio-tabs \[role=tab\]\[aria-selected=true\]::after \{[^}]*height: 2px;\s+inset: 0 1px auto;\s+background: var\(--background-color-gold\);/);
  assert.match(css, /\.rail-item\[aria-current\],\s+\.rail-item\[aria-current\]:hover:enabled \{\s+background: linear-gradient\(115deg, var\(--hi\), var\(--rail-lit\)\);\s+box-shadow: inset 2\.5px 0 var\(--background-color-gold\);/);
  assert.match(css, /\.studio-main \{[^}]*background: linear-gradient\(var\(--color-main-0\), var\(--color-main-1\)\);[^}]*color: var\(--color-main-ink\);/);
  // The tabs come first in a narrow title line. What gives way is hidden by the stylesheet, so the element carries no
  // class of its own that sets its display (a utility class would win over the rule); and a strip with tabs out of
  // view fades at that side.
  assert.match(read("src/components/TitleLine.tsx"), /<div className="title-travel">/);
  assert.match(css, /@media \(max-width: 1699px\) \{\s+\.title-badge,\s+\.title-travel \{\s+display: none;/);
  assert.match(css, /\.studio-tabs\[data-cut="both"\] \{ mask-image:/);
  assert.match(read("src/components/Shell.tsx"), /if \(side\) row\.dataset\.cut = side;\s+else delete row\.dataset\.cut;/);
  // The bottom bar runs under the rail: it is outside the row the rail is in.
  assert.match(read("src/App.tsx"), /<\/main>\s+<\/div>[^<]*(\{\/\*[^]*?\*\/\}\s*)?<div className=\{max \? "hidden" : "contents"\}>\s+<StatusLine \/>/);
});
