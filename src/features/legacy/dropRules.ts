// What the window on a row's drops (RowDrops.tsx) asks the old server's database for, and its words. Pure: no React, no Tauri.
import type { DbPage } from "../../lib/legacy/dbApi.ts";

/** An item's drop grade (`Items.Grade`, the client's `record54`), or a monster, whose MobID its database tells
 *  (`dbApi.mobOf`). */
export type DropsOf = { grade: number } | "monster";

/** What a row of an old client's items or monsters asks for; null when it has no such value. */
export function dropsOf(schemaId: string, columns: readonly { key: string }[], cells: readonly { text: string }[]): DropsOf | null {
  if (schemaId !== "ITEM") return "monster";
  const at = columns.findIndex((c) => c.key === "record54");
  const text = cells[at]?.text.trim() ?? "";
  if (at < 0 || !/^\d+$/.test(text)) return null;
  return { grade: Number(text) };
}

/** The grades of a monster's drop places, each once; 0 drops nothing. */
export const gradesOf = (drops: readonly { grade: string | null }[]): string[] => [...new Set(drops.flatMap((d) => (d.grade === null || Number(d.grade) === 0 ? [] : [d.grade])))];

type Db = { clientId: number };
/** The open database the items of a grade are read from: the client's own. A file of the disk (`archiveId` 0) is no
 *  client's: its items are known only when one database is open. */
export const gradesDatabase = <D extends Db>(databases: readonly D[], archiveId: number): D | undefined =>
  databases.find((d) => d.clientId === archiveId) ?? (archiveId === 0 && databases.length === 1 ? databases[0] : undefined);

/** Why no items stand beside the grades; null where they do. */
export const noItemsWhy = (databases: readonly Db[], archiveId: number): string | null =>
  gradesDatabase(databases, archiveId) ? null
    : archiveId !== 0 ? "Connect this client's database to see the items of each grade."
      : databases.length === 0 ? "Connect a client's database to see the items of each grade."
        : "More than one database is connected, so the items of each grade are not shown for a file from the disk.";

/** The items of a grade, from the first rows of `Items` that have it. */
export function bagText(page: DbPage): string {
  const at = (name: string) => page.columns.findIndex((c) => c.name.toLowerCase() === name);
  const [id, name] = [at("itemid"), at("itemname")];
  if (!page.total) return "No item has this grade";
  const names = page.rows.map((r) => r[name]?.trim() || r[id] || "?");
  const more = page.total - names.length;
  return `${names.join(", ")}${more > 0 ? ` and ${more.toLocaleString("en-US")} more` : ""}`;
}
