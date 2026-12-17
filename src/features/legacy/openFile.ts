// Opens a tab on one file of an old client. Imported by the client's views only, so the startup
// chunk does not carry it.

import type { EntryRow } from "../../lib/api";
import type { TextAt } from "../../lib/legacy/textApi";
import { useApp } from "../../stores/app";
import { pairKey, PAIRS, type PairKind } from "./pairs";
import { isTextName, legacyFileKey, withFileTab } from "./text";
import { noViewer } from "./tree";
import { editorHint, openEntryEditor } from "../assets";
import { keyNow } from "./follow";
import { assetTitle } from "./clients";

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
  // A server map opens in the Server maps editor, and its save is staged in the tree's list.
  if (/\.svmap$/i.test(row.name)) return void useApp.getState().openTable(archiveId, row.index);
  const none = noViewer(row.name, editorHint(row.formatId, row.name));
  if (none) useApp.getState().toast("info", none);
  else openEntryEditor(archiveId, row.index, row.formatId, row.name);
}

/** The tab of pair `kind` of the client open as `archiveId` (its table and the linked server's copy),
 *  opened or brought to the front. */
export function openPair(archiveId: number, kind: PairKind): void {
  const name = PAIRS.find((p) => p.kind === kind)?.server ?? kind;
  const title = `${assetTitle(useApp.getState().archives[archiveId]?.client?.name, name)} (client and server)`;
  useApp.setState((s) => withFileTab(s.tabs, { key: pairKey(archiveId, kind), kind: "legacyfile", title, archiveId }));
}
