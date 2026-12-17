// The game's picture shows the old-client page's edits. The tab's edit list goes to the view tool
// as Save would stage it, 400 ms after its last change and only to the page's own start; a reload shows the studio's
// picture until the game's is there again; the page says what the game draws and why edits are not drawn. The rules are
// run; the hook and the page reach React, three.js and Tauri, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { GameViewEdits, GameViewState } from "../../src/lib/api.ts";
import type { MapOp } from "../../src/lib/legacy/mapEditApi.ts";
import * as gv from "../../src/features/gameview/gameView.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
/** A Rust `&str` constant's words, its `\` line breaks joined. */
const rustWords = (path: string, name: string) => {
  const m = read(path).match(new RegExp(`pub const ${name}: &str =\\s*"((?:[^"\\\\]|\\\\[\\s\\S])*)";`));
  assert.ok(m, name);
  return m[1]!.replace(/\\\r?\n\s*/g, "");
};
const move = (row: number): MapOp => ({ op: "set", list: "buildings", row, column: "x", value: `${row}` });
const READ = "a".repeat(64);
const edits = (...rows: number[]): GameViewEdits => ({ base: READ, ops: rows.map(move) });
/** The page with Game on, its start (3) answered by a tool that draws edits and drew its first frame, which was sent none. */
const on = (more: Partial<gv.EditsNow> = {}): gv.EditsNow => ({ game: true, tool: 3, newest: 3, draws: true, framed: true, edits: edits(1), sent: JSON.stringify(gv.NO_EDITS), ...more });
const HOOK = "src/features/gameview/useGameView.ts";
const PAGE = "src/features/legacy/LegacyMap3D.tsx";

