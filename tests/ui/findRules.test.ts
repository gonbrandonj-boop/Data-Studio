import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { parseAst } from "vite";
import { KIND_NAME, RECORD_KINDS, WHY, asked, fileStands, fileWhy, frontFirst, heldAt, distinctKeys, keysAsked, placeKept, kindsAsked, nameQuery, numberedRow, offers, rankFiles, recordId, tabsApart, TAKES_AWAY, toldApart, type FileHit } from "../../src/features/findRules.ts";

const file = (name: string, index: number): FileHit => ({ name, index, archiveId: 1, folder: "", formatId: "unknown" });

// Seen 2026-12-24 with two clients open that both hold Item.SData: the client opened first was listed first, whichever
// client was being worked in.
test("of two clients' files of the same name, the one of the client in front is listed first", () => {
  const clients = [{ id: 1 }, { id: 2 }, { id: 3 }];
  assert.deepEqual(frontFirst(clients, 2).map((c) => c.id), [2, 1, 3], "the others keep the order they were opened in");
  assert.deepEqual(frontFirst(clients, null).map((c) => c.id), [1, 2, 3], "no client in front: as opened");
  assert.deepEqual(frontFirst(clients, 9).map((c) => c.id), [1, 2, 3], "a client that is not among them changes nothing");
  assert.deepEqual(clients.map((c) => c.id), [1, 2, 3], "the list it was given is left as it was");
  // The ranking keeps that order among files that match equally well, and a better name still wins over the client.
  const of = (archiveId: number, name: string, index: number): FileHit => ({ name, index, archiveId, folder: "", formatId: "unknown" });
  const pages = frontFirst([{ id: 1, hits: [of(1, "data\\Item.SData", 1), of(1, "data\\Items.SData", 3)] }, { id: 2, hits: [of(2, "data\\Item.SData", 2)] }], 2).flatMap((c) => c.hits);
  assert.deepEqual(rankFiles(pages, "item.sdata").map((f) => [f.archiveId, f.index]), [[2, 2], [1, 1], [1, 3]]);
  assert.deepEqual(rankFiles(frontFirst([{ id: 1, hits: [of(1, "data\\Item.SData", 1)] }, { id: 2, hits: [of(2, "data\\ItemOld.SData", 2)] }], 2).flatMap((c) => c.hits), "item").map((f) => f.archiveId), [1, 2], "the whole name, in another client, before a longer one in this");
  // An open tab of another client is not the first row either: it goes after the files.
  const tabs = [{ key: "a", archiveId: 1 }, { key: "own", archiveId: 2 }, { key: "disk" }, { key: "b", archiveId: 3 }];
  assert.deepEqual(tabsApart(tabs, 2), { own: [tabs[1], tabs[2]], others: [tabs[0], tabs[3]] }, "a tab of no client stays with this client's");
  assert.deepEqual(tabsApart(tabs, null), { own: tabs, others: [] }, "no client in front: every tab as before");
  const find = readFileSync("src/features/Find.tsx", "utf8");
  assert.match(find, /\.\.\.stands\(files\?\.files \?\? \[\]\),\s+\.\.\.\(names \|\| !q \? open\.others\.map\(asRow\) : \[\]\),/, "after the files");
  assert.match(find, /const front = useApp\(frontClient\);/);
  const more = readFileSync("src/features/findMore.ts", "utf8");
  assert.match(more, /const archives = frontFirst\(Object\.values\(useApp\.getState\(\)\.archives\)\.filter\(\(a\) => !only \|\| only\.includes\(a\.id\)\), frontClient\(useApp\.getState\(\)\)\);/, "files");
  assert.match(more, /const clients = frontFirst\(\s+Object\.values\(useApp\.getState\(\)\.archives\)[^;]+frontClient\(useApp\.getState\(\)\),\s+\);/, "records");
});

