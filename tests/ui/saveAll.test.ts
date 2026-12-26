// Save all: the run over a fake window that logs every step. One document that fails, asks or changes again
// never stops or loses the others, and the summary says what was saved and what was not and why.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { databaseSaid, ended as endedAs, leftAlone, NOT_OPENED, notNow, runAll, saveAll, sectionsOf, STILL, STOPPED, summaryText, type Doc, type Io } from "../../src/features/saveAll/run.ts";
import { unsavedTabs, untabbed } from "../../src/features/saveAll/documents.ts";
import { saverWhenReady, throughView } from "../../src/features/saveAll/ready.ts";
import { giveSaver, saverOf, savingAll, type Saver } from "../../src/lib/savers.ts";
import type { Tab } from "../../src/stores/app.ts";

const docs = (...keys: string[]): Doc[] => keys.map((key) => ({ key, title: `the ${key}` }));

/** A window whose documents hold unsaved work until their save ends well. */
function rig(saves: Record<string, Saver | null>, more: Partial<Io> = {}) {
  const log: string[] = [];
  const unsaved = new Set(Object.keys(saves));
  let running = 0;
  const io: Io = {
    unsaved: (d) => unsaved.has(d.key),
    settled: async () => undefined,
    open: async (d) => {
      log.push(`open ${d.key}`);
      const save = saves[d.key];
      if (!save) return null;
      return async (say) => {
        assert.equal(++running, 1, "one save at a time");
        await new Promise((r) => setTimeout(r, 1));
        try {
          const ok = await save(say);
          if (ok) unsaved.delete(d.key);
          log.push(`${ok ? "saved" : "kept"} ${d.key}`);
          return ok;
        } finally {
          running--;
        }
      };
    },
    clean: async () => undefined,
    stopped: () => false,
    at: () => undefined,
    words: (e) => (e instanceof Error ? e.message : String(e)),
    ...more,
  };
  return { io, log, unsaved };
}
const good: Saver = async (say) => (say("ok", "Saved it."), true);
const refused: Saver = async (say) => (say("error", "The file is read-only"), false);

test("a save that fails, throws or needs an answer does not stop the others, and each says why", async () => {
  const { io, log, unsaved } = rig({
    a: good,
    b: refused,
    c: async () => {
      throw new Error("Changed outside the studio");
    },
    d: null,
    e: good,
  });
  const ended = await saveAll(docs("a", "b", "c", "d", "e"), io);
  assert.deepEqual(ended.map((e) => [e.key, e.how, e.why]), [
    ["a", "saved", "Saved it."],
    ["b", "kept", "The file is read-only"],
    ["c", "kept", "Changed outside the studio"],
    ["d", "kept", NOT_OPENED],
    ["e", "saved", "Saved it."],
  ]);
  assert.deepEqual(log, ["open a", "saved a", "open b", "kept b", "open c", "open d", "open e", "saved e"]);
  assert.deepEqual([...unsaved], ["b", "c", "d"], "their work is still there");
  assert.equal(summaryText(ended), "Saved 2 documents; 3 still hold unsaved work.");
});

test("a save that says nothing is never counted as saved", async () => {
  const [one] = await saveAll(docs("a"), rig({ a: async () => false }).io);
  assert.equal(one!.how, "kept");
  assert.ok(one!.why);
});

test("with nothing unsaved no tab is opened and no save runs", async () => {
  const { io, log } = rig({});
  assert.deepEqual(await saveAll([], io), []);
  const ended = await saveAll(docs("a"), io); // saved by auto-save before its turn
  assert.equal(ended[0]!.how, "clean");
  assert.deepEqual(log, []);
  assert.equal(summaryText(ended), "Nothing was saved. 1 document had nothing left to save.");
});

test("a document changed while it was saved is not reported as saved", async () => {
  const { io, unsaved } = rig({ a: good, b: good });
  const ended = await saveAll(docs("a", "b"), { ...io, clean: async (d) => void (d.key === "a" && unsaved.add("a")) });
  assert.deepEqual(ended.map((e) => [e.how, e.why]), [["kept", STILL], ["saved", "Saved it."]]);
  assert.equal(summaryText(ended), "Saved 1 document; 1 still holds unsaved work.");
});

