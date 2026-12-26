// The tables and records the user pinned: Quick edit's rows.
import type { GridView, RowView } from "./api.ts";
import { keyOf } from "./rowKey.ts";

/** Where a pinned table is: an open client (`home`: its path), or a file on disk (`home`: ""). */
type PinKind = "archive" | "disk";
/** `file` is the table's name there (in lower case, as `isFile` needs) or its path on disk. `record`: what finds the row
 *  again (rowKey.ts `keyOf`); null for a table. `problem`: what went wrong when it was opened last. */
export type Pin = { kind: PinKind; home: string; file: string; record: { list: string; field: string | null; key: string } | null; name: string; sub: string; problem?: string };

const STORED = "studio.pins";
const KINDS: PinKind[] = ["archive", "disk"];

const idOf = (p: Pin) => [p.kind, p.home.toLowerCase(), p.file.toLowerCase(), p.record?.list ?? "", p.record?.key.toLowerCase() ?? ""].join("|");
export const samePin = (a: Pin, b: Pin): boolean => idOf(a) === idOf(b);

/** `pin` last, or in its own place when it is there already. */
export const putPin = (all: Pin[], pin: Pin): Pin[] => (all.some((p) => samePin(p, pin)) ? all.map((p) => (samePin(p, pin) ? pin : p)) : [...all, pin]);
export const dropPin = (all: Pin[], pin: Pin): Pin[] => all.filter((p) => !samePin(p, pin));

function pinFrom(value: unknown): Pin | null {
  if (typeof value !== "object" || value === null) return null;
  const { kind, home, file, record, name, sub, problem } = value as Record<string, unknown>;
  if (!KINDS.includes(kind as PinKind) || typeof home !== "string" || typeof file !== "string" || typeof name !== "string" || typeof sub !== "string") return null;
  const pin = { ...value, kind: kind as PinKind, home, file, name, sub, ...(typeof problem === "string" ? { problem } : {}) };
  if (record === null) return { ...pin, record }; // with what a newer studio wrote beside these
  if (typeof record !== "object") return null;
  const { list, field, key } = record as Record<string, unknown>;
  if (typeof list !== "string" || typeof key !== "string" || (field !== null && typeof field !== "string") || (field === null && !/^\d+$/.test(key))) return null;
  return { ...pin, record: { list, field, key } };
}

/** Every pin stored, also those this studio does not know; null when the text is no list. */
function listIn(text: string | null): unknown[] | null {
  try {
    const all: unknown = JSON.parse(text ?? "[]");
    return Array.isArray(all) ? all : null;
  } catch {
    return null;
  }
}

export const readPins = (text: string | null): Pin[] => (listIn(text) ?? []).map(pinFrom).filter((p) => p !== null);

export function savedPins(): Pin[] {
  try {
    return readPins(localStorage.getItem(STORED));
  } catch {
    return [];
  }
}

/** Writes `all`, and after them the pins a newer studio made that this one does not know. Text that is no list is kept
 *  under a name of its own first. Throws when the store is full or blocked: a pin the user asked for must not be lost
 *  without a word. */
export function savePins(all: Pin[], store: Pick<Storage, "getItem" | "setItem"> = localStorage): void {
  const text = store.getItem(STORED);
  const list = listIn(text);
  if (list === null) {
    let n = 1;
    while (store.getItem(`${STORED}.unread${n}`) !== null) n++;
    store.setItem(`${STORED}.unread${n}`, text!);
  }
  store.setItem(STORED, JSON.stringify([...all, ...(list ?? []).filter((p) => pinFrom(p) === null)]));
}

/** What asks a list for the rows that can be the pinned record: those with its key, or with its name where rows have
 *  only a place. */
export const askFor = (record: NonNullable<Pin["record"]>, name: string): string => (record.field === null ? `"${name.replaceAll('"', '""')}"` : `${record.field}=${record.key}`);

/** The pinned record among the rows `askFor` gave. "unsure": several can be it, and one of them would be a guess. */
export function pinnedRow(record: NonNullable<Pin["record"]>, name: string, head: GridView): RowView | "gone" | "unsure" {
  const found = head.rows.filter((r) => keyOf(head, r)?.field === record.field); // none in a list told apart another way now
  const named = found.filter((r) => r.name === name);
  if (record.field === null) {
    const there = named.find((r) => String(r.index) === record.key); // of several with the name, the one at its place
    return there ?? (named.length > 1 || head.matched > head.rows.length ? "unsure" : "gone");
  }
  const keyed = found.filter((r) => keyOf(head, r)!.key.toLowerCase() === record.key.toLowerCase());
  const own = keyed.filter((r) => named.includes(r));
  const can = own.length ? own : keyed;
  return can.length > 1 ? "unsure" : (can[0] ?? "gone");
}

/** The pinned records of one list of the table `table` pins. */
export const pinsOfList = (all: Pin[], table: Pin, list: string): Pin[] => all.filter((p) => p.record?.list === list && samePin({ ...p, record: null }, { ...table, record: null }));

/** Whether `row` is one of `pins` (the pins of its list): by its key, or in a list whose rows keep their place by its
 *  place and its name (another row stands there once rows moved). */
export function isPinnedRow(pins: Pin[], head: GridView, row: RowView): boolean {
  if (pins.length === 0) return false;
  const k = keyOf(head, row);
  return !!k && pins.some((p) => p.record?.field === k.field && p.record.key.toLowerCase() === k.key.toLowerCase() && (k.field !== null || p.name === row.name));
}

/** The column and the numbers a filter takes to leave a list's pinned rows alone (`id@5|9`), or why no filter does. */
export function pinnedFilter(pins: Pin[]): { key: string; value: string } | { why: string } {
  const records = pins.flatMap((p) => (p.record ? [p.record] : []));
  const field = records[0]?.field;
  if (field === undefined) return { why: "No row of this list is pinned: press the star beside a row's name first" };
  if (field === null || records.some((r) => r.field !== field)) return { why: "The rows of this list are known by their place, which no filter asks for: its pinned rows are in Quick Edit (Ctrl+E)" };
  const keys = [...new Set(records.map((r) => r.key))];
  if (keys.some((k) => !/^\d+$/.test(k))) return { why: "The rows of this list are known by a text, which this filter does not take: its pinned rows are in Quick Edit (Ctrl+E)" };
  return { key: field, value: keys.sort((a, b) => Number(a) - Number(b)).join("|") };
}
