import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { chooseTitle, connectionText, linkedText, rootItems, serverDrop, serverLeaf, STATE_LABEL } from "../../src/features/legacy/setup.ts";
import type { Connection, Setup } from "../../src/lib/legacy/setupApi.ts";

const EMPTY: Setup = { server: null, connections: [] };
const LINKED: Setup = { server: { path: "C:\\Server\\Data", name: "Data", gone: null }, connections: [] };
const GONE: Setup = { server: { path: "C:\\Server\\Data", name: "Data", gone: "C:\\Server\\Data is not there any more" }, connections: [] };
const off = (items: { label: string; why: string | null }[]) => items.filter((i) => i.why).map((i) => i.label);

test("the Client root opens, extracts, rebuilds, builds, makes, opens and applies patches, imports, saves and shows its tables", () => {
  const items = rootItems("client", EMPTY);
  assert.deepEqual(items.map((i) => i.action), ["open", "extract", "rebuild", "build", "new", "patch", "openPatch", "applyPatches", "importFiles", "importFolder", "save", "tables", "maps", "effects", "check", "rules", "links", "files", "compare"]);
  assert.deepEqual(off(items), []);
});

test("the Server root chooses a folder at any time and unlinks only a linked one", () => {
  assert.deepEqual(rootItems("server", LINKED).map((i) => [i.action, i.why]), [["choose", null], ["unlink", null]]);
  assert.deepEqual(off(rootItems("server", GONE)), [], "a gone folder can be chosen again or unlinked");
  assert.deepEqual(rootItems("server", EMPTY).find((i) => i.action === "unlink")?.why, "No server folder is linked to this client");
  assert.match(rootItems("server", undefined).find((i) => i.action === "unlink")?.why ?? "", /being read/);
  assert.deepEqual(
    rootItems("server", undefined, true).map((i) => [i.action, i.why]),
    [["choose", null], ["unlink", "The client's setup cannot be read: it is left as it is"]],
    "a setup that cannot be read is not said to be being read",
  );
});

const DATA = "D:\\Server\\Data";
const ITEM = "D:\\Server\\Data\\Item.SData";

test("one folder dropped while the Server root is shown links there; table files open as before", () => {
  assert.deepEqual(serverDrop([DATA], [], true), { link: DATA, open: [], note: null });
  assert.deepEqual(serverDrop([ITEM, DATA], [ITEM], true), { link: DATA, open: [ITEM], note: null });
});

test("a folder dropped while another root is shown is not linked, says how one is, and goes on as before (the warning)", () => {
  const { link, open, note } = serverDrop([DATA, ITEM], [ITEM], false);
  assert.equal(link, null);
  assert.deepEqual(open, [DATA, ITEM], "the table opens and the folder is left out with the warning, as before");
  assert.match(note ?? "", /^Nothing was linked/);
  assert.match(note ?? "", /showing the Server root first/, "show the Server root first");
  assert.match(note ?? "", /Choose…/, "or Choose");
  assert.match(note ?? "", /Client root is shown are imported/, "it says where else a drop goes");
});

test("files that are no table, dropped while another root is shown, say nothing of linking", () => {
  const dds = "C:\\Mine\\fire_r2.dds";
  assert.deepEqual(serverDrop([dds, ITEM], [ITEM], false), { link: null, open: [dds, ITEM], note: null });
  assert.match(serverDrop([dds, DATA], [], false).note ?? "", /^Nothing was linked/, "a folder among them still says it");
});

test("several folders dropped link none; table files alone are not a link and say nothing", () => {
  const several = serverDrop([DATA, "E:\\Other"], [], true);
  assert.equal(several.link, null);
  assert.deepEqual(several.open, [DATA, "E:\\Other"]);
  assert.match(several.note ?? "", /^Nothing was linked: drop one folder/);
  assert.doesNotMatch(several.note ?? "", /on the Server root/, "nothing is dropped on the root itself");
  for (const onServer of [true, false]) assert.deepEqual(serverDrop([ITEM], [ITEM], onServer), { link: null, open: [ITEM], note: null });
});

