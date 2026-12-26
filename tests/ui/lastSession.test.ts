// The documents of the run before (src/features/workspace/lastSession.ts): what is kept and how it stood, what is
// read back from a store that may hold anything, what a build before this one reads of it, how Home offers them and
// where they stand once opened. Nothing opens by itself.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { clientName, homeOf, isEntry, keepNow, NO_SESSION, sameDoc, lapsed, sessionFromKept, sessionLine, sessionName, sessionOf, sessionToKeep, sessionWords, SESSION_MOST, standing, UNREAD, type Kept, type KeptSession, type Open } from "../../src/features/workspace/lastSession.ts";

const read = (path: string) => readFileSync(path, "utf8");
const A = "E:\\games\\ep4\\data.sah", B = "E:\\games\\ep6\\data.sah", F = "E:\\work\\unpacked";
const NAMES: Record<string, string> = { "asset:1:7": "Character\\Human\\a.3DC", "asset:2:7": "Character\\Human\\a.3DC", "asset:1:9": "Interface\\icon.dds", "legacy:1:text:e4": "Data\\notes.txt", "asset:1:30": "World\\1.wld", "asset:1:40|2": "Character\\b.3DC" };
const open: Open = {
  tabs: [
    { key: "dashboard", kind: "dashboard" },
    { key: "archive:1", kind: "archive", title: "ep4", archiveId: 1 },
    { key: "table:2", kind: "table", tableId: 2, pinned: true },
    { key: "archive:2", kind: "archive", archiveId: 2 },
    { key: "table:3", kind: "table", tableId: 3 },
    { key: "table:4", kind: "table", tableId: 4 },
    { key: "table:9", kind: "table", tableId: 9 },
    { key: "asset:1:7", kind: "asset", title: "ep4 · a.3DC", archiveId: 1, asset: { type: "model" } },
    { key: "asset:2:7", kind: "asset", title: "ep6 · a.3DC", archiveId: 2, asset: { type: "model" } },
    { key: "asset:1:9", kind: "asset", archiveId: 1, asset: { type: "texture", alpha: 3 }, preview: true },
    { key: "asset:1:40|2", kind: "asset", title: "ep4 · Bastard Sword", archiveId: 1, asset: { type: "model", parts: [{ mesh: "b.3DC", reader: "item", texture: "b.dds", alpha: 0 }], client: { tableId: 2, list: ["items"], row: 12 }, look: [{ kind: "npc", model: 1 }, { race: 0, job: 1, sex: 0 }] } },
    { key: "asset:1:30", kind: "asset", archiveId: 1, asset: { type: "world" } },
    { key: "asset:1:55", kind: "asset", archiveId: 1, asset: { type: "sound" } },
    { key: "legacy:1:text:e4", kind: "legacyfile", archiveId: 1, text: { at: { entry: 4 }, hex: false } },
    { key: "legacy:1:hex:r:Updater.ini", kind: "legacyfile", archiveId: 1, text: { at: { root: "Updater.ini" }, hex: true } },
    { key: "legacy:2:text:s:Monster.ini", kind: "legacyfile", archiveId: 2, text: { at: { server: "Monster.ini" }, hex: false } },
    { key: "legacy:1:pair:NpcQuest", kind: "legacyfile", archiveId: 1, pair: "NpcQuest" },
    { key: "legacy:1:text:e8", kind: "legacyfile", title: "ep4 · old.txt", archiveId: 1, gone: true, text: { at: { entry: 8 }, hex: false } },
    { key: "picture:e:\\art\\a.png", kind: "asset", archiveId: 0, file: "E:\\art\\a.png", asset: { type: "texture" } },
    { key: "scene:1", kind: "scene", title: "Tower", scene: { file: "E:\\art\\tower.shmodel" } },
    { key: "scene:2", kind: "scene", title: "New scene", scene: { file: null } },
    { key: "settings", kind: "settings", title: "Settings" },
    { key: "archive:5", kind: "archive", archiveId: 5 },
    { key: "table:6", kind: "table", tableId: 6 },
  ],
  activeTab: "table:3",
  layout: { side: ["table:3", "asset:2:7"], third: ["table:4"], fourth: ["asset:1:7"], split: 0.4, down: 0.6 },
  shown: ["table:2", "table:3", "table:4", "asset:1:7"],
  archives: { 1: { path: A, client: { folder: false, name: "ep4" } }, 2: { path: B, client: { folder: false, name: "ep6" } }, 5: { path: "E:\\project\\data", client: null } },
  tables: {
    2: { archiveId: 1, title: "Item\\Item.SData", file: null },
    3: { archiveId: 2, title: "Item\\Item.SData", file: null },
    4: { archiveId: 0, title: "Skill.SData", file: "E:\\work\\Skill.SData" },
    6: { archiveId: 5, title: "Project.table", file: null },
  },
  names: (key) => NAMES[key],
};
const kept = sessionOf(open);
const at = (kind: string, n = 0) => kept.docs.filter((d) => d.kind === kind)[n]!;

