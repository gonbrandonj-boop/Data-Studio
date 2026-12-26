import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  bindingOf, changed, controlKeeps, DEFAULT_MODEL_KEYS, fixedWhy, followKeyboard, keyboardAt, labelOf, matches, meshAction, MODEL_ACTIONS, MODEL_KEYS_STORE, OPEN_WINDOW, putInForce, readModelKeys, rebind, refusal, reset, scopeOf, shown, useModelKeys, writeModelKeys,
  type Binding, type KeyPress, type ModelAction, type ModelKeys, type Rebound,
} from "../../src/lib/modelKeys.ts";
import { RESERVED } from "../../src/lib/keyBindings.ts";

// What the studio keeps in the webview, for this file's own process.
const kept = new Map<string, string>();
const store = { getItem: (name: string) => kept.get(name) ?? null, setItem: (name: string, value: string) => void kept.set(name, value) };
Object.defineProperty(globalThis, "localStorage", { value: store, configurable: true });

const D = DEFAULT_MODEL_KEYS;
const key = (code: string, held: Partial<Binding> = {}): Binding => ({ code, ctrl: false, shift: false, alt: false, ...held });
const read = (text: string | null) => readModelKeys({ getItem: () => text });
const stored = (keys: unknown, version: unknown = 1) => read(JSON.stringify({ version, keys }));
const given = (r: Rebound): ModelKeys => ("keys" in r ? r.keys : assert.fail(r.why));
const whyNot = (r: Rebound): string => ("why" in r ? r.why : assert.fail("it was not refused"));

test("the studio's own keys are today's, and none clash where they are heard together", () => {
  assert.deepEqual(Object.fromEntries(MODEL_ACTIONS.map((id) => [id, `${scopeOf(id)} ${shown(D[id])}`])), {
    undo: "both Ctrl+Z", redo: "both Ctrl+Y", redoAlso: "both Ctrl+Shift+Z", letGo: "both Escape",
    select: "both Q", move: "both W", turn: "both E", scale: "both R", frame: "both F", remove: "both Delete",
    points: "mesh 1", edges: "mesh 2", faces: "mesh 3", selectAll: "mesh Ctrl+A", uvs: "mesh U", paint: "mesh B", lasso: "mesh L",
    knife: "mesh K", inset: "mesh I", bevel: "mesh Ctrl+B", loopCut: "mesh C", soft: "mesh O", apply: "mesh Enter", takeBack: "mesh Backspace",
    duplicate: "scene Shift+D", duplicateLinked: "scene Alt+D", hide: "scene H", isolate: "scene Shift+H", rename: "scene F2",
    group: "scene Ctrl+G", parent: "scene Ctrl+P", axes: "scene X", editMesh: "scene Tab",
  });
  // Each can be had again by a reset, so no two share a key.
  for (const id of MODEL_ACTIONS) assert.ok("keys" in reset(D, id), id);
});

/** What the mesh editor's handler did with a key before its keys could be changed, after undo and redo; and L, which
 *  did nothing then and switches between the box and the lasso since. The keys of the mesh tools did nothing then
 *  either: K, I, C, O, Enter, Backspace and Ctrl+B. */
function before(e: { key: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean }): ModelAction | null {
  const k = e.key.length === 1 ? e.key.toUpperCase() : e.key;
  if (e.ctrlKey || e.metaKey || e.altKey) return !(e.ctrlKey || e.metaKey) || e.altKey ? null : k === "A" ? "selectAll" : k === "B" ? "bevel" : null;
  const plain: Record<string, ModelAction> = { 1: "points", 2: "edges", 3: "faces", Q: "select", W: "move", E: "turn", R: "scale", F: "frame", U: "uvs", B: "paint", L: "lasso", Delete: "remove", Escape: "letGo", K: "knife", I: "inset", C: "loopCut", O: "soft", Enter: "apply", Backspace: "takeBack" };
  return plain[k] ?? null;
}

