// A field of an old client's form beside its old server's database: the database's value of the place it is kept in, and
// whether the text shown says the same. Pure: no React, no Tauri.
import type { Step } from "../../lib/api";
import type { Held } from "../../lib/legacy/dbApi.ts";
import type { Place } from "./form.ts";

/** `low`: the file holds only the low byte of `text`, so it cannot be typed in. */
export interface Beside {
  agrees: boolean;
  text: string;
  low: boolean;
  /** What holds `text`, when it is not the open database. */
  where?: string;
}

/** A flag as the database has it; one stored as another number is shown `true (3)`. */
const number = (text: string): string => (text === "true" ? "1" : text === "false" ? "0" : (/^true \((\d+)\)$/.exec(text)?.[1] ?? text));

/** Whether a value says the same on both sides, as server_link/old.rs `agrees`; a NULL is an empty text. */
export const agrees = (low: boolean, client: string, database: string): boolean =>
  client === database || (low && /^\+?\d+$/.test(database) && Number(database) <= 0xffffffff && String(Number(database) & 0xff) === client);

/** `place`: from the row the database has; `text` is shown there. Compared here, never as it was when it was read. */
export function besideOf(held: Held[], place: Place, text: string): Beside | undefined {
  const v = held.find((h) => {
    if (!Array.isArray(place)) return h.at?.[0] === place.byte && h.at[1] === place.size;
    if (h.grid !== place[0]) return false;
    if (place.length === 1) return h.part === null;
    if (h.grid === "items") return h.part === Number(place[1]) * 2 + (place[2] === "count" ? 1 : 0); // a product's ids and counts
    return h.part === place[1];
  });
  return v && { agrees: agrees(v.low, number(text), v.text), text: v.text, low: v.low };
}

const WHOLE = /^\d+$/;
/** A value as the client's row would show it: a flag as its number, and of a number the file keeps one byte of, that
 *  byte. */
const asHeld = (h: Held): string => {
  const text = number(h.text);
  return h.low && WHOLE.test(text) && Number(text) <= 0xffffffff ? String(Number(text) & 0xff) : text;
};

/** An item's record: the bytes its numbers are kept in (server_link/old.rs `RECORD`). */
const RECORD = "fixed_record";

/**
 * The database's row read like the client's (form.ts `Get`): the value at a path from the row, undefined where the
 * database keeps none. A column's value, one number of a list column, a product's item or count, or one byte of a number
 * that an item's record holds in several (as `besideOf` finds each). A NULL is an empty text. A value of a column says
 * where the file keeps it too (`at`): only the record's own are found by their bytes.
 */
export function heldGet(held: readonly Held[]): (path: Step[]) => string | undefined {
  return (path) => {
    const [grid, at, more] = path;
    if (typeof grid !== "string" || path.length > 3) return undefined;
    if (path.length === 1) {
      const v = held.find((h) => h.grid === grid && h.part === null && grid !== RECORD);
      return v && asHeld(v);
    }
    if (path.length === 3) {
      if (grid !== "items" || typeof at !== "number") return undefined;
      const v = held.find((h) => h.grid === grid && h.part === at * 2 + (more === "count" ? 1 : 0));
      return v && asHeld(v);
    }
    if (typeof at !== "number") return undefined;
    const bytes = grid === RECORD ? held.find((h) => h.grid === grid && h.at !== null && at >= h.at[0] && at < h.at[0] + h.at[1]) : undefined;
    if (grid === RECORD && !bytes) return undefined;
    if (bytes?.at) {
      const text = number(bytes.text);
      if (!WHOLE.test(text) || Number(text) >= 256 ** bytes.at[1]) return undefined; // not a number the record's bytes hold
      return String(Math.floor(Number(text) / 256 ** (at - bytes.at[0])) % 256);
    }
    const v = held.find((h) => h.grid === grid && h.part === at);
    return v && asHeld(v);
  };
}
