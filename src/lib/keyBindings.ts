// The keys of the 3D map that the user can change: each command's key, kept across restarts. The map's handlers ask
// `matches` (servermap/tools/useMapTools.ts, useGizmo.ts, useDrag.ts, steps.ts, MapPage.tsx, legacy/move3d.ts,
// useMove3D.ts, gameview/flyCamera.ts); menus and tooltips ask `shown`; servermap/MapKeysDialog.tsx changes them.
// Escape, Enter, Tab and the mouse are no command's and stay as they are.

import { create } from "zustand";

/** A key by its place on the keyboard (`KeyboardEvent.code`) and what is held with it. */
export interface Binding {
  code: string;
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
}
/** What `matches` reads of a key event; what is missing is not held. */
export type KeyLike = { code: string; ctrlKey?: boolean; metaKey?: boolean; shiftKey?: boolean; altKey?: boolean };

/** "chord": the key with exactly what is held. "step": the key alone, since Shift and Ctrl with it are the size of the
 *  step. "fly": the key alone while the right button is held; no other key works then, so these are a set of their own. */
type Kind = "chord" | "step" | "fly";

/** "Ctrl+Shift+KeyZ" as a binding. */
const chord = (text: string): Binding => {
  const held = text.split("+"), code = held.pop() ?? "";
  return { code, ctrl: held.includes("Ctrl"), shift: held.includes("Shift"), alt: held.includes("Alt") };
};

const table = <Id extends string>(rows: Record<Id, readonly [name: string, key: string, kind?: Kind]>) => rows;
const COMMANDS = table({
  undo: ["Undo", "Ctrl+KeyZ"],
  redo: ["Redo", "Ctrl+KeyY"],
  redoAlso: ["Redo, a second key", "Ctrl+Shift+KeyZ"],
  select: ["The Select tool", "KeyQ"],
  move: ["The Move tool", "KeyW"],
  turn: ["The Rotate tool", "KeyE"],
  size: ["The Size tool", "KeyR"],
  copy: ["Copy", "Ctrl+KeyC"],
  paste: ["Paste under the pointer", "Ctrl+KeyV"],
  duplicate: ["Duplicate", "Ctrl+KeyD"],
  remove: ["Delete what is chosen", "Delete"],
  look: ["Look at what is chosen", "KeyF"],
  ground: ["Put what is chosen on the ground", "End"],
  stepForward: ["Step what is chosen away from the camera; with Shift by ten", "ArrowUp", "step"],
  stepBack: ["Step what is chosen towards the camera", "ArrowDown", "step"],
  stepLeft: ["Step what is chosen left", "ArrowLeft", "step"],
  stepRight: ["Step what is chosen right", "ArrowRight", "step"],
  up: ["A client place up; with Shift by ten", "PageUp", "step"],
  down: ["A client place down", "PageDown", "step"],
  turnLeft: ["Turn a client place anticlockwise by a degree; with Ctrl by 15", "BracketLeft", "step"],
  turnRight: ["Turn a client place clockwise", "BracketRight", "step"],
  flyForward: ["Fly forward, while the right button is held", "KeyW", "fly"],
  flyLeft: ["Fly left", "KeyA", "fly"],
  flyBack: ["Fly back", "KeyS", "fly"],
  flyRight: ["Fly right", "KeyD", "fly"],
  flyDown: ["Fly down", "KeyQ", "fly"],
  flyUp: ["Fly up", "KeyE", "fly"],
});
export type CommandId = keyof typeof COMMANDS;
export type Keys = Readonly<Record<CommandId, Binding>>;
export const COMMAND_IDS = Object.keys(COMMANDS) as CommandId[];
export const DEFAULT_KEYS = Object.fromEntries(COMMAND_IDS.map((id) => [id, chord(COMMANDS[id][1])])) as Keys;

/** The studio's keys and the workspace's, which other handlers take (table/keys.ts, FindLayer, QuickEdit,
 *  workspace/MenuBar.tsx, Workspace.tsx): no command of the map may have them. */
export const RESERVED: readonly (readonly [key: Binding, does: string])[] = [
  [chord("Ctrl+KeyS"), "Save"],
  [chord("Ctrl+Shift+KeyS"), "Save all"],
  [chord("Ctrl+KeyK"), "Find"],
  [chord("Ctrl+KeyE"), "Quick edit"],
  [chord("Ctrl+Shift+KeyP"), "Search the editor's commands"],
  [chord("F1"), "Keys of the table and the editor"],
  [chord("F11"), "The viewport alone, and back"],
];

const KEY = "studio.mapKeys";
const FIXED = /^(Escape|Enter|NumpadEnter|Tab)$/;
/** Every `KeyboardEvent.code` is letters and digits. */
const CODE = /^[A-Za-z0-9]{1,32}$/;
const NAMES: Record<string, string> = {
  ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right", PageUp: "Page Up", PageDown: "Page Down",
  BracketLeft: "[", BracketRight: "]", Minus: "-", Equal: "=", Comma: ",", Period: ".", Slash: "/", Backslash: "\\", Semicolon: ";", Quote: "'", Backquote: "`",
};