test("with nothing stored every key does in the mesh editor what it did, on any keyboard, whatever is held", () => {
  const presses: [string, string][] = [
    ...[..."ABCDEFGHIJKLMNOPQRSTUVWXYZ"].flatMap((c): [string, string][] => [[c.toLowerCase(), `Key${c}`], [c, `Key${c}`]]),
    ...[..."0123456789"].flatMap((c): [string, string][] => [[c, `Digit${c}`], [c, `Numpad${c}`]]),
    ["a", "KeyQ"], ["q", "KeyA"], ["z", "KeyW"], ["w", "KeyZ"], ["&", "Digit1"], ["é", "Digit2"], ["\"", "Digit3"], // a French keyboard
    ["'", "KeyQ"], [",", "KeyW"], [".", "KeyE"], ["u", "KeyF"], ["x", "KeyB"], // a Dvorak one
    ["й", "KeyQ"], ["Й", "KeyQ"], ["ф", "KeyA"], ["!", "Digit1"], ["@", "Digit2"], ["Dead", "KeyE"], ["Process", "KeyQ"],
    ["Delete", "Delete"], ["Delete", "NumpadDecimal"], ["Escape", "Escape"], ["Escape", "CapsLock"], ["Tab", "Tab"], ["Enter", "Enter"], [" ", "Space"], ["F2", "F2"], ["End", "Numpad1"], ["ArrowUp", "ArrowUp"], ["Backspace", "Backspace"],
  ];
  for (const [typed, code] of presses)
    for (let held = 0; held < 16; held++) {
      const e = { key: typed, code, ctrlKey: !!(held & 1), shiftKey: !!(held & 2), altKey: !!(held & 4), metaKey: !!(held & 8) };
      const now = meshAction(e, D);
      // Undo and redo are heard before the registry is asked (keyAct), so the handler does nothing for them here.
      const does = now === "undo" || now === "redo" || now === "redoAlso" ? null : now;
      assert.equal(does, before(e), JSON.stringify(e));
    }
});

test("a key is matched with exactly what is held, and named by what it types", () => {
  assert.equal(matches({ code: "KeyD", shiftKey: true }, D.duplicate), true);
  assert.equal(matches({ code: "KeyD" }, D.duplicate), false);
  assert.equal(matches({ code: "KeyG", key: "g", metaKey: true }, D.group), true);
  assert.equal(matches({ code: "KeyH", key: "H", shiftKey: true }, D.hide), false);
  assert.equal(matches({ code: "KeyH", key: "H", shiftKey: true }, D.isolate), true);
  assert.deepEqual(bindingOf({ code: "Numpad7", key: "7" }), key("Digit7"));
  assert.equal(shown(bindingOf({ code: "BracketLeft", key: "{", shiftKey: true, ctrlKey: true })), "Ctrl+Shift+[");
});

test("a changed key acts and the old one does nothing; a chosen key is exact, and wins over Shift with another", () => {
  const keys = given(rebind(given(rebind(D, "move", key("KeyG"))), "uvs", key("KeyQ", { shift: true })));
  const press = (typed: string, held: Partial<KeyPress> = {}) => meshAction({ code: `Key${typed.toUpperCase()}`, key: typed, ...held }, keys);
  assert.equal(press("g"), "move");
  assert.equal(press("w"), null);
  assert.equal(press("G", { shiftKey: true }), null);
  assert.equal(press("Q", { shiftKey: true }), "uvs");
  assert.equal(press("q"), "select");
  assert.equal(press("x"), null, "a key of whole objects does nothing in the mesh editor");
});

test("a key another action has in the same place is refused with that action's name, and nothing changes", () => {
  const copy = structuredClone(D);
  assert.match(whyNot(rebind(D, "uvs", key("KeyB"))), /^B is the key of “Take up or put down the brush”.*Nothing was changed\.$/);
  assert.match(whyNot(rebind(D, "uvs", key("KeyQ"))), /“The Select tool”/, "mesh meets both");
  assert.match(whyNot(rebind(D, "select", key("KeyH"))), /“Hide”/, "both meets scene");
  assert.match(whyNot(rebind(D, "hide", key("KeyX"))), /“Switch between/);
  assert.deepEqual(D, copy);
});

