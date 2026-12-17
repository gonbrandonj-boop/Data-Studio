import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { errorMessage } from "../../src/lib/api.ts";
import { LOOKS_DIFFER, looksDiffer, PLACING, type ActorRows, type ActorsInstalled } from "../../src/features/gameview/actors.ts";
import { barWords, heard, next, NONE, readKeyOf, refused, sender, wallsHeld, wallsKeyOf, wallsOf, type Said, type Sender } from "../../src/features/gameview/actorSend.ts";

// What the hook `useGameActors` does at each turn, driven as it drives it.
const SIZE = 256;
const rows = (revision: number): ActorRows => ({
  revision, size: SIZE, walls: new Uint8Array((SIZE * SIZE) / 8),
  npcs: [{ x: 5, y: 0, z: 5, angle: 0, kind: 1, id: 1 }],
  areas: [{ box: { x0: 10, z0: 10, x1: 30, z1: 30, y0: 0, y1: 5 }, count: 2, monsters: [[2, 4]] }],
});
/** A sender of start 3 with the switch on, rows read at revision 1 and the page at 1, no draft. */
function on(more: Partial<Sender> = {}): Sender {
  return Object.assign(sender(3), { on: true, rows: rows(1), revision: 1, busy: false }, more);
}
const AT: [number, number] = [0, 0];
const installed = (n: Sender, list: number, looks: ActorsInstalled["looks"] = []): ActorsInstalled => ({ start: n.start!, list, drawn: 3, skipped: 0, why: [], looks });
const apply = (said: Said, change?: (s: Said) => Said) => (change ? change(said) : said);

test("a list goes once the rows are the page's and no draft is open", () => {
  const n = on(), go = next(n, 3, AT);
  assert.ok(go?.send);
  assert.equal(go.send.actors.length, 3, "one NPC, two monsters");
  assert.equal(n.lists.waiting, true);
});

test("nothing goes during a draft, nor rows read before the last edit, nor to another start", () => {
  assert.equal(next(on({ busy: true }), 3, AT)?.send, undefined, "a drag, or a value typed and not written");
  assert.equal(next(on({ revision: 2 }), 3, AT)?.send, undefined, "read before the last edit: dropped");
  assert.equal(next(on(), 4, AT), null, "a start the sender is not for");
  assert.equal(next(on(), null, AT), null, "no picture shown");
});

test("off sends an empty list once, and only after a full one", () => {
  const n = on();
  assert.equal(next(Object.assign(sender(3), { on: false }), 3, AT)?.send, undefined, "never on: nothing");
  next(n, 3, AT);
  n.on = false;
  assert.deepEqual(next(n, 3, AT)?.send?.actors, []);
  assert.equal(next(n, 3, AT)?.send, undefined, "once");
});

test("the tool's event installs its list; another start's is not heard", () => {
  const n = on(), list = next(n, 3, AT)!.send!.list;
  assert.equal(heard(n, { ...installed(n, list), start: 9 }), null);
  const h = heard(n, installed(n, list))!;
  assert.equal(n.lists.newest, list);
  assert.equal(h.resend, false);
  const said = apply(NONE, h.said);
  assert.match(barWords(said, n.lists.waiting, true).join(" "), /Monsters and NPCs: 3 drawn/);
});

test("a looks mismatch on an old client sends the list again without monsters, with the words", () => {
  const n = on({ names: new Map([[4, "Wolf"]]) }), list = next(n, 3, AT)!.send!.list;
  const h = heard(n, installed(n, list, [{ id: 4, name: "Boar" }]))!;
  assert.equal(h.resend, true);
  const again = next(n, 3, AT)!.send!;
  assert.deepEqual(again.actors.map((a) => a.kind), ["npc"]);
  assert.ok(barWords(apply(NONE, h.said), false, true).includes(LOOKS_DIFFER));
  assert.equal(heard(n, installed(n, again.list, [{ id: 4, name: "Boar" }]))!.resend, false, "once");
});

