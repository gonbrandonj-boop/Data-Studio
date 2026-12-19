// The model picker's catalog (`legacy_model_choices`), asked again when the row
// changes what it picks from, and the preview: a model looked at is drawn on the stage as a draft of its own, never put in
// the window's. A weapon skin's model is its DBWeaponSkinData row's: looked at, the stage draws it by number; chosen, it
// is written to that table at once (`legacy_skin_model_set`), opened behind this window as NPC numbers open theirs, one
// undo step there. The calls are made here, not in lib/api.ts: the startup chunk does not carry them.

import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { api, errorMessage, type FieldEdit, type TableState } from "../../lib/api";
import { openStart, showTable, useApp } from "../../stores/app";
import { track } from "../table/pending";
import type { SkinDraw } from "../../lib/legacy/stageApi";
import { askedEdits, askKey, caughtUp, peekEdits, shownChoices, type Choice, type Choices, type PickAt } from "./modelPick.ts";

/** A weapon skin as the stage draws it; `both`: both factions use it, so the stage offers each (`side` picks one). */
export interface SkinLook extends SkinDraw { both: boolean; side: (fury: boolean) => void }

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
  /** A weapon skin as the stage draws it: the model looked at, or chosen and not yet read back, and the faction whose
   *  model is drawn; null: the row is no skin. */
  skinModel: SkinLook | null;
  /** Draws this skin model of the faction of `column` on the stage; null: its row's again. */
  lookSkin: (model: number | null, column: string) => void;
  /** Writes the skin model `model` as `column` of its DBWeaponSkinData row (`weapon`: Alliance of Light, `weapon1`: Union of Fury). */
  chooseSkin: (column: string, model: number) => void;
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
  const [skinPeek, setSkinPeek] = useState<{ model: number; held: boolean } | null>(null);
  /** The faction a skin both factions use is drawn for: the one last looked at or switched to; null, the Alliance's. */
  const [fury, setFury] = useState<boolean | null>(null);
  const tablesRevision = useApp((s) => s.tablesRevision); // the catalog may have been changed in its tab
  const key = at ? askKey(at, edits, [revision, tablesRevision]) : "";
  useEffect(() => (setPeek(null), setSkinPeek(null), setFury(null)), [at?.tableId, at?.row]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => setSkinPeek((p) => (p?.held ? null : p)), [got]); // a chosen skin model is read back with the list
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
  const skinOf = at && choices && !("why" in choices) ? (choices.skin ?? null) : null;
  const both = (skinOf?.sides.length ?? 0) > 1;
  const skinModel = useMemo(
    (): SkinLook | null => (skinOf || skinPeek ? { model: skinPeek?.model ?? null, fury, both, side: setFury } : null),
    [skinOf, skinPeek, fury, both],
  );
  return {
    choices: at ? choices : null,
    reading: at !== null && reading,
    stage,
    look: (writes) => setPeek((p) => (writes ? { writes, held: false } : p?.held ? p : null)),
    choose: (writes) => setPeek({ writes, held: true }),
    skinModel,
    lookSkin: (model, column) => {
      if (model !== null) setFury(column === "weapon1");
      setSkinPeek((p) => (model !== null ? { model, held: false } : p?.held ? p : null));
    },
    chooseSkin: (column, model) => {
      const skin = !reading && choices && !("why" in choices) ? choices.skin : null;
      if (!at || !skin || skin.entry === null || !choices || "why" in choices) return;
      const { archiveId } = choices;
      const item = { tableId: at.tableId, list: at.list, row: at.row, draft: askedEdits(edits, at.model) };
      const words = `skin ${skin.skin}, type ${skin.weapon}`;
      setSkinPeek({ model, held: true });
      setFury(column === "weapon1");
      void writeSkin(archiveId, skin.entry, item, column, model).then(
        () => useApp.getState().toast("ok", `Model ${model} written to DBWeaponSkinData (${words}); it is unsaved there`),
        (e: unknown) => (setSkinPeek(null), useApp.getState().toast("error", `DBWeaponSkinData (${words}) was not changed: ${errorMessage(e)}`)),
      );
    },
    open: (c) => {
      if (reading || !choices || "why" in choices || !choices.list || c.row === null) return;
      const { archiveId, entry, list } = choices;
      request(() => void useApp.getState().openTable(archiveId, entry, { path: [list], key: c.row!, row: c.row! }, undefined, list));
    },
  };
}

/** Opens the client's DBWeaponSkinData behind what is in front (as NPC numbers open theirs) and writes the skin model
 *  there as one change of that table, after any save of it that runs. */
async function writeSkin(archiveId: number, entry: number, item: { tableId: number; list: unknown; row: number; draft: FieldEdit[] }, column: string, model: number) {
  const info = await api.tableOpen(archiveId, entry);
  const app = useApp.getState();
  if (!app.tabs.some((t) => t.key === `table:${info.tableId}`)) {
    const front = app.activeTab;
    showTable(info, openStart(), false);
    useApp.setState({ activeTab: front });
  }
  const id = info.tableId;
  const write = async () => {
    const state = await invoke<TableState>("legacy_skin_model_set", { item, skinTableId: id, column, model });
    useApp.getState().setTableState(id, state);
  };
  await track(id, useApp.getState().runAfterSave(id, write, true, () => undefined));
}