test("actions never heard together may share a key", () => {
  const keys = given(rebind(D, "hide", key("KeyU")));
  assert.equal(shown(keys.hide), "U");
  assert.equal(shown(keys.uvs), "U");
  assert.equal(meshAction({ code: "KeyU", key: "u" }, keys), "uvs");
  assert.equal(shown(given(rebind(D, "paint", key("KeyX"))).paint), "X");
});

test("the keys of the studio, of Windows and of moving about are refused; plain keys are not", () => {
  const no: Binding[] = [
    ...["Tab", "Enter", "NumpadEnter", "Escape", "Backspace", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "ControlLeft", "Shift", "AltRight", "Alt", "Meta", "AltGraph", "CapsLock", "F5", "F11", "F12", "", "a b"].map((c) => key(c)),
    ...["KeyS", "KeyC", "KeyV", "KeyX", "KeyF", "KeyW", "Tab", "F5"].map((c) => key(c, { ctrl: true })),
    key("F4", { alt: true }), key("Tab", { shift: true }), key("F12", { shift: true }),
    ...RESERVED.map(([k]) => k),
  ];
  for (const to of no) assert.match(whyNot(rebind(D, "frame", to)), /Nothing was changed\.$/, JSON.stringify(to));
  assert.match(whyNot(rebind(D, "editMesh", key("Tab"))), /^Tab, Enter, Escape/, "a default the user may not choose");
  for (const code of ["KeyT", "Digit7", "Space", "Comma", "F3", "Home"]) assert.equal(refusal(D, "frame", key(code)), null, code);
  assert.equal(refusal(D, "frame", key("KeyT", { ctrl: true, alt: true })), null);
});

test("Undo, Redo and Escape can neither be changed nor taken", () => {
  for (const id of ["undo", "redo", "redoAlso", "letGo"] as const) {
    assert.ok(fixedWhy(id), id);
    assert.match(whyNot(rebind(D, id, key("KeyT"))), /cannot be changed/);
    if (id === "letGo") continue;
    for (const other of ["uvs", "hide", "move"] as const) {
      const why = whyNot(rebind(D, other, D[id]));
      assert.ok(why.includes(`“${labelOf(id)}”. That one cannot be changed.`), why);
    }
  }
  assert.deepEqual(MODEL_ACTIONS.filter((id) => fixedWhy(id)), ["undo", "redo", "redoAlso", "letGo", "apply"]);
});

test("changed keys are kept and read back, only those that differ, two that swapped too", () => {
  let keys = given(rebind(D, "move", key("KeyG")));
  keys = given(rebind(keys, "turn", key("KeyW")));
  keys = given(rebind(keys, "move", key("KeyE")));
  writeModelKeys(store, keys);
  assert.deepEqual(JSON.parse(kept.get(MODEL_KEYS_STORE) ?? ""), { version: 1, keys: { move: key("KeyE"), turn: key("KeyW") } });
  assert.deepEqual(readModelKeys(store), keys);
  kept.clear();
  writeModelKeys({ setItem: () => { throw new Error("full"); } }, keys);
});

test("a kept list that cannot be read, or that a later studio wrote, is the studio's own", () => {
  for (const text of [null, "", "{", "null", "3", "[]", '"x"', "{}", '{"version":1}', '{"version":1,"keys":null}', '{"version":1,"keys":7}']) assert.deepEqual(read(text), D, String(text));
  for (const version of [2, 0, "1", null]) assert.deepEqual(stored({ move: key("KeyG") }, version), D, String(version));
  assert.deepEqual(readModelKeys({ getItem: () => { throw new Error("blocked"); } }), D);
});

