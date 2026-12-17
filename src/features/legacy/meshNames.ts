// Which old-client meshes the legacy viewer reads, by name. Its own tiny module: the startup chunk
// imports it (AssetTab) without pulling in the viewer's other rules.

import type { MeshReader } from "../../lib/legacy/modelsApi";

/** The reader a file's name gives by its extension alone (a cloak's cloth is told by its folders, in Rust). */
export function readerOfName(name: string): MeshReader | null {
  const byExtension: Record<string, MeshReader> = { "3dc": "character", "3do": "item", smod: "static", vani: "morph", dg: "dungeon" };
  return byExtension[name.split(".").pop()?.toLowerCase() ?? ""] ?? null;
}

/** An effect the client reads, by its extension alone: .EFT, .3DE or .Seff. */
export function isLegacyEffect(name: string): boolean {
  return ["eft", "3de", "seff"].includes(name.split(".").pop()?.toLowerCase() ?? "");
}

/** A clip the client reads, by its extension alone: .ANI. */
export const isLegacyClip = (name: string) => /\.ani$/i.test(name);

/** A set list, by its extension alone: .MLX, which no client reads. */
export const isLegacyMlx = (name: string) => /\.mlx$/i.test(name);

/** A world file the client reads, by its extension alone: .wld, .zon, .wtr, .mani or .env. */
export const isLegacyWorld = (name: string) => /\.(wld|zon|wtr|mani|env)$/i.test(name);
