// The rail of Direction D v31: its entries, in their order, what each needs and which one is lit. Pure: no React, no
// store. Every entry goes somewhere in this studio (docs/REDESIGN.md, section 0): none is a dead button.
import type { RailPage } from "./RailMark";

export type RailId = "home" | "clients" | "files" | "items" | "monsters" | "assets" | "tables" | "records" | "lineup" | "shelf";

export interface RailItem {
  id: RailId;
  label: string;
  /** `records`: the one entry the design draws with an icon of the icon set, an open book. */
  mark: RailPage | "records";
  /** Said under the pointer, and read out: what a press does. */
  title: string;
  /** It speaks of a client's own pages or tables: with none open it is off, and says so. */
  needsClient: boolean;
}

/** `null`: the thin rule between two groups. */
export const RAIL: readonly (RailItem | null)[] = [
  { id: "home", label: "Home", mark: "home", title: "Home: what was open, and the ways to open a client", needsClient: false },
  { id: "clients", label: "Clients", mark: "clients", title: "The open clients and their pages (Ctrl+B shows and hides the list)", needsClient: false },
  { id: "files", label: "Files", mark: "files", title: "The files of the client in front", needsClient: true },
  null,
  { id: "items", label: "Items", mark: "item", title: "The item table of the client in front", needsClient: true },
  { id: "monsters", label: "Monsters", mark: "monster", title: "The monster table of the client in front", needsClient: true },
  { id: "assets", label: "Assets", mark: "asset", title: "The model of the row in front, in its editor (F6); or the model already open", needsClient: true },
  { id: "tables", label: "Tables", mark: "grid", title: "Every table of the client in front", needsClient: true },
  { id: "records", label: "Records", mark: "records", title: "Record editors: quests, skills, shops and the others, in a list beside the page (Ctrl+Alt+D)", needsClient: false },
  null,
  { id: "lineup", label: "Lineup", mark: "lineup", title: "Lineup: the selected rows of the table in front side by side, each with its model and its numbers", needsClient: true },
  { id: "shelf", label: "Shelf", mark: "shelf", title: "Shelf: the items of the client in front as pictures, under the page", needsClient: true },
];

/** The table Quick edit lists under this name (lib/legacy/quick.ts) is the one the entry opens. */
export const RAIL_TABLE: Partial<Record<RailId, string>> = { items: "Items", monsters: "Monsters" };

/** The entry's table name for a table by its file's name, as a tab or a table's title holds it (lib/legacy/quick.ts
 *  `OLDER` and `EP8`: `Item.SData` and Episode 8's `DBItemData.SData`, and the monsters' two); null for any other. */
export function railTableOf(title: string): string | null {
  const file = title.split(/[\\/]/).at(-1)?.trim().toLowerCase();
  if (file === "item.sdata" || file === "dbitemdata.sdata") return "Items";
  if (file === "monster.sdata" || file === "dbmonsterdata.sdata") return "Monsters";
  return null;
}

/** Why an entry is off, in words; null when a press does something. `client`: the name of the client it would act on. */
export function railWhy(item: Pick<RailItem, "label" | "needsClient">, client: string | null): string | null {
  return item.needsClient && client === null ? `${item.label} are of a client: open one first (Home, or File in the menu)` : null;
}

/** What is in front, as far as the rail tells one entry from another. */
export interface RailFront {
  kind: string;
  /** A client's own tab: the root it shows ("client", "server", "databases") and the page in the Client root's place. */
  root?: string;
  beside?: string | null;
  /** A table's tab: the name Quick edit lists it under, when it is one of those. */
  table?: string | null;
  /** A file's tab shows a model (the design's Workshop), not a picture, a sound, an effect or a world file. */
  model?: boolean;
}

/** The entry lit for what is in front; null when none speaks of it (a picture, a model, Settings). */
export function railCurrent(front: RailFront | undefined): RailId | null {
  if (!front) return null;
  if (front.kind === "dashboard") return "home";
  if (front.kind === "archive") {
    if ((front.root ?? "client") !== "client") return "clients";
    // The page a client's tab names "Files" is the archive's own (no page beside it); the folder on disk beside
    // data.sah ("Client folder"), its maps and its effects are the client's other pages.
    return front.beside === null ? "files" : front.beside === "tables" ? "tables" : "clients";
  }
  if (front.kind === "table") return front.table === "Items" ? "items" : front.table === "Monsters" ? "monsters" : null;
  if (front.kind === "asset") return front.model ? "assets" : null;
  return null;
}

/** The client the frame speaks of: the one of the tab in front; else the one last in front, while it is still open;
 *  else the first one open. Null with no client open. `open`: the clients that have a tab, in the tabs' order. */
export function activeClientOf(front: number | null, last: number | null, open: readonly number[]): number | null {
  if (front !== null) return front;
  if (last !== null && open.includes(last)) return last;
  return open[0] ?? null;
}