test("Choose names the linked folder it replaces, in its picker's title and its words; a drop replaces none", () => {
  const before = LINKED.server!.path;
  assert.equal(chooseTitle(EMPTY), "Choose the old server's Data folder");
  assert.equal(chooseTitle(GONE), `Choose the old server's Data folder: it replaces ${before}`, "one that cannot be seen too");
  assert.equal(linkedText("E:\\Copy\\Data", LINKED), `E:\\Copy\\Data is this client's server folder now, in place of ${before}`);
  assert.equal(linkedText("c:\\server\\data", LINKED), "c:\\server\\data is this client's server folder now", "the same folder replaces nothing");
  assert.equal(linkedText(DATA, EMPTY), `${DATA} is this client's server folder now`);
  assert.equal(linkedText(DATA, undefined), `${DATA} is this client's server folder now`);
});

test("the Databases root adds at any time, connects to a kept connection and disconnects an open one", () => {
  const items = rootItems("databases", EMPTY);
  assert.deepEqual(items.map((i) => i.action), ["add", "connect", "disconnect"]);
  assert.deepEqual(off(items), ["Connect…", "Disconnect"]);
  assert.match(items[1].why!, /Add… one/);
  const kept: Connection = { engine: "postgres", host: "localhost", port: 5432, database: "ps_gamedefs_test", user: "postgres", state: "offline" };
  assert.deepEqual(off(rootItems("databases", { ...EMPTY, connections: [kept] })), ["Disconnect"]);
  assert.deepEqual(off(rootItems("databases", { ...EMPTY, connections: [kept, { ...kept, state: "readOnly" }] })), []);
  assert.deepEqual(off(rootItems("databases", undefined)), ["Add…", "Connect…", "Disconnect"], "not while the setup is read");
  assert.match(rootItems("databases", undefined, true)[0].why!, /cannot be read/);
});

test("the Server root names its folder, or says it is gone, or that none is linked", () => {
  assert.deepEqual(serverLeaf(LINKED), { text: "Data", title: "C:\\Server\\Data", gone: false });
  assert.deepEqual(serverLeaf(GONE), { text: "Data", title: "C:\\Server\\Data is not there any more", gone: true });
  assert.deepEqual(serverLeaf(EMPTY), { text: "None linked", title: "No server folder is linked to this client", gone: false });
  assert.deepEqual(serverLeaf(undefined), { text: "Reading…", title: "The client's setup is being read", gone: false });
});

test("a connection is named by its database, place, engine and user, its state in words", () => {
  const c: Connection = { engine: "sqlServer", host: "127.0.0.1", port: 1433, database: "PS_GameDefs", user: "shaiya", state: "offline" };
  assert.equal(connectionText(c), "PS_GameDefs on 127.0.0.1:1433 (SQL Server, user shaiya)");
  assert.equal(connectionText({ ...c, engine: "postgres", port: 5432 }), "PS_GameDefs on 127.0.0.1:5432 (PostgreSQL, user shaiya)");
  assert.equal(connectionText({ ...c, user: "" }), "PS_GameDefs on 127.0.0.1:1433 (SQL Server, Windows sign-in)");
  assert.deepEqual(STATE_LABEL, { offline: "Offline", readOnly: "Read only", writing: "Writing" });
});

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("a drag over the window names every kind that opens, and what a client's page does with a drop", () => {
  const drop = read("src/components/FileDrop.tsx");
  assert.doesNotMatch(drop, /Only a client's/, "a folder named Data opens too, and a client's page takes a drop");
  assert.match(drop, /`Drop here: a client's data\.sah, data\.saf or data\.spk, a folder named Data, a picture, \$\{TABLE_FILES_TEXT\}`/);
  assert.match(drop, /On an old client's page, what is dropped on its Client root is added after one question, and a folder dropped on its Server root is linked\./);
});

test("the client's tab says the way out when an old tool finds data.sah or data.saf in use", () => {
  const tree = read("src/features/legacy/ClientTree.tsx");
  assert.match(tree, /If an old tool says data\.sah or data\.saf is in use, close that tool without doing anything else in it, close this tab, then open the client in the tool again\."/);
});
