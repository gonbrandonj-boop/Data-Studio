// Which editor a client's file opens in.

import type { AssetType } from "../lib/api";
import { opensAsLegacyTable } from "../lib/legacyTables";
import { useApp } from "../stores/app";

/** Format ids (from the registry) per asset editor. */
const ASSET_FORMATS: Record<AssetType, string[]> = {
  texture: ["legacy-texture", "legacy-cur", "gif", "ktx2"],
  sound: ["wave"],
  model: ["legacy-3dc", "legacy-3do", "legacy-smod", "legacy-vani", "legacy-dg", "legacy-mlx", "legacy-ani"],
  effect: ["legacy-eft", "legacy-3de", "legacy-seff"],
  world: ["legacy-wld", "legacy-zon", "legacy-wtr", "legacy-mani", "legacy-env"],
};

/** The asset editor for an entry, from its registry format id and name; null when none applies. */
export function assetTypeOf(formatId: string, name: string): AssetType | null {
  for (const [type, formats] of Object.entries(ASSET_FORMATS) as [AssetType, string[]][]) {
    if (formats.includes(formatId)) return type;
  }
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  if (ext === "png" && formatId !== "excluded") return "texture";
  return null;
}

export const ASSET_LABEL: Record<AssetType, string> = {
  texture: "texture editor",
  sound: "audio editor",
  model: "model viewer",
  effect: "effect inspector",
  world: "map inspector",
};

/** The editor an entry opens in on double-click, as a tooltip; undefined when none. */
export function editorHint(formatId: string, name: string): string | undefined {
  const type = assetTypeOf(formatId, name);
  if (type) return `Double-click to open in the ${ASSET_LABEL[type]}`;
  return opensAsLegacyTable(formatId, name) ? "Double-click to open in the table editor" : undefined;
}

/** Opens entry `entry` of open archive `archiveId` in its editor (asset editors, else the table editor), if any. */
export function openEntryEditor(archiveId: number, entry: number, formatId: string, name: string) {
  const type = assetTypeOf(formatId, name);
  if (type) useApp.getState().openAsset(type, archiveId, entry, name);
  else if (opensAsLegacyTable(formatId, name)) void useApp.getState().openTable(archiveId, entry);
}
