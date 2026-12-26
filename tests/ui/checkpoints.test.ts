// Checkpoints (src/features/checkpoints): the open tables kept under one name and put back together. What a
// checkpoint is of, what a tick may be on, what is said before and after, and that the page changes a table only
// through the History's own backend calls.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { checkpointSaid, checkpointsOf, confirmSaid, decisionOf, doneSaid, FILTERS, holdsSaid, inFilter, keptAtFirst, leftOut, partId, readyTicks, recoveryNote, RECOVERY_MOST_MB, standing, tickOne, type Decision, type OpenTable, type Part } from "../../src/features/checkpoints/rules.ts";
import type { Kept } from "../../src/features/history/api.ts";

const table = (tableId: number, over: Partial<OpenTable> = {}): OpenTable => ({ tableId, key: `table:${tableId}`, title: `Client · T${tableId}.SData`, client: 1, dirty: false, unsaved: 0, revision: 1, locked: null, ...over });
const kept = (file: string, name: string, at: number, over: Partial<Kept> = {}): Kept => ({ file, name, at, size: 2048, unsaved: 0, auto: false, problem: null, ...over });

test("a checkpoint is every snapshot of its name among the open tables, the newest checkpoint first", () => {
  const open = [table(1), table(2, { client: 2 }), table(3, { client: null })];
  const all = checkpointsOf(open, {
    1: [kept("b.snap", "Summer", 200), kept("a.snap", "Spring", 100), kept("auto.snap", "Before “Summer” was put back", 250, { auto: true })],
    2: [kept("c.snap", "Summer", 210), kept("bad.snap", "bad.snap", 0, { problem: "It is cut short" })],
    3: [kept("d.snap", "Summer", 190)],
  });
  assert.deepEqual(all.map((c) => [c.name, c.at, c.parts.map((p) => p.id)]), [
    ["Summer", 210, ["1:b.snap", "2:c.snap", "3:d.snap"]],
    ["Spring", 100, ["1:a.snap"]],
  ]);
  assert.equal(checkpointSaid(all[0]!), "3 tables · 2 clients · files of their own");
  assert.equal(checkpointSaid(all[1]!), "1 table · 1 client");
  // What the studio kept by itself and what does not read are not checkpoints: they are counted and left where they are.
  assert.deepEqual(leftOut(open, { 1: [kept("auto.snap", "x", 1, { auto: true })], 2: [kept("bad.snap", "bad.snap", 0, { problem: "cut" })] }), { auto: 1, unread: 1 });
  assert.equal(partId(7, "x.snap"), "7:x.snap");
});

test("a table with two snapshots of one name lists both, the newer first, and takes one tick at a time", () => {
  const open = [table(1), table(2)];
  const [c] = checkpointsOf(open, { 1: [kept("old.snap", "Pass", 100), kept("new.snap", "Pass", 300)], 2: [kept("two.snap", "Pass", 200)] });
  assert.deepEqual(c!.parts.map((p) => p.id), ["1:new.snap", "1:old.snap", "2:two.snap"]);
  let ticked = tickOne(new Set(), c!.parts, "1:new.snap", true);
  ticked = tickOne(ticked, c!.parts, "2:two.snap", true);
  ticked = tickOne(ticked, c!.parts, "1:old.snap", true);
  assert.deepEqual([...ticked].sort(), ["1:old.snap", "2:two.snap"], "the table's other snapshot lost its tick");
  assert.deepEqual([...tickOne(ticked, c!.parts, "2:two.snap", false)], ["1:old.snap"]);
  assert.deepEqual([...tickOne(ticked, c!.parts, "9:none.snap", true)].sort(), ["1:old.snap", "2:two.snap"], "a part that is not listed takes no tick");
  // "Tick the ready ones": of each table its newest snapshot that would change something.
  const ready = (): Decision => "ready";
  assert.deepEqual([...readyTicks(c!.parts, ready)], ["1:new.snap", "2:two.snap"]);
  assert.deepEqual([...readyTicks(c!.parts, (p) => (p.id === "1:new.snap" ? "same" : "ready"))], ["1:old.snap", "2:two.snap"]);
});

