// F4, Alt+Down and the menu's Pick: which picker a column has (an icon, or a referenced row found by name), and the
// picker's state; and F6, which opens an item's, monster's or NPC's model in the model viewer. Also
// the dialog renaming an old client's .MLT or .ITM row's files, in the pickers' layer.

import { Suspense, createElement, lazy, useEffect, useRef, useState, type ReactNode } from "react";
import { errorMessage, type ColumnView, type GridView, type RowView, type Step, type TableInfo } from "../../lib/api";
import { picksNames } from "../../lib/legacyTables";
import { useApp } from "../../stores/app";
import { usesOfRow } from "../uses/ofRow";
import type { Selection } from "./selection";
import type { Run } from "./useChange";
import { seenOfRow } from "./seen";
import { inFront } from "../../components/paneFocus";
import { useLineupAsk, useModelAsk, usePairAsk, useValuesRowAsk } from "./modelAsk";
import { openLineup, openPair, secondFor } from "../lineup/ask.ts";
import { askValuesOf } from "./rowDrag.ts";

// Loaded on first use: the pickers stay out of the startup chunk.
const IconPicker = lazy(() => import("./IconPicker"));
const RefPicker = lazy(() => import("./RefPicker"));
const RowFilesDialog = lazy(() => import("../legacy/RowFilesDialog"));
const GlbDialog = lazy(() => import("../legacy/GlbDialog"));
const RowDrops = lazy(() => import("../legacy/RowDrops"));
/** While a picker's (or the rename dialog's) chunk loads: a dialog, so grid keys and auto-save wait (F4 then typed digits
 *  write nothing). */
const LOADING = createElement("div", { role: "dialog", "aria-busy": true, "aria-label": "Loading the dialog" });

/** The lists with models, by schema id (`item_row_model`, `creature_row_look`, `char_row_look`, `npc_row`); an action (ALT_) is a clip, shown in the viewer only. */
const MODEL_LISTS: Record<string, string> = { ITEM: "items", MONS: "monsters", NPCQ: "npcs", MLT_: "entries", ITM_: "entries", MON_: "records", ALT_: "actions", DLCL: "records", TRMD: "records", TRWP: "records", WSKN: "records" };

/** The lists of an old client whose rows draw from that client (`legacy::looks::wanted`). */
const CLIENT_ROWS = /^(ITEM|MONS|NPCQ|MON_|ITM_|MLT_|ALT_|DLCL|TRMD|TRWP|WSKN)$/;

type Open = { row: RowView; field: string; count: number; list: Step[]; column?: ColumnView; anchor?: DOMRect };

/** Where the picker opens: under the record panel's focused value, else under the grid's active cell. */
function anchorRect(): DOMRect {
  const at = document.activeElement?.closest("[data-value]") ?? document.getElementById(inFront('[role="grid"]')?.getAttribute("aria-activedescendant") ?? "");
  return (at ?? inFront('[role="grid"]') ?? document.body).getBoundingClientRect();
}

/** Whether this list's rows have a model the stage draws: a model list of a table opened from its client, an action
 *  list (a clip, shown in the viewer only) aside. The record view is offered for these lists alone. */
export function stagedList(info: TableInfo, head: GridView | null | undefined): boolean {
  return !!head && head.path.length === 1 && head.path[0] === MODEL_LISTS[info.schemaId] && info.schemaId !== "ALT_" && !!useApp.getState().archives[info.archiveId]?.client;
}

