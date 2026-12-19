import { test } from "node:test";
import assert from "node:assert/strict";
import { COMMAND_IDS, DEFAULT_KEYS, matches, readKeys, rebind, refusal, reset, shown, useMapKeys, type Binding } from "../../src/lib/keyBindings.ts";
import { arrowStep } from "../../src/features/servermap/steps.ts";
import { nudgeOf } from "../../src/features/legacy/move3d.ts";

// What the studio keeps in the webview, for this file's own process: `rebind` and `reset` write it.
const kept = new Map<string, string>();
const store = { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => void kept.set(key, value) };
Object.defineProperty(globalThis, "localStorage", { value: store, configurable: true });

const read = (text: string | null) => readKeys({ getItem: () => text });
const key = (code: string, held: Partial<Binding> = {}): Binding => ({ code, ctrl: false, shift: false, alt: false, ...held });

test("the studio's own keys are the ones the map always had, and no two commands share one", () => {
  assert.deepEqual(
    (["undo", "redo", "redoAlso", "select", "move", "turn", "size", "copy", "paste", "duplicate", "remove", "look", "ground"] as const).map(shown),
    ["Ctrl+Z", "Ctrl+Y", "Ctrl+Shift+Z", "Q", "W", "E", "R", "Ctrl+C", "Ctrl+V", "Ctrl+D", "Delete", "F", "End"],
  );
  assert.deepEqual((["stepForward", "stepBack", "stepLeft", "stepRight", "up", "down", "turnLeft", "turnRight"] as const).map(shown), ["Up", "Down", "Left", "Right", "Page Up", "Page Down", "[", "]"]);
  assert.deepEqual((["flyForward", "flyLeft", "flyBack", "flyRight", "flyDown", "flyUp"] as const).map(shown), ["W", "A", "S", "D", "Q", "E"]);
  for (const id of COMMAND_IDS) assert.equal(refusal(DEFAULT_KEYS, id, DEFAULT_KEYS[id]), null, id);
});

test("kept keys are read over the studio's own, two commands that swapped keys too", () => {
  const one = read('{"select":{"code":"KeyT","ctrl":false,"shift":false,"alt":false}}');
  assert.deepEqual(one, { ...DEFAULT_KEYS, select: key("KeyT") });
  const swapped = read('{"select":{"code":"KeyW"},"move":{"code":"KeyQ"},"undo":{"code":"KeyU","ctrl":true,"alt":"yes"}}');
  assert.deepEqual(swapped, { ...DEFAULT_KEYS, select: key("KeyW"), move: key("KeyQ"), undo: key("KeyU", { ctrl: true }) });
});

test("what is missing, damaged, no key, or would give two commands one key is the studio's own", () => {
  const bad = [
    null, "", "null", "{", "[]", "3", '"x"', '{"select":4}', '{"select":null}', '{"select":{"code":7}}', '{"nothing":{"code":"KeyT"}}',
    '{"select":{"code":""}}', '{"select":{"code":"a b; <i>"}}', '{"select":{"code":"Escape"}}', '{"select":{"code":"Enter"}}',
    '{"select":{"code":"KeyW"}}', // Move's
    '{"copy":{"code":"KeyS","ctrl":true}}', // the studio's Save
    '{"stepLeft":{"code":"KeyJ","shift":true}}', // a step key is a key alone
    '{"look":{"code":"ArrowUp","ctrl":true}}', // a step key's, which answers with Ctrl held
  ];
  for (const text of bad) assert.deepEqual(read(text), DEFAULT_KEYS, String(text));
  assert.deepEqual(readKeys({ getItem: () => { throw new Error("blocked"); } }), DEFAULT_KEYS);
});

test("one kept key that cannot be had costs that key only", () => {
  // Copy on the studio's Save is refused; the Move tool's G beside it is kept.
  const kept = read('{"move":{"code":"KeyG"},"copy":{"code":"KeyS","ctrl":true}}');
  assert.deepEqual(kept.move, { code: "KeyG", ctrl: false, shift: false, alt: false });
  assert.deepEqual(kept.copy, DEFAULT_KEYS.copy);
  // Two commands that were given each other's keys keep them.
  const swapped = read('{"move":{"code":"KeyE"},"turn":{"code":"KeyW"}}');
  assert.equal(swapped.move.code, "KeyE");
  assert.equal(swapped.turn.code, "KeyW");
  // Two kept keys that are the same key both go back.
  assert.deepEqual(read('{"move":{"code":"KeyG"},"turn":{"code":"KeyG"}}'), DEFAULT_KEYS);
});

test("a key is a command's with exactly what is held; a step key and a fly key with Shift and Ctrl too", () => {
  assert.equal(matches({ code: "KeyZ", ctrlKey: true }, "undo"), true);
  assert.equal(matches({ code: "KeyZ", metaKey: true }, "undo"), true);
  assert.equal(matches({ code: "KeyZ" }, "undo"), false);
  assert.equal(matches({ code: "KeyZ", ctrlKey: true, shiftKey: true }, "undo"), false);
  assert.equal(matches({ code: "KeyZ", ctrlKey: true, shiftKey: true }, "redoAlso"), true);
  assert.equal(matches({ code: "KeyZ", ctrlKey: true, altKey: true }, "undo"), false);
  assert.equal(matches({ code: "KeyQ" }, "select"), true);
  assert.equal(matches({ code: "KeyQ", shiftKey: true }, "select"), false);
  assert.equal(matches({ code: "KeyQ", ctrlKey: true }, "select"), false);
  assert.equal(matches({ code: "KeyW" }, "select"), false);
  assert.equal(matches({ code: "ArrowUp", shiftKey: true, ctrlKey: true }, "stepForward"), true);
  assert.equal(matches({ code: "ArrowUp", altKey: true }, "stepForward"), false);
  assert.equal(matches({ code: "KeyW", shiftKey: true }, "flyForward"), true);
});

