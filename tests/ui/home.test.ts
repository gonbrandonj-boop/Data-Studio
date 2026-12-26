// Home as Direction D v31 has it (src/features/Welcome.tsx, src/features/home): what it lists is the studio's own, so
// the rules that pick it are tested here; the measures are the design's, in src/styles/home.css.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  OTHERS_SHOWN, RECENT_KINDS, TOOL_GROUPS, counted, emptyWords, goneParts, kindWords, recentRows, shownRows, subjectOf, toolWhy,
} from "../../src/features/home/homeRules.ts";

const read = (path: string) => readFileSync(path, "utf8");
const place = (id: string, openedMs: number, more: Partial<{ kind: "client" | "folder"; gone: string | null; kept: string | null }> = {}) =>
  ({ id, kind: "client" as const, path: `D:\\clients\\${id}\\data.sah`, name: id, openedMs, gone: null, ...more });
const project = (name: string, openedMs: number) => ({ name, dir: `D:\\projects\\${name}`, openedMs });

test("Recent is clients, folders and projects as one list, the one opened last first", () => {
  const rows = recentRows([place("a", 30), place("b", 10, { kind: "folder" })], [project("p", 20), project("q", 30)]);
  assert.deepEqual(rows.map((r) => `${r.kind} ${r.name}`), ["client a", "project q", "project p", "folder b"]);
  // The same moment: the order they came in, so two looks never differ.
  assert.deepEqual(recentRows([place("x", 5), place("y", 5)], [project("z", 5)]).map((r) => r.name), ["x", "y", "z"]);
  assert.equal(new Set(rows.map((r) => r.key)).size, rows.length, "a client and a project of one name are two rows");
  assert.equal(rows[1]!.path, "D:\\projects\\q");
  assert.equal(recentRows([place("k", 1, { kept: "D:\\projects\\k" })], [])[0]!.kept, "D:\\projects\\k");
});

test("a gone row keeps its reason whole: the path it starts with is the part that gives way", () => {
  const path = "D:\\clients\\Borea\\data.sah";
  assert.deepEqual(goneParts(path, `${path} is not there any more`), { path, why: "is not there any more" });
  // A reason that names another file first (the data.saf), or the path alone, is one part.
  assert.deepEqual(goneParts(path, "There is no data.saf beside data.sah"), { path: null, why: "There is no data.saf beside data.sah" });
  assert.deepEqual(goneParts(path, path), { path: null, why: path });
  const home = read("src/features/Welcome.tsx");
  assert.match(home, /\{r\.gone \? <GoneWords path=\{r\.path\} gone=\{r\.gone\} \/> : <EntryName name=\{r\.path\} \/>\}/);
  assert.match(home, /\{parts\.path && <span className="shrink-\[99999\] truncate">\{parts\.path\}<\/span>\}/);
  assert.match(home, /<span className="overflow-hidden text-ellipsis whitespace-pre">\{parts\.path \? ` \$\{parts\.why\}` : parts\.why\}<\/span>/, "the space between the two is text");
  assert.match(home, /className="flex min-w-0 text-err" title=\{gone\}/, "the whole reason is the tooltip");
});

test("a list of Recent shows its kind, filtered by every word typed, in a name or a path", () => {
  const rows = recentRows([place("Aurora", 3), place("Borea", 2, { kind: "folder" })], [project("Trial", 1)]);
  assert.deepEqual(RECENT_KINDS.map((k) => k.id), ["recent", "clients", "projects"]);
  assert.deepEqual(shownRows(rows, "recent", "").map((r) => r.name), ["Aurora", "Borea", "Trial"]);
  assert.deepEqual(shownRows(rows, "clients", "").map((r) => r.name), ["Aurora", "Borea"], "a folder is a client's too");
  assert.deepEqual(shownRows(rows, "projects", "").map((r) => r.name), ["Trial"]);
  assert.deepEqual(shownRows(rows, "recent", "CLIENTS aur").map((r) => r.name), ["Aurora"], "both words, in the path and the name");
  assert.deepEqual(shownRows(rows, "recent", "aurora borea"), []);
  assert.equal(emptyWords("recent", "zzz", true), "Nothing here has those words.");
  assert.equal(emptyWords("projects", "", false), "Projects you open appear here.");
  assert.equal(emptyWords("clients", "  ", true), "Clients and folders you open appear here.", "blanks are not words");
});