test("what is decided of a table: ready, the same as now, read-only, or not read", () => {
  const part = (over: Partial<OpenTable> = {}): Part => ({ id: "1:a.snap", table: table(1, over), kept: kept("a.snap", "Pass", 1) });
  assert.equal(decisionOf(part(), undefined), "reading");
  assert.equal(decisionOf(part(), { error: "The snapshot is of another table." }), "failed");
  assert.equal(decisionOf(part(), { differs: [], revision: 4 }), "same");
  assert.equal(decisionOf(part(), { differs: [{ field: "items", now: 2, then: 3 }], revision: 4 }), "ready");
  assert.equal(decisionOf(part({ locked: "It is read-only." }), { differs: [{ field: "items", now: 2, then: 3 }], revision: 4 }), "locked");
  assert.equal(decisionOf(part({ locked: "It is read-only." }), { differs: [], revision: 4 }), "same", "nothing to put back needs no warning");
  assert.deepEqual(FILTERS.map((f) => f.id), ["all", "ready", "attention", "same"]);
  assert.deepEqual((["reading", "ready", "same", "locked", "failed"] as Decision[]).map((d) => inFilter(d, "attention")), [false, false, false, true, true]);
  assert.ok(inFilter("reading", "all") && !inFilter("reading", "ready") && inFilter("same", "same"));
  // A tick stands only while its part is still listed and still ready: only those are put back.
  const parts = [part(), { ...part(), id: "2:b.snap", table: table(2) }];
  assert.deepEqual(standing(new Set(["1:a.snap", "2:b.snap", "3:gone.snap"]), parts, (p) => (p.id === "1:a.snap" ? "ready" : "same")).map((p) => p.id), ["1:a.snap"]);
});

