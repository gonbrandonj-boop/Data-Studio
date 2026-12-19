// The list of everything placed on a map's 3D page, as pure rules: one kind for each of the page's layers (the client's
// places and the server's rows), each thing by its row and its name or file, what a typed text and a chosen kind leave,
// and which thing stands on which line. The page's layers are the only source: nothing is read again or kept here.

import type { LayerDef } from "../world/mapModel.ts";

/** A layer of the server's rows as the page has it (shapes.ts `Layer`). */
interface ServerLayer {
  list: string;
  count: number;
  shapes: readonly { row: number; text: string }[];
}

export interface PlaceKind {
  /** The client's layer (mapModel `buildLayers`) or the server's list: both have "npcs" and "portals". */
  id: string;
  client: boolean;
  name: string;
  colour: string;
  /** Each thing's row in its list of the file, ascending, and its name or file. A row with no place is not drawn by
   *  the page and is not listed; `total` counts those too. */
  rows: readonly number[];
  names: readonly string[];
  total: number;
}

/** A kind by one word: the client's and the server's kinds of one name apart. */
export const kindKey = (k: Pick<PlaceKind, "client" | "id">): string => `${k.client ? "client" : "server"}:${k.id}`;

/** The kinds that have things, the client's first, each in the order of the page's switches. */
export function placeKinds(client: readonly LayerDef[], server: readonly ServerLayer[], title: (list: string) => string, colour: (list: string) => string): PlaceKind[] {
  return [
    ...client.map((l) => ({ id: l.id, client: true, name: l.label, colour: l.color, rows: l.rows, names: l.shapes.map((s) => s.label ?? ""), total: l.total })),
    ...server.map((l) => ({ id: l.list, client: false, name: title(l.list), colour: colour(l.list), rows: l.shapes.map((s) => s.row), names: l.shapes.map((s) => s.text), total: l.count })),
  ].filter((k) => k.rows.length > 0);
}

/** A kind's things left by the filter: `at` indexes its rows; null is all of them. */
export interface Section {
  kind: PlaceKind;
  at: readonly number[] | null;
}

const sizeOf = (s: Section): number => (s.at ? s.at.length : s.kind.rows.length);

/** What a typed text (part of a name or file, in any case) and a chosen kind (`kindKey`; null: every kind) leave. A
 *  kind left with nothing has no section. */
export function filterKinds(kinds: readonly PlaceKind[], typed: string, only: string | null): Section[] {
  const want = typed.trim().toLowerCase(), out: Section[] = [];
  for (const kind of kinds) {
    if (only !== null && kindKey(kind) !== only) continue;
    if (!want) {
      out.push({ kind, at: null });
      continue;
    }
    const at: number[] = [];
    kind.names.forEach((name, i) => name.toLowerCase().includes(want) && at.push(i));
    if (at.length) out.push({ kind, at });
  }
  return out;
}

/** The things left, without the headings. */
export const thingCount = (sections: readonly Section[]): number => sections.reduce((n, s) => n + sizeOf(s), 0);
/** The lines of the list: each section's heading, then its things. */
export const lineCount = (sections: readonly Section[]): number => sections.length + thingCount(sections);

export type Line =
  | { heading: true; kind: PlaceKind; /** Its things left. */ count: number }
  | { heading: false; kind: PlaceKind; row: number; name: string };

/** What stands on line `line`; null past the end. */
export function lineAt(sections: readonly Section[], line: number): Line | null {
  let first = 0;
  if (line < 0) return null;
  for (const s of sections) {
    const count = sizeOf(s), n = line - first - 1;
    if (n === -1) return { heading: true, kind: s.kind, count };
    if (n < count) {
      const i = s.at ? s.at[n]! : n;
      return { heading: false, kind: s.kind, row: s.kind.rows[i]!, name: s.kind.names[i]! };
    }
    first += count + 1;
  }
  return null;
}

/** The line of row `row` of the kind `key`; -1 when the filter leaves it out or it is not listed. */
export function lineOf(sections: readonly Section[], key: string, row: number): number {
  let first = 0;
  for (const s of sections) {
    if (kindKey(s.kind) === key) {
      const i = s.kind.rows.indexOf(row), n = s.at ? s.at.indexOf(i) : i;
      return i < 0 || n < 0 ? -1 : first + 1 + n;
    }
    first += sizeOf(s) + 1;
  }
  return -1;
}

/** The thing's line next after `from` going `by` (down 1, up -1), past a heading; -1 when there is none that way.
 *  `from` may be one before the first line or one after the last. */
export function stepLine(sections: readonly Section[], from: number, by: 1 | -1): number {
  const total = lineCount(sections);
  for (let i = from + by; i >= 0 && i < total; i += by) if (!lineAt(sections, i)!.heading) return i;
  return -1;
}
