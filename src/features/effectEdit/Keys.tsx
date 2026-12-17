// The keys of an emitter: its colors with their opacity, its sizes and its speeds, each from a time of a picture's
// life on.

import { ArrowDown, ArrowUp, Copy, Plus, Trash2 } from "lucide-react";
import { Button, IconButton } from "../../components/ui/primitives";
import { addedKey, clash, hexOf, movedKey, removedKey, rgbOf, setKey, type KeyList, type Row } from "./edits.ts";
import { NumberBox } from "./Inputs";

interface Kind {
  title: string;
  columns: string[];
  /** The key an empty list starts with. */
  first: Row;
}
const KINDS: Record<KeyList, Kind> = {
  colorKeys: { title: "Color and opacity", columns: ["Red", "Green", "Blue", "Opacity", "At (s)"], first: [1, 1, 1, 1, 0] },
  sizeKeys: { title: "Size", columns: ["From", "To", "At (s)"], first: [1, 1, 0] },
  velocityKeys: { title: "Faster or slower", columns: ["By", "At (s)"], first: [0, 0] },
};

/** `onRows`: the list as it is now; `mark` is the same while one box is typed in. */
export function Keys({ list, rows, onRows }: { list: KeyList; rows: Row[]; onRows: (rows: Row[], mark?: string) => void }) {
  const { title, columns, first } = KINDS[list];
  const color = list === "colorKeys";
  return (
    <section aria-label={title} className="flex flex-col gap-1.5">
      <div className="flex items-center justify-between">
        <h4 className="text-sm font-semibold text-text-0">{title}</h4>
        <Button tone="ghost" icon={Plus} onClick={() => onRows(addedKey(rows, rows.length - 1, first))}>
          Add a key
        </Button>
      </div>
      {!rows.length && <p className="text-2xs text-text-3">No key.</p>}
      {rows.length > 0 && (
        <table className="w-full table-fixed border-collapse text-xs">
          <thead className="text-left text-2xs text-text-3">
            <tr>
              {color && <th className="w-10 pb-1 font-normal">Color</th>}
              {columns.map((c) => (
                <th key={c} className="pb-1 pl-1 font-normal">
                  {c}
                </th>
              ))}
              <th className="w-[118px]">
                <span className="sr-only">Key</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row, i) => (
              <tr key={i}>
                {color && (
                  <td className="py-0.5">
                    <input
                      type="color"
                      aria-label={`Color of key ${i + 1}, by eye`}
                      className="h-7 w-9 shrink-0 cursor-pointer rounded-sm border border-line-strong bg-bg-2 p-0.5"
                      value={hexOf(row)}
                      onChange={(e) => onRows(rows.map((r, k) => (k === i ? [...rgbOf(e.target.value), ...r.slice(3)] : r)), `${list}.${i}.eye`)}
                    />
                  </td>
                )}
                {row.map((value, c) => {
                  const time = c === row.length - 1;
                  return (
                    <td key={c} className="py-0.5 pl-1">
                      <NumberBox label={`${columns[c]} of key ${i + 1}`} value={value} waits={time} className="w-full px-1.5 text-xs" onValue={(n) => onRows(setKey(rows, i, c, n), time ? undefined : `${list}.${i}.${c}`)} />
                    </td>
                  );
                })}
                <td className="py-0.5 pl-1">
                  <span className="flex">
                    <IconButton icon={ArrowUp} label={`Key ${i + 1} earlier: changes places with the one before`} disabled={i === 0} onClick={() => onRows(movedKey(rows, i, -1))} />
                    <IconButton icon={ArrowDown} label={`Key ${i + 1} later: changes places with the next`} disabled={i === rows.length - 1} onClick={() => onRows(movedKey(rows, i, 1))} />
                    <IconButton icon={Copy} label={`Copy key ${i + 1}`} onClick={() => onRows(addedKey(rows, i, first, true))} />
                    <IconButton icon={Trash2} label={`Remove key ${i + 1}`} onClick={() => onRows(removedKey(rows, i))} />
                  </span>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {clash(rows) && <p role="alert" className="text-2xs text-err">Two keys have one time: the game cannot go from one to the other. Give one another time before you save.</p>}
    </section>
  );
}
