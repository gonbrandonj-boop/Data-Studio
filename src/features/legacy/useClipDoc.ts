// The clip document of a clip's tab (clip_doc.rs): opened when the tab's "Change this clip" is pressed, and kept
// with the tab from then on. Whatever changes the clip (a step here, one in another tab, a change list that holds
// another file) has the tab's player draw it again.

import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage, type ModelInfo } from "../../lib/api";
import { keepChanges, useChanges } from "../../lib/legacy/editApi";
import { clipDocApi, type ClipDocView } from "../../lib/legacy/clipDocApi";
import type { ClipOp } from "../../lib/legacy/clipSteps.ts";
import { useHeld } from "../../lib/useKept";
import { useApp } from "../../stores/app";
import { clipDocKey } from "../../stores/assetDocs";
import { noted, watchMeshDocs } from "./meshDocWatch";
import { seenOf } from "./OwnFormat";

let watching = false;
/** Every tab says what closing it would lose of its clips too, whoever changed them. Started once. */
function watch(): void {
  if (watching) return;
  watching = true;
  void clipDocApi.onChanged(noted);
  // A change list that changed has every document of its client look, also the clip of a tab that is not shown.
  watchMeshDocs();
}

export interface ClipEditing {
  doc: ClipDocView | null;
  /** The document was asked for. */
  wanted: boolean;
  busy: boolean;
  /** Why there is no document, or what the last thing asked was refused for. */
  said: string | null;
  begin: () => void;
  /** One step. True: it was made; false: it was refused, and `said` has why. */
  step: (op: ClipOp) => Promise<boolean>;
  undo: () => void;
  redo: () => void;
  stage: () => void;
  saveAs: () => void;
  startOver: () => void;
  /** The steps a studio that stopped left of this clip, brought back or discarded (step_keep.rs). */
  bringBack: (file: string) => void;
  discardKept: (file: string) => void;
}

/** `shown`: the tab's player is given the clip as it is now. */
export function useClipDoc(archiveId: number, entry: number, holder: string, modelId: number, shown: (info: ModelInfo) => void): ClipEditing {
  const [doc, setDoc] = useState<ClipDocView | null>(null);
  // Kept with the tab: a tab that is not shown is unmounted, and shown again it has its document and steps again.
  const [wanted, setWanted] = useHeld(clipDocKey(holder, `${archiveId}:${entry}`), false);
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState<string | null>(null);
  const toast = useApp((s) => s.toast);
  const show = useRef(shown);
  show.current = shown;
  /** The last drawing asked for: an older answer never lands after a newer one. */
  const asked = useRef(0);

  const redraw = useCallback(() => {
    const mine = ++asked.current;
    clipDocApi.reshow(modelId).then(
      (info) => mine === asked.current && show.current(info),
      (e) => mine === asked.current && setSaid(errorMessage(e)),
    );
  }, [modelId]);

  /** The newest answer taken: an older one that arrives after it is dropped. */
  const newest = useRef<{ docId: number; revision: number } | null>(null);
  const heard = useCallback(
    (next: ClipDocView | null) => {
      if (!next) return;
      const last = newest.current;
      if (last && last.docId === next.docId && next.revision < last.revision) return;
      newest.current = { docId: next.docId, revision: next.revision };
      noted(next);
      setDoc(next);
      redraw();
    },
    [redraw],
  );

  // Steps a studio that stopped left of this clip: the document opens to offer them. Opening changes nothing.
  // Asked once a clip: a document that then fails to open is not opened again and again for what is still on disk.
  const leftAsked = useRef<string | null>(null);
  useEffect(() => {
    const of = `${archiveId}:${entry}`;
    if (wanted || leftAsked.current === of) return;
    let gone = false;
    clipDocApi.left(archiveId, entry).then((n) => {
      if (gone) return;
      leftAsked.current = of;
      if (n > 0) setWanted(true);
    }, () => undefined);
    return () => void (gone = true);
  }, [wanted, archiveId, entry, setWanted]);

  useEffect(() => {
    if (!wanted) return;
    let gone = false;
    watch();
    setSaid(null);
    clipDocApi.open(archiveId, entry, holder).then(
      (opened) => !gone && heard(opened),
      (e) => !gone && (setSaid(errorMessage(e)), setWanted(false)),
    );
    return () => {
      gone = true;
      setDoc(null);
    };
  }, [wanted, archiveId, entry, holder, heard, setWanted]);

  // Another view's step, and a change list that changed under the clip: the document looks, the player draws.
  const docId = doc?.docId;
  const revision = useRef<number | null>(null);
  revision.current = doc?.revision ?? null;
  // A look at the change list that failed moves no revision: the view shows why all the same.
  const unchecked = useRef<string | null>(null);
  unchecked.current = doc?.unchecked ?? null;
  useEffect(() => {
    let gone = false;
    const look = () => {
      if (docId === undefined) return redraw();
      void clipDocApi.view(docId).then((v) => !gone && heard(v), () => undefined);
    };
    const told = clipDocApi.onChanged((e) => e.archiveId === archiveId && e.entry === entry && (e.revision !== revision.current || e.unchecked !== unchecked.current) && look());
    const listed = useChanges.subscribe((lists, before) => lists[archiveId] !== before[archiveId] && look());
    return () => {
      gone = true;
      listed();
      void told.then((stop) => stop());
    };
  }, [docId, archiveId, entry, heard, redraw]);

  /** Runs one change of the document; refused, says why and shows the document as it is. True: it was made. */
  const change = useCallback(
    async (what: (id: number) => Promise<ClipDocView | null>): Promise<boolean> => {
      if (docId === undefined || busy) return false;
      setBusy(true);
      setSaid(null);
      try {
        heard(await what(docId));
        return true;
      } catch (e) {
        setSaid(errorMessage(e));
        await clipDocApi.view(docId).then(heard, () => undefined);
        return false;
      } finally {
        setBusy(false);
      }
    },
    [docId, busy, heard],
  );

  const stage = () =>
    change(async (id) => {
      const client = seenOf(archiveId);
      if (client === null) throw new Error("Only an old client's clip goes into a change list.");
      const answer = await clipDocApi.stage(id, client);
      keepChanges(answer.client, holder);
      toast("ok", "Added to the client's change list: saving the list puts it into data.saf.");
      return answer.doc;
    });
  const saveAs = async () => {
    if (!doc) return;
    const name = doc.title.split(/[\\/]/).pop() ?? doc.title;
    try {
      const target = await api.saveFile("Save the clip as a new file", name.replace(/(\.[^.]*)?$/, "_changed$1"), ["ani"], "Clip");
      if (!target) return;
      const notes = await clipDocApi.saveAs(doc.docId, target);
      toast("ok", `Saved as ${target}. ${notes.join(" ")}`);
    } catch (e) {
      toast("error", errorMessage(e), "message");
    }
  };

  return {
    doc,
    wanted,
    busy,
    said,
    begin: () => setWanted(true),
    step: (op) => change((id) => clipDocApi.step(id, op)),
    undo: () => void change((id) => clipDocApi.undo(id)),
    redo: () => void change((id) => clipDocApi.redo(id)),
    stage: () => void stage(),
    saveAs: () => void saveAs(),
    startOver: () => void change((id) => clipDocApi.startOver(id)),
    bringBack: (file) => void change((id) => clipDocApi.bringBack(id, file)),
    discardKept: (file) => void change((id) => clipDocApi.discardKept(id, file)),
  };
}
