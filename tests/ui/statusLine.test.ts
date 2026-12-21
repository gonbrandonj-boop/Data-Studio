// The status line's indicators of the client in front (src/components/statusRules.ts): what is known is said, what is
// not known or not read yet is said as that, and what can be written stays in a narrow window.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { indicators, type StatusFacts } from "../../src/components/statusRules.ts";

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
  assert.match(shell, /indicators\(\{ client, setup, live, unsaved \}\)/);
  assert.match(shell, /!i\.keep && "max-\[1279px\]:hidden"/, "write risk stays at every width");
  assert.match(shell, /title=\{i\.title\}/);
  assert.match(shell, /useRootAsk\.setState\(\{ asked: \{ id, root: go === "databases" \? "databases" : "server" \} \}\)/);
  assert.match(shell, /setDrawer\(\{ open: true, tab: go === "changes" \? "changes" : "properties" \}\)/);
  // A press always shows something: the drawer's subject comes to the front first, and no room is said.
  assert.match(shell, /if \(!hasDetails\(s, front\)\) \{\s+const first = unsavedTabs\(s\)\.find\(\(t\) => hasDetails\(s, t\)\);/);
  assert.match(shell, /\[1\] !== null && !now\.roomy\) now\.toast\("warn", NO_ROOM\);/);
  // A tone is never colour alone: each has its own mark.
  assert.match(shell, /const TONE_MARK: Record<Tone, LucideIcon \| null>/);
  // The guard is noted wherever the preference is read or set.
  assert.equal(read("src/features/legacy/ServerTree.tsx").match(/noteLiveGuard\(/g)?.length, 3);
  assert.match(read("src/App.tsx"), /noteLiveGuard\(/);
  assert.match(read("src/features/legacy/LegacyHome.tsx"), /useRootAsk\.setState\(\{ asked: null \}\);\s*show\(rootAsked\);/);
});
