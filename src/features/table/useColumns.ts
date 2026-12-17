// Column layout of one list view: which schema columns show, in what order and width, which are pinned.
// Selection columns and `Editing.col` are positions in `display`; `display[i]` is the schema index shown there.

import { useMemo } from "react";
import type { ColumnView, RowView } from "../../lib/api";
import { cellLook, lookWidth } from "./cellLook";
import { columnWidth, LABEL_EXTRA } from "./common";
import { columnGroups, columnOffsets, displayOrder, fitWidth, headerRoom, setWidth, type ColumnGroup, type ColumnLayout, type Offsets } from "./layout";

interface ColumnsArgs {
  columns: ColumnView[];
  typeName: string;
  isList: boolean;
  layout: ColumnLayout;
  setLayout: (l: ColumnLayout) => void;
  labelled: Set<number>;
  loaded: () => RowView[];
}

export function useColumns(a: ColumnsArgs): { display: number[]; widths: number[]; pinnedCount: number; offsets: Offsets; groups: ColumnGroup[]; fit: (keys: string[]) => void } {
  const { columns, isList, layout, labelled } = a;
  const keyList = columns.map((c) => c.key).join("\0");
  const keys = useMemo(() => columns.map((c) => c.key), [keyList]); // eslint-disable-line react-hooks/exhaustive-deps
  const display = useMemo(() => {
    if (!isList) return [0];
    const d = displayOrder(keys, layout);
    return d.length ? d : keys.map((_, i) => i); // a layout that hides everything (a stale one) shows everything
  }, [isList, keys, layout]);
  const groups = useMemo(() => columnGroups(columns), [keyList]); // eslint-disable-line react-hooks/exhaustive-deps
  const autoWidth = (i: number) => {
    const c = columns[i] as ColumnView;
    const look = lookWidth(a.typeName, c);
    if (look) return Math.max(columnWidth(c), look);
    return labelled.has(i) ? columnWidth(c) + LABEL_EXTRA : Math.max(columnWidth(c), c.named ?? 0);
  };

  const widths = isList
    ? display.map((i) => layout.widths[keys[i] as string] ?? autoWidth(i))
    : [];
  const pinnedCount = isList ? display.filter((i) => layout.pinned.includes(keys[i] as string)).length : 0;
  const offsets = columnOffsets(widths, pinnedCount);

  /** Sets each column's width to its widest header or loaded cell text, measured in the grid's fonts. */
  const fit = (which: string[]) => {
    const ctx = document.createElement("canvas").getContext("2d");
    if (!ctx) return;
    const css = getComputedStyle(document.documentElement);
    const sans = css.getPropertyValue("--font-sans") || "sans-serif";
    const mono = css.getPropertyValue("--font-mono") || "monospace";
    const measure = (text: string, font: string) => ((ctx.font = font), ctx.measureText(text).width);
    const rows = a.loaded();
    let next = layout;
    for (const key of which) {
      const i = keys.indexOf(key);
      const c = columns[i];
      if (!c) continue;
      // The sizes the grid draws: header title 13px medium, cells 13px.
      const text = [measure(c.title ?? c.key, `500 13px ${sans}`) + headerRoom(c.note)];
      const font = `13px ${c.kind === "utf8" || c.kind === "codePage" ? sans : mono}`;
      for (const r of rows) {
        const cell = r.cells[i];
        if (!cell) continue;
        const look = cellLook(a.typeName, key, cell.text);
        // What is drawn beside the number: a bar of 64 px, the six letters with their gaps, or its name.
        const beside = look?.kind === "bar" ? 72 : look && cell.classes ? 32 + measure("FDRAMP", font) : c.named && cell.label ? 8 + measure(cell.label, `13px ${sans}`) : 0;
        text.push(measure(cell.text, font) + beside);
      }
      next = setWidth(next, key, fitWidth(text, labelled.has(i) && !c.named ? LABEL_EXTRA : 0));
    }
    a.setLayout(next);
  };

  return { display, widths, pinnedCount, offsets, groups, fit };
}