test("what is said before a checkpoint is put back, and after each call", () => {
  assert.equal(confirmSaid(1), "1 table is changed, each as one change of its table that one Undo takes back. Nothing is saved by it and nothing is written to a client. Each table as it is now is kept as a snapshot first.");
  assert.match(confirmSaid(3), /^3 tables are changed/);
  assert.equal(doneSaid("kept", "Summer", [{ title: "A", error: null }, { title: "B", error: null }]), "2 tables kept as “Summer”.");
  assert.equal(doneSaid("put back", "Summer", [{ title: "A", error: null }]), "1 table put back from “Summer”.");
  assert.equal(doneSaid("put back", "Summer", [{ title: "A", error: null }, { title: "B", error: "The table changed since it was looked at. Nothing was changed." }]), "1 of 2 tables put back. Not put back: B (The table changed since it was looked at. Nothing was changed.)");
  assert.equal(doneSaid("removed", "Summer", [{ title: "A", error: "It is in use" }]), "0 of 1 table removed. Not removed: A (It is in use)");
  // A put-back is a step as large as its table: what that does to crash recovery is said before large ones.
  assert.equal(recoveryNote(2 << 20), null);
  assert.match(recoveryNote(18 << 20)!, /^A large table is among them\. Crash recovery holds 64 MiB of a table's steps since its last save.*Saving the table starts it again\.$/);
  assert.match(readFileSync("src-tauri/src/table_journal.rs", "utf8"), new RegExp(`const MOST: u64 = ${RECOVERY_MOST_MB} << 20;`), "the same limit on both sides");
});

test("a new checkpoint is of the tables that hold unsaved changes at first, and says what each holds", () => {
  const open = [table(1), table(2, { dirty: true, unsaved: 2 }), table(3, { dirty: true, unsaved: null })];
  assert.deepEqual(keptAtFirst(open), [2, 3]);
  assert.deepEqual(open.map(holdsSaid), ["as saved", "2 unsaved changes", "unsaved changes"]);
  assert.equal(holdsSaid(table(4, { dirty: true, unsaved: 1 })), "1 unsaved change");
});

test("the page is a window of its own that changes a table only by the History's put-back and the table's own Undo", () => {
  const layer = readFileSync("src/features/checkpoints/CheckpointsLayer.tsx", "utf8");
  assert.match(layer, /role="dialog" aria-modal="true" aria-label="Checkpoints" data-checkpoints className="fixed inset-x-0 top-12 bottom-0 z-40/);
  // Nothing but the five calls of the History: no save, no write to a client.
  assert.deepEqual([...new Set([...layer.matchAll(/historyApi\.(\w+)\(/g)].map((m) => m[1]))].sort(), ["keep", "list", "look", "remove", "restore"]);
  assert.doesNotMatch(layer, /\bapi\.|saveTable|editApi|invoke\(|askShell/, "no call of the table api, no save, no change list");
  assert.equal([...layer.matchAll(/setTableState\(/g)].length, 1, "a table's state is taken in one place, from what a put-back or an Undo answered");
  // A table is put back at the revision it was looked at: one that changed since is refused by the backend.
  assert.match(layer, /historyApi\.restore\(p\.table\.tableId, p\.kept\.file, looked\.revision\)/);
  assert.match(layer, /for \(const p of ready\) \{/, "only the ticks that still stand are put back, one after the other");
  assert.match(layer, /const ready = standing\(ticked, parts, decision\);/);
  // Putting back is asked first, and removing is asked first with the way out in front.
  assert.match(layer, /onClick=\{\(\) => setSide\("confirm"\)\}/);
  assert.match(layer, /<Button tone="ghost" autoFocus onClick=\{\(\) => setRemoving\(false\)\}>Keep it<\/Button>\s+<Button tone="danger" disabled=\{busy\} data-remove-checkpoint onClick=\{\(\) => void remove\(\)\}>Remove it for good<\/Button>/);
  // The limit is each table's own: many small tables are no large one.
  assert.match(layer, /\{recoveryNote\(Math\.max\(0, \.\.\.ready\.map\(\(p\) => p\.kept\.size\)\)\) && <p className="text-xs text-warn">/);
  // The one other change of a table is the table's own Undo, and only while its last step is still the put-back.
  assert.deepEqual([...layer.matchAll(/stepGroup\("(\w+)", r\.tableId\)/g)].map((m) => m[1]), ["Undo"]);
  assert.match(layer, /const stillLast = \(r: Result\): boolean => useApp\.getState\(\)\.tables\[r\.tableId\]\?\.state\.revision === r\.revision;/);
  assert.match(layer, /if \(!stillLast\(r\)\) return void setProblem\(/);
  assert.match(layer, /revision: r\.state\.revision, undone: false \}/);
  // One call at a time, also across a page closed and opened again: the flag is the store's, not the page's.
  assert.match(layer, /const busy = useCheckpointsAsk\(\(s\) => s\.working\);/);
  assert.match(layer, /if \(useCheckpointsAsk\.getState\(\)\.working\) return;\s+useCheckpointsAsk\.setState\(\{ working: true \}\);\s+try \{\s+await work\(\);\s+\} finally \{\s+useCheckpointsAsk\.setState\(\{ working: false \}\);/);
  assert.equal([...layer.matchAll(/=>\s+run\(async \(\) => \{/g)].length, 4, "keeping, putting back, taking back and removing all go through it");
  assert.match(readFileSync("src/features/checkpoints/ask.ts", "utf8"), /create<\{ open: boolean; working: boolean \}>\(\(\) => \(\{ open: false, working: false \}\)\)/);
  // While a call runs the page stays on what the call is of, and looks at nothing.
  assert.match(layer, /const show = \(to: string \| null\) => \{\s+if \(useCheckpointsAsk\.getState\(\)\.working\) return;/);
  assert.match(layer, /<Button icon=\{Plus\} disabled=\{busy\}/);
  assert.match(layer, /<button key=\{c\.name\} type="button" disabled=\{busy\}/);
  assert.match(layer, /useEffect\(\(\) => \{\s+if \(busy\) return;\s+let off = false;\s+setLooks\(\{\}\);/);
  assert.match(layer, /const partsKey = partsNow\.current\.map\(\(p\) => `\$\{p\.id\}@\$\{p\.table\.revision\}`\)\.join\(","\);/, "a table that changed is looked at again");
  // What a call did is said where the user is, when the page was left while it ran: four calls, four ways out.
  assert.equal([...layer.matchAll(/if \(!alive\.current\) return void sayOutside\(/g)].length, 5);
  // Of two reads of the lists the later one counts.
  assert.match(layer, /if \(!alive\.current \|\| mine !== reads\.current\) return;/);
  // Escape answers the question asked before it closes the page.
  assert.match(layer, /useCheckpointsAsk\.getState\(\)\.working \? close\(\) : asked\.current === "remove" \? setRemoving\(false\) : asked\.current === "confirm" \? setSide\("detail"\) : close\(\)/, "while a call runs nothing is left to cancel");
  assert.match(layer, /useFocusTrap\(box, escape\);/);
  // What was confirmed and finished after the page was left is still said.
  assert.match(layer, /alive\.current = true;[^\n]*\n\s+return \(\) => void \(alive\.current = false\);/, "left is known; a development build mounts twice");
  assert.match(layer, /if \(off\) return;\s+setLooks\(\(m\) => \(\{ \.\.\.m, \[p\.id\]: looked \}\)\);/, "a look that was overtaken sets nothing");
  assert.match(layer, /useEffect\(\(\) => void readLists\(\), \[ids, busy, readLists\]\);/, "read as the page opens, also while an earlier page's call runs, and again when it ended");
  assert.match(layer, /\{busy && <p role="status" data-working /);
  assert.match(layer, /for \(const p of current\.parts\) outcomes\.push\(\{ title: p\.table\.title, error: await historyApi\.remove\(p\.table\.tableId, p\.kept\.file\)/, "only the snapshots of the checkpoint shown are removed");
  // It gives way to a tab that is chosen, as the change centre does.
  assert.match(layer, /s\.activeTab !== was\.activeTab && close\(\)/);
  assert.match(layer, /const MOST = 40;/);
  assert.match(readFileSync("src-tauri/src/table_history.rs", "utf8"), /pub\(crate\) const MOST: usize = 40;/, "the same limit on both sides");
});

test("Checkpoints is a command of the Edit menu, and it and the change centre give way to each other", async () => {
  const { COMMANDS } = await import("../../src/features/commandRules.ts");
  const c = COMMANDS.find((x) => x.id === "review.checkpoints")!;
  assert.equal(c.menu, "Edit");
  assert.equal(c.why({} as Parameters<typeof c.why>[0]), null, "with no table open the page itself says what to do");
  assert.ok(c.synonyms.includes("checkpoint") && c.synonyms.includes("restore"));
  const commands = readFileSync("src/features/commands.ts", "utf8");
  assert.match(commands, /"review\.checkpoints": askCheckpoints,/);
  // Each page closes the other, however the change centre was asked for: seen on the stores themselves.
  const { askCheckpoints, useCheckpointsAsk } = await import("../../src/features/checkpoints/ask.ts");
  const { askReviewAll, useReviewAllAsk } = await import("../../src/features/reviewAll/ask.ts");
  askReviewAll();
  askCheckpoints();
  assert.deepEqual([useReviewAllAsk.getState().open, useCheckpointsAsk.getState().open], [false, true]);
  askReviewAll();
  assert.deepEqual([useReviewAllAsk.getState().open, useCheckpointsAsk.getState().open], [true, false]);
  useReviewAllAsk.setState({ open: false });
  assert.match(readFileSync("src/features/reviewAll/ReviewAllLayer.tsx", "utf8"), /runCommand\("review\.checkpoints"\)\}>Checkpoints<\/Button>/);
  assert.match(readFileSync("src/features/checkpoints/CheckpointsLayer.tsx", "utf8"), /runCommand\("review\.all"\)\}>Change centre<\/Button>/);
  assert.match(readFileSync("src/App.tsx", "utf8"), /\{checkpointsAsked && \(\s+<Suspense fallback=\{null\}>\s+<CheckpointsLayer \/>/);
});
