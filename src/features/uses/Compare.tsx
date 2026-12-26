// The record with one number in each of the other open clients: whether it is there, and what it is called there. A
// number is all two clients share: where the names differ it may be another thing, which is said and never smoothed.
import { errorMessage } from "../../lib/api";
import { graphApi, type Seen } from "../../lib/legacy/graph";
import { Badge, Button } from "../../components/ui/primitives";
import { askUses, type UsesAsk } from "./ask";
import { current, useRead } from "./read";
import { seenName } from "./rules";

type There = { id: number; name: string; node: Seen | null; unread: string[]; problem: string | null };

export function Compare({ asked, own, others, again, fields }: { asked: UsesAsk; own: Seen | null; others: { id: number; name: string }[]; again: number; fields: ((other: number) => void) | null }) {
  const read = useRead<There[]>(
    `compare ${others.map((o) => o.id).join()} ${asked.target} ${asked.key}`,
    () =>
      Promise.all(
        others.map((o) =>
          current(o.id, () => graphApi.uses(o.id, asked.target, asked.key)).then(
            (u) => ({ ...o, node: u?.node ?? null, unread: u?.unread.map((t) => t.title) ?? [], problem: u ? null : "Its tables changed while they were read: read again" }),
            (e: unknown) => ({ ...o, node: null, unread: [], problem: errorMessage(e) }),
          ),
        ),
      ),
    again,
  );
  return (
    <>
      <p className="text-xs text-text-2">Two clients share a record's number, not what it is: a private server gives numbers its own meaning. Where the names differ, look before you take a value across.</p>
      {read.reading && <p className="text-sm text-text-2" role="status">Reading {others.length === 1 ? "the other client" : `the ${others.length} other clients`}… It shows under Jobs, where Cancel stops it.</p>}
      {read.problem && <p role="alert" className="text-sm break-words text-err">{read.problem}</p>}
      <ul className="flex flex-col divide-y divide-line text-sm">
        {read.found?.map((o) => {
          const same = o.node?.there && own?.there && (o.node.name ?? "") === (own.name ?? "");
          return (
            <li key={o.id} className="flex flex-wrap items-center gap-x-2 gap-y-1 py-2">
              <span className="font-medium text-text-0">{o.name}</span>
              {o.problem ? (
                <span className="text-xs break-words text-err">{o.problem}</span>
              ) : !o.node!.there && o.unread.length ? (
                <Badge tone="warn" title={`Not found in the tables that were read. Not read: ${o.unread.join(", ")}`}>not found: {o.unread.length === 1 ? "a table was" : `${o.unread.length} tables were`} not read</Badge>
              ) : !o.node!.there ? (
                <Badge tone="warn" title="No row of that client has this number">not there</Badge>
              ) : (
                <>
                  <span className="text-text-1">{seenName(o.node!)}</span>
                  {own === null ? (
                    <Badge title="This client's own record is not read, so the names are not compared">not compared</Badge>
                  ) : !own.there ? (
                    <Badge tone="warn" title="No row of this client has this number: there is no name to compare with">not in this client</Badge>
                  ) : same ? (
                    <Badge tone="ok" title="The same number and the same name">same name</Badge>
                  ) : (
                    <Badge tone="warn" title="The same number under another name: it may be another thing">another name</Badge>
                  )}
                  <span className="ml-auto flex gap-1">
                    <Button tone="ghost" onClick={() => askUses({ ...asked, archiveId: o.id, name: seenName(o.node!), mode: "uses" })}>What uses it there</Button>
                    {fields && own?.there && <Button onClick={() => fields(o.id)}>Compare the fields…</Button>}
                  </span>
                </>
              )}
            </li>
          );
        })}
      </ul>
    </>
  );
}
