// Which open documents Save all saves. Pure; part of the startup chunk.
import type { Tab } from "../../stores/app";
import { clientKey } from "../../lib/drafts.ts";

interface Open {
  tabs: Tab[];
  tables: Record<number, { state: { dirty: boolean } }>;
  pending: Record<string, string>;
}
/** Pages with a form of their own: its own button keeps what is typed there. */
const FORM_PAGES: readonly Tab["kind"][] = ["settings", "dashboard"];
export const isForm = (t: Pick<Tab, "kind">): boolean => FORM_PAGES.includes(t.kind);

/** The open documents with unsaved work that a save can keep, in the order of their tabs. A server map's tab also holds
 *  its client half's edits, which its Save stages. */
export const unsavedTabs = (s: Open): Tab[] =>
  s.tabs.filter((t) => (t.kind === "table" ? !!s.tables[t.tableId ?? -1]?.state.dirty || !!s.pending[clientKey(t.tableId ?? -1)] : !isForm(t) && !!s.pending[t.key]));

/** The unsaved tables no tab shows, which Save all cannot bring to the front. */
export const untabbed = <T extends { state: { dirty: boolean } }>(s: { tabs: Tab[]; tables: Record<number, T> }): [string, T][] =>
  Object.entries(s.tables).filter(([id, t]) => t.state.dirty && !s.tabs.some((x) => x.key === `table:${id}`));
