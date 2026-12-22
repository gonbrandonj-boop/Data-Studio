// "Clone" in Quick edit, for an item whose model is an entry of a model list (a weapon, a shield): the copy can get
// files of its own, copies of the original's texture and model file under new names (legacy/clone_skin.rs makes them
// with the copy, as one action). This is what the form asks for and the words it says; nothing is written here.

import type { CloneSkin, SkinOffer as LookOffer, SkinPlan as LookPlan } from "../lib/api";

export type { CloneSkin, LookOffer, LookPlan };

/** What is ticked and typed in the form. */
export interface Look { texture: boolean; mesh: boolean; textureName: string; meshName: string }

export const noLook = (offer: LookOffer | null): Look => ({ texture: false, mesh: false, textureName: offer?.textureNew ?? "", meshName: offer?.meshNew ?? "" });

/** The form after the offer was read again (`now`): the ticks stay and so does a name that was typed; a name still
 *  as the offer before suggested it (`was` came from `noLook` or an earlier call) follows the new suggestion. */
export function followOffer(was: Look, now: LookOffer, before?: LookOffer | null): Look {
  const fresh = noLook(now);
  const old = noLook(before ?? null);
  const keep = (typed: string, suggested: string) => typed !== "" && typed !== suggested;
  return {
    texture: was.texture && now.texture !== null,
    mesh: was.mesh,
    textureName: keep(was.textureName, old.textureName) ? was.textureName : fresh.textureName,
    meshName: keep(was.meshName, old.meshName) ? was.meshName : fresh.meshName,
  };
}

/** Whether the copy is asked to get a file of its own. */
export const lookWanted = (look: Look): boolean => look.texture || look.mesh;

/** What is sent for the look, once the list's table is open (`tableId`) and the client's index known (`seen`); null:
 *  nothing is ticked, or one of the two is still missing. */
export function skinOf(look: Look, tableId: number | null, seen: string | null, expect?: number): CloneSkin | null {
  if (!lookWanted(look) || tableId === null || seen === null) return null;
  return { tableId, seen, texture: look.texture ? look.textureName : null, mesh: look.mesh ? look.meshName : null, expect };
}

const fileOf = (path: string) => path.slice(path.lastIndexOf("\\") + 1);

/** "model 3 of 01.ITM: sword.3DO with sword.dds". */
export const offerLine = (o: LookOffer): string =>
  `The original is model ${o.record} of ${fileOf(o.list)}: ${o.mesh} ${o.texture ? `with ${o.texture}` : "with no texture"}.`;

/** What the message says of the look once the copy is made: the list's table is changed and not saved, and the game
 *  finds the new model only once that table and then the client are saved. */
export function lookMade(look: Look, plan: LookPlan): string {
  const files = [look.texture && "texture", look.mesh && "model"].filter(Boolean).join(" and ");
  const list = fileOf(plan.list);
  return ` It has its own ${files} file${look.texture && look.mesh ? "s" : ""}: model ${plan.entry} was added to ${list}, which is not saved yet. Save this table and ${list}, then the client: the new file${look.texture && look.mesh ? "s wait" : " waits"} in its change list.`;
}

/** Why nothing is drawn of the new files yet. */
export const LOOK_WAITS = "A new file waits in the client's change list: the 3D view draws it once the client is saved.";
