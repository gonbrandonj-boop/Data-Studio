// How rows are read to be laid beside each other: the windows "Compare items" (CompareItems.tsx) and the page
// "Compare values" (ValuesPage.tsx) read one way. A row's form and values as its table holds them now, what is not
// saved yet included, with the record editor's own draft laid over its row. Reads only: nothing here writes.

import { api, type FieldEdit, type GridView, type Identity, type RowView, type Step } from "../../lib/api";
import { isEpisode8 } from "../../lib/legacyTables";
import { useApp } from "../../stores/app";
import { rowKey } from "../table/common";
import type { OwnNames } from "../table/ownShown";
import { readNames } from "../table/ownNames";
import { factColumns, rowFacts, type RowFacts } from "../table/recordRow";
import { nameView } from "./names";
import { seenAt, type Seen } from "../table/seen";
import { cellAt, columnAt, isId, keyOf, typeAt, type Get } from "./form.ts";
import { subtitleOf } from "./forms.ts";
import { LEVELS, type Kind } from "./compareKinds.ts";
import { itemNumber, type Compared } from "./compareRows.ts";
import { rowGroups } from "./FormFields";
import type { ItemsOf } from "./goods.ts";

const RECORD: Step[] = ["fixed_record"];
const BYTES = 200; // an item's record is 134 bytes
/** `key`: what its column holds on to (an item's key, another row's place). `at`: where its values are written (the
 *  row, or a skill's level). `count`, `seen`: that list as it was when the row was read, so that a value is never
 *  written into another row. `identity`, `shape`: of the list the row is in. `facts`: its own number and its kind in
 *  words, as the record view's list says them (table/recordRow.ts). `note`: what its column says under its name. */
export interface Read {
  key: number; index: number; row: RowView; number: string; item: Compared; at: { list: Step[]; step: Step }; count: number; seen: Seen;
  identity: Identity | null; shape: number; facts: RowFacts; levels?: number; note?: string;
}
export const NOTHING: Pick<Compared, "groups" | "get" | "nameOf"> = { groups: [], get: () => undefined, nameOf: () => undefined };

/** The rows with these keys, wherever they are now; one that is gone is left out. */
export async function readAll(table: ItemsOf, own: OwnNames, list: Step[], kind: Kind, level: number, keys: number[], draft?: { key: number; edits: FieldEdit[] }): Promise<Read[]> {
  if (keys.length === 0) return [];
  if (kind.by === "index") {
    const each = () => Promise.all(keys.map((place) => api.tableView(table.tableId, list, place, 1, "", [])));
    let views = await each();
    if (views.some((v) => v.namesLate) && (await readNames(table.tableId))) views = await each();
    return Promise.all(views.flatMap((head, i) => {
      const row = head.rows[0];
      return row && row.index === keys[i] ? [read(table, own, head, list, row, [], kind, level)] : [];
    }));
  }
  const page = () => api.tableView(table.tableId, list, 0, 500, `key@${keys.join("|")}`, []);
  let head = await page();
  // A table no tab shows (another client's, a merchant's items) has not read its client's names yet: a number with no
  // name beside the same number named would read as a difference.
  if (head.namesLate && (await readNames(table.tableId))) head = await page();
  const rows = keys.flatMap((key) => head.rows.find((r) => rowKey(head, r) === key) ?? []);
  return Promise.all(rows.map((row) => read(table, own, head, list, row, draft?.key === rowKey(head, row) ? draft.edits : [], kind, level)));
}

/** A row's form and values, with `edits` laid over it; `now`: the row as it would be. */
async function formOf({ tableId, archiveId }: ItemsOf, head: GridView, list: Step[], row: RowView, edits: FieldEdit[]): Promise<{ item: Compared; now: RowView }> {
  const at = [...list, row.step];
  const views = new Map<string, GridView>();
  if (head.columns.some((c) => c.key === RECORD[0])) views.set(keyOf(RECORD), await api.tableView(tableId, [...at, ...RECORD], 0, BYTES, "", []));
  // What the row would be: its name, icon and the names of what it points at.
  const now = edits.length ? (await api.tableDraft(tableId, at, edits)).row : row;
  const draft = new Map(edits.map((e) => [keyOf(e.path), e.text]));
  const get: Get = Object.assign((path: Step[]) => draft.get(keyOf(path)) ?? cellAt(head.columns, row.cells, views, path)?.text, { episode8: isEpisode8(useApp.getState(), { archiveId }) });
  const fixed = (path: Step[]) => {
    const at = columnAt(head, views, path);
    return !at || isId(at.column) || !at.column.editable || head.protectedFields.includes(String(path[0]));
  };
  return { item: { groups: rowGroups(head, get), get, nameOf: (path) => cellAt(head.columns, now.cells, views, path)?.label, typeOf: (path) => typeAt(head, views, path), fixed }, now };
}

/** One row. A skill is read as its level at the place `level`. */
async function read(table: ItemsOf, own: OwnNames, head: GridView, list: Step[], row: RowView, edits: FieldEdit[], kind: Kind, level: number): Promise<Read> {
  // The kind's name is the list's own once its columns are named (names.ts): the raw view has the number alone.
  const named = nameView(head, "", own);
  const facts = rowFacts(named.rows.find((r) => r.index === row.index) ?? row, factColumns(named.columns));
  const base = { key: kind.by === "key" ? rowKey(head, row) : row.index, index: row.index, identity: head.identity, shape: head.shape, facts };
  if (kind.levels) {
    const inner = [...list, row.step, ...LEVELS];
    const levels = await api.tableView(table.tableId, inner, level, 1, "", []);
    const one = levels.rows[0];
    const whole = { ...base, row, at: { list: inner, step: level }, count: levels.count, seen: seenAt(levels), levels: levels.count };
    // Which skill it is, as its own row says it ("Skill 2").
    const skill = subtitleOf(head.typeName, (path) => cellAt(head.columns, row.cells, new Map(), path)?.text) || `Row ${row.index}`;
    if (!one || one.index !== level) return { ...whole, number: skill, item: NOTHING, note: `It has no level at place ${level + 1}` };
    const { item } = await formOf(table, levels, inner, one, []);
    return { ...whole, at: { list: inner, step: one.step }, number: `${skill}, level ${item.get(["level"]) ?? level + 1}`, item };
  }
  const { item, now } = await formOf(table, head, list, row, edits);
  const number = kind.by === "key" ? itemNumber(Number(item.get(["key"]) ?? 0), own) : subtitleOf(head.typeName, item.get) || `Row ${row.index}`;
  return { ...base, row: now, number, item, at: { list, step: row.step }, count: head.count, seen: seenAt(head) };
}