test("what is kept: every document that can open again, each once, in the tabs' order, from its own client", () => {
  assert.deepEqual(kept.docs.map((d) => d.kind), ["client", "table", "client", "table", "file", "asset", "asset", "asset", "asset", "asset", "text", "text", "text", "pair", "picture", "scene", "page"]);
  // Two clients hold a file of one name: each is kept with its own client.
  assert.deepEqual([at("table", 0), at("table", 1)].map((d) => homeOf(d)), [A, B]);
  assert.equal(sameDoc(at("table", 0), at("table", 1)), false);
  assert.deepEqual([at("asset", 0), at("asset", 1)].map((d) => [homeOf(d), (d as { name: string }).name]), [[A, "Character\\Human\\a.3DC"], [B, "Character\\Human\\a.3DC"]]);
  // A file is kept by its whole name in its client, never by its place in the list.
  assert.deepEqual(at("text", 0), { kind: "text", client: A, folder: false, at: { entry: "Data\\notes.txt" }, hex: false });
  assert.deepEqual(at("text", 1), { kind: "text", client: A, folder: false, at: { root: "Updater.ini" }, hex: true });
  assert.deepEqual(at("text", 2), { kind: "text", client: B, folder: false, at: { server: "Monster.ini" }, hex: false });
  assert.deepEqual(at("pair"), { kind: "pair", client: A, folder: false, pair: "NpcQuest" });
  assert.deepEqual(at("picture"), { kind: "picture", path: "E:\\art\\a.png" });
  assert.deepEqual(at("scene"), { kind: "scene", path: "E:\\art\\tower.shmodel" });
  assert.deepEqual(at("page"), { kind: "page", page: "settings", title: "Settings" });
  // A model drawn from a row: its parts by name, its words without the client before them, and the row to draw it from.
  assert.deepEqual(at("asset", 3), { kind: "asset", client: A, folder: false, type: "model", name: "Character\\b.3DC", title: "Bastard Sword", parts: [{ mesh: "b.3DC", reader: "item", texture: "b.dds", alpha: 0 }], row: { table: "Item\\Item.SData", list: ["items"], row: 12, body: { race: 0, job: 1, sex: 0 } } });
  assert.deepEqual(at("asset", 4), { kind: "asset", client: A, folder: false, type: "world", name: "World\\1.wld" });
});

test("how each stood: its area, its pin, what its area showed, the one in front, a look, the dividers", () => {
  assert.deepEqual(at("table", 0), { kind: "table", client: A, folder: false, name: "Item\\Item.SData", pinned: true, shown: true });
  assert.deepEqual(at("table", 1), { kind: "table", client: B, folder: false, name: "Item\\Item.SData", area: 1, shown: true, front: true });
  assert.deepEqual(at("file"), { kind: "file", path: "E:\\work\\Skill.SData", area: 2, shown: true });
  assert.equal(at("asset", 0).area, 3);
  assert.equal(at("asset", 1).area, 1);
  assert.deepEqual(at("asset", 2), { kind: "asset", client: A, folder: false, type: "texture", name: "Interface\\icon.dds", alpha: 3, look: true });
  assert.deepEqual([kept.split, kept.down, kept.stack, kept.home], [0.4, 0.6, undefined, undefined]);
  assert.equal(sessionOf({ ...open, activeTab: "dashboard" }).home, true);
  assert.equal(sessionOf({ ...open, layout: { side: ["table:3"], split: 0.5, stack: true } }).stack, true);
  // One area: the dividers are not the session's to say.
  assert.equal(sessionOf({ ...open, layout: { side: [], split: 0.3 } }).split, undefined);
});

