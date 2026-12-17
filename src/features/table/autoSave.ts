// The save rules of the table editor: when auto-save saves, what the header says, what closing a tab does, and one save
// per table at a time. Pure; imports nothing.

/** The pause after the last edit. */
export const AUTO_SAVE_DELAY = 2000;

type AutoSaveInput = { enabled: boolean; editable: boolean; dirty: boolean; editing: boolean; busy: boolean; saving: boolean; dialog: boolean };

/** The `preferences.json` format this studio writes (Rust's `PREFS_VERSION`). */
const PREFS_VERSION = 1;

/**
 * The switch as read at start (`prefs_get`, or its refusal). A newer or unreadable file is never written, so
 * the switch could not be turned back off: auto-save is off (save by hand) and the switch is disabled, with the reason.
 */
export function autoSaveFromPrefs(r: { formatVersion: number; tableAutoSave: boolean } | { error: string }): {
  autoSave: boolean;
  autoSaveLocked: string | null;
} {
  if ("error" in r) return { autoSave: false, autoSaveLocked: `${r.error}. Auto-save stays off` };
  if (r.formatVersion > PREFS_VERSION)
    return {
      autoSave: false,
      autoSaveLocked: `preferences.json is from a newer studio (format ${r.formatVersion}); it is left as it is, so auto-save stays off here until the studio is updated`,
    };
  return { autoSave: r.tableAutoSave, autoSaveLocked: null };
}

/**
 * The switch after writing it (`prefs_set_table_auto_save`, or its refusal). A refused write leaves auto-save off:
 * turning it off always works, for this session at least (the file may have become newer, unreadable or unwritable).
 */
export function autoSaveWritten(on: boolean, r: { tableAutoSave: boolean } | { error: string }): { autoSave: boolean; error: string | null } {
  if (!("error" in r)) return { autoSave: r.tableAutoSave, error: null };
  const now = on ? "Auto-save stays off" : "Auto-save is off for this session";
  return { autoSave: false, error: `${now}; the preference could not be saved: ${r.error}` };
}

/** idle: nothing to save; wait: try again after the pause; save: save now. */
export function autoSaveStep(s: AutoSaveInput): "idle" | "wait" | "save" {
  if (!s.enabled || !s.editable || !s.dirty) return "idle";
  return s.editing || s.busy || s.saving || s.dialog ? "wait" : "save";
}

export type SaveShown = { tone: "ok" | "gold" | "info" | "error" | "muted"; text: string; title: string };

/** The header's save badge: "Saved" only after a confirmed save (or for a table opened from its staged copy). `held`:
 *  why auto-save waits for this table. */
export function saveStatus(s: { dirty: boolean; unsaved: number; saving: boolean; failed: string | null; problems: number; saved: boolean; held?: string | null }): SaveShown {
  if (s.saving) return { tone: "info", text: "Saving…", title: "Saving this table" };
  if (s.problems > 0)
    return { tone: "error", text: `Not saved: ${s.problems} problem${s.problems === 1 ? "" : "s"}`, title: "The issues list shows them" };
  if (s.held) return { tone: "gold", text: "Auto-save waits", title: s.held };
  if (s.failed !== null) return { tone: "error", text: "Save failed", title: s.failed };
  if (s.dirty) return { tone: "gold", text: `Unsaved (${s.unsaved})`, title: "Edit steps not saved yet" };
  if (s.saved) return { tone: "ok", text: "Saved", title: "This table is saved" };
  return { tone: "muted", text: "No edits", title: "Nothing edited since this table was opened" };
}

/** Never auto-saved: a file on disk, whose save writes the file itself. */
export const savesByHand = (t: { file: string | null }) => t.file !== null;

/**
 * A table tab closing: with auto-save on it saves first, once; after that save (or with auto-save off, or for a table
 * saved by hand) it asks.
 */
export function closeAction(s: { dirty: boolean; autoSave: boolean; afterSave: boolean; byHand: boolean }): "close" | "save" | "ask" {
  if (!s.dirty) return "close";
  return s.autoSave && !s.afterSave && !s.byHand ? "save" : "ask";
}

/**
 * A tab change saves an editable, dirty table that is still open in the store; a closing tab has already saved, or the
 * user discarded its edits. Never a table saved by hand.
 */
export function saveOnLeave(s: { enabled: boolean; editable: boolean; dirty: boolean; open: boolean; byHand: boolean }): boolean {
  return s.enabled && s.editable && s.dirty && s.open && !s.byHand;
}

/**
 * One call per key at a time: a call while one runs for the same key returns that call's promise (its arguments win);
 * after it settles the next call runs again. `running(key)` is the running call's promise, if any.
 */
export function perKeyOnce<T, A extends unknown[] = []>(run: (key: number, ...args: A) => Promise<T>) {
  const running = new Map<number, Promise<T>>();
  const once = (key: number, ...args: A): Promise<T> => {
    const now = running.get(key);
    if (now) return now;
    const p = run(key, ...args);
    running.set(key, p);
    const drop = () => void (running.get(key) === p && running.delete(key));
    p.then(drop, drop);
    return p;
  };
  return Object.assign(once, { running: (key: number): Promise<T> | undefined => running.get(key) });
}

