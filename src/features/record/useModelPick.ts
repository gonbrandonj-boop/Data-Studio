// The model picker's catalog (`legacy_model_choices`), asked again when the row
// changes what it picks from, and the preview: a model looked at is drawn on the stage as a draft of its own, never put in
// the window's. The calls are made here, not in lib/api.ts: the startup chunk does not carry them.

import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage, type FieldEdit } from "../../lib/api";
import { useApp } from "../../stores/app";
import { askedEdits, askKey, caughtUp, peekEdits, shownChoices, type Choice, type Choices, type PickAt } from "./modelPick.ts";

/** What a model field asks of its picker (ModelPicker.tsx). */
export interface ModelPick {
  /** The catalog, or why there is none; null while it is read. */
  choices: Choices | null;
  /** The catalog shown is not yet the row's as it is now (another row, type or level): choosing by name waits. */
  reading: boolean;
  /** Draws these writes on the stage; null: the window's draft again. */
  look: (writes: FieldEdit[] | null) => void;
  /** These writes go into the draft now: the stage keeps them until the draft with them is drawn. */
  choose: (writes: FieldEdit[]) => void;
  /** The model's record in its catalog's own tab. */
  open: (c: Choice) => void;
  /** The stage's draft while a model is looked at, else null. */
  stage: FieldEdit[] | null;
}

/** Waits this long after the last change before the catalog is asked again. */
const SETTLE = 150;

/** `at`: the table, list and row whose model field picks, and its places (`keyOf`), or null when nothing does. `edits`:
 *  the window's draft, `seen` the draft the stage last drew; `request`: runs `go` on leaving the window, after asking
 *  about what is not applied. */
export function useModelPick(
  at: PickAt | null,
  edits: FieldEdit[],
  seen: FieldEdit[] | undefined,
  revision: number,
  request: (go: () => void) => void,
): ModelPick {
  const [got, setGot] = useState<{ key: string; choices: Choices } | null>(null);
  const [peek, setPeek] = useState<{ writes: FieldEdit[]; held: boolean } | null>(null);
  const tablesRevision = useApp((s) => s.tablesRevision); // the catalog may have been changed in its tab
  const key = at ? askKey(at, edits, [revision, tablesRevision]) : "";
  useEffect(() => setPeek(null), [at?.tableId, at?.row]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!at) return setGot(null);
    if (!at.client) return setGot({ key, choices: { why: "Models are listed for an old client's tables" } });
    let live = true;
    const timer = setTimeout(() => {
      invoke<Choices>("legacy_model_choices", { tableId: at.tableId, list: at.list, row: at.row, draft: askedEdits(edits, at.model) }).then(
        (c) => live && setGot({ key, choices: c }),
        (e: unknown) => live && setGot({ key, choices: { why: errorMessage(e) } }),
      );
    }, SETTLE);
    return () => (live = false, clearTimeout(timer));
  }, [key]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (peek?.held && caughtUp(seen, edits)) setPeek(null);
  }, [peek, seen, edits]);
  const stage = useMemo(() => (peek ? peekEdits(edits, peek.writes) : null), [peek, edits]);
  const { choices, reading } = shownChoices(got, key);
  return {
    choices: at ? choices : null,
    reading: at !== null && reading,
    stage,
    look: (writes) => setPeek((p) => (writes ? { writes, held: false } : p?.held ? p : null)),
    choose: (writes) => setPeek({ writes, held: true }),
    open: (c) => {
      if (reading || !choices || "why" in choices || !choices.list || c.row === null) return;
      const { archiveId, entry, list } = choices;
      request(() => void useApp.getState().openTable(archiveId, entry, { path: [list], key: c.row!, row: c.row! }, undefined, list));
    },
  };
}
