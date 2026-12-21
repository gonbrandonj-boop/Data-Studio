// The filter and sort controls of a list of files.
import { ArrowDown, ArrowUp, Search, X } from "lucide-react";
import { formatCount } from "../lib/format";
import { cx, TextInput } from "./ui/primitives";

export type SortKey = "name" | "size" | "type";

/** The filter box of an entry list. */
export function FilterBox({ text, setText }: { text: string; setText: (text: string) => void }) {
  return (
    <div className="relative w-[260px] min-w-[180px] shrink">
      <Search size={13} className="absolute top-1/2 left-2 -translate-y-1/2 text-text-3" />
      <TextInput aria-label="Filter by name or folder" className="w-full pr-7 pl-7" onKeyDown={(e) => { if (e.key === "Escape" && text && !e.nativeEvent.isComposing) { e.preventDefault(); e.stopPropagation(); setText(""); } }} placeholder="Filter by name or folder" value={text} onChange={(e) => setText(e.target.value)} />
      {text && (
        <button type="button" aria-label="Clear filter" className="absolute top-1/2 right-1.5 -translate-y-1/2 text-text-3 hover:text-text-0" onClick={() => setText("")}>
          <X size={12} />
        </button>
      )}
    </div>
  );
}

/**
 * The type filter of an entry list: "f:<format id>" (a registry format, by name or, for unnamed entries, by content)
 * or "e:<extension>"; null for all types. A screen that opens a package gives several formats, with commas.
 */
export function TypeFilter({
  value,
  onChange,
  formats,
  extensions,
}: {
  value: string | null;
  onChange: (value: string | null) => void;
  formats: [string, number][];
  extensions: [string, number][];
}) {
  return (
    <select
      aria-label="Filter by type"
      className="h-7 max-w-[220px] rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0 focus:border-gold/70 focus:outline-none"
      value={value ?? ""}
      onChange={(e) => onChange(e.target.value || null)}
    >
      <option value="">All types</option>
      {value?.includes(",") && <option value={value}>{value.slice(2).replaceAll(",", ", ")}</option>}
      {formats.length > 0 && (
        <optgroup label="Formats">
          {formats.map(([f, n]) => (
            <option key={`f:${f}`} value={`f:${f}`}>
              {f} ({formatCount(n)})
            </option>
          ))}
        </optgroup>
      )}
      {extensions.length > 0 && (
        <optgroup label="Extensions">
          {extensions.map(([e, n]) => (
            <option key={`e:${e}`} value={`e:${e}`}>
              .{e} ({formatCount(n)})
            </option>
          ))}
        </optgroup>
      )}
    </select>
  );
}

/** The query fields a type filter value stands for. */
export function typeQuery(typeFilter: string | null): { extension: string | null; formats: string[] | null } {
  return {
    extension: typeFilter?.startsWith("e:") ? typeFilter.slice(2) : null,
    formats: typeFilter?.startsWith("f:") ? typeFilter.slice(2).split(",") : null,
  };
}

/** A column header of an entry list; sortable when it has a key (click again to reverse). */
export function SortHeader<K extends string = SortKey>({
  sortKey,
  label,
  className,
  sort,
  descending,
  onSort,
}: {
  sortKey: K | null;
  label: string;
  className: string;
  sort: K | null;
  descending: boolean;
  onSort: (key: K) => void;
}) {
  const SortIcon = descending ? ArrowDown : ArrowUp;
  return (
    <button
      type="button"
      disabled={!sortKey}
      onClick={() => sortKey && onSort(sortKey)}
      className={cx("flex min-h-6 items-center gap-1 text-left text-2xs font-medium text-text-3", sortKey && "hover:text-text-1", className)}
    >
      {label}
      {sortKey && sort === sortKey && <SortIcon size={10} />}
    </button>
  );
}