test("nothing is left out quietly: what cannot come back is said, with why", () => {
  assert.deepEqual(kept.lost, [
    // A table still being read and a file whose name is still asked for: kept once they are known, and said until then.
    "A table: it was still opening when the studio closed",
    "A file: it was still opening when the studio closed",
    "ep4 · old.txt: its file is no longer in its client",
    "New scene: it has no project file yet (steps made in it are kept apart, and offered on Home when there are any)",
    "2 tabs of the open project: they come back with the project",
  ]);
  // A page that opens from its own button only (the list of releases asks the update server, which only the user
  // starts), a file the client could not name, a kind of file this build cannot open again: each is said.
  const odd = sessionOf({
    ...open,
    tabs: [...open.tabs, { key: "releases", kind: "releases", title: "What's new" }, { key: "asset:1:77", kind: "asset", title: "ep4 · x.dds", archiveId: 1, asset: { type: "texture" } }, { key: "asset:1:91", kind: "asset", title: "ep4 · y.zzz", archiveId: 1, asset: { type: "hologram" } }],
    names: (k) => (k === "asset:1:77" ? null : k === "asset:1:91" ? "x\\y.zzz" : NAMES[k]),
  });
  assert.deepEqual(odd.lost.filter((l) => !kept.lost.includes(l)), [
    "What's new: this page opens from its own button only, and is not opened again for you",
    "ep4 · x.dds: its place in its client could not be read, so there is no name to find it by at the next start",
    "ep4 · y.zzz: this version of the studio does not know how to open this kind of file again",
  ]);
  assert.equal(odd.docs.length, kept.docs.length);
  // No kept page is the list of releases, and a store that names it is not followed.
  assert.equal(sessionFromKept(JSON.stringify({ v: 1, tabs: [], full: { v: 2, docs: [{ kind: "page", page: "changelog", title: "What's new" }], more: 0, lost: [] } })).docs.length, 0);
  // A file whose name is not known yet (it is being asked for) and a table still opening are kept once they are known.
  assert.equal(kept.docs.some((d) => d.kind === "asset" && d.type === "sound"), false);
  assert.equal(sessionOf({ ...open, names: (k) => (k === "asset:1:55" ? "Sound\\a.wav" : NAMES[k]) }).docs.some((d) => d.kind === "asset" && d.type === "sound"), true);
  // More than are kept: the first ones, and how many were left.
  const many: Open = { ...open, tabs: Array.from({ length: 60 }, (_, i) => ({ key: `table:${100 + i}`, kind: "table", tableId: 100 + i })), tables: Object.fromEntries(Array.from({ length: 60 }, (_, i) => [100 + i, { archiveId: 0, title: `t${i}`, file: `E:\\t\\${i}.SData` }])) };
  const cut = sessionOf(many);
  assert.equal(SESSION_MOST, 48);
  assert.deepEqual([cut.docs.length, cut.more], [48, 12]);
  // More reasons than are kept: the last line says how many more.
  const gone: Open = { ...open, tabs: Array.from({ length: 20 }, (_, i) => ({ key: `legacy:1:text:e${i}`, kind: "legacyfile", title: `f${i}`, archiveId: 1, gone: true, text: { at: { entry: i }, hex: false } })) };
  assert.deepEqual([sessionOf(gone).lost.length, sessionOf(gone).lost.at(-1)], [12, "and 9 more that cannot come back"]);
});

