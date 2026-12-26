import { api, type AssetType } from "../lib/api";
import { meshDocApi } from "../lib/legacy/meshDocApi";
import { clipDocApi } from "../lib/legacy/clipDocApi";
import { paintDocApi } from "../lib/legacy/paintDocApi";
import { held } from "../lib/held";
import { forgetHolder, pendingOf } from "../lib/legacy/meshDocHeld";

/** Closes an editor's backend document. A world file keeps none. */
export async function closeAssetDoc(type: AssetType, id: number): Promise<void> {
  if (type === "texture") await api.textureClose(id);
  else if (type === "sound") await api.soundClose(id);
  else if (type === "model" || type === "effect") await api.modelClose(id);
}

/** Where the tab `tabKey` keeps what is typed into a model document's boxes for the file `of`. */
export const meshEditKey = (tabKey: string, of: string) => `${tabKey}:mesh-edit:${of}`;
/** Where a tab keeps that its clip's tools are open (useClipDoc.ts), by the clip. */
export const clipDocKey = (tabKey: string, of: string) => `${tabKey}:clip-doc:${of}`;

/** The tab `key` is closing or showing its file anew: the model documents it opened (mesh_doc.rs) are let go, each
 *  with its steps when no other tab shows it, and what was typed into their boxes goes. `inBackend` false: it is no
 *  model's tab, or its client is closing, which drops them there itself; else the backend is told whether or not a
 *  document is known here, since one may still be opening. Answers what each tab that had one of them open too
 *  would lose now by closing (null: nothing), by its key: it may be the only one left on it. */
export function letGoModelDocs(key: string, inBackend = true): Record<string, string | null> {
  const prefix = meshEditKey(key, "");
  const clips = clipDocKey(key, "");
  for (const k of [...held.keys()]) if (k.startsWith(clips)) held.delete(k);
  for (const k of [...held.keys()]) if (k.startsWith(prefix)) held.delete(k);
  const { others } = forgetHolder(key);
  if (inBackend) void meshDocApi.release(key).catch(() => undefined);
  // The pictures painted from the tab's editing view go with it (paint_doc.rs).
  if (inBackend) void paintDocApi.release(key).catch(() => undefined);
  if (inBackend) void clipDocApi.release(key).catch(() => undefined);
  return Object.fromEntries(others.map((h) => [h, pendingOf(h)]));
}

/** `pending` with what `said` says of each tab (letGoModelDocs): null takes the tab out. */
export function withSaid(pending: Record<string, string>, said: Record<string, string | null>): Record<string, string> {
  const next = { ...pending };
  for (const [key, what] of Object.entries(said)) {
    if (what === null) delete next[key];
    else next[key] = what;
  }
  return next;
}