const kindOf = (id: CommandId): Kind => COMMANDS[id][2] ?? "chord";
const same = (a: Binding, b: Binding) => a.code === b.code && a.ctrl === b.ctrl && a.shift === b.shift && a.alt === b.alt;

export const nameOf = (id: CommandId): string => COMMANDS[id][0];
/** Whether the command's key is not the studio's own. */
export const changed = (keys: Keys, id: CommandId): boolean => !same(keys[id], DEFAULT_KEYS[id]);

/** A key as menus and tooltips say it: "Ctrl+Shift+Z".
 *  shortcut: a letter is named by its place on a US keyboard, as the defaults always were; ask the keyboard's layout
 *  (navigator.keyboard) when a user of another layout reports it. */
export const keyText = (k: Binding): string =>
  [k.ctrl && "Ctrl", k.alt && "Alt", k.shift && "Shift", NAMES[k.code] ?? k.code.replace(/^(Key|Digit)/, "").replace(/^Numpad/, "Numpad ")].filter(Boolean).join("+");

/** Why the command `id` cannot have the key `to` among `keys`, in words for the user. null: it can. */
export function refusal(keys: Keys, id: CommandId, to: Binding): string | null {
  if (!CODE.test(to.code)) return "That key has no place on the keyboard the studio can read.";
  if (FIXED.test(to.code)) return "Escape, Enter and Tab stay as they are: no command can have them.";
  const kind = kindOf(id), alone = kind !== "chord", fly = kind === "fly";
  if (alone && (to.ctrl || to.shift || to.alt)) return `“${nameOf(id)}” takes a key alone: ${fly ? "the right button is held with it" : "Shift and Ctrl with it are the size of the step"}.`;
  // A key alone answers with Shift and Ctrl held too, so it shares its key with no chord.
  const clash = (other: Binding, otherAlone: boolean) => other.code === to.code && (alone || otherAlone || same(other, to));
  const taken = COMMAND_IDS.find((other) => other !== id && (kindOf(other) === "fly") === fly && clash(keys[other], kindOf(other) !== "chord"));
  if (taken) return `${keyText(to)} is the key of “${nameOf(taken)}”. Give that one another key first.`;
  const studio = fly ? undefined : RESERVED.find(([key]) => clash(key, false));
  return studio ? `${keyText(to)} is the studio's key for “${studio[1]}”, which cannot be changed here.` : null;
}

/** The kept keys over the studio's own. An entry that is no key, or one no command may have now, is left out and
 *  the rest are kept; a list that cannot be read is the studio's own whole. */
export function readKeys(store: Pick<Storage, "getItem">): Keys {
  try {
    const kept: unknown = JSON.parse(store.getItem(KEY) ?? "null");
    if (!kept || typeof kept !== "object") return DEFAULT_KEYS;
    const keys = { ...DEFAULT_KEYS };
    for (const id of COMMAND_IDS) {
      const k = (kept as Record<string, unknown>)[id] as Partial<Binding> | null | undefined;
      if (k && typeof k === "object" && typeof k.code === "string") keys[id] = { code: k.code, ctrl: k.ctrl === true, shift: k.shift === true, alt: k.alt === true };
    }
    // A kept key that is refused goes back to the studio's; that may free or take another, so until none is.
    for (let bad; (bad = COMMAND_IDS.filter((id) => keys[id] !== DEFAULT_KEYS[id] && refusal(keys, id, keys[id]))).length; ) for (const id of bad) keys[id] = DEFAULT_KEYS[id];
    return keys;
  } catch {
    return DEFAULT_KEYS;
  }
}

export const useMapKeys = create<Keys>(() => readKeys({ getItem: (key) => localStorage.getItem(key) }));

function keep(keys: Keys): void {
  useMapKeys.setState(keys, true);
  try {
    localStorage.setItem(KEY, JSON.stringify(Object.fromEntries(COMMAND_IDS.filter((id) => changed(keys, id)).map((id) => [id, keys[id]]))));
  } catch {
    // They hold for this run; the choice just does not survive a restart.
  }
}

/** Whether the key event is the command's key in force. A "step" or "fly" command's key counts with Shift and Ctrl held:
 *  what they mean is its handler's. */
export function matches(x: KeyLike, id: CommandId): boolean {
  const k = useMapKeys.getState()[id];
  if (x.code !== k.code || !!x.altKey !== k.alt) return false;
  return kindOf(id) !== "chord" || (!!(x.ctrlKey || x.metaKey) === k.ctrl && !!x.shiftKey === k.shift);
}

/** The command's key in force, for menus and tooltips. */
export const shown = (id: CommandId): string => keyText(useMapKeys.getState()[id]);

/** Gives the command the key. The refusal for the user when it cannot have it, and then nothing changes; null: done. */
export function rebind(id: CommandId, to: Binding): string | null {
  const keys = useMapKeys.getState(), why = refusal(keys, id, to);
  if (!why) keep({ ...keys, [id]: to });
  return why;
}

/** The studio's own key for one command, refused like any change when another command has it by now; or for all. */
export function reset(id?: CommandId): string | null {
  if (id) return rebind(id, DEFAULT_KEYS[id]);
  keep(DEFAULT_KEYS);
  return null;
}
