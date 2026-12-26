// What names one file of an open old client, and for a map what the map names: the lists themselves, drawn in the
// window that asks about a file (FileUsesLayer) and in the Links of a file's Properties (Inspector). It reads only. A
// list is "none" only when every table was read (besideRules.ts).
import { useEffect } from "react";
import { errorMessage } from "../../lib/api";
import { jump } from "../../lib/back";
import type { BrokenLink, LinkTable } from "../../lib/links";
import { linkPlace } from "../../lib/links";
import { graphApi, type FileNamedBy, type MapNames } from "../../lib/legacy/graph";
import { useApp } from "../../stores/app";
import { Badge, Button, cx } from "../../components/ui/primitives";
import { openLine } from "../checks/store";
import { FOLD } from "../legacy/OperationUI";
import { askUses, type FileAsk } from "./ask";
import { leaveForms } from "../record/leaveForms";
import { NotRead } from "./More";
import { namedBySaid, rowLine, throughSaid } from "./besideRules";
import { current, useRead } from "./read";
import { STATE, byTable, seenName } from "./rules";

/** `again`: a number that moves when the lists are to be read anew. `close`: what stands over the page goes before a
 *  row is opened. `onFound`: how many rows name the file, once that is read. */
export function FileUses({ asked, again, close, onFound, className }: { asked: FileAsk; again: number; close: () => void; onFound?: (rows: number | null) => void; className?: string }) {
  const client = useApp((s) => s.archives[asked.archiveId]);
  const users = useRead<FileNamedBy>(`named ${asked.archiveId} ${asked.entry}`, () => current(asked.archiveId, () => graphApi.fileNamedBy(asked.archiveId, asked.entry)), again);
  const names = useRead<MapNames>(`names ${asked.archiveId} ${asked.entry}`, () => (asked.map ? current(asked.archiveId, () => graphApi.mapNames(asked.archiveId, asked.entry)) : Promise.resolve({ map: false, lines: [], found: 0, unread: [] })), again);
  const u = users.found;
  const n = names.found;
  const found = u ? u.found : null;
  useEffect(() => onFound?.(found), [found]); // eslint-disable-line react-hooks/exhaustive-deps
  if (!client) return null; // closed meanwhile
  const open = (table: LinkTable, line: BrokenLink) => {
    if (!leaveForms()) return;
    close();
    window.setTimeout(() => void jump(() => openLine(table, line)).catch((e: unknown) => useApp.getState().toast("error", errorMessage(e))), 0);
  };
  return (
    <div className={cx("flex flex-col gap-3", className)}>
    {users.reading && <p className="text-sm text-text-2" role="status">Reading the client's tables… It shows under Jobs, where Cancel stops it.</p>}
    {users.problem && <p role="alert" className="text-sm break-words text-err">{users.problem}</p>}
    {u && (
      <>
        <p className="text-sm font-medium text-text-0" aria-live="polite">{namedBySaid(u.found, u.rows.length, u.complete)}</p>
        {byTable(u.rows, u.tables).map(({ table, lines }) => (
          <details key={table.title} open className={FOLD}>
            <summary className="cursor-pointer text-sm font-medium text-text-0">{table.title} <span className="font-normal text-text-2 tabular">({lines.length.toLocaleString("en-US")})</span></summary>
            <ul className="mt-2 flex flex-col divide-y divide-line">
              {lines.map((row, i) => (
                <li key={i} className="py-1">
                  <button type="button" title="Open the row" onClick={() => open(table, rowLine(row))} className="w-full rounded-xs px-1.5 py-1 text-left text-xs hover:bg-bg-3">
                    <Badge tone={row.direct ? "ok" : "info"} title={row.direct ? "This row holds the file's name itself." : "This row picks a model whose row holds the file's name."}>{row.direct ? "names it" : "draws it"}</Badge>{" "}
                    <span className="font-medium text-text-0">{linkPlace(row.path)}</span>{" "}
                    {!row.direct && <span className="text-text-2">{throughSaid(row.through)}</span>}
                  </button>
                </li>
              ))}
            </ul>
          </details>
        ))}
        <NotRead unread={u.unread} />
      </>
    )}
    {asked.map && names.problem && <p role="alert" className="text-sm break-words text-err">{names.problem}</p>}
    {asked.map && n && (
      <>
        <p className="text-sm font-medium text-text-0" aria-live="polite">
          {n.map ? (n.found ? `This map names ${n.found.toLocaleString("en-US")} ${n.found === 1 ? "record" : "records"}. It is read, never changed from here.` : "This map names no record by a rule the studio follows.") : "This map could not be read, so what it names is not known."}
        </p>
        {n.lines.length > 0 && (
          <ul className="flex flex-col divide-y divide-line">
            {n.lines.map((line, i) => {
              const s = STATE[line.state];
              return (
                <li key={i} className="flex items-start gap-2 py-1">
                  <div className="min-w-0 flex-1 px-1.5 py-1 text-xs">
                    <Badge tone={s.tone} title={s.says}>{s.word}</Badge>{" "}
                    <span className="font-medium text-text-0">{seenName(line.to)}</span>{" "}
                    <span className="text-text-2">{line.times === 1 ? "once" : `${line.times.toLocaleString("en-US")} times`}: {line.places.join(", ")}{line.times > line.places.length ? ", …" : ""}</span>
                  </div>
                  {line.to.there && <Button tone="ghost" className="shrink-0" title={`What uses ${seenName(line.to)}`} onClick={() => (close(), askUses({ archiveId: asked.archiveId, target: line.to.target, key: line.to.key, name: seenName(line.to), mode: "uses" }))}>Follow</Button>}
                </li>
              );
            })}
          </ul>
        )}
        <NotRead unread={n.unread} />
      </>
    )}
    </div>
  );
}