test("Continue working is about an open document first, then the place opened last, then the first start", () => {
  const home = { key: "dashboard", kind: "dashboard", title: "Home" };
  const client = { key: "archive:1", kind: "archive", title: "Aurora · data.sah" };
  const items = { key: "table:4", kind: "table", title: "Aurora · Item.SData" };
  const mobs = { key: "table:5", kind: "table", title: "Aurora · Monster.SData" };
  const rows = recentRows([place("gone", 9, { gone: "The file is no longer there" }), place("Aurora", 5), place("Borea", 4)], []);
  const none = new Set<string>();

  // The one that was in front before Home.
  let s = subjectOf([home, client, items, mobs], "table:4", none, rows);
  assert.ok(s.kind === "document" && s.tab === items && !s.unsaved);
  assert.deepEqual(s.kind === "document" && s.others.map((t) => t.key), ["archive:1", "table:5"], "Home is not a document");
  // That one closed: the one with unsaved work, which is the work at risk; else the last opened.
  s = subjectOf([home, client, items, mobs], "table:99", new Set(["table:4"]), rows);
  assert.ok(s.kind === "document" && s.tab === items && s.unsaved);
  s = subjectOf([home, client, items, mobs], null, none, rows);
  assert.ok(s.kind === "document" && s.tab === mobs);
  // Nothing open: the place opened last that is still there.
  s = subjectOf([home], "table:4", none, rows);
  assert.ok(s.kind === "recent" && s.row.name === "Aurora", "one that is gone cannot be gone on with");
  assert.deepEqual(s.kind === "recent" && s.others.map((r) => r.name), ["Borea"]);
  // Nothing at all: the first start.
  assert.deepEqual(subjectOf([home], null, none, recentRows([place("gone", 1, { gone: "moved" })], [])), { kind: "first" });
  // Never more small buttons than the card has room for.
  const many = Array.from({ length: 12 }, (_, i) => ({ key: `table:${i}`, kind: "table", title: `T${i}` }));
  s = subjectOf([home, ...many], "table:0", none, []);
  assert.equal(s.kind === "document" && s.others.length, OTHERS_SHOWN);
});

test("Home's words: a tab's kind, a count with its noun, and why a client's tool is off", () => {
  assert.equal(kindWords("table"), "Table");
  assert.equal(kindWords("archive"), "Client");
  assert.equal(kindWords("something new"), "Document");
  assert.equal(counted(1, "change"), "1 change");
  assert.equal(counted(1234, "change"), "1,234 changes");
  assert.equal(toolWhy(true, null), "Open a client first: this works on the client in front");
  assert.equal(toolWhy(true, "Aurora"), null);
  assert.equal(toolWhy(false, null), null);
  assert.deepEqual(TOOL_GROUPS.map((g) => g.label), ["Quick access", "Creative tools", "Data tools"]);
});

