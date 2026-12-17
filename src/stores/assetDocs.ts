import { api, type AssetType } from "../lib/api";

/** Closes an editor's backend document. A world file keeps none. */
export async function closeAssetDoc(type: AssetType, id: number): Promise<void> {
  if (type === "texture") await api.textureClose(id);
  else if (type === "sound") await api.soundClose(id);
  else if (type === "model" || type === "effect") await api.modelClose(id);
}
