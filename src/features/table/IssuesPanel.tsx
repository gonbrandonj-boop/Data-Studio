import { CircleAlert, CircleCheck, TriangleAlert, X } from "lucide-react";
import type { Issue, Step } from "../../lib/api";
import { Badge, cx, IconButton } from "../../components/ui/primitives";

/** `map`: a server map's problems name their row in words, so the path is not shown. `stale`: the table changed and is
 *  being checked again, so a click does nothing. */
export function IssuesPanel({ issues, map, stale, onClose, onGo }: { issues: Issue[]; map: boolean; stale: boolean; onClose: () => void; onGo: (path: Step[]) => void }) {
  const errors = issues.filter((i) => i.severity === "error").length;
  return (
    <div className="max-h-[30%] min-h-[80px] overflow-y-auto border-t border-line bg-bg-1">
      <div className="sticky top-0 flex items-center gap-2 border-b border-line bg-bg-1 px-3 py-1.5 text-xs">
        {errors ? (
          <CircleAlert size={13} className="text-err" />
        ) : issues.length ? (
          <TriangleAlert size={13} className="text-warn" />
        ) : (
          <CircleCheck size={13} className="text-ok" />
        )}
        <span className="font-medium text-text-0">
          {issues.length === 0 ? "No problems" : `${errors} error${errors === 1 ? "" : "s"}, ${issues.length - errors} warning${issues.length - errors === 1 ? "" : "s"}`}
        </span>
        <span className="text-text-3">{stale ? "Checking again…" : errors ? (map ? "Errors block saving." : "Errors block saving: the client would reject the table.") : ""}</span>
        <div className="flex-1" />
        <IconButton icon={X} label="Close the problems list" onClick={onClose} />
      </div>
      <ul className="px-3 py-1">
        {issues.map((i, n) => (
          <li key={n} className="flex items-center gap-2 py-0.5 text-xs">
            <Badge tone={i.severity === "error" ? "err" : "warn"}>{i.severity}</Badge>
            <button type="button" aria-disabled={stale} className={cx("min-w-0 flex-1 text-left", stale ? "text-text-3" : "text-text-1 hover:text-gold", !map && "truncate")} onClick={() => onGo(i.path)} title={map ? undefined : i.path.join(" / ")}>
              {i.message}
            </button>
            {!map && <span className="font-mono text-2xs text-text-3">{i.path.join(" / ")}</span>}
          </li>
        ))}
      </ul>
    </div>
  );
}
