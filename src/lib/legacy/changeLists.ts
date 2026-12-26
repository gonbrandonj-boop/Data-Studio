// Each open client's change list, by archive id: the store alone, apart from the code that fills it (editApi.ts), so
// the frame can say what waits in a list without loading that code at startup.
import { create } from "zustand";
import { errorMessage } from "../api";
import { useApp } from "../../stores/app";
import type { ClientChanges } from "./editApi";

export const useChanges = create<Record<number, ClientChanges | undefined>>(() => ({}));

/** Reads a client's change list again after something was kept in it from outside its own page (a table's save), so
 *  what the frame says waits is what waits. A list that cannot be read is said: the count would be an old one. */
export async function readChanges(archiveId: number): Promise<void> {
  try {
    const { editApi } = await import("./editApi");
    const list = await editApi.changes(archiveId);
    // The client may have been closed while it was read.
    if (useApp.getState().archives[archiveId]) useChanges.setState({ [archiveId]: list });
  } catch (e) {
    useApp.getState().toast("error", `The client's change list could not be read: ${errorMessage(e)}`, "message");
  }
}
