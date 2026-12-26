// The keys of the model editor that the user can change, kept across restarts. The mesh editor's handler
// (legacy/edit3d/MeshEditor.tsx) asks `meshAction`; its tooltips ask `shown`; legacy/scene/KeysDialog.tsx changes them.
// The 3D map's keys are a list of their own (keyBindings.ts), which this one follows.

import { useEffect, useRef } from "react";
import { create } from "zustand";
import { keyText, RESERVED, type Binding, type KeyLike } from "./keyBindings.ts";

export type { Binding };
/** Where a key is heard: while a mesh's points and faces are edited, while whole objects are, or in both. */
export type Scope = "mesh" | "scene" | "both";
/** What is read of a key event. Without `key`, the place on the keyboard is the key. */
export type KeyPress = KeyLike & { key?: string };

const key = (code: string, held: Partial<Binding> = {}): Binding => ({ code, ctrl: false, shift: false, alt: false, ...held });
const CTRL = { ctrl: true }, SHIFT = { shift: true };

interface Action {
  label: string;
  scope: Scope;
  binding: Binding;
  /** Why its key cannot be changed; without it, it can. */
  fixed?: string;
}
const HISTORY = "The model's own page uses this key for the same steps.";
const table = <Id extends string>(rows: Record<Id, Action>) => rows;
const ACTIONS = table({
  undo: { label: "Undo", scope: "both", binding: key("KeyZ", CTRL), fixed: HISTORY },
  redo: { label: "Redo", scope: "both", binding: key("KeyY", CTRL), fixed: HISTORY },
  redoAlso: { label: "Redo, a second key", scope: "both", binding: key("KeyZ", { ctrl: true, shift: true }), fixed: HISTORY },
  letGo: { label: "Drop a drag, or select nothing", scope: "both", binding: key("Escape"), fixed: "Escape is the way out everywhere in the studio." },
  select: { label: "The Select tool", scope: "both", binding: key("KeyQ") },
  move: { label: "The Move tool", scope: "both", binding: key("KeyW") },
  turn: { label: "The Turn tool", scope: "both", binding: key("KeyE") },
  scale: { label: "The Scale tool", scope: "both", binding: key("KeyR") },
  frame: { label: "Look at what is selected", scope: "both", binding: key("KeyF") },
  remove: { label: "Delete what is selected", scope: "both", binding: key("Delete") },
  points: { label: "Select points", scope: "mesh", binding: key("Digit1") },
  edges: { label: "Select edges", scope: "mesh", binding: key("Digit2") },
  faces: { label: "Select faces", scope: "mesh", binding: key("Digit3") },
  selectAll: { label: "Select everything", scope: "mesh", binding: key("KeyA", CTRL) },
  uvs: { label: "Show or hide the UV view", scope: "mesh", binding: key("KeyU") },
  paint: { label: "Take up or put down the brush", scope: "mesh", binding: key("KeyB") },
  lasso: { label: "Switch between a box and a lasso", scope: "mesh", binding: key("KeyL") },
  knife: { label: "Take up or put down the knife", scope: "mesh", binding: key("KeyK") },
  inset: { label: "The Inset tool", scope: "mesh", binding: key("KeyI") },
  bevel: { label: "The Bevel tool", scope: "mesh", binding: key("KeyB", CTRL) },
  loopCut: { label: "The Loop cut tool", scope: "mesh", binding: key("KeyC") },
  soft: { label: "Switch soft editing on or off", scope: "mesh", binding: key("KeyO") },
  apply: { label: "Make the edit that is shown on the mesh", scope: "mesh", binding: key("Enter"), fixed: "Enter makes what is shown everywhere in the studio." },
  takeBack: { label: "Take back the knife's last place", scope: "mesh", binding: key("Backspace") },
  duplicate: { label: "Duplicate",scope: "scene", binding: key("KeyD", SHIFT) },
  duplicateLinked: { label: "Duplicate as a linked instance", scope: "scene", binding: key("KeyD", { alt: true }) },
  hide: { label: "Hide", scope: "scene", binding: key("KeyH") },
  isolate: { label: "Show only this", scope: "scene", binding: key("KeyH", SHIFT) },
  rename: { label: "Rename", scope: "scene", binding: key("F2") },
  group: { label: "Group", scope: "scene", binding: key("KeyG", CTRL) },
  parent: { label: "Set the parent", scope: "scene", binding: key("KeyP", CTRL) },
  axes: { label: "Switch between the object's own axes and the world's", scope: "scene", binding: key("KeyX") },
  editMesh: { label: "Edit the object's mesh", scope: "scene", binding: key("Tab") },
});
export type ModelAction = keyof typeof ACTIONS;
export type ModelKeys = Readonly<Record<ModelAction, Binding>>;
export const MODEL_ACTIONS = Object.keys(ACTIONS) as ModelAction[];
export const DEFAULT_MODEL_KEYS = Object.fromEntries(MODEL_ACTIONS.map((id) => [id, ACTIONS[id].binding])) as ModelKeys;