test("a change still running is waited for before the document is looked at", async () => {
  const { io, log, unsaved } = rig({ a: good });
  unsaved.delete("a");
  const ended = await saveAll(docs("a"), { ...io, settled: async () => void (log.push("settled"), unsaved.add("a")) });
  assert.deepEqual(log, ["settled", "open a", "saved a"]);
  assert.equal(ended[0]!.how, "saved");
});

test("stopping leaves the documents after the one being saved alone, and says so", async () => {
  let stop = false;
  const { io, log } = rig({ a: async (say) => ((stop = true), good(say)), b: good });
  const ended = await saveAll(docs("a", "b"), { ...io, stopped: () => stop });
  assert.deepEqual(ended.map((e) => [e.how, e.why]), [["saved", "Saved it."], ["kept", STOPPED]]);
  assert.deepEqual(log, ["open a", "saved a"]);
  assert.equal(summaryText([ended[1]!]), "Nothing was saved: 1 still holds unsaved work.");
});

test("it does not start over a value, a record or a form being filled in", () => {
  assert.match(notNow({ "table:3": "a value is being edited" }, false)!, /Enter keeps it/);
  assert.match(notNow({ "record:3": "x" }, false)!, /not applied/);
  assert.ok(notNow({}, true));
  assert.equal(notNow({ "asset:texture:1:2": "a replacement", "portals:3": "x" }, false), null);
});

test("the unsaved documents are the edited tables and editors, in tab order; forms and portal choices are not", () => {
  const tab = (key: string, kind: Tab["kind"], tableId?: number): Tab => ({ key, kind, title: key, tableId });
  const tabs = [tab("dashboard", "dashboard"), tab("asset:1", "asset"), tab("table:1", "table", 1), tab("table:2", "table", 2), tab("settings", "settings"), tab("cfg", "legacyfile"), tab("asset:2", "asset")];
  const s = { tabs, tables: { 1: { state: { dirty: false } }, 2: { state: { dirty: true } } }, pending: { dashboard: "x", settings: "x", "asset:1": "x", cfg: "x", "portals:1": "x" } };
  assert.deepEqual(unsavedTabs(s).map((t) => t.key), ["asset:1", "table:2", "cfg"]);
  assert.deepEqual(unsavedTabs({ ...s, tables: {}, pending: {} }), []);
});

test("a form and a map's portal choices are named in the summary as not saved", () => {
  const tabs: Tab[] = [{ key: "settings", kind: "settings", title: "Settings" }, { key: "table:3", kind: "table", title: "Map 3", tableId: 3 }, { key: "cfg", kind: "legacyfile", title: "a.ini" }];
  const left = leftAlone({ tabs, tables: {}, pending: { settings: "x", cfg: "a document the run told of already", "portals:3": "x", "portals:9": "its tab is closed" } });
  assert.deepEqual(left.map((l) => [l.key, l.title, l.how]), [["settings", "Settings", "kept"], ["table:3", "Map 3", "kept"]]);
  assert.match(left[1]!.why, /portal choices/);
});

const boom = () => {
  throw new Error("the window broke");
};

test("a run that breaks between two saves lists the documents it did not reach, with the reason", async () => {
  const { io, log } = rig({ a: good, b: good, c: good });
  const { ended, problem } = await runAll(docs("a", "b", "c"), { ...io, at: (i) => void (i === 1 && boom()) }, async () => void log.push("back"), () => []);
  assert.deepEqual(ended.map((e) => [e.key, e.how, e.why]), [
    ["a", "saved", "Saved it."],
    ["b", "kept", "Save all stopped before it: the window broke"],
    ["c", "kept", "Save all stopped before it: the window broke"],
  ]);
  assert.equal(problem, null, "each document says it");
  assert.deepEqual(log, ["open a", "saved a", "back"], "the user's tab still comes back");
});

test("auto-save on leaving a tab runs again once Save all has ended, whatever threw", async () => {
  const run = async (more: Partial<Io>, back: () => Promise<unknown>, left: () => never[]) => {
    const during: boolean[] = [];
    const { io } = rig({ a: async (say) => (during.push(savingAll()), good(say)) }, more);
    const out = await runAll(docs("a"), io, async () => (during.push(savingAll()), back()), left);
    assert.ok(during.length && during.every(Boolean), "off during the run, also while the first tab comes back");
    assert.equal(savingAll(), false);
    return out;
  };
  assert.match(readFileSync(new URL("../../src/features/table/useSave.ts", import.meta.url), "utf8"), /mounted\.current = false;\s+if \(savingAll\(\)\) return;/, "the one thing that holds it");
  const none = () => [];
  assert.equal((await run({}, async () => undefined, none)).ended[0]!.how, "saved");
  assert.equal((await run({ at: boom }, async () => undefined, none)).ended[0]!.how, "kept");
  assert.equal((await run({ open: boom }, async () => undefined, none)).ended[0]!.how, "kept");
  const back = await run({}, async () => boom(), none);
  assert.deepEqual([back.ended[0]!.how, back.problem], ["saved", "the window broke"], "what was saved is still told");
  const left = await run({}, async () => undefined, boom);
  assert.deepEqual([left.ended[0]!.how, left.problem], ["saved", "the window broke"]);
});

