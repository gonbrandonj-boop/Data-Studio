import type { CellView } from "../../lib/api";
import { cx } from "../../components/ui/primitives";
import { Hl } from "./Highlight";

/** What a label cell shows when the backend sent no text for it. */
const LABEL_FALLBACK = { unresolved: "no row", sentinel: "none" } as const;

/** The muted name after an id cell's value. */
export function CellLabel({ cell, search }: { cell: CellView; search?: string[] }) {
  const state = cell.labelState;
  if (!state) return null;
  const text = cell.label ?? (state === "unresolved" || state === "sentinel" ? LABEL_FALLBACK[state] : "");
  if (!text) return null;
  const tone =
    state === "placeholder"
      ? "text-text-3/70 italic"
      : state === "unresolved" || state === "sentinel"
        ? "text-text-3 italic"
        : state === "serverDiffers"
          ? "text-warn/90"
          : "text-text-2";
  return (
    <span className={cx("ml-2 min-w-0 truncate font-sans", tone)} title={cell.labelDetail}>
      <Hl text={text} words={search} />
      {state === "serverDiffers" && (
        <span className="ml-1 not-italic" aria-label="The server names this differently">
          &#9888;
        </span>
      )}
    </span>
  );
}