export const labelOf = (id: ModelAction): string => ACTIONS[id].label;
export const scopeOf = (id: ModelAction): Scope => ACTIONS[id].scope;
/** Why the action's key cannot be changed; null: it can. */
export const fixedWhy = (id: ModelAction): string | null => (ACTIONS[id] as Action).fixed ?? null;
/** A key in words: "Ctrl+Shift+Z". */
export const shown = keyText;

const same = (a: Binding, b: Binding) => a.code === b.code && a.ctrl === b.ctrl && a.shift === b.shift && a.alt === b.alt;
/** Whether the action's key is not the studio's own. */
export const changed = (keys: ModelKeys, id: ModelAction): boolean => !same(keys[id], DEFAULT_MODEL_KEYS[id]);

const PRINTED: Record<string, string> = {
  " ": "Space", "[": "BracketLeft", "]": "BracketRight", "-": "Minus", "=": "Equal", ",": "Comma", ".": "Period",
  "/": "Slash", "\\": "Backslash", ";": "Semicolon", "'": "Quote", "`": "Backquote",
};
const NO_NAME = /^(Dead|Unidentified|Process)$/;

/** The key pressed, named by what it types: Q is the key that types q, wherever the keyboard has it, and 1 is also
 *  the number pad's. A key that types something else is named by its place. "": it types a letter of another
 *  alphabet, and is not taken for the Latin one in its place. */
function codeOf(e: KeyPress): string {
  const typed = e.key;
  if (!typed) return e.code;
  if (/^[a-z]$/i.test(typed)) return `Key${typed.toUpperCase()}`;
  if (/^[0-9]$/.test(typed)) return `Digit${typed}`;
  if (PRINTED[typed]) return PRINTED[typed];
  if (typed.length > 1 && !NO_NAME.test(typed)) return typed;
  return /^(Key|Digit)/.test(e.code) && !e.shiftKey && !e.altKey ? "" : e.code;
}

/** The key pressed with what is held, as a binding. */
export const bindingOf = (e: KeyPress): Binding => ({ code: codeOf(e), ctrl: !!(e.ctrlKey || e.metaKey), shift: !!e.shiftKey, alt: !!e.altKey });

/** Whether the key event is the binding, with exactly what is held. */
export const matches = (e: KeyPress, binding: Binding): boolean => same(bindingOf(e), binding);

/** What the key does in the mesh editor; null: nothing. The studio's own keys there always answered with Shift held
 *  too, and still do where Shift with the key is no other action's. A key the user chose is exact. */
export function meshAction(e: KeyPress, keys: ModelKeys): ModelAction | null {
  const heard = MODEL_ACTIONS.filter((id) => scopeOf(id) !== "scene");
  const exact = heard.find((id) => matches(e, keys[id]));
  if (exact || !e.shiftKey) return exact ?? null;
  const alone = { ...e, shiftKey: false };
  return heard.find((id) => !changed(keys, id) && matches(alone, keys[id])) ?? null;
}

/** What the key does while whole objects are edited; null: nothing. Exactly the key with exactly what is held. */
export function sceneAction(e: KeyPress, keys: ModelKeys): ModelAction | null {
  return MODEL_ACTIONS.find((id) => scopeOf(id) !== "mesh" && matches(e, keys[id])) ?? null;
}

/** A window over the page: while one is open every key is its own, and none reaches the scene or the mesh behind it. */
export const OPEN_WINDOW = '[role="dialog"], [aria-modal]';
/** The keys that go from one control to the next, or press the one that has the keyboard. */
const CONTROL_KEYS = /^(Tab|Enter|NumpadEnter|Space)$/;
/** What can have the keyboard; and the drawn views, which have it for the model's own keys. */
const CONTROL = 'a[href], button, input, select, textarea, summary, [contenteditable], [tabindex], [role="treeitem"]';
const DRAWN_VIEW = '[role="application"]';

