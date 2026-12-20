// A model of the user's own brought into the client: a .glb or an .obj picked from the disk, made into the game's
// .smod with its textures and put in the client's change list (src-tauri world_stamps.rs `world_model_import`).
// The Stamps panel and the Content Browser both import through here, so the change list is kept the same way.

import { api } from "../../../lib/api";
import { keepChanges } from "../../../lib/legacy/editApi";
import { stampsApi, type ModelImported } from "../../../lib/legacy/stampsApi";
import type { MapRef } from "../../../lib/legacy/worldApi";

/** The placement lists a model can be imported for: buildings, shapes, trees and grass. */
export const IMPORT_LISTS = 4;

/** Asks for a .glb or an .obj and imports it for placement list `list`; null when no file was picked. Throws what the
 *  importer refuses, in its words. */
export async function pickAndImport(map: MapRef, list: number): Promise<ModelImported | null> {
  const [path] = await api.pickFiles("A model to put on the map", ["glb", "obj"]);
  if (!path) return null;
  const made = await stampsApi.modelImport(map, path, list);
  keepChanges(made.changes);
  return made;
}

const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
/** What was imported, in words. */
export const importedWords = (made: ModelImported): string =>
  `${made.name} (${made.vertices} vertices, ${count(made.triangles, "triangle")}) is in the client's change list${made.notes.length ? `: ${made.notes.join("; ")}` : ""}`;