test("Home is the design's page on the studio's own data: no made-up row, no dead button, the map editor reachable", () => {
  const page = read("src/features/Welcome.tsx");
  // The mark is the studio's own picture, and the name is text.
  assert.match(page, /<Mark size=\{60\} className="home-brand" \/>/);
  assert.match(page, /<small>SHAIYA<\/small>\s+<h1>Data Studio<\/h1>/);
  // "Browse files" is of the client in front and says why it is off; "Open local" lists the ways to open from this PC.
  assert.match(page, /aria-disabled=\{why \? true : undefined\} title=\{why \?\? `The files of \$\{frontName\}`\} onClick=\{\(\) => \(why \? useApp\.getState\(\)\.toast\("info", why\) : void railGo\("files"\)\)\}/);
  assert.match(page, /<OpenLocalMenu \/>/);
  assert.match(read("src/components/frame/TitleMenu.tsx"), /export function OpenLocalMenu\(\) \{[^]*?text="Open local"[^]*?commands\("File", close, OPEN\)/);
  // What the lists show comes from the studio: open tabs, unsaved work, change lists, places and projects opened before.
  assert.match(page, /const rows = recentRows\(places, recent\);/);
  assert.match(page, /const unsaved = unsavedTabs\(\{ tabs, tables, pending \}\);/);
  assert.match(page, /const changes = useChanges\(\);/);
  assert.match(page, /const subject = subjectOf\(tabs, lastDocument\(\), new Set\(unsaved\.map\(\(t\) => t\.key\)\), rows\);/);
  assert.doesNotMatch(page, /Long Sword|Gray Wolf|Sample session/, "nothing of the design's sample data");
  // A tool that works on a client says so and does nothing else while none is open.
  assert.match(page, /onClick=\{\(\) => \(why \? useApp\.getState\(\)\.toast\("info", why\) : onClick\(\)\)\}/);
  assert.match(page, /<small>\{why \?\? hint\}<\/small>/);
  // The client map editor is one press from Home: the client's Maps page, where each map opens in it.
  assert.match(page, /why=\{why\}[^>]*onClick=\{\(\) => front !== null && goClientPage\(front, "maps"\)\}>Maps<\/Start>/);
  // Every tool listed in a group exists.
  const names = [...page.matchAll(/^ {4}(\w+): <Start /gm)].map((m) => m[1]!);
  assert.ok(names.length >= 12, `${names.length} tools`);
  const groups = /const GROUPS: [^=]+= \{([^]*?)\n {2}\};/.exec(page)![1]!;
  for (const id of groups.matchAll(/"(\w+)"/g)) assert.ok(names.includes(id[1]!), `${id[1]} is a tool`);
  // Opening again is by the kind of place, and a project asks first (its opening closes other tabs).
  assert.match(page, /r\.kind === "project" \? \(dropSecondClick\(\), void open\(r\.path, r\.name\)\) : openPlace\(\{ kind: r\.kind, path: r\.path \}\)/);
});

test("Home's measures are the design's: a hero of 317, tool cards of 93, recent rows of 62 and a line, three columns of tools", () => {
  const css = read("src/styles/home.css");
  assert.match(css, /\.home-body \{[^}]*grid-template-columns: minmax\(0, 1\.92fr\) minmax\(300px, 1fr\);[^}]*column-gap: 37px;/);
  assert.match(css, /\.home-brand \{\s+width: 60px;\s+height: 60px;[^}]*border-radius: 13px;/);
  assert.match(css, /\.home-hero \{[^}]*min-height: 317px;[^}]*border-radius: 11px;[^}]*radial-gradient\(circle at 69% 51%, var\(--hero-0\), var\(--hero-1\) 58%, var\(--hero-2\) 83%, var\(--hero-3\)\)/);
  assert.match(css, /\.home-tools \{[^}]*grid-template-columns: repeat\(3, minmax\(0, 1fr\)\);\s+gap: 8px;/);
  assert.match(css, /\.home-tool \{[^}]*height: 93px;[^}]*border-radius: 8px;/);
  assert.match(css, /\.home-row-main \{[^}]*height: 62px;/);
  assert.match(css, /\.home-client \{[^}]*height: 39px;/);
  assert.match(css, /\.home-button \{[^}]*height: 36px;[^}]*border-radius: var\(--radius-md\);/);
  // The design's lower pages: 251 and 224, cards of 80 and 75.
  assert.match(css, /@media \(max-height: 800px\) \{[^]*?\.home-hero \{ min-height: 251px;[^]*?\.home-tool \{ height: 80px; \}/);
  assert.match(css, /@media \(max-height: 720px\) \{\s+\.home-hero \{ min-height: 224px; \}[^]*?\.home-tool \{ height: 75px; \}/);
  // Both themes carry the lit card's own colours.
  const tokens = read("src/styles/index.css");
  for (const [name, dark, light] of [["hero-0", "#336bb4", "#e7faff"], ["hero-1", "#123662", "#d3e9ff"], ["hero-edge", "#36567b", "#bbd0e4"], ["hero-ink", "#f0f5fd", "#122d50"]] as const) {
    const found = [...tokens.matchAll(new RegExp(`--${name}: (#[0-9a-f]{6});`, "g"))].map((m) => m[1]);
    assert.deepEqual(found, [dark, light], name);
  }
});
