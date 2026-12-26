// Go back (Alt+Left) and forward (Alt+Right): where the user was before Find, a reference or "what uses this" took
// them somewhere else. A place is a tab and, in a table, the row that was in front. Nothing is kept on the disk, and
// going back changes nothing but what is shown.
import { create } from "zustand";
import { useApp, type TableFocus } from "../stores/app";
import { remembered, stepBack, type Place } from "./backRules";

/** The row in front in each open table, as its editor says it (TableEditor). */
const rows = new Map<number, TableFocus>();

export function noteRow(tableId: number, focus: TableFocus | null): void {
  if (focus) rows.set(tableId, focus);
  else rows.delete(tableId);
}

export const useBack = create<{ past: Place[]; ahead: Place[] }>(() => ({ past: [], ahead: [] }));

/** Where the user is now; null with no tab in front. */
export function here(): Place | null {
  const s = useApp.getState();
  const tab = s.tabs.find((t) => t.key === s.activeTab);
  if (!tab) return null;
  const focus = tab.tableId === undefined ? undefined : rows.get(tab.tableId);
  return { tab: tab.key, title: tab.title, tableId: tab.tableId, focus: focus && { path: focus.path, key: focus.key, row: focus.row, field: focus.field } };
}

/** Rows asked for since the studio started: a jump inside one table asks for one and changes no tab. */
let asks = 0;
useApp.subscribe((s, was) => {
  if (s.tableFocus === was.tableFocus) return;
  if (Object.entries(s.tableFocus).some(([id, focus]) => focus && focus !== was.tableFocus[Number(id)])) asks += 1;
});

/** Runs `open`, which may take the user somewhere else, and remembers where they were when it did. */
export async function jump<T>(open: () => T | Promise<T>): Promise<T> {
  const from = here();
  const before = asks;
  const out = await open();
  const moved = asks !== before || useApp.getState().activeTab !== from?.tab;
  if (from && moved) useBack.setState((b) => ({ past: remembered(b.past, from), ahead: [] }));
  return out;
}

function go(to: Place): void {
  const s = useApp.getState();
  s.activate(to.tab);
  if (to.tableId !== undefined && to.focus && s.tables[to.tableId]) s.focusTable(to.tableId, to.focus);
}

function step(from: "past" | "ahead"): void {
  const s = useApp.getState();
  const b = useBack.getState();
  const { to, past: left, gone } = stepBack(b[from], (key) => s.tabs.some((t) => t.key === key));
  const closed = gone.length ? ` (${gone.join(", ")} ${gone.length === 1 ? "is" : "are"} closed)` : "";
  if (!to) {
    useBack.setState({ [from]: [] });
    return void s.toast("info", `There is nowhere to go ${from === "past" ? "back" : "forward"} to${closed}`);
  }
  const now = here();
  const other = from === "past" ? "ahead" : "past";
  useBack.setState({ [from]: left, [other]: now ? remembered(b[other], now) : b[other] } as Partial<{ past: Place[]; ahead: Place[] }>);
  go(to);
  if (closed) s.toast("info", `Back at ${to.title}${closed}`);
}

export const goBack = (): void => step("past");
export const goForward = (): void => step("ahead");
