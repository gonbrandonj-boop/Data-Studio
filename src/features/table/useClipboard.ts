// Copy, cut and paste of the selected block. Copy writes tab-separated text; paste reads the DOM paste event (no
// clipboard permission needed) and Rust applies it as one undo step, refusing with a message that names the cell.

import { useEffect, useRef, type RefObject } from "react";
import { api, errorMessage, type ColumnView, type RecordTarget, type SortKey, type Step, type TableInfo, type TableState } from "../../lib/api";
import { namesChanged } from "./ownNames";
import { pasteKind } from "./record";
import { blockOf, oneBlockProblem, spansOf, type Bounds, type Range, type Selection } from "./selection";
import { mustSee, type Seen } from "./seen";

interface ClipboardArgs {
  info: TableInfo;
  /** The schema columns: record text names them in its first line. */
  columns: ColumnView[];
  /** The document index a new row goes at (useTableActions), or null when refused (already toasted). */
  insertAt: () => Promise<number | null>;
  path: Step[];
  filter: string;
  sortKeys: SortKey[];
  sel: Selection | null;
  bounds: Bounds;
  /** Schema index of each displayed column. */
  display: number[];
  /** The names the rows shown were found by. */
  names: () => string | undefined;
  /** The read of the table the rows shown are of (`useGrid`). */
  seen: () => Seen | undefined;
  scrollRef: RefObject<HTMLDivElement | null>;
  /** `names`: those the rows were found by, when the act began before now (a cut). */
  clear: (names?: string, at?: Seen) => void;
  run: (fn: () => Promise<TableState | void>, ok?: string, follow?: boolean) => Promise<boolean>;
  toast: (kind: "ok" | "info" | "warn" | "error", text: string) => void;
}

export function useClipboard(a: ClipboardArgs) {
  const { info, sel, toast } = a;
  const oneBlock = () => {
    const problem = oneBlockProblem(sel, "copy");
    if (!sel || problem) {
      toast("warn", problem ?? "Select a block first");
      return null;
    }
    return blockOf(sel, a.bounds);
  };

  const copyOf = async (block: Range, cut: boolean) => {
    const names = a.names(), at = a.seen(); // a cut clears the rows it copied, or none: named on the read they were copied from
    try {
      await navigator.clipboard.writeText(await api.tableCopy(info.tableId, a.path, a.filter, a.sortKeys, block, a.display, names));
    } catch (e) {
      namesChanged(e);
      return toast("error", errorMessage(e));
    }
    if (cut) a.clear(names, at);
    else toast("ok", "Copied");
  };
  const copy = async (cut: boolean) => {
    const block = oneBlock();
    if (block) await copyOf(block, cut);
  };

  const paste = (text: string) => {
    const block = oneBlock();
    if (!block) return;
    if (!info.editable) return toast("warn", info.readOnlyReason ?? "This file is read-only");
    const names = a.names(), at = a.seen(); // the rows the block was chosen on
    void a.run(async () => {
      const r = await api.tablePaste(info.tableId, a.path, a.filter, a.sortKeys, block, text, a.display, mustSee(at), names);
      if (r.value) toast("ok", `Pasted ${r.value} cell${r.value === 1 ? "" : "s"} (one undo step)`);
      else toast("info", "Nothing changed: the cells already hold the pasted values");
      return r.state;
    });
  };

  /** Records: whole rows are overwritten by the pasted records (`over`), or added as new rows (`new`); one undo step, all or nothing. */
  const pasteRecords = async (kind: "over" | "new" | "needRows", text: string) => {
    if (kind === "needRows") return toast("info", "These are records: select whole rows (Shift+Space) to paste over them, or press Ctrl+Shift+V to add them as new rows");
    if (!info.editable) return toast("warn", info.readOnlyReason ?? "This file is read-only");
    let target: RecordTarget;
    if (kind === "over" && sel) target = { kind, spans: spansOf(sel, a.bounds) };
    else if (kind === "new") {
      const at = await a.insertAt();
      if (at === null) return;
      target = { kind, at };
    } else return toast("warn", "Select whole rows (Shift+Space) to paste over them");
    const names = target.kind === "over" ? a.names() : undefined, at = a.seen();
    void a.run(async () => {
      const r = await api.tablePasteRecords(info.tableId, a.path, a.filter, a.sortKeys, text, target, mustSee(at), names);
      const n = `${r.value} row${r.value === 1 ? "" : "s"}`;
      toast(r.value ? "ok" : "info", r.value ? `${kind === "new" ? "Added" : "Pasted over"} ${n} (one undo step)${r.note ? `. ${r.note}` : ""}` : "Nothing changed: the rows already hold the pasted values");
      return r.state;
    }, undefined, kind === "over"); // new rows shift the document indexes: the selection is dropped
  };
  /** `json`: as a JSON list of objects, for scripts and other tools; it pastes back like the tab-separated text. */
  const copyRecords = async (json = false) => {
    if (!sel) return toast("warn", "Select a row first");
    const spans = spansOf(sel, a.bounds);
    try {
      await navigator.clipboard.writeText(await api.tableCopyRecords(info.tableId, a.path, a.filter, a.sortKeys, spans, json, a.names()));
    } catch (e) {
      namesChanged(e);
      return toast("error", errorMessage(e));
    }
    const n = spans.reduce((t, s) => t + s.rows, 0);
    toast("ok", `Copied ${n} record${n === 1 ? "" : "s"}${json ? " as JSON" : ""}`);
  };

  // Ctrl+Shift+V arms this; the paste event that follows within a second adds new rows.
  const armed = useRef(0);
  const routed = (text: string, asNew: boolean) => {
    const kind = pasteKind(text, a.columns.map((c) => c.key), sel?.mode ?? null, asNew);
    if (kind === "notRecords") return toast("warn", "Nothing pasted: Ctrl+Shift+V adds records as new rows, and the clipboard holds no records of this list (Copy records copies them)");
    return kind === "block" ? paste(text) : void pasteRecords(kind, text);
  };
  const onPaste = useRef((_e: ClipboardEvent) => {});
  onPaste.current = (e) => {
    if (e.target !== a.scrollRef.current) return;
    e.preventDefault();
    const asNew = Date.now() - armed.current < 1000;
    armed.current = 0;
    routed(e.clipboardData?.getData("text/plain") ?? "", asNew);
  };
  // On the document, not the scroll element: Grid and TileView each mount their own, so one bound at mount goes stale.
  useEffect(() => {
    const listener = (e: ClipboardEvent) => onPaste.current(e);
    document.addEventListener("paste", listener);
    return () => document.removeEventListener("paste", listener);
  }, []);

  return { copy: () => void copy(false), cut: () => void copy(true), copyRecords: (json?: boolean) => void copyRecords(json), pasteText: (text: string) => routed(text, false),
    pasteRecordsText: (text: string, asNew: boolean) => void pasteRecords(asNew ? "new" : sel?.mode === "rows" ? "over" : "needRows", text),
    armPasteNew: () => void (armed.current = Date.now()) };
}
