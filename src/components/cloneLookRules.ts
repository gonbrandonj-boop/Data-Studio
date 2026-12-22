// "Clone" in Quick edit, for an item whose model is a row of the client's lists: the copy can get files of its own,
// copies of the original's texture and model files under new names (legacy/clone_skin.rs makes them with the copy,
// as one action). A weapon or a shield has one list and a file of each kind, named as typed; an armour piece has a
// list per body that wears it and a file or more per body, each named as it is with one ending typed. A costume is
// a record of the costume table that names a row in the list of each part of each body: its copy gets a record and
// rows of its own, written into the client's change list with the new files, and no list is opened as a table. This
// is what the form asks for and the words it says; nothing is written here.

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

/** Whether the offer is a costume's: its lists are changed in the client's change list, and none is opened. */
export const isCostume = (o: LookOffer | { why: string } | null): boolean => !!o && !("why" in o) && !!o.costume;

/** What is sent for the look, once every list's table is open (`tables`) and the client's index known (`seen`);
 *  null: nothing is ticked, or one of the two is still missing. A `costume` has no table to wait for. */
export function skinOf(look: Look, tables: readonly number[] | null, seen: string | null, expect?: number, costume = false): CloneSkin | null {
  if (costume) tables = [];
  if (!lookWanted(look) || tables === null || (tables.length === 0 && !costume) || seen === null) return null;
  return { tables: [...tables], seen, texture: look.texture ? look.textureName : null, mesh: look.mesh ? look.meshName : null, expect };
}

const fileOf = (path: string) => path.slice(path.lastIndexOf("\\") + 1);
const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** "model 3 of 01.ITM: sword.3DO with sword.dds"; an armour's: its lists, and how many files they name; a costume's:
 *  its table, how many lists draw it, and how many costume numbers the client still has. */
export function offerLine(o: LookOffer): string {
  const [first] = o.lists;
  if (o.naming === "name" && first) return `The original is model ${o.record} of ${fileOf(first.list)}: ${o.mesh} ${o.texture ? `with ${o.texture}` : "with no texture"}.`;
  const files = `${count(o.meshes, "model file")} and ${o.textures ? count(o.textures, "texture file") : "no texture"}`;
  if (o.costume) return `The original is costume ${o.record} of ${fileOf(o.costume.table)}, drawn from ${count(o.costume.lists, "list")} of the bodies that wear it: ${files}. A copy with its own files takes ${o.costume.left === 1 ? "the last free costume number" : `one of the ${o.costume.left} costume numbers still free`}.`;
  if (o.lists.length === 1 && first) return `The original is model ${o.record} of ${fileOf(first.list)}, the list of the one body that wears it: ${files}.`;
  return `The original is model ${o.record} of ${count(o.lists.length, "list")}, one per body that wears it (${o.lists.map((l) => fileOf(l.list)).join(", ")}): ${files}.`;
}

/** What a box of the form is called and what is typed beside it: a file's name, or the ending of several files'. */
export function boxWords(o: LookOffer, kind: "texture" | "mesh"): { label: string; typed: string; hint: string } {
  const what = kind === "texture" ? "texture" : "model";
  const original = kind === "texture" ? (o.texture ?? "") : o.mesh;
  if (o.naming === "name") return { label: `Its own ${what} file`, typed: `The name of the copy's own ${what} file`, hint: `A copy of ${original}` };
  const n = kind === "texture" ? o.textures : o.meshes;
  return { label: `Its own ${what} file${n === 1 ? "" : "s"}`, typed: n === 1 ? `The ending of the name of the copy's own ${what} file` : `The ending of the names of the copy's own ${what} files`, hint: `${n === 1 ? "The file is" : `Each of the ${n} files is`} copied under its own name with this ending: ${original} with 2 becomes ${withEnding(original, "2")}` };
}

/** `plate.dds` with `2` is `plate_2.dds` (clone_skin/files.rs `with_ending`). */
export function withEnding(name: string, ending: string): string {
  const dot = name.lastIndexOf(".");
  return dot < 0 ? `${name}_${ending}` : `${name.slice(0, dot)}_${ending}${name.slice(dot)}`;
}

/** What the message says of the look once the copy is made: the lists' tables are changed and not saved, and the game
 *  finds the new model only once they and then the client are saved. A costume's lists are in the change list. */
export function lookMade(look: Look, plan: LookPlan): string {
  const kinds = [look.texture && "texture", look.mesh && "model"].filter(Boolean).join(" and ");
  const lists = plan.lists.map(fileOf);
  const [one] = lists;
  const many = plan.files !== 1;
  // A costume's tables are in the client's change list already, with its files: only this table is still to be saved.
  if (plan.costume) return ` It has its own ${kinds} file${many ? "s" : ""}: costume ${plan.entry} was added to ${fileOf(plan.costume.table)} and its rows to ${count(plan.costume.lists, "list")}, in the client's change list with the new file${many ? "s" : ""}. Save this table, then the client.`;
  const where = lists.length === 1 && one ? `${one}, which is not saved yet. Save this table and ${one}` : `${lists.length} lists (${lists.join(", ")}), which are not saved yet. Save this table and those lists`;
  return ` It has its own ${kinds} file${many ? "s" : ""}: model ${plan.entry} was added to ${where}, then the client: the new file${many ? "s wait" : " waits"} in its change list.`;
}

/** Opens every list's table behind the form. Each one that was opened for it is handed to `keep` as it comes, so
 *  that it is closed again with the form also when another list cannot be opened, or the form went meanwhile. */
export function openLists<T extends { added: boolean; info: { tableId: number } }>(entries: readonly number[], open: (entry: number) => Promise<T>, keep: (ids: number[]) => void): Promise<T[]> {
  return Promise.all(
    entries.map((entry) =>
      open(entry).then((opened) => {
        if (opened.added) keep([opened.info.tableId]);
        return opened;
      }),
    ),
  );
}

/** What stands in the way once every list is open: the first one that takes no row, in words; null: none. */
export function shutList(opened: readonly { info: { title: string; editable: boolean; readOnlyReason?: string | null } }[]): string | null {
  const shut = opened.find((o) => !o.info.editable)?.info;
  return shut ? `${fileOf(shut.title)} is read only${shut.readOnlyReason ? `: ${shut.readOnlyReason}` : ""}, so it takes no model for the copy.` : null;
}

/** The lists the form opens for a look, as one value that changes only when they do. */
export const listsKey = (o: LookOffer | { why: string } | null): string => (o && !("why" in o) ? o.lists.map((l) => l.entry).join(",") : "");

/** Why nothing is drawn of the new files yet. */
export const LOOK_WAITS = "A new file waits in the client's change list: the 3D view draws it once the client is saved.";