test("with no names of its own the studio compares nothing, so no monster is hidden for it", () => {
  assert.equal(looksDiffer([{ id: 4, name: "Wolf" }], new Map()), false);
  const n = on({ names: new Map() }), list = next(n, 3, AT)!.send!.list;
  assert.equal(heard(n, installed(n, list, [{ id: 4, name: "Wolf" }]))!.resend, false);
});

test("an older tool's refusal is said in the backend's words, and the lists before stay", () => {
  const rust = readFileSync(new URL("../../src-tauri/src/game_view/actors.rs", import.meta.url), "utf8");
  const oldTool = rust.match(/pub const OLD_TOOL: &str = "([^"]*)";/s)![1]!.replace(/\\\s+/g, "");
  const n = on(), first = next(n, 3, AT)!.send!.list;
  heard(n, installed(n, first));
  const second = next(n, 3, AT)!.send!.list;
  const said = apply(apply(NONE, heard(n, installed(n, first))?.said), refused(n, second, errorMessage({ code: "refused", message: oldTool })));
  assert.equal(n.lists.newest, first);
  assert.equal(n.lists.waiting, false);
  assert.deepEqual(barWords(said, false, true), [oldTool], "the words alone, no count");
  assert.ok(barWords(NONE, true, true).includes(PLACING));
  assert.deepEqual(barWords(said, false, false), [], "off: nothing said");
});

/** The old-client page's source as `useActorSource` runs it, through actorSend: the read goes again when its key moves;
 *  the walls are fetched when the held ones are not the source's; the switch off drops them. Counts the reads and fetches. */
function page(archiveId = 1, entry = 2) {
  const p = { server: null as string | null, tables: 0, on: true, from: "client copy", size: 8, readKey: null as string | null, reads: 0, fetches: 0, held: null as Held };
  const settle = () => {
    const key = readKeyOf(archiveId, entry, p.on, p.tables, p.server);
    if (key !== p.readKey && key !== null) p.reads++; // the source is read again (its effect's dependency)
    p.readKey = key;
    p.held = wallsHeld(p.held, p.on ? null : "off");
    if (!p.on) return;
    p.from = p.server ? "saved file" : "client copy"; // what the backend answers for the setup
    const k = wallsKeyOf(archiveId, entry, { from: p.from, size: p.size }, p.server);
    if (!wallsOf(p.held, k)) (p.fetches++, (p.held = { key: k, bits: new Uint8Array([p.fetches]) }));
  };
  return { p, settle };
}
type Held = Parameters<typeof wallsOf>[0];

test("a link, a Choose of another server and an unlink read the source again and fetch its walls", () => {
  const { p, settle } = page();
  settle();
  assert.deepEqual([p.reads, p.fetches], [1, 1], "the client's copy");
  p.server = "D:/A/Data";
  settle();
  assert.deepEqual([p.reads, p.fetches], [2, 2], "linked to A");
  p.server = "D:/B/Data";
  settle();
  assert.deepEqual([p.reads, p.fetches], [3, 3], "Choose: B, a map of the same size and label");
  p.server = null;
  settle();
  assert.deepEqual([p.reads, p.fetches], [4, 4], "unlinked: the client's copy again");
  p.tables++;
  settle();
  assert.deepEqual([p.reads, p.fetches], [5, 4], "an edit in an open table: read again, the same walls");
});

test("turning the switch off and on fetches the walls again", () => {
  const { p, settle } = page();
  settle();
  p.on = false;
  settle();
  assert.equal(p.held, null, "off drops them");
  p.on = true;
  settle();
  assert.deepEqual([p.reads, p.fetches], [2, 2]);
});

test("the walls key is the map's file and its server half: the saved file and the open one share them; another entry does not", () => {
  const saved = wallsKeyOf(1, 2, { from: "saved file", size: 8 }, "D:/A/Data");
  assert.equal(wallsKeyOf(1, 2, { from: "open, with your unsaved edits", size: 8 }, "D:/A/Data"), saved);
  assert.notEqual(wallsKeyOf(1, 3, { from: "saved file", size: 8 }, "D:/A/Data"), saved);
  assert.notEqual(wallsKeyOf(1, 2, { from: "saved file", size: 16 }, "D:/A/Data"), saved);
  assert.equal(readKeyOf(1, 2, false, 0, null), null, "off: nothing is read");
});