/**
 * The editor's save holds its one-change guard while `save` runs. The guard is freed in the same reaction
 * that receives the save's result, before the commits queued behind it (`behindSave`, one hop later) run.
 */
export async function holding<T>(hold: (on: boolean) => void, save: () => Promise<T>): Promise<T> {
  hold(true);
  try {
    return await save();
  } finally {
    hold(false);
  }
}

/**
 * A cell commit writes to the row index its editor opened on. Rows added or removed since then (Remove, Add
 * row, Duplicate, an undo or redo) put another row at that index, so the commit is not applied: the message keeps the
 * typed text in full (the sticky toast is its only copy). `before`: the list's row count when the editor opened; `now`: when the
 * commit applies. Value edits and saves never change it.
 */
export function rowsMoved(before: number, now: number, text: string): string | null {
  if (before === now) return null;
  return `Not applied: rows were added or removed while you typed. Your text: «${text}»`;
}

/**
 * After a refused typed commit its editor comes back with the text only where its cell still shows that row and
 * no other editor or field is in use (reopening would take its place or its focus), and its tab is not closing (the
 * blur commit of Done or ×); otherwise a toast that stays until dismissed carries the text (`notApplied`; a rows-moved
 * refusal's own toast already does).
 */
export function afterRefusal(cellShown: boolean, otherInUse: boolean, tabClosing = false): "reopen" | "toast" {
  return cellShown && !otherInUse && !tabClosing ? "reopen" : "toast";
}

/** The toast of a refused commit whose editor does not come back (the reason has its own toast). */
export function notApplied(text: string): string {
  return `Not applied. Your text: «${text}»`;
}

/**
 * The window's close while a table value is being edited (useSave's `table:<id>` entry in `pending`) only says to
 * finish it first: a prompt would leave the keyboard in the editor, whose Escape drops the typing.
 */
export function valueBeingEdited(pending: Record<string, string>): boolean {
  return Object.keys(pending).some((k) => k.startsWith("table:"));
}

/** The tab in front and the number of `input` events so far, when the user asks for a tab that opens later. */
export type OpenStart = { tab: string; typed: number };

/**
 * A tab coming to the front takes the place of what is being typed (a cell, a map value, a new project's form), so the tab
 * `key`, ready now, opens behind when the user went on since `start`: typed anything, or chose another tab than `key` itself.
 */
export function opensBehind(start: OpenStart, now: OpenStart, key: string, editing: boolean): boolean {
  return editing || now.typed !== start.typed || (now.tab !== start.tab && now.tab !== key);
}

/** How many toasts carry typed text, which closing would lose; a sticky "message" only stays until it is closed. */
export const typedToasts = (list: { sticky?: boolean | "message" }[]): number => list.filter((t) => t.sticky === true).length;

/** The toasts after adding one: the last four, but a sticky toast (it carries typed text, say) or an error is never pushed
 *  out, only replaced by the same words said again (typed text never is). */
export function keepToasts<T extends { tone: string; text: string; sticky?: boolean | "message" }>(list: T[], add: T): T[] {
  const loose = list.filter((t) => !t.sticky && t.tone !== "error");
  const same = list.filter((t) => t.sticky !== true && add.sticky !== true && t.tone === add.tone && t.text === add.text);
  const gone = new Set([...loose.slice(0, Math.max(0, loose.length - 3)), ...same]);
  return [...list.filter((t) => !gone.has(t)), add];
}

/**
 * A cell commit (`queue`: it carries typed text, and a tab click's blur commit has no editor left to give it
 * back to) started while a save of its table runs (`saving(key)`), or else any change (`changing(key)`), waits for it
 * and for every commit queued before it, then runs: one at a time, in order, so none is refused. Any other change is
 * refused during a save (`refuse`: WAIT), so a key repeat or a second click never applies twice; with no save running
 * it runs at once, and the editor's one-change guard decides (WAIT).
 */
export function behindSave(saving: (key: number) => Promise<unknown> | undefined, changing: (key: number) => Promise<unknown> | null) {
  const line = new Map<number, Promise<unknown>>();
  return <T>(key: number, run: () => Promise<T>, queue: boolean, refuse: () => T): Promise<T> => {
    const save = saving(key);
    if (save && !queue) return Promise.resolve(refuse());
    // A commit snapshots the running change before it is tracked itself, so it never waits for itself.
    const before = queue ? (save ?? changing(key)) : null;
    if (!before) return run();
    const p = Promise.allSettled([before, line.get(key)]).then(run);
    line.set(key, p);
    const drop = () => void (line.get(key) === p && line.delete(key));
    p.then(drop, drop);
    return p;
  };
}

/** The newer of two states of one table: a save's answer can come after that of an edit made later. */
export const newestState = <T extends { revision: number }>(known: T, got: T): T => (got.revision < known.revision ? known : got);

/** An .SData file keeps the code page it was opened with: its names are read and written in that one. */
export function fixedCodePage(t: { file: string | null; format: string }): boolean {
  return t.file !== null && t.format.startsWith(".SData");
}
