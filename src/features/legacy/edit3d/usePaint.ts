// The picture document of the editing view (paint_doc.rs): opened when the brush is taken up, its pixels painted in
// place by the views and each stroke sent whole when the brush is lifted. The document belongs to the tab, like the
// mesh's: it stays, with its strokes, when the editing view is closed, and goes when the tab does.

import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../../../lib/api";
import { keepChanges, useChanges } from "../../../lib/legacy/editApi";
import { paintDocApi, type PaintDocView } from "../../../lib/legacy/paintDocApi";
import { useApp } from "../../../stores/app";
import { noted, watchMeshDocs } from "../meshDocWatch";
import { seenOf } from "../OwnFormat";
import { Stroke, colourAt, cropped, type Brush, type Canvas, type Rgba } from "./paint";

let watching = false;
/** Every tab says what closing it would lose of its pictures too, whoever painted. Started once. */
function watch(): void {
  if (watching) return;
  watching = true;
  void paintDocApi.onChanged(noted);
  // A change list that changed has every document of its client look, also a picture nobody shows.
  watchMeshDocs();
}

/** What the views paint with: the picture, painted in place, and what to do with a stroke. */
export interface Painter {
  canvas: Canvas;
  brush: Brush;
  /** A new stroke; null while the last one is still being kept. */
  begin: () => Stroke | null;
  /** The picture's pixels changed in place: every view draws them again. */
  touched: () => void;
  /** The brush was lifted: the stroke becomes a step, or is taken back when it is refused. */
  lifted: (stroke: Stroke) => void;
  /** The colour at a pixel of the picture becomes the brush's. */
  pick: (x: number, y: number) => void;
}

export interface Painting {
  doc: PaintDocView | null;
  canvas: Canvas | null;
  /** One more whenever the picture's pixels changed. */
  at: number;
  busy: boolean;
  /** Why there is no picture to paint, or what the last thing asked was refused for. */
  said: string | null;
  painter: Painter | null;
  undo: () => void;
  redo: () => void;
  stage: () => void;
  saveAs: () => void;
  startOver: () => void;
  /** The strokes a studio that stopped left of this picture, brought back or discarded (step_keep.rs). */
  bringBack: (file: string) => void;
  discardKept: (file: string) => void;
}