test("a file with the whole name comes first, then one that starts with it, holds it, or has it in its folder", () => {
  const all = [file("sword\\a.dds", 1), file("tex\\longsword.dds", 2), file("tex\\swords.dds", 3), file("tex\\Sword.dds", 4)];
  assert.deepEqual(rankFiles(all, "SWORD").map((f) => f.index), [4, 3, 2, 1]);
  assert.equal(rankFiles(all, "swords.dds")[0]!.index, 3);
});

test("a number asks for the row by its key, an item by its ItemID, and a row without a key by its place", () => {
  assert.deepEqual(numberedRow({ by: "uniqueKey", field: "key" }, "0042", false), { field: "key", key: "42" });
  assert.deepEqual(numberedRow({ by: "uniqueKey", field: "key" }, "1042", true), { field: "key", key: String((1 << 8) | 42) });
  assert.equal(numberedRow({ by: "uniqueKey", field: "key" }, "1256", true), null, "no item has type id 256");
  assert.deepEqual(numberedRow({ by: "position" }, "7", false), { row: 7 });
  assert.deepEqual(numberedRow({ by: "together", fields: ["map"] }, "7", false), { field: "map", key: "7" });
  for (const identity of [{ by: "together", fields: ["a", "b"] }, { by: "free" }, { by: "firstMatchText", field: "name" }] as const) assert.equal(numberedRow(identity as never, "7", false), null);
});

test("a name is asked for as plain words, whatever signs are in it", () => {
  assert.equal(nameQuery("long sword"), '"long sword"');
  assert.equal(nameQuery('level>1, "x"'), '"level>1, ""x"""');
  for (const q of ["a", "", "1042"]) assert.equal(nameQuery(q), null, "too short, or a number");
});

test("a button that takes something away is no command", () => {
  for (const name of ["Delete", "Discard all", "Revert working copy", "Close project", "Put back a.dds", "Take over", "Set aside", "Wipe", "Remove this list", "Undo (Ctrl+Z)", "Clean test files"]) assert.match(name, TAKES_AWAY);
  for (const name of ["Drops", "Save all", "Open a file", "Closed maps", "Used by", "Takeoff", "Put map 3 in the view"]) assert.doesNotMatch(name, TAKES_AWAY);
});

test("Find offers a button only when it opens something or is marked, never work that starts at once", () => {
  for (const says of ["Send names", "Apply my waiting edits", "Apply entries", "Save both", "Save layout", "Rebuild", "Build anyway", "Saving…", "Sending ...", "Redo (Ctrl+Y)"]) assert.ok(!offers(says, false, false), says);
  assert.ok(offers("Open a file…", false, false) && offers("Format", true, false) && offers("Drops", false, true));
  for (const says of ["Undo (Ctrl+Z)", "Take back…", "Remove…"]) assert.ok(!offers(says, true, true), says);
});

interface Node extends Record<string, unknown> { type: string; start: number; end: number }

/** The words a label can say: its texts, and those of every way its code can go. `${}` is a name of data. */
function wordsIn(node: unknown): string[] {
  if (Array.isArray(node)) return node.flatMap(wordsIn);
  if (typeof node !== "object" || node === null) return [];
  const n = node as Node;
  if (n.type === "JSXText") return [(n["value"] as string).replace(/\s+/g, " ").trim()].filter(Boolean);
  if (n.type === "Literal") return typeof n["value"] === "string" ? [n["value"]] : [];
  if (n.type === "TemplateLiteral") return [(n["quasis"] as { value: { cooked: string } }[]).map((q) => q.value.cooked).join("${}")];
  if (n.type === "ConditionalExpression") return wordsIn([n["consequent"], n["alternate"]]);
  if (n.type === "JSXElement") return wordsIn(n["children"]);
  if (n.type === "LogicalExpression") return wordsIn(n["operator"] === "&&" ? n["right"] : [n["left"], n["right"]]);
  return Object.values(n).flatMap(wordsIn);
}

/** Every button of the source that Find offers while it shows: its file, and the words it can say. Only a button its
 *  page marks (`data-find`) is offered; the studio's own commands are a list (commandRules.ts, commands.test.ts). */