test("what is on offer is not given up for what was opened since: it stays until it opens or is dismissed", () => {
  const file = (name: string, more: Partial<Kept> = {}): Kept => ({ kind: "file", path: `E:\\${name}`, ...more }) as Kept;
  const names = (docs: readonly Kept[]) => docs.map((d) => (d as { path: string }).path.slice(3));
  // An offer that was neither taken nor dismissed, and one document opened by hand: both are there the next time.
  const offered = [file("a", { area: 1, shown: true, front: true }), file("b", { pinned: true })];
  const next = sessionFromKept(sessionToKeep({ ...NO_SESSION, docs: [file("x", { shown: true, front: true })] }, offered));
  assert.deepEqual(names(next.docs), ["x", "a", "b"]);
  assert.deepEqual(next.docs.map((d) => d.why), [undefined, undefined, undefined]);
  // The offer keeps its areas, its pins and what it says of the front; opened together, the one that was open when
  // the studio closed is the one in front, and the offer's own comes to the front when that one stays closed.
  assert.deepEqual(next.docs.map((d) => [d.front ?? false, d.shown ?? false, d.area ?? 0, d.pinned ?? false]), [[true, true, 0, false], [true, true, 1, false], [false, false, 0, true]]);
  assert.equal(standing(next.docs, ["kx", "ka", "kb"], () => true).front, "kx");
  assert.equal(standing(next.docs, [null, "ka", "kb"], () => true).front, "ka");
  // One of the offer that is open now is not kept twice.
  assert.deepEqual(names(sessionFromKept(sessionToKeep({ ...NO_SESSION, docs: [file("a")] }, offered)).docs), ["a", "b"]);
  // With nothing open at the close, the offer says itself which was in front.
  assert.equal(sessionFromKept(sessionToKeep(NO_SESSION, offered)).docs[0]!.front, true);
  // One that stayed closed says where it stood beside the one that is open now: which of them stands is settled
  // when they open (`standing`), so the open one keeps its place when the other stays closed again.
  const mixed = sessionFromKept(sessionToKeep({ ...NO_SESSION, docs: [file("x", { shown: true, front: true })] }, [file("a", { nth: 0, why: "w", shown: true, front: true })]));
  assert.deepEqual(mixed.docs.map((d) => [(d as { path: string }).path.slice(3), d.front ?? false, d.shown ?? false]), [["a", true, true], ["x", true, true]]);
  const all = () => true;
  // Both open: the one that had stayed closed is in front again, as it stood (stopped, closed, started again).
  assert.deepEqual([standing(mixed.docs, ["ka", "kx"], all).front, standing(mixed.docs, ["ka", "kx"], all).shown], ["ka", ["ka", "kx"]]);
  // It stays closed once more: the one that was open at the close is in front and shown.
  assert.deepEqual([standing(mixed.docs, [null, "kx"], all).front, standing(mixed.docs, [null, "kx"], all).shown], ["kx", ["kx"]]);
  // The user went to a tab since: that choice stands, and the one that stayed closed no longer says it is in front,
  // nor what that area shows. Another area's is left as it was, and so is one that is only on offer.
  const left = [file("a", { why: "w", shown: true, front: true }), file("b", { why: "w", area: 2, slot: 2, shown: true }), file("c", { why: "w", area: 3, slot: 3, own: true, shown: true }), file("o", { shown: true, front: true })];
  assert.deepEqual(lapsed(left, 0).map((d) => [d.front ?? false, d.shown ?? false]), [[false, false], [false, true], [false, true], [true, true]]);
  assert.deepEqual(lapsed(left, 2).map((d) => [d.front ?? false, d.shown ?? false]), [[false, true], [false, false], [false, true], [true, true]]);
  assert.deepEqual(lapsed(left, 3).map((d) => d.shown ?? false), [true, true, true, true], "an area that is not in the window yet is nobody's choice");
  const none = [file("o", { shown: true, front: true }), file("p", { why: "w" })];
  assert.equal(lapsed(none, 0), none, "the same list when nothing changes");
  assert.match(read("src/stores/app.ts"), /if \(s\.activeTab !== was\.activeTab && s\.activeTab !== "dashboard" && s\.reopening === null\) \{\n    const docs = lapsed\(s\.lastSession\.docs, areaOf\(s\.layout, s\.activeTab\)\);/);
  // With Home in front at the close, the first area's document is kept as the one it shows.
  assert.match(read("src/stores/app.ts"), /shown: \[\.\.\.shownAll\(s\.tabs, s\.activeTab, s\.layout\), \.\.\.\(s\.activeTab === "dashboard" \? \[underHome\(s\.tabs, s\.layout, s\.recent\)\] : \[\]\)\],/);
  // 48 open and ten that stayed closed: all 58 are read back; what is over either list's most is counted.
  const open48 = Array.from({ length: 48 }, (_, i) => file(`o${i}`));
  const left10 = Array.from({ length: 10 }, (_, i) => file(`l${i}`, { why: "w", nth: i }));
  const both = sessionFromKept(sessionToKeep({ ...NO_SESSION, docs: open48 }, left10));
  assert.deepEqual([both.docs.length, both.docs.filter((d) => d.why).length, both.more], [58, 10, 0]);
  const over = sessionFromKept(sessionToKeep({ ...NO_SESSION, docs: open48 }, Array.from({ length: 50 }, (_, i) => file(`l${i}`, { why: "w" }))));
  assert.deepEqual([over.docs.length, over.more], [96, 2]);
});

test("it comes back as it was written, with what stayed closed after it", () => {
  assert.deepEqual(sessionFromKept(sessionToKeep(kept)), kept);
  const left: Kept[] = [{ kind: "table", client: "Z:\\gone\\data.sah", folder: false, name: "Item\\Item.SData", area: 2, why: "its client did not open (no such file)" }];
  const back = sessionFromKept(sessionToKeep(kept, left));
  assert.deepEqual(back.docs.slice(0, -1), kept.docs);
  assert.deepEqual(back.docs.at(-1), left[0]);
  // One that stayed closed goes back to its place in the row, so the row reads as it did once it opens.
  const row: Kept[] = ["a", "b", "c", "d", "e"].map((name) => ({ kind: "file", path: `E:\\${name}` }));
  const closed: Kept[] = [{ ...row[1]!, nth: 1, why: "x" }, { ...row[3]!, nth: 3, why: "x" }];
  assert.deepEqual(sessionFromKept(sessionToKeep({ ...NO_SESSION, docs: [row[0]!, row[2]!, row[4]!] }, closed)).docs.map((d) => [(d as { path: string }).path, d.why]), [["E:\\a", undefined], ["E:\\b", "x"], ["E:\\c", undefined], ["E:\\d", "x"], ["E:\\e", undefined]]);
  assert.equal(sameDoc(closed[0]!, row[1]!), true);
  // A reason is of the ones that stayed closed only.
  assert.equal(sessionFromKept(sessionToKeep({ ...NO_SESSION, docs: [{ kind: "file", path: "E:\\a", why: "x" }] })).docs[0]!.why, undefined);
});

// What the builds before this one do with a store, in their own words (lastSession.ts as it was): they read `tabs`.
function olderBuildReads(store: string): { kind: string }[] {
  const { v, tabs } = JSON.parse(store) as { v?: unknown; tabs?: unknown };
  if (v !== 1 || !Array.isArray(tabs)) return [];
  const text = (x: unknown): x is string => typeof x === "string" && x.length > 0 && x.length <= 1024;
  const out: Record<string, unknown>[] = [];
  for (const raw of tabs.slice(0, 48) as Record<string, unknown>[]) {
    const t = raw.kind === "client" && text(raw.path) ? { kind: "client", path: raw.path, folder: raw.folder === true }
      : raw.kind === "table" && text(raw.client) && text(raw.name) ? { kind: "table", client: raw.client, folder: raw.folder === true, name: raw.name }
      : raw.kind === "file" && text(raw.path) ? { kind: "file", path: raw.path } : null;
    if (!t || out.some((o) => JSON.stringify(o).toLowerCase() === JSON.stringify(t).toLowerCase())) continue;
    if (t.kind === "table" && !out.some((o) => o.kind === "client" && String(o.path).toLowerCase() === String(t.client).toLowerCase())) continue;
    out.push(t);
  }
  return out.slice(0, 12) as { kind: string }[];
}

test("a store of the builds before this one still opens, and they still read a store of this one", () => {
  const old = JSON.stringify({ v: 1, tabs: [{ kind: "client", path: A, folder: false }, { kind: "table", client: A, folder: false, name: "Item\\Item.SData" }, { kind: "file", path: "E:\\work\\Skill.SData" }, { kind: "table", client: B, folder: false, name: "x" }] });
  assert.deepEqual(sessionFromKept(old), { docs: [{ kind: "client", path: A, folder: false }, { kind: "table", client: A, folder: false, name: "Item\\Item.SData" }, { kind: "file", path: "E:\\work\\Skill.SData" }], more: 0, lost: [] });
  assert.deepEqual(olderBuildReads(sessionToKeep(kept)), [
    { kind: "client", path: A, folder: false }, { kind: "table", client: A, folder: false, name: "Item\\Item.SData" },
    { kind: "client", path: B, folder: false }, { kind: "table", client: B, folder: false, name: "Item\\Item.SData" },
    { kind: "file", path: "E:\\work\\Skill.SData" },
  ]);
  // Never more than they take, each table after its client.
  const wide: KeptSession = { ...NO_SESSION, docs: Array.from({ length: 30 }, (_, i): Kept => ({ kind: "table", client: A, folder: false, name: `t${i}` })) };
  const theirs = olderBuildReads(sessionToKeep(wide));
  assert.deepEqual([theirs.length, theirs[0]!.kind, theirs[1]!.kind], [12, "client", "table"]);
});

test("what an offer says is not in its list, or cannot come back, is kept with it until it is answered", () => {
  const file = (n: string): Kept => ({ kind: "file", path: `E:\\${n}` });
  const offer: KeptSession = { docs: [file("a"), file("b")], more: 12, lost: ["Scene: it has no project file yet", "x"] };
  // Something else was opened, and the offer was not answered: its documents, its count and its lines are all kept.
  const next = sessionFromKept(sessionToKeep({ docs: [file("c")], more: 1, lost: ["x", "y"] }, offer.docs, offer));
  assert.deepEqual(next.docs.map((d) => (d as { path: string }).path), ["E:\\c", "E:\\a", "E:\\b"]);
  assert.equal(next.more, 13);
  assert.deepEqual(next.lost, ["x", "y", "Scene: it has no project file yet"], "each line once");
  // Three starts without an answer: nothing of it goes quietly.
  let kept = offer;
  for (let run = 0; run < 3; run++) kept = sessionFromKept(sessionToKeep({ ...NO_SESSION, docs: [file(`r${run}`)] }, kept.docs, kept));
  assert.deepEqual(kept.docs.map((d) => (d as { path: string }).path), ["E:\\r2", "E:\\r1", "E:\\r0", "E:\\a", "E:\\b"]);
  assert.equal(kept.more, 12);
  assert.equal(kept.lost.length, 2);
  // More on offer than it holds: the newest stay, and the rest is counted, also after the next write.
  const many = Array.from({ length: SESSION_MOST }, (_, i) => file(`old${i}`));
  const full = sessionFromKept(sessionToKeep({ ...NO_SESSION, docs: Array.from({ length: SESSION_MOST }, (_, i) => file(`new${i}`)) }, many));
  const then = sessionFromKept(sessionToKeep({ ...NO_SESSION, docs: [file("one")] }, full.docs, full));
  assert.equal(then.docs.length, 1 + SESSION_MOST);
  assert.equal(then.more, SESSION_MOST, "the ones that no longer fit are counted, and stay counted");
  assert.equal((then.docs[1] as { path: string }).path, "E:\\new0", "the newer ones stay");
  // Answered (opened again, or dismissed), the offer is none, and nothing of it is carried.
  assert.equal(sessionFromKept(sessionToKeep({ ...NO_SESSION, docs: [file("c")] }, [], NO_SESSION)).more, 0);
});

test("a store that holds anything else gives no documents, and what does not read is never opened as something else", () => {
  for (const none of [null, "", "  ", JSON.stringify({ v: 1 }), JSON.stringify({ v: 1, tabs: "x" })]) assert.deepEqual(sessionFromKept(none), NO_SESSION);
  // Something was kept and does not read: no document, and it is said (it cannot be named any more).
  for (const bad of ["{", "[]", "7", "null", JSON.stringify({ v: 2, tabs: [] })]) assert.deepEqual(sessionFromKept(bad), { ...NO_SESSION, lost: [UNREAD] });
  const full = (docs: unknown[], more: Record<string, unknown> = {}) => JSON.stringify({ v: 1, tabs: [], full: { v: 2, docs, ...more } });
  const ok = { kind: "table", client: A, folder: false, name: "Item\\Item.SData" };
  const got = sessionFromKept(full([
    ok, { ...ok }, 7, null, { kind: "table", client: A }, { kind: "asset", client: A, name: "a", type: "program" }, { kind: "hologram", path: "x" },
    { kind: "asset", client: A, name: "m.3DC", type: "model", parts: [{ mesh: "a", reader: "item", texture: null, alpha: 0 }, { mesh: 5 }] },
    { kind: "asset", client: A, name: "m.3DC", type: "model", row: { table: "", list: [], row: -1 } },
    { kind: "text", client: A, at: { entry: "" }, hex: 1 }, { kind: "page", page: "admin" }, { kind: "file", path: "x".repeat(1025) },
    { ...ok, name: "b", area: 7, pinned: "yes", front: true, shown: true }, { ...ok, name: "c", area: 3, front: true, shown: true, look: true }, { ...ok, name: "d", area: 3, shown: true, look: true },
  ], { split: 9, down: 0.3, stack: "yes", more: -4, lost: ["said", 5, ""], home: 1 }));
  assert.deepEqual(got.docs, [
    ok,
    { kind: "asset", client: A, folder: false, type: "model", name: "m.3DC" }, // its row did not read: the file's own model
    { ...ok, name: "b", shown: true, front: true },
    { ...ok, name: "c", area: 3, shown: true, look: true }, // one in front, one shown in an area, one look
    { ...ok, name: "d", area: 3 },
  ]);
  assert.deepEqual([got.split, got.down, got.stack, got.more, got.home], [undefined, 0.3, undefined, 0, undefined]);
  assert.deepEqual(got.lost, ["said", "9 documents this version of the studio does not know how to open"]);
  // No more than are kept, however many the store names.
  assert.equal(sessionFromKept(full(Array.from({ length: 300 }, (_, i) => ({ kind: "file", path: `E:\\${i}` })))).docs.length, 48);
});

test("the offer's words", () => {
  assert.equal(sessionWords(kept), "2 clients, 3 tables, 12 other documents, in 4 areas");
  assert.equal(sessionWords({ ...NO_SESSION, docs: [{ kind: "client", path: A, folder: false }, { kind: "table", client: A, folder: false, name: "a" }] }), "1 client, 1 table");
  assert.equal(sessionWords({ ...NO_SESSION, docs: [{ kind: "scene", path: "E:\\a.shmodel" }] }), "1 document");
  assert.equal(clientName(A, false), "ep4");
  assert.equal(clientName(F, true), "unpacked");
  assert.deepEqual(kept.docs.map(sessionName), ["ep4", "Item.SData", "ep6", "Item.SData", "Skill.SData", "a.3DC", "a.3DC", "icon.dds", "Bastard Sword", "1.wld", "notes.txt", "Updater.ini (hex)", "Monster.ini", "NpcQuest beside the server's file", "a.png", "tower.shmodel", "Settings"]);
  // The whole of it says which client, where two hold a file of one name.
  assert.equal(sessionLine(at("table", 0)), `${A}: Item\\Item.SData`);
  assert.equal(sessionLine(at("table", 1)), `${B}: Item\\Item.SData`);
  assert.equal(sessionLine(at("client")), A);
  assert.equal(sessionLine(at("file")), "E:\\work\\Skill.SData");
  assert.equal(sessionLine(at("page")), "Settings");
});

test("a kept file is found again by its place in the client, whatever the case or the slashes", () => {
  assert.equal(isEntry({ name: "Item\\Item.SData" }, "item/item.sdata"), true);
  assert.equal(isEntry({ name: "\\Item\\Item.SData" }, "Item\\Item.SData"), true);
  assert.equal(isEntry({ name: "Item\\ItemEnglish.SData" }, "Item\\Item.SData"), false);
  assert.equal(isEntry({ name: "Old\\Item\\Item.SData" }, "Item\\Item.SData"), false, "a file of the same name in another folder is another file");
});

test("a run that opened nothing leaves the documents of the run before on offer", () => {
  assert.equal(keepNow(NO_SESSION, false), null);
  assert.equal(keepNow(kept, false), kept);
  assert.deepEqual(keepNow(NO_SESSION, true), NO_SESSION, "the last one closed: none to offer");
});

test("where the opened ones stand: their areas, the row, the pins, what each area shows, the one in front", () => {
  const docs: Kept[] = [
    { kind: "client", path: A, folder: false },
    { kind: "table", client: A, folder: false, name: "a", pinned: true, shown: true },
    { kind: "table", client: A, folder: false, name: "b", area: 1, shown: true, front: true },
    { kind: "table", client: A, folder: false, name: "c", area: 2, shown: true },
    { kind: "table", client: A, folder: false, name: "d", area: 3, shown: true },
    { kind: "table", client: A, folder: false, name: "e", area: 3 },
  ];
  const none = docs.map(() => null);
  const all = standing(docs, ["archive:1", "table:1", "table:2", "table:3", "table:4", "table:5"], () => true);
  assert.deepEqual(all, { areas: [{ at: 1, insert: false, keys: ["table:2"] }, { at: 2, insert: false, keys: ["table:3"] }, { at: 3, insert: false, keys: ["table:4", "table:5"] }], shown: ["table:2", "table:1", "table:3", "table:4"], front: "table:2", order: ["archive:1", "table:1", "table:2", "table:3", "table:4", "table:5"], pinned: ["table:1"], left: none });
  // What did not open leaves no hole: the areas after it stand one nearer, and nothing is in front for it. What
  // stayed closed remembers where its area goes: a new one at 1, a new one at 2 (before the one that is there now).
  const some = standing(docs, ["archive:1", "table:1", null, null, "table:4", "table:5"], () => true);
  assert.deepEqual(some, { areas: [{ at: 1, insert: false, keys: ["table:4", "table:5"] }], shown: ["table:1", "table:4"], front: null, order: ["archive:1", "table:1", "table:4", "table:5"], pinned: ["table:1"], left: [null, null, { slot: 1, own: true }, { slot: 1, own: true }, null, null] });
  // One of an area's documents stayed closed: its area is there, and it goes into it.
  assert.deepEqual(standing(docs, ["archive:1", "table:1", "table:2", null, "table:4", null], () => true).left, [null, null, null, { slot: 2, own: true }, null, { slot: 2 }]);
  // A tab that never leaves the first area (a map, a page) stays there.
  assert.deepEqual(standing(docs, ["archive:1", "table:1", "table:2", "table:3", "table:4", "table:5"], (k) => k !== "table:3").areas.map((x) => [x.at, x.keys]), [[1, ["table:2"]], [2, ["table:4", "table:5"]]]);
  // Two documents answered by one tab: it stands where the first stood.
  assert.deepEqual(standing(docs, ["archive:1", "table:1", "table:1", null, null, null], () => true).order, ["archive:1", "table:1"]);
});

test("tried again, what stayed closed goes back between the others: its area, not another one's", () => {
  // Areas 1 and 3 stayed closed the first time (the window then had one more area: what was area 2).
  const again: Kept[] = [
    { kind: "table", client: B, folder: false, name: "b", area: 1, shown: true, slot: 1, own: true, nth: 1, why: "x" },
    { kind: "table", client: B, folder: false, name: "d", area: 3, slot: 2, own: true, nth: 3, why: "x" },
    { kind: "table", client: B, folder: false, name: "e", area: 3, slot: 2, own: true, nth: 4, why: "x" },
  ];
  // All open: a new area at 1, and a new one at 3, the old area standing between them.
  assert.deepEqual(standing(again, ["t:b", "t:d", "t:e"], () => true).areas, [{ at: 1, insert: true, keys: ["t:b"] }, { at: 3, insert: true, keys: ["t:d", "t:e"] }]);
  // The first still closed: the other's area goes in at 2, after the old one; the first still goes in at 1.
  const half = standing(again, [null, "t:d", null], () => true);
  assert.deepEqual(half.areas, [{ at: 2, insert: true, keys: ["t:d"] }]);
  assert.deepEqual(half.left, [{ slot: 1, own: true }, null, { slot: 2 }]);
  // Read back at the next start, they stand in the numbers of the open ones: the open area becomes the middle one.
  const open: Kept[] = [{ kind: "table", client: A, folder: false, name: "a" }, { kind: "table", client: A, folder: false, name: "c", area: 1, shown: true }];
  assert.deepEqual(sessionFromKept(sessionToKeep({ ...NO_SESSION, docs: open }, again)).docs.map((d) => [(d as { name: string }).name, d.area ?? 0]), [["a", 0], ["b", 1], ["c", 2], ["d", 3], ["e", 3]]);
  // One whose area is there goes into it.
  const into: Kept[] = [{ kind: "table", client: B, folder: false, name: "z", area: 3, slot: 1, nth: 2, why: "x" }];
  assert.deepEqual(sessionFromKept(sessionToKeep({ ...NO_SESSION, docs: open }, into)).docs.map((d) => [(d as { name: string }).name, d.area ?? 0, d.slot, d.own]), [["a", 0, undefined, undefined], ["c", 1, undefined, undefined], ["z", 1, undefined, undefined]]);
});

test("Home offers them; nothing opens by itself; each opens from its own client; what does not open stays on offer", () => {
  const store = read("src/stores/app.ts");
  assert.match(store, /lastSession: sessionFromKept\(keptSession\(\)\),/);
  assert.match(store, /const keep = keepNow\(open, everOpened\);/);
  assert.match(store, /if \(sessionHeld\) return;/, "nothing is written over the run before while it is being opened again");
  assert.match(store, /const rest = s\.lastSession\.docs;/, "what is still on offer is kept beside what is open");
  assert.match(store, /keepSession\(rest\.length > 0 && !own \? \{ \.\.\.keep, [^;]+ \} : keep, rest, s\.lastSession\);/, "and what that offer said is not in its list");
  assert.match(store, /localStorage\.setItem\(SESSION_KEPT, text\);\n    sessionKept = text;\n  \} catch \(e\) \{[^}]*toast\("warn", `What is open could not be kept for the next start: /, "a list that could not be kept is said, and tried again");
  const welcome = read("src/features/Welcome.tsx");
  assert.match(welcome, /<SessionOffer \/>/);
  assert.match(welcome, /<TablesKeptOffer \/>\n\s*<SceneKeptOffer \/>/, "the offers of work kept from a run that ended badly stand as they did");
  const offer = read("src/features/workspace/SessionOffer.tsx");
  assert.match(offer, /import\("\.\.\/session\/restore"\)/, "the code that opens loads on the press");
  assert.match(offer, /dismissSession\(\)/);
  assert.match(offer, /\{left \? "Try again" : "Reopen"\}/);
  assert.match(offer, /Cannot come back: \{line\}/);
  assert.doesNotMatch(read("src/App.tsx"), /restoreWorkspace|session\/restore/, "never at startup");
  const restore = read("src/features/session/restore.ts");
  assert.match(restore, /const id = clients\.get\(home\.toLowerCase\(\)\);\n  if \(id === undefined\) throw new Error\("its client was not opened"\);/, "no other client answers for it");
  assert.match(restore, /const row = rows\.find\(\(r\) => isEntry\(r, name\)\);/);
  assert.match(restore, /throw new Error\("its client no longer has this file"\);/);
  assert.match(restore, /holdSession\(true\);/);
  assert.match(restore, /\} finally \{\n[^}]*const left = docs\.flatMap\(\(d, i\) => \{\n      if \(keys\[i\] !== null\) return \[\];/, "cut off or stopped, what was not reached stays on offer");
  assert.match(restore, /useApp\.setState\(\{ reopening: null, lastSession: left\.length \? \{ \.\.\.NO_SESSION, docs: left, [^;]+ \} : NO_SESSION \}\);\n    holdSession\(false\);/);
  assert.match(restore, /if \(running\) return null;\n  running = true;\n  try \{\n    return await reopenAll\(session\);\n  \} finally \{\n    running = false;/, "one reopening at a time");
  assert.match(offer, /if \(useApp\.getState\(\)\.reopening\) return;\n    useApp\.setState\(\{ reopening: /, "a second press starts nothing");
  assert.match(restore, /if \(tab && behind\.ours\?\.\(tab, s\)\) \{\n    behind\.took = tab\.key;\n    if \(s\.tabs\.some\(\(t\) => t\.key === behind!\.stay\)\) useApp\.setState\(\{ activeTab: behind\.stay \}\);\n    return;\n  \}\n  behind\.stay = s\.activeTab;/, "the one being opened stays behind the tab the user is on, where Stop is; a tab the user opens or chooses meanwhile is theirs");
  assert.match(restore, /s\.tables\[t\.tableId!\]\?\.archiveId === id && s\.tables\[t\.tableId!\]\?\.entry === entry;/, "a table is known as the one being opened by its client and its place in it");
  assert.match(restore, /stand\(session, [^\n]+, was, showed, stay !== from \? stay : null\);/, "a tab the user went to meanwhile stays in front at the end");
  assert.match(restore, /const front = chose \?\? to\.front \?\? /);
  assert.match(restore, /const seen = to\.shown\.filter\(\(k\) => k !== state\(\)\.activeTab && [^\n]+\n  if \(seen\.length > 0\) useApp\.setState\(\(s\) => \(\{ recent: \[\.\.\.s\.recent\.slice\(0, 1\), \.\.\.seen, /, "what the first area showed is shown there again when a later try brings the other areas back");
  assert.match(restore, /reopening: \{ done: 0, of: docs\.length, name: "", stop: s\.reopening\?\.stop \?\? false \}/, "a Stop pressed while the opener loads holds");
  assert.match(restore, /keys\[i\] = `archive:\$\{id\}`;\n      done\+\+;/, "a client that opened is not said as still closed when the rest is stopped");
  assert.match(offer, /const closed = docs\.filter\(\(d\) => d\.why\);\n  const left = docs\.length > 0 && closed\.length === docs\.length;/);
  assert.match(offer, /\{!busy && closed\.length > 0 && \(\n\s*<ul [^>]*aria-label="Documents that did not open">\n\s*\{reasons\(closed\)/, "the ones that stayed closed say why, beside ones not asked for yet too");
  assert.match(restore, /const off = useApp\.subscribe\(keepBehind\);/);
  assert.match(restore, /doc\.look === true && !state\(\)\.tabs\.some\(\(t\) => t\.preview\)/, "a look of this run is not replaced");
  assert.match(restore, /sameParts\(t\.parts, parts\)/, "a row that draws other parts now is not drawn in the model's place");
  // The opener of the builds before is gone (owner, 2026-12-25): the one here finds a table by the same rule.
  assert.match(restore, /rows\.find\(\(r\) => isEntry\(r, name\)\)/);
});
