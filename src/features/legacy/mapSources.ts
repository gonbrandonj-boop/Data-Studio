// Which file map n of an old client opens from, as pure rules (openMap runs
// them). The choice of file is the backend's (legacy/map_sources.rs): the linked server's map first, then the client's.

import type { MapSources } from "../../lib/legacy/mapsApi.ts";

/** The map a file's name starts with, as the backend's `number_of` reads it: "2nd.svmap" is not map 2. */
export function mapNumberOf(path: string): number | null {
  const m = /^(\d+)(?![\p{L}\p{N}])/u.exec(path.split(/[\\/]/).pop() ?? "");
  return m ? Number(m[1]) : null;
}

/** Which file map n's editor opens: the server's, else the client's .svmap; null when there is none. */
export const mapOpens = (s: MapSources | null): { server: string } | { entry: number } | null =>
  s?.server ? { server: s.server } : s?.clientSvmap != null ? { entry: s.clientSvmap } : null;
