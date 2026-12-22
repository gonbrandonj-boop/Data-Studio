// Keeps every tab's "closing this would lose..." true for the model documents it has open (meshDocHeld), whether the
// tab is shown or not: from each command's answer, from what the backend tells of a document, and by having the
// documents look at their client's change list whenever that list changes.

import { useChanges } from "../../lib/legacy/editApi";
import { meshDocApi } from "../../lib/legacy/meshDocApi";
import { hasDocs, noteDoc, pendingOf } from "../../lib/legacy/meshDocHeld";
import { useApp } from "../../stores/app";

/** The tab `holder` says what closing it would lose now. A tab that is gone says nothing. */
export function settle(holder: string): void {
  const s = useApp.getState();
  if (s.tabs.some((t) => t.key === holder)) s.setPending(holder, pendingOf(holder));
}

/** What a document says now, from an answer or from the backend: its tabs say what closing them would lose. */
export function noted(doc: { docId: number; archiveId: number; changed: boolean; holders: string[] }): void {
  const tabs = new Set(useApp.getState().tabs.map((t) => t.key));
  noteDoc(doc, undefined, (holder) => tabs.has(holder)).forEach(settle);
}

let watching = false;
/** Starts listening, once: the first panel that opens a document asks for it. */
export function watchMeshDocs(): void {
  if (watching) return;
  watching = true;
  void meshDocApi.onChanged(noted);
  // A change list that changed may hold another file than the one a document's steps were made on, or than the one
  // a document with no step shows: each document of that client looks, and tells what it found.
  useChanges.subscribe((lists, before) => {
    for (const id of Object.keys(lists).map(Number)) if (lists[id] !== before[id] && hasDocs(id)) void meshDocApi.look(id).catch(() => undefined);
  });
}
