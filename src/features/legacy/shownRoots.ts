// The root each client's tab shows, by archive id, kept while the studio runs: its view keeps it and
// opens on it again, and App reads it, as the inspector stands beside the Client root only. Startup code: tiny.
import { create } from "zustand";
import type { CutOff } from "../../lib/api";
import type { Root } from "./setup";

export const useShownRoots = create<Record<number, Root>>(() => ({}));

/** In place of the Client root's tree (null): Client folder, Tables, Maps or Effects. */
export type Beside = "folder" | "tables" | "maps" | "effects" | null;
/** What each client's tab shows there, kept the same way: a table opened from Tables and its tab left come back to it. The
 *  sidebar marks the page shown. */
export const useShownBeside = create<Record<number, Beside>>(() => ({}));
/** A client opens on its tables; one with a save to look at (a cut-off one) on its files, which say so. */
export const firstBeside = (id: number, cutOff: number): Beside => {
  const shown = useShownBeside.getState();
  return id in shown ? shown[id]! : cutOff ? null : "tables";
};

/** The client in front: the one of the tab in front, when it is an old client (which has these pages); else null. */
export function frontClient(s: { tabs: readonly { key: string; archiveId?: number }[]; activeTab: string; archives: Record<number, { client?: unknown } | undefined> }): number | null {
  const id = s.tabs.find((t) => t.key === s.activeTab)?.archiveId;
  return id !== undefined && s.archives[id]?.client ? id : null;
}

/** The client's pages the sidebar lists under the client in front, as the buttons above its tab name them. */
export const CLIENT_PAGES: readonly { to: Exclude<Beside, null>; label: string }[] = [
  { to: "tables", label: "Tables" },
  { to: "folder", label: "Client folder" },
  { to: "maps", label: "Maps" },
  { to: "effects", label: "Effects" },
];
/** A page the sidebar asks a client's tab to show; its view shows it, as its own buttons do, and clears the ask. */
export const usePageAsk = create<{ asked: { id: number; to: Beside } | null }>(() => ({ asked: null }));
/** A root the status line asks a client's tab to show (its server folder, its databases); its view shows it, as its
 *  own buttons do, and clears the ask. */
export const useRootAsk = create<{ asked: { id: number; root: Root } | null }>(() => ({ asked: null }));
/** A dialog of a client's own page the rail asks for (its Patches row, "Compare with another client"): its view opens
 *  it, as its own menus do, and clears the ask. */
export const useActionAsk = create<{ asked: { id: number; action: "patch" | "compare" } | null }>(() => ({ asked: null }));
/** Whether a client read again has a cut-off save it had not: its files then show, as at its first open. */
export const newCutOff = (was: Pick<CutOff, "name" | "atMs">[] | undefined, now: Pick<CutOff, "name" | "atMs">[] | undefined): boolean =>
  !!now?.some((c) => !was?.some((w) => w.name === c.name && w.atMs === c.atMs));