test("an unsaved table with no tab is counted and named in the summary as not saved", () => {
  const tables = { 1: { title: "a\\Item.SData", state: { dirty: true } }, 2: { title: "Quest.SData", state: { dirty: true } }, 3: { title: "x", state: { dirty: false } } };
  const s = { tabs: [{ key: "table:2", kind: "table" as const, title: "Quest", tableId: 2 }], tables, pending: {} };
  assert.deepEqual(unsavedTabs(s).map((t) => t.key), ["table:2"]);
  assert.deepEqual(untabbed(s).map(([id]) => id), ["1"]);
  const [one, ...more] = leftAlone(s);
  assert.deepEqual([one!.key, one!.title, one!.how, more.length], ["table:1", "Item.SData", "kept", 0]);
  assert.match(one!.why, /no tab/);
});

test("a save made in another view of its tab: Stop ends the wait, and the view the user had comes back", async () => {
  const log: string[] = [];
  const show = () => void log.push("edit"), back = () => void log.push("back");
  let said = "";
  const say = (_: string, text: string) => (said = text);
  let stop = false;
  const from = Date.now();
  const waiting = throughView("map", show, back, say, () => stop);
  setTimeout(() => (stop = true), 40);
  assert.equal(await waiting, false);
  assert.ok(Date.now() - from < 5000, "it does not wait its 30 seconds out");
  assert.match(said, /^You stopped/);
  assert.deepEqual(log, ["edit", "back"]);
  const take = giveSaver("map", async (s, stopped) => (log.push(`save ${stopped?.()}`), good(s)));
  assert.equal(await throughView("map", show, back, say, () => false), true);
  assert.deepEqual(log.slice(2), ["edit", "save false", "back"]);
  take();
  const broken = giveSaver("map", boom);
  await assert.rejects(throughView("map", show, back, say), /broke/);
  assert.equal(log.at(-1), "back");
  broken();
});

test("a tab's save is the newest one given, and goes with its editor", async () => {
  const back = giveSaver("t", good);
  const newer = giveSaver("t", refused);
  back(); // the older one's clean-up comes after the newer one is in
  assert.equal(saverOf("t"), refused);
  assert.equal(await saverWhenReady("t", 0), refused);
  newer();
  assert.equal(await saverWhenReady("t", 0), null);
  const soon = saverWhenReady("t", 1000);
  setTimeout(() => giveSaver("t", good), 40);
  assert.equal(await soon, good);
});

