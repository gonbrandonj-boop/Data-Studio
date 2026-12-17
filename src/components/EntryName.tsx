import { cx } from "./ui/primitives";

/** A path in a list: its folder gives up all its room before the file name loses a letter. */
export function EntryName({ name, className }: { name: string; className?: string }) {
  const at = Math.max(name.lastIndexOf("\\"), name.lastIndexOf("/"));
  return (
    <span className={cx("flex min-w-0 font-mono", className)} title={name}>
      {at > 0 && <span className="shrink-[99999] truncate">{name.slice(0, at)}</span>}
      <span className="truncate">{name.slice(Math.max(at, 0))}</span>
    </span>
  );
}
