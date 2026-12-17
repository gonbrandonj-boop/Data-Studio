// An NPC's faces: the old client's own `interface\NpcFace` folder. The calls are made here, not in lib/api.ts: the startup
// chunk does not carry them.

import { invoke } from "@tauri-apps/api/core";

/** The faces there are, and the picture of one of them as PNG. */
export type Faces = { models: number[]; picture: (model: number) => Promise<ArrayBuffer> };

/** The picture of the Portrait model `model` in the old client `client`. */
export const facePicture = (client: number, model: number) => invoke<ArrayBuffer>("legacy_npc_face", { archiveId: client, model });

/** Every face of the old client `client`. */
export const facesOf = async (client: number): Promise<Faces> => ({
  models: await invoke<number[]>("legacy_npc_faces", { archiveId: client }),
  picture: (model) => facePicture(client, model),
});
