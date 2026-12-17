// What Save in another format says it did: the files written, the one change added to the
// client's change list, or nothing and why. The words follow the backend's result, never what the button meant to do.

/** What `tableChangeFormat` gave back, as far as its words need it. */
type Outcome = {
  written: { path: string }[];
  added: boolean;
  taken?: boolean;
  /** The change went over other files of the client, and the table's own Save goes on. */
  ownKept?: boolean;
  staged: { warnings: { message: string }[]; files?: string[] } | null;
};

/** The client's files of several a change of format went over, in words. */
const filesNamed = (files: string[]) => (files.length === 7 ? `${files[0]} and its six text files` : files.join(", "));

/** `client`: the client entry's name when the format was saved into the client, else null (new files). */
export function formatOutcome(r: Outcome, label: string, client: string | null): { tone: "ok" | "warn"; text: string } {
  if (client === null) {
    if (r.written.length === 0) return { tone: "warn", text: "Nothing was written." };
    return { tone: "ok", text: `Saved ${r.written.map((w) => w.path).join(", ")} as ${label}` };
  }
  if (r.staged === null) return { tone: "warn", text: "Nothing was staged: this table is no client's table any more." };
  const notes = r.staged.warnings.map((w) => w.message).join(" ");
  if (!r.added) return { tone: "warn", text: notes ? `Nothing was staged: ${notes}` : "Nothing was staged." };
  // Episode 8's files of several, over the client's own; the backend says whether the table's own was one.
  const set = r.staged.files ?? [];
  // The edits are in the change; a file that holds the table as it is becomes the tab's own.
  const tab = r.taken
    ? "Your edits are in it, and this table now holds that file: Save puts your next edits into the client too."
    : !r.ownKept
      ? `Your edits are in it. This table stays open in its earlier form, and its Save is refused now: close it and open ${client} again to go on editing.`
      : `Your edits are in it, and stay in this table unsaved: its own ${client} is not changed.`;
  const whole = set.length > 1 ? ", which one Undo takes back whole" : "";
  const what = set.length ? `${filesNamed(set)} ${set.length > 1 ? "become" : "becomes"} ${label}: one change in Changes${whole}` : `${client} becomes ${label}: one change in Changes`;
  const said = `Your client's ${what}. The client's game reads its own episode's format: undo the change in Changes if that is not what you want. ${tab}`;
  return { tone: "ok", text: notes ? `${said} ${notes}` : said };
}

// The open table's Format menu. The formats, which is the table's and how each is reached are
// the backend's (`tableFormatMenu`); the words are here.

/** A format of the menu, as `tableFormatMenu` gives it. */
export type MenuItem = { id: string; label: string; note: string | null; current: boolean; how: "here" | "copy"; several: boolean; reason: string | null };

/** An entry of the menu: ticked when it is the table's format, greyed with the reason when it cannot be chosen, `copy`
 *  when Save in another format makes it; `detail`, the format's own note, shown under it. */
export type MenuEntry = { id: string; text: string; note: string; detail: string | null; checked: boolean; disabled: boolean; title: string; copy: boolean };

/** The reason every format of the menu shares (a table that is no source, one shown read-only): said once, below the
 *  menu, not under each entry; null when none is shared. */
export function menuRefused(items: MenuItem[]): string | null {
  const why = items[0]?.reason ?? null;
  return why !== null && items.every((i) => i.reason === why) ? why : null;
}

/** The words the Format control says of the thing it changes: its name, a format reached in place, no format at all, and
 *  what the question says before "Not kept". */
export type FormatWords = { thing: string; here: string; none: string; ask: string };

export const TABLE_WORDS: FormatWords = {
  thing: "table",
  here: "Changes this table; Save writes it",
  none: "This table has no other episode's format.",
  ask: "This table changes in memory: nothing is written until you save, and one Undo brings these values back. Cancel changes nothing.",
};

export function menuEntries(items: MenuItem[], words: FormatWords = TABLE_WORDS): MenuEntry[] {
  const shared = menuRefused(items);
  return items.map((i) => {
    const copy = i.how === "copy" && !i.current;
    const other = i.several ? "Save in another format… (several files)" : "Save in another format… (another file)";
    const own = i.reason === shared ? null : i.reason;
    const note = own ?? (i.current ? `This ${words.thing}'s format` : shared !== null ? "" : copy ? other : words.here);
    const title = [note, i.note].filter(Boolean).join("\n");
    return { id: i.id, text: i.label, note, detail: i.note, checked: i.current, disabled: i.current || i.reason !== null, title, copy };
  });
}

/** What the menu says about the envelope a change here keeps; null when the table's file is not known. */
export function keptEnvelope(sealed: boolean | null): string | null {
  if (sealed === null) return null;
  return `A change here keeps the file ${sealed ? "encrypted" : "not encrypted"}, as it is now. Save in another format can change that.`;
}

/** The client's words after the change: Save asks before it stages the table, and auto-save waits for that answer. */
export function clientWarned(warning: string): string {
  return `${warning} Save asks before it puts it in the client's change list; auto-save waits until you answer Save anyway.`;
}

/** The words of a client check that failed: Save asks then, as for another format. */
export const notChecked = (why: string) => `The studio could not check which format this client reads (${why}).`;

/** Why auto-save waits for a table: `said`, what Save would ask; null when the user answered Save anyway
 *  since the table's last change of format or Redo, or when nothing is asked. Null: auto-save saves it. */
export function autoSaveWaits(said: string | null): string | null {
  return said && `Auto-save waits: ${said} Save asks first.`;
}

const lines = (n: number) => `${n} ${n === 1 ? "line" : "lines"} of the list`;

/** The toast after the table changed into `label`; `lost` and `filled`, the lines of what it could not hold and of what
 *  it filled in. */
export function switchedText(label: string, lost: number, filled = 0): string {
  const gone = lost ? ` What it cannot hold is gone from the table (${lines(lost)}).` : "";
  const added = filled ? ` It filled in what the old format had no place for (${lines(filled)}).` : "";
  return `This table is now ${label}.${gone}${added} Nothing is written until you save; one Undo changes it back.`;
}