test("every editor that keeps unsaved work of a tab gives its own save", () => {
  // A new editor with `setPending(tabKey` or a tab's draft and no save here would only ever be reported as not opened.
  const editors = ["table/useSave.ts", "effectEdit/EffectEditor.tsx", "legacy/OwnFormat.ts", "legacy/TextEditor.tsx", "legacy/MlxSets.tsx", "legacy/LegacyMapEdit.tsx", "legacy/LegacyMap.tsx", "legacy/PairView.tsx"];
  for (const file of editors) assert.match(readFileSync(new URL(`../../src/features/${file}`, import.meta.url), "utf8"), /useSaver\(/, file);
});

test("each document's outcome says what was done to it, and where a save went: none is tried twice, none is called saved that was not", async () => {
  const calls: Record<string, number> = {};
  const counted = (key: string, save: Saver): Saver => async (say, stopped) => ((calls[key] = (calls[key] ?? 0) + 1), save(say, stopped));
  let stop = false;
  const { io, unsaved } = rig(
    {
      staged: counted("staged", good),
      file: counted("file", good),
      refused: counted("refused", refused),
      threw: counted("threw", async () => {
        throw new Error("The disk is full");
      }),
      again: counted("again", async (say) => (say("ok", "Saved it."), true)),
      nothing: counted("nothing", good),
      noTab: null,
      stopsHere: counted("stopsHere", async (say) => ((stop = true), say("warn", "Stopped while it waited for an answer"), false)),
      after: counted("after", good),
    },
    { stopped: () => stop },
  );
  unsaved.delete("nothing");
  // `again` is saved and holds unsaved work again at once.
  const inner = io.open;
  io.open = async (d) => {
    const save = await inner(d);
    return save && d.key === "again" ? async (say, stopped) => ((await save(say, stopped)) ? (unsaved.add("again"), true) : false) : save;
  };
  const where: Record<string, Doc> = { staged: { key: "staged", title: "Item.SData", where: "list", to: "The change list of Aurora." }, file: { key: "file", title: "Monster.SData", where: "disk", to: "Its file on the disk" } };
  const list = ["staged", "file", "refused", "threw", "again", "nothing", "noTab", "stopsHere", "after"].map((k) => where[k] ?? { key: k, title: k, where: "own" as const });
  const { ended } = await runAll(list, io, async () => undefined, () => [endedAs({ key: "unticked", title: "unticked" }, "skipped", "You left it unticked: it is still unsaved.")]);
  assert.deepEqual(ended.map((e) => [e.key, e.outcome, e.how]), [
    ["staged", "saved", "saved"],
    ["file", "saved", "saved"],
    ["refused", "failed", "kept"],
    ["threw", "failed", "kept"],
    ["again", "again", "kept"],
    ["nothing", "clean", "clean"],
    ["noTab", "notAttempted", "kept"],
    ["stopsHere", "cancelled", "kept"],
    ["after", "cancelled", "kept"],
    ["unticked", "skipped", "kept"],
  ]);
  assert.deepEqual(calls, { staged: 1, file: 1, refused: 1, threw: 1, again: 1, stopsHere: 1 }, "each save is made once: a failed one is not made again, and none after the stop");
  assert.deepEqual(ended.filter((e) => e.outcome === "saved").map((e) => e.to), ["The change list of Aurora.", "Its file on the disk"], "a saved document keeps where it went");
  const sections = sectionsOf(ended);
  assert.deepEqual(sections.map((s) => [s.title, s.rows.map((r) => r.key), s.goTo]), [
    ["Failed", ["refused", "threw"], true],
    ["Saved, and unsaved again", ["again"], true],
    ["Stopped", ["stopsHere", "after"], true],
    ["Never attempted", ["noTab"], true],
    ["Left unticked", ["unticked"], true],
    ["Staged in a client's change list", ["staged"], false],
    ["Written to the disk", ["file"], false],
    ["Nothing left to save", ["nothing"], false],
  ]);
  assert.equal(sections.reduce((n, s) => n + s.rows.length, 0), ended.length, "every document is in exactly one list");
  assert.match(sections[5]!.note, /Not in the client's files yet/);
  // A run that breaks off names what it never reached as never attempted.
  const broken = rig({ a: good, b: good }, { at: (i) => { if (i === 1) throw new Error("the window broke"); } });
  const off = await runAll(docs("a", "b"), broken.io, async () => undefined, () => []);
  assert.deepEqual(off.ended.map((e) => [e.key, e.outcome]), [["a", "saved"], ["b", "notAttempted"]]);
  assert.match(off.ended[1]!.why, /^Save all stopped before it: the window broke$/);
});

test("the summary always says that no database was written, and what waits for one", () => {
  assert.equal(databaseSaid([]), "Nothing was sent to a server's database: Save all never does.");
  assert.equal(
    databaseSaid([{ client: "Aurora", monsters: 2 }, { client: "Twin (C:\\one)", monsters: 1 }]),
    "Nothing was sent to a server's database: Save all never does. Values typed for a server's database still wait for their own review, in Review changes of that client's Monster table (Aurora: 2 monsters; Twin (C:\\one): 1 monster).",
  );
  const dialog = readFileSync("src/features/saveAll/SaveAllDialog.tsx", "utf8");
  assert.match(dialog, /sectionsOf\(ended\)\.map/);
  assert.match(dialog, /databaseSaid\(serverWaiting\(useServerDrafts\.getState\(\)\.drafts, namesNow\(\)\)\)/);
  assert.doesNotMatch(dialog, /dbApi|setServerDrafts|drafts: \{\}/, "it reads what waits and sends or drops none of it");
});