test("one bad kept entry costs that entry only", () => {
  const bad: Record<string, unknown>[] = [
    { nothing: key("KeyT") }, { __proto__x: 1 }, { uvs: null }, { uvs: 4 }, { uvs: { code: 7 } }, { uvs: { code: "KeyT", ctrl: "yes" } }, { uvs: key("a b") },
    { uvs: key("Tab") }, { uvs: key("KeyS", { ctrl: true }) }, { uvs: key("KeyZ", { ctrl: true }) }, { uvs: key("KeyQ") }, { undo: key("KeyT") }, { letGo: key("KeyT") },
  ];
  for (const entry of bad) assert.deepEqual(stored({ move: key("KeyG"), ...entry }), { ...D, move: key("KeyG") }, JSON.stringify(entry));
  assert.deepEqual(stored({ move: { code: "KeyG" } }).move, key("KeyG"), "what is not said to be held is not");
  // Refusing one gives back its own key, which another kept entry had taken: that one goes back too.
  assert.deepEqual(stored({ move: key("Tab"), turn: key("KeyW"), uvs: key("KeyT") }), { ...D, uvs: key("KeyT") });
});

test("one action or all go back to the studio's own, refused while another action has that key", () => {
  const keys = given(rebind(given(rebind(D, "move", key("KeyG"))), "uvs", key("KeyW")));
  assert.match(whyNot(reset(keys, "move")), /^W is the key of “Show or hide the UV view”/);
  const back = given(reset(given(reset(keys, "uvs")), "move"));
  assert.equal(MODEL_ACTIONS.some((id) => changed(back, id)), false);
  assert.deepEqual(given(reset(keys)), D);
  const mesh = given(rebind(D, "editMesh", key("KeyM")));
  assert.equal(shown(given(reset(mesh, "editMesh")).editMesh), "Tab", "a reset gives Tab back, which a change cannot");
});

test("a change is in force at once and kept; a refused one changes and keeps nothing", () => {
  kept.clear();
  const was = useModelKeys.getState();
  assert.match(putInForce(rebind(was, "uvs", key("KeyB"))) ?? "", /^B is the key/);
  assert.equal(useModelKeys.getState(), was);
  assert.equal(kept.size, 0);
  assert.equal(putInForce(rebind(was, "uvs", key("KeyT"))), null);
  assert.equal(shown(useModelKeys.getState().uvs), "T");
  assert.deepEqual(readModelKeys(store), useModelKeys.getState());
  assert.equal(putInForce(reset(useModelKeys.getState())), null);
  assert.deepEqual(readModelKeys(store), D);
});

/** An element as `controlKeeps` asks it: what its nearest control is by selector, `drawn` for a 3D or UV view. */
const on = (control: string | null, drawn = false) => ({ closest: (list: string) => (control && list.split(", ").includes(control) ? { matches: () => drawn } : null) }) as unknown as Element;

test("Tab, Enter and Space belong to the control they are pressed on, and to the model only in a view or on nothing", () => {
  const press = (code: string, held: Partial<KeyPress> = {}): KeyPress => ({ code, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...held });
  const CONTROLS = ["a[href]", "button", "input", "select", "textarea", "summary", "[tabindex]", '[role="treeitem"]'];
  for (const control of CONTROLS)
    for (const e of [press("Tab"), press("Tab", { shiftKey: true }), press("Enter"), press("NumpadEnter"), press("Space", { key: " " })]) assert.equal(controlKeeps(e, on(control)), true, `${control} ${e.code}`);
  // The view has a tabindex too, and is no control; body has none; and any other key is the model's as before.
  assert.equal(controlKeeps(press("Tab"), on("[tabindex]", true)), false);
  assert.equal(controlKeeps(press("Tab"), on(null)), false);
  assert.equal(controlKeeps(press("Tab"), null), false);
  for (const code of ["KeyW", "Delete", "F2", "Escape"]) assert.equal(controlKeeps(press(code), on("button")), false, code);
});