/** Whether the key belongs to the control it is pressed on (`at`) and to no action of the model: Tab, Enter and Space
 *  are the model's only while a drawn view has the keyboard, or nothing has. */
export function controlKeeps(e: KeyPress, at: Pick<Element, "closest"> | null): boolean {
  if (!at || !CONTROL_KEYS.test(codeOf(e))) return false;
  const control = at.closest(CONTROL);
  return !!control && !control.matches(DRAWN_VIEW);
}

/** What last had the keyboard on this page. A button that is switched off while its change is made loses the
 *  keyboard to nothing; that nothing is not the drawn view. A press of the mouse begins anew. */
let last: Element | null = null;

/** Follows the keyboard on `page`: what gets it, and a mouse press, which takes it away from what had it. */
export function followKeyboard(page: Pick<Document, "addEventListener">): void {
  page.addEventListener("focusin", (e) => void (last = e.target instanceof Element ? e.target : null), true);
  page.addEventListener("pointerdown", () => void (last = null), true);
}
if (typeof document !== "undefined") followKeyboard(document);

/** Where a key is pressed, for [`controlKeeps`]: on `target`; with the keyboard on nothing (`nothing`, the page's
 *  body), on the control that had it last and is still on the page, else on nothing. */
export function keyboardAt<T extends Pick<Element, "closest">>(target: T | null, nothing: unknown, had: (T & { isConnected: boolean }) | null = last as never): T | null {
  if (target !== nothing) return target;
  return had?.isConnected ? had : null;
}

/** Gives the keyboard back to the control that lost it while a change was made (`busy`), once the change is made and
 *  the control can be pressed again: the next Tab goes on from it, and the next Space presses it. */
export function useKeyboardBack(busy: boolean): void {
  const first = useRef(true);
  useEffect(() => {
    if (first.current) return void (first.current = false);
    if (busy || document.activeElement !== document.body) return;
    if (last instanceof HTMLElement && last.isConnected && !last.matches(":disabled")) last.focus({ preventScroll: true });
  }, [busy]);
}

/** Every key's name is letters and digits. */
const CODE = /^[A-Za-z0-9]{1,32}$/;
const HELD = /^((Control|Shift|Alt|Meta|OS)(Left|Right)?|AltGraph|Fn|CapsLock|NumLock|ScrollLock)$/;
const KEPT = /^(Tab|Enter|NumpadEnter|Escape|Backspace|Arrow(Up|Down|Left|Right))$/;
/** Keys of the studio's window and of Windows, whatever is held with them. */
const WINDOW_KEYS = /^(F5|F11|F12)$/;
/** More keys of the studio and of Windows, beside RESERVED (App.tsx, railRules.ts, drawer/rules.ts, LegacyModel.tsx). */
const OWNED: readonly (readonly [key: Binding, does: string])[] = [
  ...RESERVED,
  [key("KeyC", CTRL), "Copy"],
  [key("KeyV", CTRL), "Paste"],
  [key("KeyX", CTRL), "Cut"],
  [key("KeyF", CTRL), "Find in the page"],
  [key("KeyW", CTRL), "Close"],
  [key("KeyR", CTRL), "Load the window again"],
  [key("KeyB", CTRL), "The side bar"],
  [key("KeyB", { ctrl: true, alt: true }), "The drawer"],
  [key("KeyI", CTRL), "The model's inspector"],
  [key("Digit1", CTRL), "The first area"],
  [key("Digit2", CTRL), "The second area"],
  [key("Backslash", CTRL), "The tab beside"],
  [key("F4", { alt: true }), "Close the window"],
  [key("Space", { alt: true }), "The window's menu"],
];

const meet = (a: Scope, b: Scope) => a === b || a === "both" || b === "both";

/** The refusal when another action heard in the same place has the key. */
function taken(keys: ModelKeys, id: ModelAction, to: Binding): string | null {
  const other = MODEL_ACTIONS.find((o) => o !== id && same(keys[o], to) && (fixedWhy(o) !== null || meet(scopeOf(o), scopeOf(id))));
  if (!other) return null;
  const then = fixedWhy(other) ? "That one cannot be changed." : "Give that one another key first.";
  return `${shown(to)} is the key of “${labelOf(other)}”. ${then} Nothing was changed.`;
}

