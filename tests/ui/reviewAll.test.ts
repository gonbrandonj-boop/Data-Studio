// Review all (src/features/reviewAll): every unsaved document of every open client in one window, each with a tick,
// each saved by its own save and reported on its own.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { byRecord, clientNames, goesTo, groupsOf, isArchivePath, OUTSIDE, SERVER_NOT_HERE, serverWaiting, tickedAtFirst, ticksSaid, UNTICKED, type Doc } from "../../src/features/reviewAll/rules.ts";
import { runAll, summaryText, type Doc as SaveDoc, type Ended, type Io } from "../../src/features/saveAll/run.ts";

const doc = (key: string, over: Partial<Doc> = {}): Doc => ({ key, title: key, kind: "table", tableId: 1, client: 1, file: null, unsaved: 2, locked: null, ...over });

test("the documents stand under their clients; two clients named alike stay apart and are told apart", () => {
  const names = clientNames([{ id: 1, name: "EP5 · data.sah", path: "C:\\a\\data.sah" }, { id: 2, name: "EP5 · data.sah", path: "C:\\b\\data.sah" }, { id: 3, name: "EP8 · data.sah", path: "C:\\c\\data.sah" }]);
  assert.deepEqual(names, { 1: "EP5 · data.sah (C:\\a\\data.sah)", 2: "EP5 · data.sah (C:\\b\\data.sah)", 3: "EP8 · data.sah" });
  const docs = [doc("a", { client: 2 }), doc("f", { client: null, file: "C:\\x\\Item.SData" }), doc("b", { client: 1 }), doc("c", { client: 2 }), doc("gone", { client: 9 })];
  const groups = groupsOf(docs, names);
  assert.deepEqual(groups.map((g) => [g.name, g.docs.map((d) => d.key)]), [
    ["EP5 · data.sah (C:\\b\\data.sah)", ["a", "c"]],
    ["EP5 · data.sah (C:\\a\\data.sah)", ["b"]],
    [OUTSIDE, ["f", "gone"]],
  ]);
});

test("each document says where its save writes, and none says a database", () => {
  assert.equal(goesTo(doc("a"), "EP5"), "The change list of EP5. data.sah and data.saf get it when you save that list.");
  assert.equal(goesTo(doc("a"), "My folder", true), "The change list of My folder. The folder's files get it when you save that list.");
  assert.equal(isArchivePath("C:\\x\\data.sah") && isArchivePath("D:\\y\\DATA.SAF") && !isArchivePath("C:\\x\\Data"), true);
  assert.equal(goesTo(doc("f", { file: "C:\\x\\Item.SData" }), null), "Its file on the disk: C:\\x\\Item.SData");
  assert.equal(goesTo(doc("m", { kind: "other", tableId: null }), "EP5"), "Saved by its own editor, as its Save button does.");
  const layer = readFileSync("src/features/reviewAll/ReviewAllLayer.tsx", "utf8");
  assert.doesNotMatch(layer, /dbApi|reviewApi|tableSave|saveTable/, "it writes nothing itself: Save all's run does, with each document's own save");
  assert.match(layer, /useReviewAllAsk\.setState\(\{ open: false, only: \[\.\.\.ticked\] \}\);\s+askShell\("saveAll"\);/);
});

