// A field of an old client's form beside its old server's database: the database's value of the place it is kept in, and
// whether the text shown says the same. Pure: no React, no Tauri.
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
