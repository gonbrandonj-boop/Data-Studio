// A row's model picked in Properties: the record editor's own picker (record/ModelPicker.tsx) over the catalog the game
// reads for this row (`legacy_model_choices`, asked with no draft: Properties holds none). The model under the arrows
// or the mouse is drawn on the stage beside the panel as a draft (modelLook.ts) and changes nothing; Enter or a press
// chooses it, which the panel writes at once as one change of the table. A weapon skin's model is kept in another
// table: its picker stays the full editor's.

import { useEffect, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { errorMessage, type Step } from "../../lib/api";
import { useApp } from "../../stores/app";
import { writeField, type Field, type Get } from "../record/form.ts";
import { ModelPicker } from "../record/ModelPicker";
import { shownChoices, type Choice, type Choices } from "../record/modelPick.ts";
import { lookAt, lookEnd } from "./modelLook.ts";

/** Waits this long after the row or the table changed before the catalog is asked again. */
const SETTLE = 150;

interface FormModelProps {
  tableId: number;
  /** 0: the table is no client's, and no catalog is read for it. */
  archiveId: number;
  list: Step[];
  row: number;
  /** The table's own revision: the catalog's use counts are the table's as it is now. */
  revision: number;
  field: Field;
  get: Get;
  /** The number as typed, else as the row holds it. */
  text: string;
  /** Text is typed and not written yet. */
  typing: boolean;
  /** The table can be edited. */
  editable: boolean;
  onType: (text: string) => void;
  onCommit: () => void;
  onChoose: (model: number) => void;
  /** What stands in the picker's place for a weapon skin: the way to the full editor. */
  elsewhere: ReactNode;
}

export function FormModel(p: FormModelProps) {
  const { tableId, archiveId, list, row, field, get } = p;
  const [got, setGot] = useState<{ key: string; choices: Choices } | null>(null);
  const tablesRevision = useApp((s) => s.tablesRevision); // the catalog may have been changed in its own tab
  const key = `${tableId}|${JSON.stringify(list)}|${row}|${p.revision}|${tablesRevision}`;
  useEffect(() => {
    if (archiveId === 0) return setGot({ key, choices: { why: "Models are listed for an old client's tables" } });
    let live = true;
    const timer = setTimeout(() => {
      invoke<Choices>("legacy_model_choices", { tableId, list, row, draft: [] }).then(
        (c) => live && setGot({ key, choices: c }),
        (e: unknown) => live && setGot({ key, choices: { why: errorMessage(e) } }),
      );
    }, SETTLE);
    return () => ((live = false), clearTimeout(timer));
  }, [key]); // eslint-disable-line react-hooks/exhaustive-deps
  // The picker goes, or shows another row: the stage draws the row as it is again.
  useEffect(() => () => lookEnd(tableId, row), [tableId, row]);

  const { choices, reading } = shownChoices(got, key);
  if (choices && !("why" in choices) && choices.skin) return <>{p.elsewhere}</>;
  const open = (c: Choice) => {
    if (reading || !choices || "why" in choices || !choices.list || c.row === null) return;
    void useApp.getState().openTable(choices.archiveId, choices.entry, { path: [choices.list], key: c.row, row: c.row }, undefined, choices.list);
  };
  return (
    <ModelPicker
      well locked={!p.editable} label={field.label} text={p.text} choices={choices} reading={reading} changed={p.typing} bad={false}
      onType={p.onType} onCommit={p.onCommit} onOpen={open}
      onLook={(model) => (model === null ? lookEnd(tableId, row) : lookAt({ tableId, row, edits: writeField(field, get, String(model)).map(({ path, text }) => ({ path, text })) }))}
      onChoose={(model) => (lookEnd(tableId, row), p.onChoose(model))}
    />
  );
}
