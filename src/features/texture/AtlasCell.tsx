// An icon sheet's cell in the texture page's Inspector (Direction D v31, TEX-007): which cell the pixel read is in,
// where it stands, how large it is in the level shown, and "Save cell", which writes that cell of that level as a
// PNG of its own. A saved cell is a file and nothing more: no slot of the sheet is taken, given or written.
import { Download } from "lucide-react";
import { Button } from "../../components/ui/primitives";
import { cellPlace, levelRect, noCellWhy, type Cell, type Grid } from "./atlasRules.ts";
import type { Sized } from "./baseRules.ts";

/** `cell` null: nothing is read yet. `level`: the level shown, which the cell would be saved from. `pinned`: the
 *  cell is a pinned pixel's, so it stays while the pointer goes to the button; only such a cell can be saved. */
export function AtlasCell({ grid, cell, pinned, level, levelName, onSave }: { grid: Grid; cell: Cell | null; pinned: boolean; level: Sized; levelName: string; onSave: (cell: Cell) => void }) {
  const why = noCellWhy(grid, level);
  const rect = cell ? levelRect(grid, level, cell) : null;
  return (
    <section aria-label="Atlas cell" data-atlas-cell={cell?.index ?? ""}>
      <div className="mb-2 flex items-baseline justify-between gap-2">
        <h3 className="mb-0!">{cell ? `Atlas cell ${cell.index}` : "Atlas cell"}</h3>
        <span className="font-mono text-2xs text-text-2 tabular">
          {/* The cell's size in the level shown; a level that holds no whole cells has none to name. */}
          {rect ? `${rect[2]} × ${rect[3]}` : why ? "no whole cell" : `${grid.edge} × ${grid.edge}`}
        </span>
      </div>
      {cell ? (
        <div className="flex min-h-6 items-center justify-between gap-2">
          <span className="min-w-0 truncate text-xs text-text-1" data-cell-place>{cellPlace(cell)}</span>
          {pinned && (
            <Button
              icon={Download}
              aria-disabled={why ? true : undefined}
              title={why ?? `Save cell ${cell.index} of ${levelName} as a PNG of its own: the sheet and the client stay as they are`}
              className="h-6! shrink-0 px-2! text-2xs! aria-disabled:cursor-not-allowed aria-disabled:opacity-[.43]"
              data-save-cell
              onClick={() => !why && onSave(cell)}
            >
              Save cell
            </Button>
          )}
        </div>
      ) : (
        <p className="text-xs leading-relaxed text-text-2">
          This sheet is cut into {grid.columns} icons across and {grid.rows} down, as the game cuts it. Move the pointer over the picture, or pin a pixel, to read its cell.
        </p>
      )}
      {cell && !pinned && <p className="mt-2 text-2xs text-text-3" data-cell-hint>Click the picture, or press P on it, to pin this cell: a pinned cell can be saved as a PNG.</p>}
      {cell && pinned && why && <p className="mt-2 text-2xs text-text-3" data-cell-why>{why}</p>}
    </section>
  );
}