test("the tab's edit list goes as the 3D view's moves send it to Save's check; none when it began on another reading", () => {
  const ops = [move(1), move(2)];
  assert.deepEqual(gv.NO_EDITS, { base: null, ops: [] });
  assert.deepEqual(gv.gameEdits({ base: null, ops }, READ), { base: READ, ops });
  assert.deepEqual(gv.gameEdits({ base: READ, ops }, READ), { base: READ, ops });
  assert.deepEqual(gv.gameEdits({ base: "b".repeat(64), ops }, READ), gv.NO_EDITS, "another reading: no ops, the words stay");
  assert.deepEqual(gv.gameEdits({ base: READ, ops: [] }, READ), gv.NO_EDITS, "all taken back: the file as the studio reads it");
  // The page reads the tab's own edit list, the one the 3D view's moves and Undo and the Edit view write.
  const page = read(PAGE);
  assert.match(page, /useApp\(\(s\) => \(tabKey \? \(s\.drafts\[tabKey\] as MapDraft \| undefined\) : undefined\)\) \?\? NO_DRAFT;/);
  assert.match(page, /const edits = useMemo\(\(\) => gameEdits\(draft, read\), \[draft, read\]\);/);
  assert.match(page, /useGameView\(game, map \?\? 0, box, stage, side, \{ archiveId, entry \}, edits\)/);
  assert.match(read("src/features/legacy/useMove3D.ts"), /set: \(d: MapDraft\) => tabKey && useApp\.getState\(\)\.setDraft\(tabKey, d,/);
  assert.match(read("src/features/legacy/LegacyMapEdit.tsx"), /set: \(d: MapDraft\) => useApp\.getState\(\)\.setDraft\(tabKey, d,/);
});

test("EDITS_SETTLE: the edits go 400 ms after the last finished move, turn, Undo or Edit-view edit, the newest, once", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  assert.equal(gv.EDITS_SETTLE, 400);
  let now = on({ edits: gv.NO_EDITS });
  const sent: GameViewEdits[] = [];
  const push = gv.editsAfter(() => now, (e) => {
    sent.push(e);
    now = { ...now, sent: JSON.stringify(e) };
  });
  now = { ...now, edits: edits(1) }; // a move, let go
  push();
  t.mock.timers.tick(300);
  now = { ...now, edits: edits(1, 2) }; // a turn
  push();
  t.mock.timers.tick(399);
  assert.deepEqual(sent, [], "nothing within 400 ms of the last change");
  t.mock.timers.tick(1);
  assert.deepEqual(sent, [edits(1, 2)], "one call, with the newest");
  now = { ...now, edits: edits(1) }; // Undo
  push();
  t.mock.timers.tick(400);
  assert.deepEqual(sent, [edits(1, 2), edits(1)], "Undo sends");
  now = { ...now, edits: edits(1, 3) }; // an Edit-view edit: the same edit list
  push();
  t.mock.timers.tick(400);
  assert.equal(sent.length, 3);
  push();
  t.mock.timers.tick(400);
  assert.equal(sent.length, 3, "an unchanged edit list is not sent again");
  // Game turned off before it settled: nothing.
  now = { ...now, edits: edits(4) };
  push();
  now = { ...now, game: false };
  t.mock.timers.tick(400);
  assert.equal(sent.length, 3);
  // The hook: every change of the edit list pushes, as do the start's answer and Game on again; one send under way,
  // the newest waiting (`newest`).
  const hook = read(HOOK);
  assert.match(hook, /useEffect\(\(\) => push\(\), \[edits, push\]\);/);
  assert.match(hook, /return editsAfter\(state, \(edits\) => \{/);
  assert.match(hook, /edits: newest\(\(reload: GameViewReload\) => \{/);
});

test("nothing is sent with Game off, before the start answered or drew its first frame, after a stop, while the client is saved, or from a page whose start is not the tool's", () => {
  assert.equal(gv.sendsEdits(on()), true);
  assert.equal(gv.sendsEdits(on({ game: false })), false, "Game off");
  assert.equal(gv.sendsEdits(on({ tool: null, draws: null })), false, "the start has not answered");
  assert.equal(gv.sendsEdits(on({ framed: false })), false, "before the start's first frame, or stopped: a save of the client stops the tool first (save_client)");
  assert.equal(gv.sendsEdits(on({ newest: 4 })), false, "another tab's start is the tool's now");
  assert.equal(gv.sendsEdits(on({ draws: false })), false, "an older tool draws none");
  assert.equal(gv.sendsEdits(on({ sent: JSON.stringify(edits(1)) })), false, "the edits the tool was sent");
  assert.equal(gv.sendsEdits(on({ edits: undefined })), false, "no edits, nothing to send");
  // The call carries the page's own start; the backend checks it, and the save, under the service's lock.
  const hook = read(HOOK);
  assert.match(hook, /void send\.edits\(\{ start: n\.tool, revision: \+\+starts, map: n\.map, x, z, file: n\.file, edits \}\);/);
  assert.match(hook, /toolStart = revision;/);
  assert.match(hook, /framed: seenNow\.current\?\.state === "ready"/);
  const service = read("src-tauri/src/game_view/service.rs");
  const reload = service.slice(service.indexOf("pub fn reload<"));
  assert.ok(reload.indexOf("NOT_THIS_START") < reload.indexOf("self.is_saving(&args.source)"));
  assert.ok(reload.indexOf("self.is_saving(&args.source)") < reload.indexOf("let world = world()?;"), "refused before a file is made");
});

test("the start carries the edits, and after its answer a changed edit list goes; its refusal is said", () => {
  assert.match(read("src/lib/api.ts"), /invoke<GameViewInfo>\("game_view_start", \{ map, revision, x, z, file: file \?\? null, edits: edits \?\? null \}\)/);
  const hook = read(HOOK);
  assert.match(hook, /n\.sent = JSON\.stringify\(n\.edits \?\? null\);\s+return api\.gameViewStart\(number, revision, x, z, file, n\.edits\);/);
  assert.match(hook, /setRefused\(info\.editsRefused === null \? null : \{ at: "start", words: info\.editsRefused \}\);/);
  assert.match(hook, /catchUp\(false\); \/\/ the box last: no picture, so no `ready`, before it\s+push\(\);/);
});

test("a reload shows the studio's picture with \"Updating the game view…\" from its updating until its first frame", () => {
  const ready: gv.Seen = { revision: 3, answered: true, state: "ready", reason: null };
  let updating = gv.reloadHeard(false, 5, { state: "updating", revision: 5 });
  assert.equal(updating, true);
  assert.deepEqual(gv.withReload(ready, updating), { ...ready, state: "updating" });
  assert.equal(gv.reloadHeard(updating, 5, { state: "ready", revision: 4 }), true, "another revision's frame");
  assert.equal(gv.reloadHeard(updating, 5, { state: "updating", revision: 6 }), true);
  updating = gv.reloadHeard(updating, 5, { state: "ready", revision: 5 });
  assert.equal(updating, false);
  assert.deepEqual(gv.withReload(ready, updating), ready);
  assert.equal(gv.reloadHeard(false, null, { state: "updating", revision: 5 }), false, "a refused reload's late updating shows nothing");
  const stopped: gv.Seen = { ...ready, state: "stopped", reason: "The view tool stopped" };
  assert.deepEqual(gv.withReload(stopped, true), stopped, "a stop shows today's words and [Start again]");
  assert.equal(gv.withReload(null, true), null);
  // The look and the words follow it; the page's start stays the tool's (`n.tool`).
  const hook = read(HOOK);
  assert.match(hook, /const showing = withReload\(seen, updating\);/);
  assert.match(hook, /const look = game && showing\?\.state === "ready" \? "game" : "studio";/);
  assert.match(hook, /seen: game \? showing : null/);
  assert.match(hook, /setUpdating\(\(u\) => reloadHeard\(u, reload, e\)\)/);
  assert.match(read("src/features/gameview/GameViewWords.tsx"), /says\?\.state === "updating" \? "Updating the game view…"/);
  // A refused reload goes back to the game's picture, with its words.
  assert.match(hook, /n\.reload = null; \/\/ a late `updating` of it shows nothing\s+setUpdating\(false\);\s+setRefused\(\{ at: "reload", words: errorMessage\(e\) \}\);/);
});

test("the note becomes \"the game draws your edits\" with a tool that draws them, and stays, with \"update the view tool\", without one", () => {
  const note = "The game draws map 3 as the client holds it: the change list's copy of world\\3.wld, which the studio draws, shows in the game once the client is saved.";
  const drawn = "The game draws your edits to world\\3.wld: the 2 other change(s) in the change list show in the game once the client is saved.";
  const file = { map: 3, note, drawn };
  assert.equal(gv.fileNote(file, true), drawn);
  assert.equal(gv.fileNote({ ...file, drawn: null }, true), null, "nothing else in the change list: the game draws what the studio draws");
  assert.equal(gv.fileNote(file, false), note);
  assert.equal(gv.fileNote(file, null), null, "Game off, or its start not answered");
  assert.equal(gv.editsNote(false, 2, null), gv.OLD_TOOL);
  assert.equal(gv.editsNote(false, 0, null), null, "no edits for it to draw");
  assert.equal(gv.editsNote(true, 2, null), null);
  assert.equal(gv.editsNote(null, 2, null), null);
  // The words are the backend's.
  assert.equal(gv.OLD_TOOL, rustWords("src-tauri/src/game_view/service.rs", "OLD_TOOL"));
  assert.ok(read("src-tauri/src/game_view/mod.rs").includes('"The game draws your edits to {name}: the {others} other change(s) in the change list show in the game \\'));
  const page = read(PAGE);
  assert.match(page, /const note = fileNote\(file, gv\.draws\);/);
  assert.match(page, /const said = editsNote\(gv\.draws, edits\.ops\.length, gv\.refused\);/);
  assert.match(page, /\{said && <p role="note"/);
  assert.match(read(HOOK), /draws: game \? draws : null, refused: game \? refused : null/);
});

test("refused edits are said in words: at the start as saved, at a reload as before the last edits", () => {
  const changed = "The file changed since these edits were made.";
  assert.equal(gv.editsNote(true, 1, { at: "start", words: changed }), `The game shows the map as saved, without your edits: ${changed}`);
  assert.equal(gv.editsNote(false, 1, { at: "start", words: gv.OLD_TOOL }), gv.OLD_TOOL, "an older tool, in its own words");
  const notThis = rustWords("src-tauri/src/game_view/service.rs", "NOT_THIS_START");
  assert.equal(gv.editsNote(true, 1, { at: "reload", words: notThis }), `The game shows the map before your last edits: ${notThis}`);
  const saving = rustWords("src-tauri/src/game_view/mod.rs", "BEING_SAVED");
  assert.equal(gv.editsNote(true, 1, { at: "reload", words: saving }), `The game shows the map before your last edits: ${saving}`);
  assert.equal(gv.editsNote(null, 1, { at: "reload", words: saving }), null, "Game off");
});

test("the commands go through api.ts", () => {
  const api = read("src/lib/api.ts");
  assert.match(api, /gameViewEdits: \(reload: GameViewReload\) => invoke<void>\("game_view_edits", reload\),/);
  assert.match(api, /export type GameViewReload = \{ start: number; revision: number; map: number; x: number; z: number; file: GameViewFile; edits: GameViewEdits \};/);
  assert.match(api, /drawsEdits: boolean;/);
  assert.match(api, /editsRefused: string \| null/);
  assert.match(api, /drawn: string \| null/);
  const hook = read(HOOK);
  assert.match(hook, /api\.gameViewEdits\(reload\)/);
  assert.doesNotMatch(hook, /invoke[<(]/);
  assert.doesNotMatch(read(PAGE), /invoke[<(]/);
  assert.match(read("src-tauri/src/lib.rs"), /game_view_cmd::game_view_file,\s+game_view_cmd::game_view_edits,/);
});

/** The hook's events and its 400 ms send, run on the rules, against a service that draws only its newest
 *  revision (`service.rs`: a reload's `open` makes it the newest, and older frames are skipped). `order`: the start's
 *  answer, an edit, and a frame of the tool's newest revision; each is followed by 400 ms. */
type Step = "answer" | "edit" | "frame" | "stopped" | "starting";
const TOOL_REFUSED = "world must be in the temporary folder";
function play(t: { mock: { timers: { tick: (ms: number) => void } } }, order: Step[]) {
  const START = 3;
  let seen: gv.Seen = { revision: START, answered: false, state: "starting", reason: null };
  let updating = false, newest = START, reloads = 0, early = false;
  const n = { tool: null as number | null, draws: null as boolean | null, edits: gv.NO_EDITS, sent: JSON.stringify(gv.NO_EDITS), reload: null as number | null };
  const event = (e: GameViewState) => {
    seen = gv.heard(seen, e);
    updating = gv.reloadHeard(updating, n.reload, e);
    if (e.state === "ready" && e.revision === START) push(); // the hook's: the start's first frame lets its edits go
  };
  const push = gv.editsAfter(
    () => ({ game: true, tool: n.tool, newest: START, draws: n.draws, framed: seen.state === "ready", edits: n.edits, sent: n.sent }),
    (sent) => {
      early ||= seen.state !== "ready";
      n.sent = JSON.stringify(sent);
      n.reload = newest = 10 + ++reloads;
      event({ state: "updating", revision: newest });
    },
  );
  const step = {
    answer: () => ((seen = { ...seen, answered: true }), (n.tool = START), (n.draws = true), push()),
    edit: () => ((n.edits = edits(1)), push()),
    frame: () => event({ state: "ready", revision: newest }),
    // A new tool that refuses the start's world file is stopped in its words, and a second one starts
    // the same revision without it, all before the start answers (`service.rs` start, `edits::start`).
    stopped: () => event({ state: "stopped", reason: TOOL_REFUSED }),
    starting: () => event({ state: "starting", revision: START }),
  };
  for (const s of order) {
    step[s]();
    t.mock.timers.tick(gv.EDITS_SETTLE);
  }
  step.frame(); // the tool goes on drawing its newest
  t.mock.timers.tick(gv.EDITS_SETTLE);
  step.frame();
  return { look: gv.withReload(seen, updating)?.state === "ready" ? "game" : "studio", early, sent: n.sent, reloads, seen };
}

test("in every order of the start's answer, an edit and the frames, the game's picture comes, with the edit", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const orders: Step[][] = [];
  const all = ["answer", "edit", "frame"] as const;
  for (const a of all) for (const b of all) for (const c of all) if (new Set([a, b, c]).size === 3) orders.push([a, b, c]);
  orders.push(["answer", "edit", "edit", "frame", "edit"], ["edit", "answer", "frame", "frame"]);
  for (const order of orders) {
    const r = play(t, order);
    assert.equal(r.early, false, `${order}: no reload before the start's first frame`);
    assert.equal(r.look, "game", `${order}: the game's picture, not "Starting the game view…" for good`);
    assert.equal(r.sent, JSON.stringify(edits(1)), `${order}: the edit goes`);
    assert.equal(r.reloads, 1, `${order}: once`);
  }
  // The hook pushes on the start's first frame, which lets the edits go.
  const hook = read(HOOK);
  assert.match(hook, /if \(e\.state === "ready" && e\.revision === now\.current\.latest\) push\(\);/);
});

test("a queued reload goes only while Game is on and the page's start is the tool's; Game off sends it again later", () => {
  assert.equal(gv.queuedGoes({ game: true, tool: 3 }, 3), true);
  assert.equal(gv.queuedGoes({ game: false, tool: 3 }, 3), false, "Game off: nothing is sent");
  assert.equal(gv.queuedGoes({ game: true, tool: null }, 3), false, "the page is gone (n.tool null)");
  assert.equal(gv.queuedGoes({ game: true, tool: 5 }, 3), false, "a newer start of the page carried its own edits");
  const hook = read(HOOK);
  assert.match(hook, /if \(!queuedGoes\(n, reload\.start\)\) \{\s+if \(!n\.game\) n\.sent = ""; \/\/ Game on again sends them\s+return Promise\.resolve\(\);\s+\}\s+n\.reload = reload\.revision;/);
});

test("a start whose world the new tool refuses ends on the retry's frame, with the tool's words and no stop", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const orders: Step[][] = [
    ["stopped", "starting", "frame", "answer", "edit"],
    ["edit", "stopped", "starting", "frame", "answer"],
    ["stopped", "edit", "starting", "answer", "frame"],
    ["stopped", "starting", "answer", "edit", "frame"],
  ];
  for (const order of orders) {
    const r = play(t, order);
    assert.equal(r.seen.state, "ready", `${order}: the retry's frame ends the start`);
    assert.equal(r.seen.reason, null, `${order}: no stopped alert sticks`);
    assert.equal(r.look, "game", order.join());
    assert.equal(r.early, false, order.join());
    assert.equal(r.sent, JSON.stringify(edits(1)), `${order}: the edit goes`);
    assert.equal(r.reloads, 1, `${order}: once`);
  }
  // Tauri does not order events against a command's answer, so the answer may come first. The
  // first tool's `stopped` then belongs to a start the retry superseded, and must not stick.
  const late: Step[][] = [
    ["answer", "stopped", "starting", "frame", "edit"],
    ["answer", "edit", "stopped", "starting", "frame"],
    ["edit", "answer", "stopped", "starting", "frame"],
    ["answer", "stopped", "edit", "starting", "frame"],
  ];
  for (const order of late) {
    const r = play(t, order);
    assert.equal(r.seen.state, "ready", `${order}: the retry's frame ends the start`);
    assert.equal(r.seen.reason, null, `${order}: no stopped alert sticks`);
    assert.equal(r.look, "game", order.join());
    assert.equal(r.early, false, order.join());
    assert.equal(r.sent, JSON.stringify(edits(1)), `${order}: the edit goes`);
    assert.equal(r.reloads, 1, `${order}: once`);
  }
  // A stop of the answered start's own tool still sticks: only a `starting` of that start's revision leaves it.
  const answered: gv.Seen = { revision: 3, answered: true, state: "ready", reason: null };
  const stopped = gv.heard(answered, { state: "stopped", reason: "gone" });
  assert.deepEqual(gv.heard(stopped, { state: "ready", revision: 3 }), stopped, "a frame does not leave it");
  assert.deepEqual(gv.heard(stopped, { state: "starting", revision: 4 }), stopped, "another start's does not");
  // The start's answer carries the tool's words in `editsRefused`, said as the map as saved.
  assert.equal(gv.editsNote(true, 1, { at: "start", words: TOOL_REFUSED }), `The game shows the map as saved, without your edits: ${TOOL_REFUSED}`);
});