/** Why the action cannot have the key `to` among `keys`, in words for the user. null: it can. */
export function refusal(keys: ModelKeys, id: ModelAction, to: Binding): string | null {
  const fixed = fixedWhy(id);
  if (fixed) return `The key of “${labelOf(id)}” cannot be changed. ${fixed}`;
  if (!CODE.test(to.code)) return "The studio cannot read that key. Nothing was changed.";
  if (HELD.test(to.code)) return "That key is only held with others, so it cannot be a key alone. Nothing was changed.";
  if (KEPT.test(to.code)) return "Tab, Enter, Escape, Backspace and the arrow keys stay as they are, so no action can be given them. Nothing was changed.";
  const owner = OWNED.find(([k]) => same(k, to));
  if (owner) return `${shown(to)} is the key of the studio or of Windows for “${owner[1]}”. Nothing was changed.`;
  if (WINDOW_KEYS.test(to.code)) return `${shown(to)} is a key of the studio's window. Nothing was changed.`;
  return taken(keys, id, to);
}

export type Rebound = { keys: ModelKeys } | { why: string };

/** `keys` with the action's key changed to `to`, or why it cannot be. */
export function rebind(keys: ModelKeys, id: ModelAction, to: Binding): Rebound {
  const why = refusal(keys, id, to);
  return why ? { why } : { keys: { ...keys, [id]: to } };
}

/** `keys` with the studio's own key for one action, refused when another action has it by now; or for all. */
export function reset(keys: ModelKeys, id?: ModelAction): Rebound {
  if (!id) return { keys: DEFAULT_MODEL_KEYS };
  const why = taken(keys, id, DEFAULT_MODEL_KEYS[id]);
  return why ? { why } : { keys: { ...keys, [id]: DEFAULT_MODEL_KEYS[id] } };
}

export const MODEL_KEYS_STORE = "studio.modelKeys";
const VERSION = 1;

/** A kept entry as a binding; null: it is none. */
function bindingFrom(kept: unknown): Binding | null {
  if (!kept || typeof kept !== "object") return null;
  const { code, ctrl = false, shift = false, alt = false } = kept as Record<string, unknown>;
  if (typeof code !== "string" || typeof ctrl !== "boolean" || typeof shift !== "boolean" || typeof alt !== "boolean") return null;
  return { code, ctrl, shift, alt };
}

/** The kept keys over the studio's own. An entry that is no key, of no action, or refused now is left out and the
 *  rest are kept. A list that cannot be read, or that a later studio wrote, is the studio's own whole. */
export function readModelKeys(store: Pick<Storage, "getItem">): ModelKeys {
  try {
    const kept = JSON.parse(store.getItem(MODEL_KEYS_STORE) ?? "null") as { version?: unknown; keys?: unknown } | null;
    if (kept?.version !== VERSION || !kept.keys || typeof kept.keys !== "object") return DEFAULT_MODEL_KEYS;
    const keys = { ...DEFAULT_MODEL_KEYS }, entries = kept.keys as Record<string, unknown>;
    for (const id of MODEL_ACTIONS) keys[id] = (Object.hasOwn(entries, id) && bindingFrom(entries[id])) || keys[id];
    // A refused key goes back to the studio's own, which may take another's: again until none is refused.
    const refused = () => MODEL_ACTIONS.filter((id) => keys[id] !== DEFAULT_MODEL_KEYS[id] && refusal(keys, id, keys[id]));
    for (let bad = refused(); bad.length; bad = refused()) for (const id of bad) keys[id] = DEFAULT_MODEL_KEYS[id];
    return keys;
  } catch {
    return DEFAULT_MODEL_KEYS;
  }
}

/** Keeps the keys that differ from the studio's own. */
export function writeModelKeys(store: Pick<Storage, "setItem">, keys: ModelKeys): void {
  const own = MODEL_ACTIONS.filter((id) => changed(keys, id)).map((id) => [id, keys[id]]);
  try {
    store.setItem(MODEL_KEYS_STORE, JSON.stringify({ version: VERSION, keys: Object.fromEntries(own) }));
  } catch {
    // They hold for this run; the choice just does not survive a restart.
  }
}

/** The keys in force. */
export const useModelKeys = create<ModelKeys>(() => readModelKeys({ getItem: (name) => localStorage.getItem(name) }));

/** Puts a change in force and keeps it. The refusal when there is one, and then nothing changes; null: done. */
export function putInForce(next: Rebound): string | null {
  if ("why" in next) return next.why;
  useModelKeys.setState(next.keys, true);
  writeModelKeys({ setItem: (name, value) => localStorage.setItem(name, value) }, next.keys);
  return null;
}
