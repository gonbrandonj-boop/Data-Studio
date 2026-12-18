// Map n of an old client opens in one editor: the server map with the client's world\<n>.wld in its 3D view. With a
// server Data folder linked to the client, that folder's map n comes before the client's own .svmap (the server runs
// its own); without one, or when it has no map n, the client's .svmap opens. The choice is the backend's
// (legacy_map_sources). Imported by the client's views only, so the startup chunk does not carry it.

import { mapsApi } from "../../lib/legacy/mapsApi";
import { useApp } from "../../stores/app";
import { mapOpens } from "./mapSources.ts";

export { mapNumberOf, mapOpens } from "./mapSources.ts";

/** Opens the editor of map `number` of the client `archiveId` (server first, then client); `own`: the client's .svmap
 *  that was opened (from the Client folder), which opens itself when the server has no map n. False: there is no map. */
export async function openMapEditor(archiveId: number, number: number, own?: number): Promise<boolean> {
  const sources = await mapsApi.sources(archiveId, number).catch(() => null);
  const to = sources?.server || own === undefined ? mapOpens(sources) : { entry: own };
  if (!to) return false;
  if ("server" in to) await useApp.getState().openTable(0, 0, undefined, to.server);
  else await useApp.getState().openTable(archiveId, to.entry);
  return true;
}

/** Brings the world file's own tab to the front (its Edit view saves the edits). */
export function showWorldTab(archiveId: number, entry: number, name: string): void {
  useApp.getState().openAsset("world", archiveId, entry, name);
}
