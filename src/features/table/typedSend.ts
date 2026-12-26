// Sends the text typed and not entered to the studio, which keeps it beside the table's journal (typedKeep.ts).
import { invoke } from "@tauri-apps/api/core";
import { isCommandError, type Step } from "../../lib/api";
import { useApp } from "../../stores/app";
import { runningChange } from "./pending";
import { typedPlace, type TypedOne } from "./typedKeep";

const places = new Map<string, ReturnType<typeof typedPlace>>();
const said = new Set<string>();
const refused = (key: string, e: unknown) => {
  if (!isCommandError(e) || said.has(key)) return;
  said.add(key);
  useApp.getState().toast("warn", e.message, true);
};
const place = (tableId: number, source: string) => {
  const key = `${tableId}:${source}`;
  let at = places.get(key);
  // Typing goes on whatever the answer. A studio that keeps none (the browser preview, a table of a file) says nothing;
  // one that refuses (more text than it keeps) is heard once, so that "kept" is never believed wrongly.
  if (!at) places.set(key, (at = typedPlace((typed) => invoke("table_typed_keep", { tableId, source, typed }).catch((e: unknown) => refused(key, e)))));
  return at;
};

/** `typed` is what `source` of the table holds typed and not entered now. */
export const keepTyped = (tableId: number, source: string, typed: TypedOne[]) => place(tableId, source).keep(typed);
/** `source` of the table holds no typed text any more: said once the table's running changes have landed. */
export const typedDone = (tableId: number, source: string) => place(tableId, source).done(runningChange(tableId));

/** The table each open cell editor of a grid belongs to, by the edit it shows. */
const tables = new WeakMap<object, number>();
export const typingIn = (editing: object, tableId: number) => void tables.set(editing, tableId);

/** The grid's cell editor of the edit `at` shows `text`; its value was `was`. */
export function gridTyped(at: { path: Step[] }, was: string, text: string) {
  const tableId = tables.get(at);
  if (tableId === undefined) return;
  if (text === was) typedDone(tableId, "grid");
  else keepTyped(tableId, "grid", [{ path: at.path, text, was }]);
}

/** The grid's cell editor of the edit `at` is gone: entered, cancelled, or its row went. */
export function gridOver(at: object) {
  const tableId = tables.get(at);
  if (tableId !== undefined) typedDone(tableId, "grid");
}
