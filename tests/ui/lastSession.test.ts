// The tabs of the run before (src/features/workspace/lastSession.ts): what is kept, what is read back from a store
// that may hold anything, and how Home offers them. Nothing opens by itself.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { isEntry, keepNow, sessionFromKept, sessionName, sessionOf, sessionToKeep, sessionWords, SESSION_MOST, type KeptTab } from "../../src/features/workspace/lastSession.ts";

const read = (path: string) => readFileSync(path, "utf8");
const CLIENT = "E:\\games\\ep4\\data.sah";
const open = {
  tabs: [
    { kind: "dashboard" },
    { kind: "table", tableId: 2 },
    { kind: "archive", archiveId: 1 },
    { kind: "table", tableId: 3 },
    { kind: "table", tableId: 4 },
    { kind: "settings" },
    { kind: "table", tableId: 9 },
  ],
  archives: { 1: { path: CLIENT, client: { folder: false } } },
  tables: {
    2: { archiveId: 1, title: "Item\\Item.SData", file: null },
    3: { archiveId: 1, title: "Monster\\Monster.SData", file: null },
    4: { archiveId: 0, title: "Skill.SData", file: "E:\\work\\Skill.SData" },
  },
};

test("what is kept: clients, their tables after them, table files; each once, in the tabs' order", () => {
  assert.deepEqual(sessionOf(open), [
    { kind: "client", path: CLIENT, folder: false },
    { kind: "table", client: CLIENT, folder: false, name: "Item\\Item.SData" },
    { kind: "table", client: CLIENT, folder: false, name: "Monster\\Monster.SData" },
    { kind: "file", path: "E:\\work\\Skill.SData" },
  ]);
  assert.deepEqual(sessionOf({ tabs: [{ kind: "dashboard" }], archives: {}, tables: {} }), []);
  // A table whose client is not known (closing) is not kept as one that could open.
  assert.deepEqual(sessionOf({ tabs: [{ kind: "table", tableId: 2 }], archives: {}, tables: open.tables }), []);
});

test("it comes back as it was written", () => {
  const tabs = sessionOf(open);
  assert.deepEqual(sessionFromKept(sessionToKeep(tabs)), tabs);
});

test("a store that holds anything else gives no tabs, and never more than are kept", () => {
  for (const bad of [null, "", "x", "[]", "7", '{"v":2,"tabs":[]}', '{"v":1,"tabs":7}', '{"v":1}']) assert.deepEqual(sessionFromKept(bad), [], String(bad));
  const mixed = JSON.stringify({ v: 1, tabs: [7, null, { kind: "client" }, { kind: "client", path: "" }, { kind: "client", path: "x".repeat(2000) }, { kind: "other", path: "a" }, { kind: "file", path: "E:\\a.SData" }, { kind: "file", path: "e:\\A.sdata" }] });
  assert.deepEqual(sessionFromKept(mixed), [{ kind: "file", path: "E:\\a.SData" }]);
  // A table without its client cannot open: left out.
  assert.deepEqual(sessionFromKept(JSON.stringify({ v: 1, tabs: [{ kind: "table", client: CLIENT, name: "a" }] })), []);
  const many = JSON.stringify({ v: 1, tabs: Array.from({ length: 80 }, (_, i) => ({ kind: "file", path: `E:\\${i}.SData` })) });
  assert.equal(sessionFromKept(many).length, SESSION_MOST);
});

test("the offer's words", () => {
  const tabs = sessionOf(open);
  assert.equal(sessionWords(tabs), "1 client, 3 tables");
  assert.equal(sessionWords([{ kind: "file", path: "a" }]), "1 table");
  assert.equal(sessionWords([{ kind: "client", path: "a", folder: true }, { kind: "client", path: "b", folder: false }]), "2 clients");
  assert.deepEqual(tabs.map(sessionName), ["ep4", "Item.SData", "Monster.SData", "Skill.SData"]);
  assert.equal(sessionName({ kind: "client", path: "E:\\games\\ep6\\Data\\", folder: true }), "Data");
});

test("a kept table is found again by its place in the client, whatever the case or the slashes", () => {
  // As the client lists a file (seen in the real EP4 client): its name is its whole place.
  assert.equal(isEntry({ name: "Item\\Item.SData" }, "item\\item.sdata"), true);
  assert.equal(isEntry({ name: "Item\\Item.SData" }, "Item/Item.SData"), true);
  assert.equal(isEntry({ name: "Cash.SData" }, "Cash.SData"), true);
  assert.equal(isEntry({ name: "Monster\\Item.SData" }, "Item\\Item.SData"), false);
  assert.equal(isEntry({ name: "Item\\Item.SData.bak" }, "Item\\Item.SData"), false);
});

test("a run that opened nothing leaves the tabs of the run before on offer", () => {
  const some: KeptTab[] = [{ kind: "file", path: "a" }];
  assert.equal(keepNow([], false), null, "nothing written at startup");
  assert.equal(keepNow(some, false), some);
  assert.deepEqual(keepNow([], true), [], "the last tab closed: none to offer");
});

test("Home offers them; nothing opens by itself, and what does not open is said", () => {
  const store = read("src/stores/app.ts");
  assert.match(store, /lastSession: sessionFromKept\(keptSession\(\)\),/);
  assert.match(store, /const keep = keepNow\(sessionOf\(s\), everOpened\);/);
  const welcome = read("src/features/Welcome.tsx");
  assert.match(welcome, /<SessionOffer \/>/);
  const offer = read("src/features/workspace/SessionOffer.tsx");
  assert.match(offer, /import\("\.\/restoreSession"\)/, "the code that opens loads on the press");
  assert.match(offer, /dismissSession\(\)/);
  const restore = read("src/features/workspace/restoreSession.ts");
  assert.doesNotMatch(read("src/App.tsx"), /restoreSession/, "never at startup");
  assert.match(restore, /rows\.find\(\(r\) => isEntry\(r, tab\.name\)\)/);
  assert.match(restore, /did not open again/);
});
