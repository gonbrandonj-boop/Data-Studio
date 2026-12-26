// The icons that stand next to the row's own in its sheet, at the size a list of rows shows them (Direction D v31,
// `capture27.jsx`: the 32 px picture among its neighbours). Read only: the sheet as this client has it now, its
// change list's files among them. Where they cannot be read nothing is drawn beside the picture.

import { useEffect, useState } from "react";
import { api, type IconCell } from "../../lib/api";
import { iconStyle, inSheet } from "../table/icons";
import type { DrawnRow } from "../legacy/IconFromModel";
import { neighboursOf } from "./captureRules.ts";

export function CaptureNeighbours({ archiveId, row }: { archiveId: number; row: DrawnRow }) {
  const [shown, setShown] = useState<{ url: string; size: [number, number]; cells: { value: number; cell: IconCell }[] } | null>(null);
  // Read once for the row: its caller makes `row` anew with every drawing of its own, so the row is told by what is
  // in it. A sheet's picture that is given back is never left drawn.
  const { tableId, row: index } = row, list = JSON.stringify(row.list);
  useEffect(() => {
    let url: string | undefined, gone = false;
    setShown(null);
    (async () => {
      const icons = await api.tableIconChoices(tableId, JSON.parse(list) as DrawnRow["list"], index, null);
      const at = icons.choices.findIndex((c) => c.value === icons.current);
      const cells = neighboursOf(icons.choices, at);
      if (cells.length === 0) return;
      const { editApi } = await import("../../lib/legacy/editApi");
      const blob = new Blob([await editApi.iconSheet(archiveId, cells[0]!.cell)], { type: "image/png" });
      const bitmap = await createImageBitmap(blob);
      const size: [number, number] = [bitmap.width, bitmap.height];
      bitmap.close();
      if (gone) return;
      url = URL.createObjectURL(blob);
      setShown({ url, size, cells: cells.filter((c) => inSheet(c.cell, size)) });
    })().catch(() => undefined); // a row without an icon, a sheet that cannot be read: the picture stands alone
    return () => {
      gone = true;
      if (url) URL.revokeObjectURL(url);
    };
  }, [archiveId, tableId, list, index]);
  if (!shown) return null;
  return (
    <>
      {shown.cells.map((c) => (
        <span key={c.value} role="img" data-capture-neighbour aria-label={`Icon ${c.value} of the same sheet, as it is now`} title={`Icon ${c.value} of interface\\icon\\${c.cell.file}, as it is now`}
          className="inline-block size-8 shrink-0 rounded-xs border border-line bg-bg-2 bg-no-repeat" style={{ backgroundImage: `url(${shown.url})`, ...iconStyle(c.cell, 32, shown.size) }} />
      ))}
    </>
  );
}
