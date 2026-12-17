// The words of Compare with another client. Pure: no React, no Tauri.
import { formatCount } from "../../lib/format.ts";

export type How = "changed" | "otherForm" | "onlyHere" | "onlyThere";

/** legacy/compare.rs `Difference`. */
export interface ClientDifference {
  path: string;
  how: How;
  table: boolean;
  /** Its entry in each client; null where it is not, or not saved yet. */
  here: number | null;
  there: number | null;
}

export interface Compared {
  same: number;
  changed: number;
  otherForm: number;
  onlyHere: number;
  onlyThere: number;
  /** The first of the files that differ, the tables before the others. */
  files: ClientDifference[];
  unread: string[];
  /** The paths that more than one file of a client has: the one its game reads was compared. */
  twins: { path: string; here: boolean }[];
  /** The index each client was read with: the entry numbers are of it. */
  index: [here: string, there: string];
}

export const HOWS: { how: How; label: string; hint: string; count: (c: Compared) => number }[] = [
  { how: "changed", label: "Changed", hint: "A click on a table opens this client's, with a list of what differs in the other client's.", count: (c) => c.changed },
  { how: "otherForm", label: "In another form", hint: "The same table in a form with other columns, so its lines cannot be compared. A click opens this client's.", count: (c) => c.otherForm },
  { how: "onlyHere", label: "Only in this client", hint: "A click on a table opens it.", count: (c) => c.onlyHere },
  { how: "onlyThere", label: "Only in the other client", hint: "A click on a table opens the other client's.", count: (c) => c.onlyThere },
];

/** Whether a click on it opens a table: not one that only the list of changes has, which opens after a save. */
export const opens = (f: ClientDifference): boolean => f.table && (f.how === "onlyThere" ? f.there !== null : f.here !== null && (f.how !== "changed" || f.there !== null));

export const filesOf = (c: Compared, how: How) => c.files.filter((f) => f.how === how);

export function clientSums(c: Compared): string {
  const all = c.same + c.changed + c.otherForm + c.onlyHere + c.onlyThere;
  return c.same === all ? `All ${formatCount(all)} files are the same` : `${formatCount(c.same)} files are the same, ${formatCount(all - c.same)} are not`;
}
