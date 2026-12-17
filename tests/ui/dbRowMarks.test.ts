// The marks of an open record beside the old server's database and a monster's source, through the hooks the window
// uses (useDbRow.ts, useMonsterSource.ts) in React itself: after an Apply and an Undo a mark says what is true of the
// value on the screen, also while the database's side is being asked for again.
import { registerHooks } from "node:module";
import { test } from "node:test";
import assert from "node:assert/strict";
import { createElement } from "react";
import type { Get } from "../../src/features/record/form.ts";
import type { Beside } from "../../src/features/record/dbRow.ts";
import type { Held } from "../../src/lib/legacy/dbApi.ts";

// The window's own modules import each other without an extension, as Vite takes it.
registerHooks({
  resolve: (name, context, next) => {
    try {
      return next(name, context);
    } catch (e) {
      if (!name.startsWith(".")) throw e;
      return next(`${name}.ts`, context);
    }
  },
});
// As much of a page as React needs to run a component that draws nothing.
const page = Object.assign(new EventTarget(), { nodeType: 9, nodeName: "#document", activeElement: null, defaultView: null as unknown, documentElement: { style: {} } });
const box = () => Object.assign(new EventTarget(), { nodeType: 1, nodeName: "DIV", tagName: "DIV", namespaceURI: "http://www.w3.org/1999/xhtml", ownerDocument: page, textContent: "" });
/** What was asked of the backend, each answered by hand. */
const asked: { cmd: string; args: Record<string, unknown>; answer: (with_: unknown) => void }[] = [];
const invoke = (cmd: string, args: Record<string, unknown>) => new Promise((answer) => asked.push({ cmd, args, answer }));
class HTMLIFrameElement {}
Object.assign(globalThis, { window: Object.assign(globalThis, { HTMLIFrameElement, __TAURI_INTERNALS__: { invoke, transformCallback: () => 0 } }), document: page, localStorage: { getItem: () => null, setItem: () => undefined }, IS_REACT_ACT_ENVIRONMENT: true });
page.defaultView = globalThis;

const { act } = await import("react");
const { createRoot } = await import("react-dom/client");
const { useDbRow } = await import("../../src/features/record/useDbRow.ts");
const { useMonsterSource } = await import("../../src/features/record/useMonsterSource.ts");

const held = (text: string, agrees: boolean, more: Partial<Held> = {}): Held => ({ grid: "hp", text, agrees, part: null, at: null, low: false, ...more });
const at = (path: string[]) => ({ label: "", at: [path] });

/** A hook shown again and again with other arguments, as the window does. */
async function shown<A, T>(use: (a: A) => T, first: A) {
  let got: T;
  const root = createRoot(box() as never);
  const Show = ({ a }: { a: A }) => ((got = use(a)), null);
  const show = (a: A) => act(async () => root.render(createElement(Show, { a })));
  await show(first);
  return { show, got: () => got!, close: () => act(async () => root.unmount()) };
}
const answer = (cmd: string, value: unknown) => act(async () => {
  const last = asked.filter((x) => x.cmd === cmd).at(-1);
  assert.ok(last, `${cmd} was not asked`);
  last.answer(value);
  asked.splice(asked.indexOf(last), 1);
});

test("a mark follows Apply, Undo and Redo, and is right while the database's side is asked for again", async () => {
  const LIST = ["monsters"];
  const w = await shown((revision: number) => useDbRow(1, true, LIST, 5, false, revision), 1 as number);
  const mark = (text: string) => w.got()(at(["hp"]), () => text)?.agrees;
  const read = (value: string) => answer("legacy_db_values", [[held("100", value === "100")]]);
  assert.equal(mark("100"), undefined, "not read yet");
  await read("100");
  assert.equal(mark("100"), true);
  assert.equal(mark("999"), false, "typed");

  let revision = 1;
  // Apply 999, Undo to 100, Redo to 999.
  for (const value of ["999", "100", "999"]) {
    await w.show(++revision);
    assert.notEqual(mark(value), value !== "100", `${value}: no mark of the value before while it is asked again`);
    await read(value);
    assert.equal(mark(value), value === "100", `${value} once it was asked again`);
  }
  // The row moved in the list: what was read of the row that was there says nothing.
  await w.show(++revision);
  assert.equal(mark("100"), undefined);
  await w.close();
});

test("a skill level's mark follows an Apply too", async () => {
  const LIST = ["groups"];
  const w = await shown((revision: number) => useDbRow(1, true, LIST, 5, true, revision), 1 as number);
  const mark = (text: string) => w.got()(at(["levels", 1, "heal_hp"] as never), () => text)?.agrees;
  const rows = (value: string) => [[], [held("30", value === "30", { grid: "heal_hp" })]];
  await answer("legacy_db_values", rows("30"));
  assert.equal(mark("30"), true);
  await w.show(2);
  assert.notEqual(mark("31"), true);
  await answer("legacy_db_values", rows("31"));
  assert.equal(mark("31"), false);
  assert.equal(mark("30"), true, "undone, before it is asked again");
  await w.close();
});

test("a monster's copy beside its source follows an Apply, and nothing of another monster is shown meanwhile", async () => {
  const state = (revision: number, unsaved = revision) => ({ revision, unsaved, dirty: unsaved > 0 });
  const none = (): Beside | undefined => undefined;
  const w = await shown(([row, at]: [number, ReturnType<typeof state>]) => useMonsterSource(1, 0, row, none, at), [5, state(1)] as [number, ReturnType<typeof state>]);
  const from = (hp: string) => ({ sources: [{ source: { kind: "file", path: "C:\\a\\MonsterEx.SData" }, label: "C:\\a\\MonsterEx.SData", own: false }], chosen: 0, waits: null, mob: 5, values: { exp: "7" }, held: [held("100", hp === "100")], named: null, row: 5, entry: null, ep8: false, others: [], problem: null });
  const same = (text: string): Get => () => text;
  const mark = (text: string) => w.got()!.besideOf(at(["hp"]), same(text))?.agrees;
  await answer("monster_ex_from_server", from("100"));
  assert.equal(mark("100"), true);
  await w.show([5, state(2)]);
  assert.notEqual(mark("999"), true);
  await answer("monster_ex_from_server", from("999"));
  assert.equal(mark("999"), false);
  assert.equal(mark("100"), true);
  // A save changes the list's own file: asked again, and what was read stays until then.
  await w.show([5, state(2, 0)]);
  assert.equal(w.got()!.from?.values.exp, "7");
  await answer("monster_ex_from_server", { ...from("999"), values: { exp: "8" } });
  assert.equal(w.got()!.from?.values.exp, "8");
  // Only a source chosen just now is kept with the client.
  const keep = () => asked.filter((x) => x.cmd === "monster_ex_from_server").at(-1)!.args.keep;
  await act(async () => w.got()!.choose({ kind: "file", path: "C:\\b\\MonsterEx.SData" }));
  assert.equal(w.got()!.from, null, "another source's values are not this one's");
  assert.equal(keep(), true);
  await answer("monster_ex_from_server", from("999"));
  await w.show([5, state(3)]);
  assert.equal(keep(), false);
  await answer("monster_ex_from_server", from("999"));
  await w.show([6, state(3)]);
  assert.equal(w.got()!.from, null);
  assert.equal(mark("100"), undefined);
  await w.close();
});