test("a key that another command has is refused with that command's name, and nothing changes", () => {
  const before = useMapKeys.getState();
  const refused = (why: string | null, says: RegExp) => (assert.ok(says.test(why ?? ""), `${why} is not ${says}`), assert.equal(useMapKeys.getState(), before), assert.equal(kept.size, 0));
  refused(rebind("copy", key("KeyZ", { ctrl: true })), /^Ctrl\+Z is the key of “Undo”/);
  refused(rebind("look", key("KeyQ")), /^Q is the key of “The Select tool”/);
  refused(rebind("look", key("ArrowUp", { ctrl: true })), /^Ctrl\+Up is the key of “Step what is chosen away from the camera/);
  refused(rebind("stepLeft", key("KeyC")), /^C is the key of “Copy”/);
  refused(rebind("flyUp", key("KeyW")), /^W is the key of “Fly forward/);
  refused(rebind("select", key("KeyS", { ctrl: true })), /^Ctrl\+S is the studio's key for “Save”/);
  refused(rebind("look", key("F11")), /^F11 is the studio's key/);
  refused(rebind("up", key("KeyU", { shift: true })), /takes a key alone/);
  refused(rebind("flyUp", key("KeyU", { ctrl: true })), /takes a key alone/);
  for (const code of ["Escape", "Enter", "NumpadEnter", "Tab"]) refused(rebind("look", key(code)), /^Escape, Enter and Tab stay as they are/);
  refused(rebind("look", key("")), /no place on the keyboard/);
});

test("the same key with other keys held is free, and the fly keys are a set of their own", () => {
  assert.equal(rebind("look", key("KeyZ", { ctrl: true, alt: true })), null);
  assert.equal(shown("look"), "Ctrl+Alt+Z");
  assert.equal(rebind("flyUp", key("KeyR")), null, "R is the Size tool's, not while the right button is held");
  assert.equal(rebind("flyDown", key("KeyS")), "S is the key of “Fly back”. Give that one another key first.");
  assert.equal(reset(), null);
  assert.equal(useMapKeys.getState(), DEFAULT_KEYS);
});

test("a change is in force at once, is kept, and one command or all go back to the studio's own", () => {
  assert.equal(rebind("select", key("KeyT")), null);
  assert.equal(shown("select"), "T");
  assert.equal(matches({ code: "KeyT" }, "select"), true);
  assert.equal(matches({ code: "KeyQ" }, "select"), false);
  assert.equal(rebind("look", key("KeyQ")), null, "the key Select gave up");
  // Only what differs is kept, and a start of the studio reads it back.
  assert.deepEqual(JSON.parse(kept.get("studio.mapKeys") ?? ""), { select: key("KeyT"), look: key("KeyQ") });
  assert.deepEqual(readKeys(store), useMapKeys.getState());
  // Select's own key is Look's by now: its reset is refused like any change.
  assert.equal(reset("select"), "Q is the key of “Look at what is chosen”. Give that one another key first.");
  assert.equal(shown("select"), "T");
  assert.equal(reset("look"), null);
  assert.equal(shown("look"), "F");
  assert.equal(reset("select"), null);
  assert.equal(shown("select"), "Q");
  assert.deepEqual(readKeys(store), DEFAULT_KEYS);
  assert.equal(rebind("undo", key("KeyU", { ctrl: true })), null);
  assert.equal(reset(), null);
  assert.equal(useMapKeys.getState(), DEFAULT_KEYS);
  assert.equal(kept.get("studio.mapKeys"), "{}");
});

test("the handlers ask the keys in force: a changed step key steps, and the old one does nothing", () => {
  const east = { x: 1, z: 0 }, press = (code: string) => ({ code, key: code, shiftKey: false });
  assert.equal(rebind("stepForward", key("KeyI")), null);
  assert.equal(rebind("turnRight", key("KeyO")), null);
  assert.deepEqual(arrowStep("KeyI", true, 0), [0, 10]);
  assert.equal(arrowStep("ArrowUp", false, 0), null);
  assert.deepEqual(nudgeOf(press("KeyI"), east), { dx: 0, dy: 0, dz: 1, turn: 0 });
  assert.deepEqual(nudgeOf(press("KeyO"), east), { dx: 0, dy: 0, dz: 0, turn: Math.PI / 180 });
  assert.equal(nudgeOf(press("ArrowUp"), east), null);
  assert.equal(nudgeOf(press("BracketRight"), east), null);
  reset();
  assert.deepEqual(arrowStep("ArrowUp", false, 0), [0, 1]);
  assert.deepEqual(nudgeOf(press("BracketRight"), east), { dx: 0, dy: 0, dz: 0, turn: Math.PI / 180 });
});
