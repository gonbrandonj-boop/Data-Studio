import { useEffect, useRef, type KeyboardEvent, type RefObject } from "react";
import type { ColumnView } from "../../../lib/api";
import { notApplied } from "../autoSave";
import { editorKey } from "../keys";

export interface EditorProps {
  column: ColumnView;
  initial: string;
  /** The cell's stored text (`initial` is the typed text when a refused editor comes back). */
  base: string;
  /** A typed key started the edit: it replaces the text. */
  replaceWith?: string;
  /** `blur`: focus went elsewhere, so the grid must not take it back or move the selection. */
  onCommit: (text: string, dRow: number, dCol: number, blur?: boolean) => void;
  /** `warn`: a blur or a vanished cell ended the edit, for the toast ("": none, and focus stays); `typed`: it carries typed text, so it stays. */
  onCancel: (warn?: string, typed?: boolean) => void;
  /** Long text (`isLongText`): a text editor starts as its text area. */
  multiline?: boolean;
}

export const FIELD = "h-[22px] w-full rounded-xs border bg-bg-0 px-1 text-xs text-text-0 outline-none";

/**
 * Commit and cancel fire once: Enter moves focus to the grid, which blurs the field, and blur would commit again.
 * `onKey` maps a key through `editorKey`; `invalid` blocks the commit keys; `value` is read at commit time. An editor
 * that goes away without either (its row is gone) gives its typed text to a toast. `box`: the editor's element.
 */
export function useEditorKeys(p: EditorProps, multiline: boolean, text: string, box: RefObject<HTMLElement | null>) {
  const done = useRef(false);
  const last = useRef({ p, text });
  last.current = { p, text };
  useEffect(() => {
    const el = box.current;
    return () => {
      const { p, text } = last.current;
      // StrictMode runs this once with the editor still on the page.
      if (done.current || el?.isConnected) return;
      done.current = true;
      if (text !== p.base) p.onCancel(`${p.column.key}: the editor closed. ${notApplied(text)}`, true);
      else p.onCancel("");
    };
  }, [box]);
  const once = (fn: () => void) => {
    if (!done.current) {
      done.current = true;
      fn();
    }
  };
  return {
    blurCommit: (text: string) => once(() => p.onCommit(text, 0, 0, true)),
    blurCancel: (problem: string) =>
      once(() => (text === p.base ? p.onCancel("") : text.trim() ? p.onCancel(`${p.column.key}: ${problem}. ${notApplied(text)}`, true) : p.onCancel(`${p.column.key}: ${problem} — not saved`))),
    onKey(e: KeyboardEvent, value: () => string, invalid: boolean, onNewline?: () => void) {
      e.stopPropagation();
      const a = editorKey(e.nativeEvent, multiline);
      if (!a) return;
      e.preventDefault();
      if (a.type === "cancel") once(() => p.onCancel());
      else if (a.type === "newline") onNewline?.();
      else if (!invalid) once(() => p.onCommit(value(), a.dRow, a.dCol));
    },
  };
}
