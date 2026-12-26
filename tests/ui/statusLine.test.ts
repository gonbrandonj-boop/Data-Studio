// The status line's indicators of the client in front (src/components/statusRules.ts): what is known is said, what is
// not known or not read yet is said as that, and what can be written stays in a narrow window.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { indicators, recovery, type StatusFacts } from "../../src/components/statusRules.ts";

const read = (path: string) => readFileSync(path, "utf8");
const client = { name: "ep4copy", path: "D:\\clients\\ep4\\data.sah", profile: "Episodes 4 to 6", version: 0 };
const connection = (state: "offline" | "readOnly" | "writing") => ({ engine: "sqlServer" as const, host: "h", port: 1433, database: "PS_GameDefs", user: "", state });
const facts = (more: Partial<StatusFacts> = {}): StatusFacts => ({ client, setup: { server: null, connections: [] }, live: true, unsaved: 0, ...more });
const by = (list: ReturnType<typeof indicators>, id: string) => list.find((i) => i.id === id)!;

test("without a client in front the line says only what is not saved", () => {
  assert.deepEqual(indicators(facts({ client: null })), []);
  const one = indicators(facts({ client: null, unsaved: 2 }));
  assert.deepEqual(one.map((i) => [i.id, i.text, i.keep, i.go]), [["unsaved", "2 unsaved", true, "changes"]]);
});

test("a client in front: itself, its profile, its server folder, its databases and the live guard, in that order", () => {
  const list = indicators(facts());
  assert.deepEqual(list.map((i) => i.id), ["client", "profile", "server", "database", "guard"]);
  assert.deepEqual(list.map((i) => i.text), ["ep4copy", "Episodes 4 to 6", "No server folder", "No database", "Live guard on"]);
  assert.deepEqual(list.map((i) => i.go), ["client", "profile", "server", "databases", "server"]);
  assert.ok(list.every((i) => i.title.length > 20), "each has its explanation");
  assert.ok(list.every((i) => !i.keep), "nothing here can be written or lost: all may give way in a narrow window");
});

test("a profile that is not known is said, never taken for a neighbour's", () => {
  const profile = by(indicators(facts({ client: { ...client, profile: null, version: 7 } })), "profile");
  assert.equal(profile.text, "Profile not known");
  assert.equal(profile.tone, "warn");
  assert.equal(profile.keep, true);
  assert.match(profile.title, /\(7\) is one no known client has/);
  assert.match(profile.title, /are not written/);
});

test("what has not been read is not shown as absent", () => {
  const list = indicators(facts({ setup: undefined, live: undefined }));
  assert.deepEqual([by(list, "server").text, by(list, "server").tone], ["Server: not read yet", "unknown"]);
  assert.deepEqual([by(list, "database").text, by(list, "database").tone], ["Database: not read yet", "unknown"]);
  assert.deepEqual([by(list, "guard").text, by(list, "guard").tone], ["Live guard: checking", "unknown"]);
  const failed = by(indicators(facts({ live: null })), "guard");
  assert.deepEqual([failed.text, failed.tone, failed.keep], ["Live guard: not known", "warn", true]);
});

test("the server folder: linked, or linked and gone", () => {
  const linked = by(indicators(facts({ setup: { server: { path: "D:\\server\\Data", name: "Data", gone: null }, connections: [] } })), "server");
  assert.deepEqual([linked.text, linked.tone], ["Server: Data", "ok"]);
  const gone = by(indicators(facts({ setup: { server: { path: "D:\\server\\Data", name: "Data", gone: "the folder is not there" }, connections: [] } })), "server");
  assert.deepEqual([gone.text, gone.tone], ["Server folder missing", "warn"]);
  assert.match(gone.title, /the folder is not there/);
});

test("a database that can be written to, and a live guard switched off, never give way", () => {
  const setup = (...states: ("offline" | "readOnly" | "writing")[]) => ({ server: null, connections: states.map(connection) });
  const db = (...states: ("offline" | "readOnly" | "writing")[]) => by(indicators(facts({ setup: setup(...states) })), "database");
  assert.deepEqual([db("offline", "offline").text, db("offline").keep], ["Database: offline", false]);
  assert.deepEqual([db("offline", "readOnly").text, db("readOnly").tone, db("readOnly").keep], ["Database: read only", "ok", false]);
  assert.deepEqual([db("readOnly", "writing").text, db("writing").tone, db("writing").keep], ["Database: WRITING", "risk", true]);
  assert.equal(db("writing", "writing").text, "Database: WRITING (2)");
  const off = by(indicators(facts({ live: false })), "guard");
  assert.deepEqual([off.text, off.tone, off.keep], ["Live guard OFF", "risk", true]);
});