function offered(file: string): string[] {
  const text = readFileSync(file, "utf8");
  const out: string[] = [];
  const visit = (node: unknown): void => {
    if (Array.isArray(node)) return node.forEach(visit);
    if (typeof node !== "object" || node === null) return;
    const n = node as Node;
    const tag = n.type === "JSXElement" ? (n["openingElement"] as Node) : null;
    if (tag && /button$/i.test(text.slice((tag["name"] as Node).start, (tag["name"] as Node).end))) {
      const at = new Map((tag["attributes"] as Node[]).filter((a) => a.type === "JSXAttribute").map((a) => [text.slice((a["name"] as Node).start, (a["name"] as Node).end), a["value"]]));
      const says = wordsIn(at.get("aria-label") ?? at.get("label") ?? n["children"]);
      const marked = at.has("data-find");
      const can = marked ? says.filter((w) => offers(w, false, true)) : [];
      if (can.length || (marked && !says.length)) out.push(`${file.replaceAll("\\", "/").replace("src/", "")}: ${can.join(" | ") || "(a name of data)"}`);
    }
    Object.values(n).forEach(visit);
  };
  visit(parseAst(text, { lang: "tsx" }, file));
  return out;
}

test("every button Find offers is listed in findButtons.txt: a new one that sends or writes at once must not be there", () => {
  const sources = readdirSync("src", { recursive: true }).map((f) => join("src", String(f))).filter((f) => f.endsWith(".tsx"));
  const found = [...new Set(sources.flatMap(offered))].sort();
  assert.deepEqual(found, readFileSync("tests/ui/findButtons.txt", "utf8").trimEnd().split("\n"));
});

