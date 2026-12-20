// Opens a tab on one file of an old client. Imported by the client's views only, so the startup
// chunk does not carry it.

import { api, type EntryRow } from "../../lib/api";
import type { TextAt } from "../../lib/legacy/textApi";
import { useApp } from "../../stores/app";
import { pairKey, PAIRS, type PairKind } from "./pairs";
import { isTextName, legacyFileKey, withFileTab } from "./text";
import { noViewer } from "./tree";
import { editorHint, openEntryEditor } from "../assets";
import { keyNow } from "./follow";
import { assetTitle } from "./clients";
import { mapNumberOf, openMapEditor } from "./openMap";
import { mapsApi } from "../../lib/legacy/mapsApi";

/** The tab of the file `at` (named `name`) of the client open as `archiveId`, as text or in hex, opened or brought to
 *  the front. */
export function openLegacyFile(archiveId: number, at: TextAt, name: string, hex: boolean): void {
  const key = legacyFileKey(archiveId, at, hex);
  const title = `${assetTitle(useApp.getState().archives[archiveId]?.client?.name, name)}${hex ? " (hex)" : ""}`;
  useApp.setState((s) => withFileTab(s.tabs, { key, kind: "legacyfile", title, archiveId }, keyNow));
}

/** Opens a file of the client as its tree does: text as text, others in their editor; one no viewer opens says so. */
export function openClientFile(archiveId: number, row: Pick<EntryRow, "index" | "name" | "formatId">): void {
  if (isTextName(row.name)) return openLegacyFile(archiveId, { entry: row.index }, row.name, false);
  // A server map opens in the Server maps editor, and its save is staged in the tree's list. With a server Data folder
  // linked to the client, that folder's map of the same number opens instead (openMap).
  if (/\.svmap$/i.test(row.name)) return void openClientMap(archiveId, row.index, row.name);
  // A map's world\<n>.wld opens on its map's one tab when the map has a .svmap; else on its own page.
  if (/\.wld$/i.test(row.name) && mapNumberOf(row.name) !== null) return void openClientWorld(archiveId, row);
  const none = noViewer(row.name, editorHint(row.formatId, row.name));
  if (none) void openByBytes(archiveId, row, none);
  else openEntryEditor(archiveId, row.index, row.formatId, row.name);
}

/** A file whose name opens no viewer: its first bytes are read, and a map kept under another name (its signature is
 *  FLD or DUN) opens as a map. Any other says `none`. */
async function openByBytes(archiveId: number, row: Pick<EntryRow, "index" | "name">, none: string): Promise<void> {
  const format = await api.archiveEntryDetail(archiveId, row.index).then((d) => d.format.id, () => null);
  if (format === "legacy-wld") openEntryEditor(archiveId, row.index, format, row.name);
  else useApp.getState().toast("info", none);
}

/** A client's .svmap: map n's editor (the linked server's map n first), or this entry when its name has no number. */
function openClientMap(archiveId: number, entry: number, name: string): void {
  const number = mapNumberOf(name);
  if (number === null) void useApp.getState().openTable(archiveId, entry);
  else void openMapEditor(archiveId, number, entry);
}

/** A .wld: the editor of its map (server first, then the client's .svmap), else its own page. */
async function openClientWorld(archiveId: number, row: Pick<EntryRow, "index" | "name" | "formatId">): Promise<void> {
  const number = mapNumberOf(row.name);
  const sources = number === null ? null : await mapsApi.sources(archiveId, number).catch(() => null);
  if (number !== null && sources?.wld === row.index && (await openMapEditor(archiveId, number))) return;
  openEntryEditor(archiveId, row.index, row.formatId, row.name);
}

/** The tab of pair `kind` of the client open as `archiveId` (its table and the linked server's copy),
 *  opened or brought to the front. */
export function openPair(archiveId: number, kind: PairKind): void {
  const name = PAIRS.find((p) => p.kind === kind)?.server ?? kind;
  const title = `${assetTitle(useApp.getState().archives[archiveId]?.client?.name, name)} (client and server)`;
  useApp.setState((s) => withFileTab(s.tabs, { key: pairKey(archiveId, kind), kind: "legacyfile", title, archiveId }));
}