test("the status line draws them as buttons that go somewhere, and hides only those that may give way", () => {
  const shell = read("src/components/Shell.tsx");
  // `waiting` joined them with Direction D v31: what is saved in a client's change list and not yet in the client
  // (tests/ui/waiting.test.ts).
  assert.match(shell, /indicators\(\{ client, setup, live, unsaved, waiting, table, recovery \}\)/);
  assert.match(shell, /!i\.keep && "max-\[1279px\]:hidden"/, "write risk stays at every width");
  assert.match(shell, /title=\{i\.title\}/);
  assert.match(shell, /useRootAsk\.setState\(\{ asked: \{ id, root: go === "databases" \? "databases" : "server" \} \}\)/);
  assert.match(shell, /setDrawer\(\{ open: true, tab: go === "changes" \? "changes" : "properties" \}\)/);
  // A press always shows something: the drawer's subject comes to the front first, and no room is said.
  assert.match(shell, /if \(!hasDetails\(s, front\)\) \{\s+const first = unsavedTabs\(s\)\.find\(\(t\) => hasDetails\(s, t\)\);/);
  assert.match(shell, /if \(areasOn\(shownAll\(now\.tabs, now\.activeTab, now\.layout, aloneTabs\(now\.tabs, now\.tables, now\.narrow\)\)\) > 1 && !now\.roomy\) now\.toast\("warn", NO_ROOM\);/);
  // A tone is never colour alone: each has its own mark.
  assert.match(shell, /const TONE_MARK: Record<Tone, LucideIcon \| null>/);
  // The guard is noted wherever the preference is read or set.
  assert.equal(read("src/features/legacy/ServerTree.tsx").match(/noteLiveGuard\(/g)?.length, 3);
  assert.match(read("src/App.tsx"), /noteLiveGuard\(/);
  assert.match(read("src/features/legacy/LegacyHome.tsx"), /useRootAsk\.setState\(\{ asked: null \}\);\s*show\(rootAsked\);/);
});

test("the table in front says where a save of it writes, before anything is saved", () => {
  const table = { title: "Item.SData", file: null, editable: true, why: null };
  const inClient = by(indicators(facts({ table })), "target");
  assert.equal(inClient.text, "Save goes to ep4copy's change list");
  assert.equal(inClient.keep, true, "it stays in a narrow window");
  assert.match(inClient.title, /keeps Item\.SData in the change list of ep4copy\. The client's own files are written only by Save on the client\./);
  assert.match(inClient.title, /sends nothing before you say so/);
  assert.deepEqual(indicators(facts({ table, unsaved: 1 })).map((i) => i.id), ["client", "profile", "server", "database", "guard", "target", "unsaved"]);
  // A table of a file on the disk, with no client in front: the file is named, with its whole path in the explanation.
  const file = indicators(facts({ client: null, table: { ...table, file: "D:\\work\\out\\Item.SData" } }));
  assert.deepEqual(file.map((i) => [i.id, i.text, i.tone, i.keep]), [["target", "Save writes Item.SData", "warn", true]]);
  assert.match(file[0]!.title, /over the file on your disk: D:\\work\\out\\Item\.SData$/);
  // One that takes no edits says so, with the reason, and that a save writes nothing.
  const closed = by(indicators(facts({ table: { ...table, editable: false, why: "data.spk opens to read only" } })), "target");
  assert.deepEqual([closed.text, closed.tone, closed.keep], ["Read only", "plain", false]);
  assert.match(closed.title, /takes no edits here: data\.spk opens to read only\. A save of it writes nothing\./);
  // No table in front, or a map's tab: nothing is said of a save.
  assert.ok(!indicators(facts()).some((i) => i.id === "target"));
  assert.ok(!indicators(facts({ table: null })).some((i) => i.id === "target"));
  const shell = read("src/components/Shell.tsx");
  assert.match(shell, /return info && !isMapTab\(tab!, s\.tables\) \? info : undefined;/);
  // `waiting` joined them with Direction D v31: what is saved in a client's change list and not yet in the client
  // (tests/ui/waiting.test.ts).
  assert.match(shell, /indicators\(\{ client, setup, live, unsaved, waiting, table, recovery \}\)/);
});

test("Recovery: on while every unsaved edit of a client's table is in its journal, and said plainly where one is not", () => {
  assert.equal(recovery({ kept: 0, trouble: [], unkept: [] }), null, "no table holds unsaved edits: nothing to say");
  const on = recovery({ kept: 2, trouble: [], unkept: [] })!;
  assert.deepEqual([on.id, on.text, on.tone, on.keep, on.go, on.tab], ["recovery", "Recovery on", "ok", false, "recovery", undefined]);
  assert.match(on.title, /unsaved edits of 2 open tables are written to this PC as they are made/);
  // A journal that cannot be written: the table is named with its own reason, and a press goes to it.
  const off = recovery({ kept: 1, trouble: [{ title: "Aurora · Item.SData", why: "The disk is full.", tab: "t7" }], unkept: [] })!;
  assert.deepEqual([off.text, off.tone, off.keep, off.tab], ["Recovery off: 1 table", "risk", true, "t7"]);
  assert.match(off.title, /Aurora · Item\.SData are not being kept against a crash: The disk is full\. The edits are in the table and a save writes them/);
  // A table of a file on the disk has no journal: said, never "on".
  const file = recovery({ kept: 3, trouble: [], unkept: [{ title: "Cash.SData", tab: "t9" }] })!;
  assert.deepEqual([file.text, file.tone, file.keep, file.tab], ["No recovery: 1 file", "warn", true, "t9"]);
  assert.match(file.title, /Cash\.SData is a table opened from a file on your disk: such a table has no crash recovery/);
  assert.equal(recovery({ kept: 0, trouble: [{ title: "A", why: "x.", tab: "1" }, { title: "B", why: "y.", tab: "2" }], unkept: [{ title: "C", tab: "3" }] })!.text, "Recovery off: 2 tables");
  // In the line it stands after the unsaved work, before what waits in a change list.
  const line = indicators({ client: null, setup: undefined, live: undefined, unsaved: 1, waiting: 2, recovery: { kept: 1, trouble: [], unkept: [] } }).map((i) => i.id);
  assert.deepEqual(line, ["unsaved", "recovery", "waiting"]);
  const shell = readFileSync("src/components/Shell.tsx", "utf8");
  assert.match(shell, /return info\?\.state\.dirty \? \[\[t\.key, t\.title, info\.archiveId === 0, info\.state\.stepsTrouble \?\? null\]\] : \[\];/, "of the tables that hold unsaved edits: a file's has no journal");
  assert.match(shell, /if \(go === "recovery"\) return void \(tab && s\.tabs\.some\(\(t\) => t\.key === tab\) \? s\.activate\(tab\) : runCommand\("review\.checkpoints"\)\);/);
});