test("Find says that there is more when it left names out or did not look at every row", () => {
  assert.match(readFileSync("src/features/findMore.ts", "utf8"), /more: head\.matched > head\.rows\.length/);
  assert.match(readFileSync("src/features/findMore.ts", "utf8"), /more: found\.length > MOST_NAMED \|\| all\.some/);
  assert.match(readFileSync("src/features/Find.tsx", "utf8"), /names\?\.more\s*\? "Only the first matches are shown/);
});

test("a first word says what is looked for; alone it is a name like any other", () => {
  assert.deepEqual(asked("item 1001"), { scope: "item", text: "1001" });
  assert.deepEqual(asked("  MOB   wolf "), { scope: "monster", text: "wolf" });
  assert.deepEqual(asked("skill heal"), { scope: "playerSkill", text: "heal" });
  assert.deepEqual(asked("file .3dc"), { scope: "file", text: ".3dc" });
  assert.deepEqual(asked("> compare"), { scope: "command", text: "compare" });
  assert.deepEqual(asked(">"), { scope: "command", text: "" }, "every command");
  assert.deepEqual(asked("npc guard"), { scope: "npc", text: "guard" });
  assert.deepEqual(asked("quest first mission"), { scope: "quest", text: "first mission" });
  assert.deepEqual(asked("item"), { scope: "any", text: "item" }, "a record can be called Item");
  assert.deepEqual(asked("item "), { scope: "any", text: "item" });
  assert.deepEqual(asked("long sword"), { scope: "any", text: "long sword" });
  assert.deepEqual(asked("1:1"), { scope: "any", text: "1:1" });
  assert.deepEqual(asked(""), { scope: "any", text: "" });
});

test("a number names a record the way people write it for that kind, and no key is made up", () => {
  const item = (type: number, id: number) => type * 256 + id;
  assert.deepEqual(keysAsked("item", "1001"), [{ target: "item", key: item(1, 1) }], "an ItemID is type x 1000 + type id");
  assert.deepEqual(keysAsked("item", "1:1"), [{ target: "item", key: item(1, 1) }]);
  assert.deepEqual(keysAsked("item", "25043"), [{ target: "item", key: item(25, 43) }]);
  assert.deepEqual(keysAsked("item", "1256"), [], "no item has type id 256");
  assert.deepEqual(keysAsked("item", "256:1"), [], "nor type 256");
  assert.deepEqual(keysAsked("item", "999"), [], "an ItemID has a type");
  // One item, three writings, one key: 1:2 is ItemID 1002 is key 258. None is read as another.
  for (const text of ["1:2", "1002", "#258"]) assert.deepEqual(keysAsked("item", text), [{ target: "item", key: 258 }], text);
  assert.deepEqual(keysAsked("item", "258"), [], "258 alone is an ItemID without a type, not a key");
  assert.deepEqual(keysAsked("item", "#1002"), [{ target: "item", key: 1002 }], "and #1002 is the key 1002 (3:234), not ItemID 1002");
  assert.equal(recordId("item", 1002), "3:234 (3234)");
  // Past 32,767, and to the last item there can be: nothing is narrowed.
  assert.deepEqual(keysAsked("item", "150255"), [{ target: "item", key: 150 * 256 + 255 }]);
  assert.deepEqual(keysAsked("item", "255:255"), [{ target: "item", key: 65535 }]);
  assert.deepEqual(keysAsked("item", "#65535"), [{ target: "item", key: 65535 }]);
  // A half too large for its byte is no item: never the low eight bits of it.
  for (const text of ["#65536", "256255", "1:256", "300:1", "1256"]) assert.deepEqual(keysAsked("item", text), [], text);
  assert.deepEqual(keysAsked("npc", "#524371"), [{ target: "npc", key: 8 * 65536 + 83 }]);
  assert.deepEqual(keysAsked("monster", "#2008"), [{ target: "monster", key: 2008 }]);
  assert.deepEqual(keysAsked("monster", "2008"), [{ target: "monster", key: 2008 }]);
  assert.deepEqual(keysAsked("npc", "8:83"), [{ target: "npc", key: 8 * 65536 + 83 }]);
  assert.deepEqual(keysAsked("npc", "83"), [], "an NPC is a type and a number");
  assert.deepEqual(keysAsked("quest", "1:1"), []);
  assert.deepEqual(keysAsked("monster", "wolf"), []);
  assert.deepEqual(keysAsked("monster", "12345678901234567"), [], "too long to be a number of a row");
  // Unqualified: every kind the text can name, so the same number shows once per kind and says which.
  assert.deepEqual(keysAsked("any", "1001").map((k) => k.target), ["item", "monster", "quest", "playerSkill", "npcSkill", "set"]);
  assert.deepEqual(keysAsked("any", "1:1"), [{ target: "item", key: item(1, 1) }, { target: "npc", key: 65537 }]);
  assert.deepEqual(keysAsked("file", "1001"), []);
  assert.deepEqual(keysAsked("command", "1"), []);
});

test("which kinds a client is asked for, and what a hit says", () => {
  assert.deepEqual(kindsAsked("any"), RECORD_KINDS);
  assert.deepEqual(kindsAsked("monster"), ["monster"]);
  assert.deepEqual(kindsAsked("file"), []);
  assert.deepEqual(kindsAsked("command"), []);
  assert.equal(recordId("item", 257), "1:1 (1001)");
  assert.equal(recordId("npc", 8 * 65536 + 83), "8:83");
  assert.equal(recordId("monster", 2008), "2008");
  assert.equal(WHY.key, "number");
  for (const by of ["key", "whole", "start", "word", "part"] as const) assert.ok(WHY[by]);
  assert.equal(KIND_NAME.playerSkill, "Skill");
});

test("Find draws its rows a part at a time, and never leaves the chosen row undrawn", async () => {
  const { ROWS_DRAWN, drawnOf } = await import("../../src/features/findRules.ts");
  assert.equal(drawnOf(1100, ROWS_DRAWN, 0), ROWS_DRAWN, "over a thousand found: the first part");
  assert.equal(drawnOf(40, ROWS_DRAWN, 0), 40, "fewer found than a part: all of them");
  assert.equal(drawnOf(1100, ROWS_DRAWN, -1), ROWS_DRAWN, "nothing chosen yet");
  assert.ok(drawnOf(1100, ROWS_DRAWN, 300) > 301, "a row chosen by key is drawn, with rows after it");
  assert.equal(drawnOf(1100, ROWS_DRAWN, 1099), 1100, "the last row (Ctrl+End): all of them");
  assert.equal(drawnOf(1100, 2 * ROWS_DRAWN, 0), 2 * ROWS_DRAWN, "scrolled on: the next part too");
  const find = readFileSync("src/features/Find.tsx", "utf8");
  assert.match(find, /rows\.slice\(0, drawn\)\.map\(/);
  assert.match(find, /moveTo\(stepTo\(at, rows\.length, /, "the keys still go through every row found, drawn or not");
  assert.match(find, /useEffect\(\(\) => setAsked\(ROWS_DRAWN\), \[q\]\);/, "another search starts at its top");
  assert.match(find, /\{drawn < rows\.length && <p role="presentation"[^>]*>\{\(rows\.length - drawn\)\.toLocaleString\("en-US"\)\} more below/);
});

test("a file found says why, whose it is and how it stands; what is not known is never called saved", () => {
  assert.deepEqual(["Item.SData", "item.sdata.bak", "MyItem.SData", "Other.dat"].map((name) => fileWhy({ name: `data\\item\\${name}` }, "item")), ["name", "start", "part", "folder"]);
  const whole = { entries: [4, 9], unsure: false }, folders = { entries: [4], unsure: true };
  assert.equal(fileStands(4, whole, false), "listed");
  assert.equal(fileStands(5, whole, false), "saved");
  assert.equal(fileStands(5, whole, true), "unsaved", "an editor's unsaved work comes first");
  assert.equal(fileStands(5, folders, false), "unknown", "a list that changes whole folders may change it");
  assert.equal(fileStands(4, folders, false), "listed");
  assert.equal(fileStands(5, null, false), "unknown", "a list that could not be read says nothing");
  const more = readFileSync("src/features/findMore.ts", "utf8");
  assert.match(more, /notKnown: stands === "unknown" \? true : undefined,/);
  assert.match(more, /invoke<Listed>\("legacy_listed_entries", \{ id \}\)\.catch\(\(\) => null\)/, "a list that cannot be read is not known, not empty");
  const find = readFileSync("src/features/Find.tsx", "utf8");
  assert.match(find, /rows\.filter\(\(r\) => !r\.notKnown && \(r\.fresh \?\? "saved"\) === ask\.fresh\)/, "is:saved never finds what is not known");
  assert.match(find, /\.\.\.stands\(files\?\.files \?\? \[\]\),/, "files answer to is: as records do");
});

test("two clients named alike are told apart by the folders they are in, as few as it takes", () => {
  const names = toldApart([
    { id: 1, name: "Twin", path: "C:\\clients\\one\\Twin\\data.sah" },
    { id: 2, name: "Twin", path: "C:\\clients\\two\\Twin\\data.sah" },
    { id: 3, name: "Aurora", path: "C:\\clients\\Aurora\\data.sah" },
    { id: 4, name: "Same", path: "C:\\a\\data.sah" },
    { id: 5, name: "Same", path: "C:\\a\\data.sah" },
  ]);
  assert.deepEqual(names, { 1: "Twin (one\\Twin)", 2: "Twin (two\\Twin)", 3: "Aurora", 4: "Same (C:\\a\\data.sah)", 5: "Same (C:\\a\\data.sah)" });
  const more = readFileSync("src/features/findMore.ts", "utf8");
  assert.equal(more.match(/shown\[a\.id\] \?\? /g)?.length, 4, "records and texts name their client the same way");
  assert.match(more, /id: several \? `\$\{f\.folder\} · \$\{client\}` : f\.folder,/);
});

test("the chosen row stays the chosen row when rows arrive above it", () => {
  const before = ["cmd", "item A", "item B"];
  // Late names arrive above the chosen row: the highlight follows the row, not the place.
  assert.equal(heldAt(["cmd", "item 0", "item A", "item B"], "item A", 1), 2);
  assert.equal(heldAt(before, "item A", 1), 1);
  // The chosen row is gone: the place is kept, inside what is there.
  assert.equal(heldAt(["cmd"], "item B", 2), 0);
  assert.equal(heldAt(["cmd", "x", "y", "z"], "item B", 2), 2);
  // Nothing chosen yet, and no query: as it was.
  assert.equal(heldAt(before, null, 0), 0);
  assert.equal(heldAt(before, null, -1), -1);
  assert.equal(heldAt([], null, 0), -1);
  // No rows yet (the first results of a typed text come later): nothing is shown chosen, and the place asked for
  // is kept, so the first row is the chosen one when the rows come. Found in the real window: without this the
  // place became "none" for good and Enter opened nothing until an arrow key was pressed.
  assert.equal(placeKept(0, -1, 0), 0);
  assert.equal(heldAt(["item A", "item B"], null, placeKept(0, heldAt([], null, 0), 0)), 0);
  assert.equal(placeKept(3, 2, 0), 2);
  assert.equal(placeKept(1, 0, 2), 0, "fewer rows than the place: the place moves in");
  const find = readFileSync("src/features/Find.tsx", "utf8");
  assert.match(find, /const at = heldAt\(keys, chosen\.current\?\.for === q \? chosen\.current\.key : null, placed\);/, "a row chosen for another text is not held");
  assert.match(find, /const row = rows\[at\];\s+if \(!row \|\| e\.repeat\) return;/, "Enter opens the row that is shown chosen");
  assert.match(find, /const rowKey = \(r: Found\): string => \[r\.kind, r\.id, r\.name, r\.where \?\? ""\]\.join/);
});

test("rows alike in all they say are still two rows: the keys go from one to the next", () => {
  // The same table open from two clients finds the same row twice, with nothing said to tell them apart.
  const keys = distinctKeys(["cmd", "Item.SData 1001 Long Sword", "Item.SData 1001 Long Sword", "Item.SData 1001 Long Sword", "file"]);
  assert.equal(new Set(keys).size, keys.length, "every row has a key of its own");
  assert.equal(keys[1], "Item.SData 1001 Long Sword", "the first of them keeps its key: a row alone is as it was");
  // Chosen, the second one is found as the second one, not as the first.
  assert.equal(heldAt(keys, keys[2]!, 1), 2);
  assert.equal(heldAt(keys, keys[3]!, 1), 3);
  assert.deepEqual(distinctKeys(["a", "b"]), ["a", "b"]);
  const find = readFileSync("src/features/Find.tsx", "utf8");
  assert.match(find, /const keys = distinctKeys\(rows\.map\(rowKey\)\);/);
});

test("a file's standing is asked before the list is cut, and a table that was not searched is said", () => {
  const more = readFileSync("src/features/findMore.ts", "utf8");
  // is:unsaved and is:listed look at every file found, not at the twenty with the best names.
  assert.match(more, /const shown = fresh \? ranked : ranked\.slice\(0, MOST_FILES\);/);
  assert.match(readFileSync("src/features/Find.tsx", "utf8"), /await more\.files\(text, only, ask\.fresh\)/);
  // A search of an open table that fails is a problem shown, unless the table was closed meanwhile.
  assert.match(more, /if \(t\.tableId in useApp\.getState\(\)\.tables\) problems\.push\(`\$\{tableTitle\(t\)\} was not searched: \$\{errorMessage\(e\)\}`\);/);
  assert.doesNotMatch(more, /ask\(t, l, q\)\.catch\(\(\) => NONE\)/);
  assert.match(readFileSync("src/features/Find.tsx", "utf8"), /problem: of\.problem \?\? others\.problem/);
});