test("a button that lost the keyboard by being switched off still keeps Tab, Enter and Space from the model", () => {
  const press = (code: string): KeyPress => ({ code, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false });
  const body = {} as unknown as Element;
  const had = (control: string | null, isConnected: boolean, drawn = false) => Object.assign(on(control, drawn), { isConnected });
  // Pressed on something: that is where the key is, whatever had the keyboard before.
  const eye = on("button");
  assert.equal(keyboardAt(eye, body, had("input", true)), eye);
  // On nothing: the control that had the keyboard last keeps the three keys, while it is on the page.
  const lost = had("button", true);
  assert.equal(keyboardAt(body, body, lost), lost);
  for (const code of ["Tab", "Enter", "Space"]) assert.equal(controlKeeps(press(code), keyboardAt(body, body, lost)), true, code);
  // One that is gone from the page keeps nothing, and neither does a drawn view or a mouse press (which leaves none).
  assert.equal(keyboardAt(body, body, had("button", false)), null);
  assert.equal(controlKeeps(press("Tab"), keyboardAt(body, body, had("[tabindex]", true, true))), false);
  assert.equal(keyboardAt(body, body, null), null);
  // The page is followed for what gets the keyboard and for a mouse press, before any handler of a tab.
  const heard: [string, boolean][] = [];
  followKeyboard({ addEventListener: (name: string, _: unknown, first: boolean) => void heard.push([name, first]) } as unknown as Document);
  assert.deepEqual(heard, [["focusin", true], ["pointerdown", true]]);
  // The scene gives the keyboard back when its change is made.
  assert.match(readFileSync("src/features/legacy/scene/SceneTab.tsx", "utf8"), /useKeyboardBack\(busy\);/);
});

test("no key reaches the scene or the mesh while a window is open over the page", () => {
  assert.equal(OPEN_WINDOW, '[role="dialog"], [aria-modal]');
  const scene = readFileSync("src/features/legacy/scene/SceneTab.tsx", "utf8");
  // Before the first key is looked at: Delete, Escape and Tab with the picture's window open are that window's.
  assert.match(scene, /k\.editing !== null \|\| !k\.view \|\| document\.querySelector\(OPEN_WINDOW\)\) return;[\s\S]*?saveScene\(k\.view[\s\S]*?keyAct\(e, typing\)[\s\S]*?if \(typing \|\| controlKeeps\(e, keyboardAt\(at, document\.body\)\)\) return;\s+const action = sceneAction\(e, k\.bound\);/);
  const mesh = readFileSync("src/features/legacy/edit3d/MeshEditor.tsx", "utf8");
  assert.match(mesh, /e\.defaultPrevented \|\| document\.querySelector\(OPEN_WINDOW\)\) return;[\s\S]*?keyAct\(e, typing\)/);
  assert.match(readFileSync("src/components/Modal.tsx", "utf8"), /role="dialog" aria-modal="true"/);
  // The drawn views are told from the controls by their role.
  for (const view of ["scene/SceneViewport", "edit3d/EditViewport", "edit3d/UvPane"]) assert.match(readFileSync(`src/features/legacy/${view}.tsx`, "utf8"), /ref=\{host\} role="application"/, view);
});

test("the mesh editor asks the registry, and a box typed in keeps its keys", () => {
  const editor = readFileSync("src/features/legacy/edit3d/MeshEditor.tsx", "utf8");
  assert.match(editor, /const typing = !!at\?\.closest\(TYPING\) \|\| at instanceof HTMLSelectElement;/);
  // In this order: the window the keys are changed in, undo and redo, a box typed in, and only then the registry.
  assert.match(editor, /if \(k\.choosingKeys\) return;\s+const history = keyAct\(e, typing\);[\s\S]*?if \(typing \|\| controlKeeps\(e, keyboardAt\(at, document\.body\)\)\) return;\s+const action = meshAction\(e, k\.bound\);/);
  assert.match(editor, /const bound = useModelKeys\(\);/);
  assert.doesNotMatch(editor, /e\.key\b|e\.code\b/, "no key is named in the handler");
  for (const id of MODEL_ACTIONS.filter((a) => scopeOf(a) !== "scene" && !["undo", "redo", "redoAlso"].includes(a))) assert.match(editor, new RegExp(`action(: | === )"${id}"`), id);
  assert.match(editor, /label="Keys of the model editor" onClick=\{\(\) => setChoosingKeys\(true\)\}/);
});