export function usePick(a: {
  info: TableInfo;
  path: Step[];
  head: GridView | null;
  /** Schema index of each displayed column (the selection's columns are positions in it). */
  display: number[];
  sel: Selection | null;
  rowAt: (row: number) => RowView | undefined;
  run: Run;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string) => void;
  announce: (t: string) => void;
  focusGrid: () => void;
  /** The selected rows' document indexes (useRowIndexes). */
  rowIndexes: () => Promise<number[]>;
}): { pick: (col?: ColumnView) => void; kind: (c: ColumnView | undefined) => "icon" | "ref" | null; openModel: () => void; models: boolean; /** `openModel` has a client to read from: without one it only says so. */ canModel: boolean; stage: boolean; rowFiles: ((index: number) => void) | null; glb: ((index: number, replace: boolean) => void) | null; drops: ((index: number) => void) | null; uses: ((index: number) => void) | null; layer: ReactNode } {
  const { info, head } = a;
  const [open, setOpen] = useState<Open | null>(null);
  const [renaming, setRenaming] = useState<number | null>(null); // the document index of the row whose files are renamed
  const [glbOf, setGlbOf] = useState<{ row: number; replace: boolean } | null>(null);
  const [dropping, setDropping] = useState<{ list: Step[]; row: number } | null>(null);
  const from = useRef<Element | null>(null); // the record panel's value a picker opened from gets focus back
  // A skill group has no icon field of its own (its levels do): its `levels` cell answers with the way there.
  const kind = (c: ColumnView | undefined): "icon" | "ref" | null =>
    !c || !head ? null : c.key === head.iconField || (!head.iconField && c.key === "levels" && head.rows.some((r) => r.icon)) ? "icon" : c.refers && picksNames(useApp.getState(), info, c.refers) ? "ref" : null;

  const pick = (col?: ColumnView) => {
    const c = col ?? head?.columns[a.display[a.sel?.active.col ?? -1] ?? -1];
    const row = a.sel && a.rowAt(a.sel.active.row);
    const k = kind(c);
    if (!head || !row || !k) return a.toast("warn", "Nothing to pick in this column");
    if (!info.editable) return a.toast("warn", info.readOnlyReason ?? "This file is read-only");
    from.current = document.activeElement;
    setOpen({ row, field: c!.key === "levels" ? "icon" : c!.key, count: head.count, list: head.path, ...(k === "ref" && { column: c, anchor: anchorRect() }) });
  };
  /** F6 and the menu's Open model: what the active row draws, in a tab named after a look's row; the command's refusal (no model of its own, no mesh, not in its client) is the toast. */
  const openModel = () => {
    const row = a.sel && a.rowAt(a.sel.active.row);
    if (!head || !row) return a.toast("warn", "Select a row to open its model");
    // An old client's item, monster or NPC row, or a row of its own character files, draws from that client, as its record
    // page does.
    if (CLIENT_ROWS.test(info.schemaId) && useApp.getState().archives[info.archiveId]?.client)
      return void import("../../lib/legacy/stageApi").then((m) => m.openClientModel(info.tableId, head.path, row.index, row.name || row.label)).catch((e: unknown) => a.toast("warn", errorMessage(e)));
    return a.toast("warn", "Open this table from its client to see its models"); // `models` is false
  };
  // The rail's Assets asks for it from outside the table.
  useModelAsk(info.tableId, openModel);
  // And the rail's Lineup: the selected rows side by side, the first four; with fewer, the rows next to them too.
  useLineupAsk(info.tableId, () => {
    const row = a.sel && a.rowAt(a.sel.active.row);
    if (!head || !stagedList(info, head)) return a.toast("warn", "Lineup stands rows with models side by side: open the items, monsters or NPCs of a client");
    if (!row) return a.toast("warn", "Select a row to line up");
    const list = head.path, count = head.count;
    void a.rowIndexes().then((rows) => openLineup(info.tableId, list, rows.length > 0 ? rows : [row.index], count)).catch((e: unknown) => a.toast("warn", errorMessage(e)));
  });
  // "Compare models" (the row's menu, the key C on the model, the command): the active row as A; B the other selected
  // row, else the row compared last, else the next with a name of its own.
  usePairAsk(info.tableId, () => {
    const row = a.sel && a.rowAt(a.sel.active.row);
    if (!head || !stagedList(info, head)) return a.toast("warn", "Compare models stands two rows with models side by side: open the items, monsters or NPCs of a client");
    if (!row) return a.toast("warn", "Select a row to compare");
    const list = head.path, count = head.count;
    void a.rowIndexes().then((rows) => openPair(info.tableId, list, [row.index, ...rows.filter((r) => r !== row.index)], count))
      .then((opened) => void (opened || a.toast("info", "This list has one row alone: there is no other to compare it with")))
      .catch((e: unknown) => a.toast("warn", errorMessage(e)));
  });
  // "Compare values" (the row's menu, Shift+V on the model, the command): the active row is the one a value is given
  // to; the reference the other selected row, else as B of "Compare models" is chosen. The table's own compare opens
  // it (record/useRecordEditor.tsx), as a row dropped on Properties does.
  useValuesRowAsk(info.tableId, () => {
    const row = a.sel && a.rowAt(a.sel.active.row);
    if (!head) return;
    if (!row) return a.toast("warn", "Select a row to compare");
    const list = head.path, count = head.count;
    void a.rowIndexes().then(async (rows) => rows.find((r) => r !== row.index) ?? (await secondFor(info.tableId, list, row.index, count)))
      .then((second) => (second === null ? a.toast("info", "This list has one row alone: there is no other to compare it with") : askValuesOf(info.tableId, [row.index, second])))
      .catch((e: unknown) => a.toast("warn", errorMessage(e)));
  });
  // A file of the disk has no client to read its models from.
  const models = head?.path.length === 1 && head.path[0] === MODEL_LISTS[info.schemaId] && (!!useApp.getState().archives[info.archiveId]?.client);
  const rowFiles = models && /^(MLT|ITM|MON)_$/.test(info.schemaId) && useApp.getState().archives[info.archiveId]?.client ? setRenaming : null;
  const glb = models && /^(MON|MLT|ITM|ALT)_$/.test(info.schemaId) && useApp.getState().archives[info.archiveId]?.client ? (row: number, replace: boolean) => setGlbOf({ row, replace }) : null;
  const archive = useApp.getState().archives[info.archiveId];
  // A body part and an action are not scaled: the clips of a body move all its armour (scale.rs).
  const drops = archive?.client && /^(ITEM|MONS)$/.test(info.schemaId) && models ? (row: number) => setDropping({ list: head.path, row }) : null;
  const close = () => {
    setOpen(null);
    const f = from.current;
    if (f instanceof HTMLElement && f.isConnected && f.matches("[data-value]")) f.focus({ preventScroll: true });
    else a.focusGrid();
  };
  // An undo that was still running can leave the list the picker opened in (useTableActions): its row is another one now.
  useEffect(() => {
    if (open) close();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [a.path]);
  const picker = !open
    ? null
    : open.column && open.anchor
      ? createElement(RefPicker, { tableId: info.tableId, column: open.column, rowPath: [...open.list, open.row.step], count: open.count, seen: seenOfRow(open.row), anchor: open.anchor, run: a.run, onClose: close, announce: a.announce })
      : createElement(IconPicker, { tableId: info.tableId, row: open.row, field: open.field, count: open.count, list: open.list, run: a.run, onClose: close, announce: a.announce, toast: a.toast });
  const renamer = renaming !== null && createElement(RowFilesDialog, { tableId: info.tableId, archiveId: info.archiveId, row: renaming, run: a.run, onClose: () => setRenaming(null) });
  const model = head && glbOf && createElement(GlbDialog, { archiveId: info.archiveId, of: { tableId: info.tableId, list: head.path, row: glbOf.row }, replace: glbOf.replace, onClose: () => setGlbOf(null) });
  const dropped = dropping && createElement(RowDrops, { tableId: info.tableId, archiveId: info.archiveId, ...dropping, onClose: () => (setDropping(null), a.focusGrid()) });
  const layer = (picker || renamer || model || dropped) && createElement(Suspense, { fallback: LOADING }, picker || renamer || model || dropped);
  // A client's rows that a number elsewhere names: what uses one (uses/ofRow.ts says so where no number names them).
  const uses = archive?.client && head?.path.length === 1 ? (row: number) => void usesOfRow(info.tableId, head.path[0]!, row) : null;
  return { pick, kind, openModel, models, canModel: CLIENT_ROWS.test(info.schemaId) && !!archive?.client, stage: models && info.schemaId !== "ALT_", rowFiles, glb, drops, uses, layer };
}
