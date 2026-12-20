// "Save as" for a map on its 3D page: the server's map and the client's world file, as this tab has them, written as new
// files into a folder the user chooses. The files the tab opened, and the tab's edits, stay as they are. Nothing is
// written unless both can be: a name that is taken, or client edits that no longer apply, stop it first.

import { api, errorMessage } from "../../lib/api";
import { clientKey } from "../../lib/drafts";
import { inTurn, mapEditApi } from "../../lib/legacy/mapEditApi";
import { useApp } from "../../stores/app";
import { halfDraft } from "./clientHalf";
import { serverStillHolds } from "./halves";

/** The file's own name in a client path ("world\18.wld" is "18.wld"). */
export const fileOf = (title: string): string => title.split(/[\\/]/).pop() || "world.wld";

export async function saveMapAs(tableId: number): Promise<void> {
  const { toast, halves } = useApp.getState(), half = halves[tableId];
  let server: string | null = null;
  try {
    const folder = await api.pickFolder("Choose the folder for the copy of this map");
    if (!folder) return;
    if (!half) {
      server = await api.tableSaveCopy(tableId, folder);
      return void toast("ok", `Saved as ${server}. The client's world file of this map is not known here: it was not copied.`, "message");
    }
    const world = `${folder.replace(/[\\/]+$/, "")}\\${fileOf(half.title)}`;
    // In the draft's own turn, both files: no edit of the client's map lands between the reading and the writes.
    const said = await inTurn(clientKey(tableId), async () => {
      const d = halfDraft(tableId);
      // The two copies are one map: an NPC taken out of the client's list with its server row is not copied out
      // while the server's map, as this tab has it, still holds that NPC (halves.ts).
      if (d.ops.some((op) => op.op === "removeRow" && op.withServer)) {
        const why = serverStillHolds(d.ops, await api.serverMapView(tableId));
        if (why) throw new Error(`${why}. Nothing was written`);
      }
      // Read as it would be saved, before anything is written: edits that no longer apply stop the copy.
      const read = await mapEditApi.edit(half.archiveId, half.entry, d.name ?? null, d.base, d.ops, null);
      if (d.refused?.length || read.refused?.length) throw new Error("some edits of the client's map do not apply to its file as it is now: look at them in the client's map file first. Nothing was written");
      const name = d.name ?? read.title, base = d.base ?? read.base;
      await mapEditApi.targetFree(half.archiveId, half.entry, name, base, d.ops, world);
      // The server's map is refused when the folder has a file of its name, with nothing written.
      server = await api.tableSaveCopy(tableId, folder);
      return (await mapEditApi.save(half.archiveId, half.entry, name, d.seen ?? read.seen, base, d.ops, world)).message;
    });
    toast("ok", `Saved as ${server} and ${world}. This tab still edits the files it opened. ${said}`, "message");
  } catch (e) {
    toast("error", `${server ? `Saved as ${server}, but the client's world file was not saved beside it` : "Not saved as a copy"}: ${errorMessage(e)}`, "message");
  }
}