export function usePaint(on: boolean, modelId: number, slot: number | null, holder: string, brush: Brush, setColour: (c: Rgba) => void): Painting {
  const [doc, setDoc] = useState<PaintDocView | null>(null);
  const [canvas, setCanvas] = useState<Canvas | null>(null);
  const [at, setAt] = useState(0);
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState<string | null>(null);
  /** The document's revision the pixels here are of. */
  const drawn = useRef<number | null>(null);
  const toast = useApp((s) => s.toast);

  const heard = useCallback((next: PaintDocView | null) => {
    if (!next) return;
    noted(next);
    setDoc(next);
  }, []);

  // The document is opened the first time the brush is taken up, and kept from then on.
  const wanted = on || doc !== null;
  useEffect(() => {
    if (!wanted || slot === null) return;
    let gone = false;
    watch();
    setSaid(null);
    paintDocApi.open(modelId, slot, holder).then(
      (opened) => !gone && heard(opened),
      (e) => !gone && setSaid(errorMessage(e)),
    );
    return () => {
      gone = true;
      drawn.current = null;
      setDoc(null);
      setCanvas(null);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [wanted && slot !== null, modelId, slot, holder]);

  // The pixels are read whenever the document has others than the ones here.
  const [docId, revision] = [doc?.docId, doc?.revision];
  useEffect(() => {
    if (docId === undefined || revision === undefined || drawn.current === revision) return;
    let gone = false;
    paintDocApi.pixels(docId).then(
      (p) => {
        if (gone) return;
        drawn.current = p.revision;
        setCanvas({ width: p.width, height: p.height, rgba: p.rgba });
        setAt((n) => n + 1);
      },
      (e) => !gone && setSaid(errorMessage(e)),
    );
    return () => void (gone = true);
  }, [docId, revision]);

  // Another view's stroke, and a change list that changed under the document.
  const archiveId = doc?.archiveId;
  // A look at the change list that failed moves no revision: the view shows why all the same.
  const unchecked = useRef<string | null>(null);
  unchecked.current = doc?.unchecked ?? null;
  useEffect(() => {
    if (docId === undefined || archiveId === undefined) return;
    let gone = false;
    const look = () => void paintDocApi.view(docId).then((v) => !gone && heard(v), () => undefined);
    const told = paintDocApi.onChanged((e) => e.docId === docId && (e.revision !== drawn.current || e.unchecked !== unchecked.current) && look());
    const listed = useChanges.subscribe((lists, before) => lists[archiveId] !== before[archiveId] && look());
    return () => {
      gone = true;
      listed();
      void told.then((stop) => stop());
    };
  }, [docId, archiveId, heard]);

  /** Runs one change of the document; refused, says why and shows the document as it is. */
  const change = useCallback(
    (what: (id: number) => Promise<PaintDocView | null>, refused?: () => void) => {
      if (docId === undefined || busy) return;
      setBusy(true);
      setSaid(null);
      what(docId)
        .then(heard, (e) => {
          refused?.();
          setSaid(errorMessage(e));
          return paintDocApi.view(docId).then(heard, () => undefined);
        })
        .finally(() => setBusy(false));
    },
    [docId, busy, heard],
  );

  const lifted = (stroke: Stroke) => {
    const part = stroke.part();
    if (!part || !canvas) return;
    change(
      async (id) => {
        const next = await paintDocApi.stroke(id, part, cropped(canvas, part));
        // The pixels here are the ones the stroke left: nothing is read again for it.
        if (drawn.current !== null && next.revision === drawn.current + 1) drawn.current = next.revision;
        return next;
      },
      () => {
        stroke.takeBack();
        setAt((n) => n + 1);
      },
    );
  };
  const stage = () =>
    change(async (id) => {
      const client = archiveId === undefined ? null : seenOf(archiveId);
      if (client === null) throw new Error("Only an old client's picture goes into a change list.");
      const answer = await paintDocApi.stage(id, client);
      keepChanges(answer.client, holder);
      toast("ok", "Added to the client's change list: saving the list puts it into data.saf.");
      return answer.doc;
    });
  const saveAs = async () => {
    if (!doc) return;
    const name = doc.title.split(/[\\/]/).pop() ?? doc.title;
    try {
      const target = await api.saveFile("Save the painted picture as a new file", name.replace(/(\.[^.]*)?$/, "_painted$1"), [name.split(".").pop() ?? ""], "Picture");
      if (!target) return;
      const notes = await paintDocApi.saveAs(doc.docId, target);
      toast("ok", `Saved as ${target}. ${notes.join(" ")}`);
    } catch (e) {
      toast("error", errorMessage(e), "message");
    }
  };

  const painter: Painter | null =
    on && canvas && doc
      ? {
          canvas,
          brush,
          begin: () => (busy ? null : new Stroke(canvas, brush)),
          touched: () => setAt((n) => n + 1),
          lifted,
          pick: (x, y) => {
            const c = colourAt(canvas, x, y);
            if (c) setColour(c);
          },
        }
      : null;

  return {
    doc,
    canvas,
    at,
    busy,
    said: slot === null ? "This mesh is drawn with no picture of this client: there is nothing to paint on." : said,
    painter,
    undo: () => change((id) => paintDocApi.undo(id)),
    redo: () => change((id) => paintDocApi.redo(id)),
    stage,
    saveAs: () => void saveAs(),
    startOver: () => change((id) => paintDocApi.startOver(id)),
    bringBack: (file) => change((id) => paintDocApi.bringBack(id, file)),
    discardKept: (file) => change((id) => paintDocApi.discardKept(id, file)),
  };
}