test("a table's changes stand under their record, in the table's order; the window's lit button is Review all", () => {
  const list = [{ r: "1001 · Long Sword", f: "Reach" }, { r: "1001 · Long Sword", f: "Level" }, { r: "1002 · Noble Long Sword", f: "Reach" }, { r: "1001 · Long Sword", f: "Price" }];
  assert.deepEqual(byRecord(list, (c) => c.r).map((g) => [g.record, g.changes.map((c) => c.f)]), [
    ["1001 · Long Sword", ["Reach", "Level"]],
    ["1002 · Noble Long Sword", ["Reach"]],
    ["1001 · Long Sword", ["Price"]],
  ]);
  assert.deepEqual(byRecord([], () => ""), []);
  const layer = readFileSync("src/features/reviewAll/ReviewAllLayer.tsx", "utf8");
  assert.match(layer, /byRecord\(found, \(f\) => rowText\(f\.change\)\)\.map\(/);
  for (const head of ["Field", "Before", "After", "State"]) assert.match(layer, new RegExp(`<span role="columnheader">${head}</span>`));
  assert.match(layer, /<details key=\{d\.key\} open className=/, "each document is open: what would be saved is in sight without a click");
  // The title line: Review all is lit and counts; Save all beside it is quiet and keeps Ctrl+Shift+S.
  const line = readFileSync("src/components/TitleLine.tsx", "utf8");
  assert.match(line, /onClick=\{\(\) => void runCommand\("review\.all"\)\} className="studio-main title-save">/);
  const save = readFileSync("src/components/SaveAll.tsx", "utf8");
  assert.doesNotMatch(save, /studio-main/);
  assert.match(save, /e\.key\.toLowerCase\(\) !== "s"/);
  assert.match(save, /aria-label=\{count \? `Save all: \$\{count\} document/);
});

test("every document that can be saved is ticked at first; a read-only one never is", () => {
  const docs = [doc("a"), doc("b", { unsaved: 1, client: 2 }), doc("ro", { locked: "It is read-only." }), doc("m", { kind: "other", tableId: null, unsaved: null })];
  const all = new Set(tickedAtFirst(docs));
  assert.deepEqual([...all], ["a", "b", "m"]);
  assert.equal(ticksSaid(docs, all), "3 documents of 2 clients would be saved, with 3 changes in tables; 1 document stays unsaved.");
  assert.equal(ticksSaid(docs, new Set(["a", "ro"])), "1 document would be saved, with 2 changes in tables; 3 documents stay unsaved.");
  assert.equal(ticksSaid(docs, new Set()), "Nothing is ticked; 4 documents stay unsaved.");
  const layer = readFileSync("src/features/reviewAll/ReviewAllLayer.tsx", "utf8");
  assert.match(layer, /disabled=\{!!d\.locked\} checked=\{!d\.locked && ticked\.has\(d\.key\)\}/);
});

test("Save all over the ticked documents saves those alone, reports each on its own, and names the unticked as unsaved", async () => {
  const dialog = readFileSync("src/features/saveAll/SaveAllDialog.tsx", "utf8");
  assert.match(dialog, /const \[docs\] = useState<Doc\[\]>\(\(\) => all\.filter\(\(d\) => !only \|\| only\.includes\(d\.key\)\)\);/);
  assert.match(dialog, /all\.filter\(\(d\) => !docs\.includes\(d\)\)\.map\(\(d\) => endedAs\(d, "skipped", d\.locked \? `It cannot be saved from here: \$\{d\.locked\}` : UNTICKED\)\)/);
  const shell = readFileSync("src/components/SaveAll.tsx", "utf8");
  assert.match(shell, /const ticked = takeOnly\(\);/);
  assert.match(shell, /if \(ticked\) ticks\.current = ticked;\s+if \(starting\.current\) return;/, "ticks that come while a run is starting are that run's, not a later one's");
  assert.match(shell, /else \(setOnly\(ticks\.current\), setOpen\(true\)\);/);
  assert.match(shell, /finally \{\s+ticks\.current = null;/, "a run that does not start keeps no ticks for the next one");
  assert.match(shell, /what you ticked is not kept: choose again in Review all\./, "and says so, where it tells the user to save all later");

  // The run itself: one document's refusal stops none of the others, and each has its own words.
  const all: SaveDoc[] = [{ key: "a", title: "Item.SData" }, { key: "b", title: "Monster.SData" }, { key: "c", title: "Skill.SData" }];
  const only = ["a", "b"];
  const docs = all.filter((d) => only.includes(d.key));
  const unsaved = new Set(["a", "b", "c"]);
  const saved: string[] = [];
  const io: Io = {
    unsaved: (d) => unsaved.has(d.key),
    settled: async () => undefined,
    open: async (d) => async (say) => {
      if (d.key === "a") return say("error", "Row 3: the name is too long for the file"), false;
      saved.push(d.key);
      unsaved.delete(d.key);
      say("ok", "Saved Monster.SData in the client's change list");
      return true;
    },
    clean: async () => undefined,
    stopped: () => false,
    at: () => undefined,
    words: String,
  };
  const left = (): Ended[] => all.filter((d) => !docs.includes(d)).map((d) => ({ ...d, how: "kept" as const, why: UNTICKED }));
  const { ended, problem } = await runAll(docs, io, async () => undefined, left);
  assert.equal(problem, null);
  assert.deepEqual(saved, ["b"], "the unticked document's save never ran");
  assert.deepEqual(ended.map((e) => [e.key, e.how, e.why]), [
    ["a", "kept", "Row 3: the name is too long for the file"],
    ["b", "saved", "Saved Monster.SData in the client's change list"],
    ["c", "kept", UNTICKED],
  ]);
  assert.equal(summaryText(ended), "Saved 1 document; 2 still hold unsaved work.");
});

test("Review all is a command, and the Changes panel leads to it", () => {
  assert.match(readFileSync("src/features/commands.ts", "utf8"), /"review\.all": askReviewAll,/);
  assert.match(readFileSync("src/features/drawer/ChangesPanel.tsx", "utf8"), /unsaved\.length > 0 && <Button className="mt-3" onClick=\{askReviewAll\}/);
});

test("what waits for a server's database is listed with its client and is never saved from here", () => {
  const names = { 1: "Aurora", 2: "Twin (C:\\one\\data.sah)" };
  assert.deepEqual(serverWaiting({ 1: { 10: {}, 11: {} }, 2: {}, 7: { 3: {} } }, names), [
    { id: 1, client: "Aurora", monsters: 2 },
    { id: 7, client: "A client that is not open (7)", monsters: 1 },
  ]);
  assert.deepEqual(serverWaiting({}, names), []);
  assert.match(SERVER_NOT_HERE, /never sent with Save all/);
  const layer = readFileSync("src/features/reviewAll/ReviewAllLayer.tsx", "utf8");
  assert.match(layer, /const waiting = serverWaiting\(drafts, names\);/);
  assert.match(layer, /aria-label="Waiting for a server's database"/);
});

// The change centre (Direction D v31's `center27`): Review all as a page under the title line.
import { EVERY, WORKS, clientCounts, finds, foundChanges, headSaid, inWork, listNeedsLook, nothingSaid, shownItems, tableStays, workCounts, type Item } from "../../src/features/reviewAll/centre.ts";

const item = (id: string, work: Item["work"], client: number | null, attention = false): Item => ({ id, work, client, attention });

test("the change centre is narrowed by kind of work and by client, and each choice says how much it holds", () => {
  const items = [item("a", "tables", 1), item("b", "tables", 2, true), item("m", "documents", 1), item("l", "lists", 2), item("s", "server", 1), item("f", "tables", null)];
  assert.deepEqual(WORKS.map((w) => w.id), ["all", "attention", "tables", "documents", "lists", "server"]);
  assert.deepEqual(workCounts(items, EVERY), { all: 6, attention: 1, tables: 3, documents: 1, lists: 1, server: 1 });
  assert.deepEqual(workCounts(items, 2), { all: 2, attention: 1, tables: 1, documents: 0, lists: 1, server: 0 });
  assert.deepEqual(workCounts(items, null), { all: 1, attention: 0, tables: 1, documents: 0, lists: 0, server: 0 }, "files of no client are a choice of their own");
  assert.deepEqual(shownItems(items, "tables", 1).map((i) => i.id), ["a"]);
  assert.deepEqual(shownItems(items, "attention", EVERY).map((i) => i.id), ["b"]);
  assert.equal(inWork(item("x", "lists", 1, true), "attention") && inWork(item("x", "lists", 1, true), "lists"), true, "what needs attention stays in its own kind too");
  // Clients in the order they first appear, files of no client last; the count is of the work picked.
  assert.deepEqual(clientCounts([item("f", "tables", null), ...items], "all"), [{ client: 1, count: 3 }, { client: 2, count: 2 }, { client: null, count: 2 }]);
  assert.deepEqual(clientCounts(items, "lists"), [{ client: 1, count: 0 }, { client: 2, count: 1 }, { client: null, count: 0 }], "a client stays listed when the work picked holds none of it");
  assert.equal(headSaid(6, 6, null), "6 entries · All clients");
  assert.equal(headSaid(1, 6, "Aurora"), "1 of 6 entries · Aurora");
  assert.equal(headSaid(1, 1, null), "1 entry · All clients");
  assert.match(headSaid(0, 0, null), /^Nothing waits/);
});

test("a change list needs a look when its save was refused, a change lost its file, or a save left files behind", () => {
  const fine = { refused: null, leftovers: [], rows: [{ lost: null }] };
  assert.equal(listNeedsLook(fine), false);
  assert.equal(listNeedsLook({ ...fine, refused: "The client is open in the game" }), true);
  assert.equal(listNeedsLook({ ...fine, leftovers: ["data.saf.new"] }), true);
  assert.equal(listNeedsLook({ ...fine, rows: [{ lost: null }, { lost: "Its folder is gone" }] }), true);
});

test("the find box looks in names, fields and values, every word of it, whatever the case", () => {
  assert.equal(finds(["1001 · Long Sword", "Level", "2", "7"], "long LEVEL"), true);
  assert.equal(finds(["1001 · Long Sword", "Level", "2", "7"], "long axe"), false);
  assert.equal(finds(["x", null, undefined], ""), true, "nothing typed finds everything");
  const changes = [{ r: "1001 · Long Sword", f: "Level", was: "2", now: "7" }, { r: "1011 · Bastard Sword", f: "Reach", was: "1", now: "3" }];
  const texts = (c: (typeof changes)[number]) => [c.r, c.f, c.was, c.now];
  assert.deepEqual(foundChanges(changes, texts, "Aurora · Item.SData", "bastard").map((f) => f.at), [1], "a found change keeps its place in the list, so a press chooses the right one");
  assert.deepEqual(foundChanges(changes, texts, "Aurora · Item.SData", "item.sdata").map((f) => f.at), [0, 1], "the table's own name finds all of its changes");
  assert.deepEqual(foundChanges(changes, texts, "Aurora · Item.SData", "  ").map((f) => f.at), [0, 1]);
  assert.deepEqual(foundChanges(changes, texts, "Aurora · Item.SData", "wolf"), []);
  assert.deepEqual(foundChanges(changes, texts, "Aurora · Item.SData", "aurora bastard").map((f) => f.at), [1], "one word in the table's name, another in the change");
  // A table stays while what was typed may be in a change that is not listed here.
  assert.equal(tableStays({ read: true, found: 0, more: false }, "wolf"), false);
  assert.equal(tableStays({ read: true, found: 0, more: true }, "wolf"), true, "more changes than are listed: never said to hold nothing");
  assert.equal(tableStays({ read: false, found: 0, more: false }, "wolf"), true, "not read yet");
  assert.equal(tableStays({ read: true, found: 2, more: false }, "wolf"), true);
  assert.equal(tableStays({ read: true, found: 0, more: false }, " "), true);
  assert.match(nothingSaid("all", "wolf"), /^Nothing here holds "wolf"\./);
  assert.equal(nothingSaid("attention", ""), "Nothing needs attention: everything listed can be saved as it is.");
});

test("the change centre is a page under the title line that keeps every action of the window it replaces", () => {
  const layer = readFileSync("src/features/reviewAll/ReviewAllLayer.tsx", "utf8");
  assert.match(layer, /role="dialog" aria-modal="true" aria-label="Change centre" data-change-centre className="fixed inset-x-0 top-12 bottom-0 /, "the title line stays: the window can still be moved, made small and closed");
  assert.match(layer, /useFocusTrap\(box, close\);/, "the keyboard stays in it, and Escape closes it");
  assert.match(layer, /useApp\.subscribe\(\(s, was\) => void \(s\.activeTab !== was\.activeTab && close\(\)\)\)/, "a tab chosen in the title line closes it");
  // Every action the window had: a tick per document, Tick all and none, Save the ticked, the table's own Review.
  for (const kept of [/Tick all<\/button>/, /Tick none<\/button>/, /`Save the \$\{ticked\.size\} ticked`/, /"Open its own Review, with the server's side…" : "Go to it"/, /Goes to: \{goesTo\(d, /]) assert.match(layer, kept);
  // What a filter hides is still saved when it is ticked, and the page says so beside the button.
  assert.match(layer, /const hiddenTicked = docs\.filter\(\(d\) => ticked\.has\(d\.key\) && !shown\.some\(/);
  assert.match(layer, /<span role="status" data-hidden-ticked className="shrink-0 /, "in a place of its own that is never cut short");
  assert.match(layer, /not shown here and \{hiddenTicked === 1 \? "is" : "are"\} saved too\./);
  // A change list has no tick: Save all does not write it, and the page says where it is saved.
  assert.match(layer, /A change list is written into its client only by Save on the client's Files page\. Save all does not write it\./);
  assert.match(layer, /onClick=\{\(\) => \(close\(\), goClientPage\(e\.client!, null\)\)\}/);
  // The change chosen is shown only while the list it was chosen in is the one read, and its row only while the
  // table has not moved on.
  assert.match(layer, /chosenList\.revision === chosen\.revision \? chosenList\.changes\[chosen\.at\] : undefined/);
  assert.match(layer, /const valid = \(\) => isCurrent\(chosenList\.revision, useApp\.getState\(\)\.tables\[tableId\]\?\.state\) && runningChange\(tableId\) === null;/);
  assert.match(layer, /if \(focus && valid\(\)\) useApp\.getState\(\)\.focusTable\(tableId, focus\);/);
  assert.match(layer, /disabled=\{nowhere \|\| unsure\} title=\{nowhere \? "A removed row has no place in the table to show"/);
  assert.match(layer, /if \(!valid\(\)\) return void useApp\.getState\(\)\.toast\("info", "The table changed since this list was read[^"]*"\);\s+close\(\);/, "a row that is not known is not gone to, and the page stays and says why");
  assert.match(layer, /e\.target\.closest\("\.studio-tabs \[role=tab\]"\) && close\(\)/, "a press on the tab in front closes it too");
  assert.match(layer, /<div role="grid" aria-label="What changed"/, "rows that are chosen stand in a grid, where a chosen row is said");
  assert.match(readFileSync("src/components/ui/focusTrap.ts", "utf8"), /el\.getClientRects\(\)\.length > 0 && \(typeof el\.checkVisibility !== "function" \|\| el\.checkVisibility\(\)\)/);
});

test("Review all stays in reach while a change list holds something, though every document is saved", async () => {
  const { COMMANDS } = await import("../../src/features/commandRules.ts");
  const why = COMMANDS.find((c) => c.id === "review.all")!.why!;
  const at = { unsaved: 0, waiting: 0 } as Parameters<typeof why>[0];
  assert.equal(why(at), "Nothing is changed since the last save, and no change list holds anything");
  assert.equal(why({ ...at, unsaved: 1 }), null);
  assert.equal(why({ ...at, waiting: 2 }), null, "what is saved and not in a client yet is listed there too");
  assert.match(readFileSync("src/features/commands.ts", "utf8"), /waiting: waitingCount\(s, useChanges\.getState\(\)\),/);
  const line = readFileSync("src/components/TitleLine.tsx", "utf8");
  assert.match(line, /disabled=\{!count && !waiting\}/);
  assert.match(line, /waiting \? `Review all: \$\{waiting\} change\$\{waiting === 1 \? "" : "s"\} waiting in a change list` : "Review all"/);
  assert.match(line, /\{count > 0 && <b>\{count\}<\/b>\}/, "the number on the button stays the unsaved documents alone");
});
