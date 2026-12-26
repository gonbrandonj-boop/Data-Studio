// The window on one record's references in an open old client: what names it, what it names, and what a change of it
// reaches, in this client and in the others that are open. It reads only. Every list says how each reference stands
// (rules.ts) and what was not looked at; an empty list is "none" only when the index says nothing was left out.
import { useRef, useState } from "react";
import { ArrowLeft, RefreshCw } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { jump } from "../../lib/back";
import { linkPlace, type BrokenLink } from "../../lib/links";
import { graphApi, type Gap, type Impact, type ImpactHit, type Line, type Seen, type Unread, type Uses } from "../../lib/legacy/graph";
import { useApp } from "../../stores/app";
import { Badge, Button, cx } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { openLine } from "../checks/store";
import { FOLD } from "../legacy/OperationUI";
import { askRepair } from "../repair/ask";
import { askUses, useUsesAsk, type UsesAsk, type UsesMode } from "./ask";
import { leaveForms } from "../record/leaveForms";
import { Compare } from "./Compare";
import { CompareFields } from "./CompareFields";
import { FilesOf, MapsOf, TextsOf } from "./More";
import { CHANGING, current, useRead } from "./read";
import { GAP_WHY, LEVEL, STATE, byTable, impactSaid, notLookedAt, seenName, statesOf, usesSaid } from "./rules";

type Tab = "into" | "out" | "files" | "texts" | "maps" | "impact" | "compare";
const TAB_OF: Record<UsesMode, Tab> = { uses: "into", impact: "impact", compare: "compare" };

function StateBadge({ line }: { line: Line }) {
  const s = STATE[line.state];
  return <Badge tone={s.tone} title={s.says}>{s.word}</Badge>;
}

/** What was not looked at: said in every list, and open when it stands between the list and the whole answer. */
function NotLookedAt({ unread, gaps }: { unread: readonly Unread[]; gaps: readonly Gap[] }) {
  const said = notLookedAt(unread, gaps);
  if (!said) return <p className="text-xs text-ok">Every table of this client was read, and every kind of reference to this record is followed.</p>;
  return (
    <details open className={FOLD}>
      <summary className="cursor-pointer text-sm font-medium text-warn">{said}</summary>
      <ul className="mt-2 flex flex-col gap-1 text-xs text-text-1" data-selectable>
        {unread.map((u) => <li key={u.title}><span className="font-medium text-text-0">{u.title}</span> <span className="text-text-2">was not read: {u.why}</span></li>)}
        {gaps.map((g) => <li key={g.what}><Badge tone="neutral">{GAP_WHY[g.why]}</Badge> {g.what}</li>)}
      </ul>
    </details>
  );
}

function Lines<L extends Line>({ lines, tables, side, open, explore, extra }: { lines: readonly L[]; tables: Uses["tables"]; side: "holder" | "to"; open: (table: Uses["tables"][number], line: L) => void; explore: (of: Seen) => void; extra?: (line: L) => React.ReactNode }) {
  return (
    <>
      {byTable(lines, tables).map(({ table, lines: of }) => (
        <details key={table.title} open className={FOLD}>
          <summary className="cursor-pointer text-sm font-medium text-text-0">{table.title} <span className="font-normal text-text-2 tabular">({of.length.toLocaleString("en-US")})</span></summary>
          <ul className="mt-2 flex flex-col divide-y divide-line">
            {of.map((line, n) => {
              const other = side === "holder" ? line.holder : line.to;
              return (
                <li key={n} className="flex items-start gap-2 py-1">
                  <button type="button" title="Open the row that holds it" onClick={() => open(table, line)} className="min-w-0 flex-1 rounded-xs px-1.5 py-1 text-left text-xs hover:bg-bg-3">
                    <StateBadge line={line} />{" "}
                    <span className="font-medium text-text-0">{other ? seenName(other) : (line.name ?? line.key ?? "A row")}</span>{" "}
                    <span className="text-text-2">{side === "holder" ? `names it in ${linkPlace(line.path)}` : `in ${linkPlace(line.path)}`}</span>
                    {extra?.(line)}
                  </button>
                  {other && other.there && <Button tone="ghost" className="shrink-0" title={`What uses ${seenName(other)}`} onClick={() => explore(other)}>Follow</Button>}
                </li>
              );
            })}
          </ul>
        </details>
      ))}
    </>
  );
}

/** The states of a list's lines, counted, each with what its word claims. */
function States({ lines }: { lines: readonly Line[] }) {
  const of = statesOf(lines);
  if (!of.length) return null;
  return (
    <p className="flex flex-wrap items-center gap-1.5 text-xs text-text-2">
      {of.map(([state, n]) => <Badge key={state} tone={STATE[state].tone} title={STATE[state].says}>{n.toLocaleString("en-US")} {STATE[state].word}</Badge>)}
    </p>
  );
}

function Through({ hit }: { hit: ImpactHit }) {
  const l = LEVEL[hit.level];
  return (
    <span className="block text-text-2">
      <Badge tone={l.tone} title={l.says}>{l.word}</Badge>{hit.through.length > 0 && ` through ${hit.through.map(seenName).join(" → ")}`}
    </span>
  );
}

function ImpactOf({ asked, others, open, explore, again }: { asked: UsesAsk; others: { id: number; name: string }[]; open: (table: Uses["tables"][number], line: Line) => void; explore: (of: Seen) => void; again: number }) {
  const here = useRead<Impact>(`impact ${asked.archiveId} ${asked.target} ${asked.key}`, () => current(asked.archiveId, () => graphApi.impact([asked.archiveId], asked.target, asked.key).then((a) => a[0]!)), again);
  const there = useRead<{ id: number; name: string; impact: Impact | null; problem: string | null }[]>(
    `impact others ${others.map((o) => o.id).join()} ${asked.target} ${asked.key}`,
    () =>
      Promise.all(
        others.map((o) =>
          current(o.id, () => graphApi.impact([o.id], asked.target, asked.key).then((a) => a[0]!)).then(
            (impact) => ({ ...o, impact, problem: impact ? null : CHANGING }),
            (e: unknown) => ({ ...o, impact: null, problem: errorMessage(e) }),
          ),
        ),
      ),
    again,
  );
  const i = here.found;
  return (
    <>
      {here.reading && <p className="text-sm text-text-2" role="status">Reading the client's tables… It shows under Jobs, where Cancel stops it.</p>}
      {here.problem && <p role="alert" className="text-sm break-words text-err">{here.problem}</p>}
      {i && (
        <>
          <p className="text-sm font-medium text-text-0" aria-live="polite">{impactSaid(i)}</p>
          <p className="text-xs text-text-2">This is what its number changing, or its row being removed, reaches in this client. Nothing is changed here.</p>
          <Lines lines={i.hits} tables={i.tables} side="holder" open={open} explore={explore} extra={(hit) => <Through hit={hit} />} />
          {i.breaks + i.follows > i.hits.length && <p className="text-xs text-text-2">The first {i.hits.length.toLocaleString("en-US")} are listed.</p>}
          <NotLookedAt unread={i.unread} gaps={i.gaps} />
        </>
      )}
      {others.length > 0 && (
        <section aria-label="The other open clients" className="flex flex-col gap-1.5">
          <h3 className="text-xs font-semibold text-text-1">The record with this number in the other open clients</h3>
          {there.reading && <p className="text-xs text-text-2" role="status">Reading {others.length === 1 ? "the other client" : `the ${others.length} other clients`}…</p>}
          {there.problem && <p role="alert" className="text-xs break-words text-err">{there.problem}</p>}
          <ul className="flex flex-col divide-y divide-line text-xs">
            {there.found?.map((o) => (
              <li key={o.id} className="flex flex-wrap items-baseline gap-x-2 py-1.5">
                <span className="font-medium text-text-0">{o.name}</span>
                {o.problem ? (
                  <span className="text-err">{o.problem}</span>
                ) : !o.impact!.node.there ? (
                  <span className="text-text-2">{o.impact!.unread.length ? `has no such record in the tables that were read (not read: ${o.impact!.unread.map((t) => t.title).join(", ")})` : "has no such record"}{o.impact!.breaks > 0 ? `, and ${o.impact!.breaks.toLocaleString("en-US")} of its rows name the number` : ""}</span>
                ) : (
                  <>
                    <span className="text-text-1">{seenName(o.impact!.node)}</span>
                    <span className="text-text-2">{impactSaid(o.impact!)}</span>
                    <Button tone="ghost" className="ml-auto" onClick={() => askUses({ ...asked, archiveId: o.id, name: seenName(o.impact!.node), mode: "impact" })}>Show</Button>
                  </>
                )}
              </li>
            ))}
          </ul>
        </section>
      )}
    </>
  );
}

/** The one other open client, when there is exactly one. */
function onlyOther(own: number): number | null {
  const others = Object.values(useApp.getState().archives).filter((a) => a.client && a.id !== own);
  return others.length === 1 ? others[0]!.id : null;
}

function Window({ asked, close }: { asked: UsesAsk; close: () => void }) {
  const [tab, setTab] = useState<Tab>(TAB_OF[asked.mode]);
  const [trail, setTrail] = useState<UsesAsk[]>([]);
  const [again, setAgain] = useState(0);
  /** The other client the record's fields are laid beside, in the tab of the other clients. */
  // Asked to compare with one other client open: its fields at once, with "The other clients" one press back.
  const [fieldsOf, setFieldsOf] = useState<number | null>(() => (asked.mode === "compare" ? onlyOther(asked.archiveId) : null));
  const was = useRef(asked);
  if (was.current !== asked) {
    // Another record was asked for (Follow, or a client's Show): its own first tab.
    was.current = asked;
    if (asked.mode !== "uses") setTab(TAB_OF[asked.mode]);
  }
  const client = useApp((s) => s.archives[asked.archiveId]);
  const clients = useApp((s) => s.archives);
  const tabs = useApp((s) => s.tabs);
  const nameOf = (id: number): string => clients[id]?.client?.name || tabs.find((t) => t.kind === "archive" && t.archiveId === id)?.title || clients[id]?.path || "";
  const others = Object.values(clients).flatMap((a) => (a.client && a.id !== asked.archiveId ? [{ id: a.id, name: nameOf(a.id) }] : []));
  const comparing = fieldsOf !== null && others.some((o) => o.id === fieldsOf); // the other client is still open
  const uses = useRead<Uses>(`uses ${asked.archiveId} ${asked.target} ${asked.key}`, () => current(asked.archiveId, () => graphApi.uses(asked.archiveId, asked.target, asked.key)), again);
  const u = uses.found;

  // Closed first: a table opens behind a window that is still there. Go back returns to where the user was.
  const open = (table: Uses["tables"][number], line: BrokenLink) => {
    if (!leaveForms()) return;
    close();
    window.setTimeout(() => void jump(() => openLine(table, line)).catch((e: unknown) => useApp.getState().toast("error", errorMessage(e))), 0);
  };
  const explore = (of: Seen) => {
    setTrail((t) => [...t, asked]);
    askUses({ archiveId: asked.archiveId, target: of.target, key: of.key, name: seenName(of), mode: "uses" });
  };
  const back = () => {
    const to = trail[trail.length - 1];
    if (!to) return;
    setTrail((t) => t.slice(0, -1));
    askUses(to);
  };
  // The same two the other way: the window is the other client's then, and takes into its table.
  const swap = () => {
    if (fieldsOf === null) return;
    const from = asked.archiveId;
    askUses({ ...asked, archiveId: fieldsOf, mode: "compare" });
    setFieldsOf(from);
  };
  if (!client) return null; // closed meanwhile

  const TABS: [Tab, string][] = [
    ["into", u ? `Used by (${u.intoFound.toLocaleString("en-US")})` : "Used by"],
    ["out", u ? `Uses (${u.outFound.toLocaleString("en-US")})` : "Uses"],
    ["files", "Files"],
    ["texts", "Texts"],
    ["maps", "Maps"],
    ["impact", "A change reaches"],
    ...(others.length ? [["compare", "In other clients"] as [Tab, string]] : []),
  ];
  const shown = TABS.some(([t]) => t === tab) ? tab : "into";
  const onKeys = (e: React.KeyboardEvent) => {
    if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
    const at = TABS.findIndex(([t]) => t === shown);
    const to = TABS[(at + (e.key === "ArrowRight" ? 1 : TABS.length - 1)) % TABS.length]![0];
    setTab(to);
    document.getElementById(`uses-tab-${to}`)?.focus();
  };
  const title = u ? seenName(u.node) : asked.name;
  return (
    <Modal
      title={`${title} in ${nameOf(asked.archiveId)}`}
      width={shown === "compare" && comparing ? 1180 : 820}
      onClose={close}
      footer={
        <>
          {trail.length > 0 && <Button tone="ghost" icon={ArrowLeft} className="mr-auto" onClick={back}>Back to {trail[trail.length - 1]!.name}</Button>}
          <Button tone="ghost" icon={RefreshCw} onClick={() => setAgain((n) => n + 1)} title="Reads the client's tables again if one changed, and asks again">Read again</Button>
          <Button onClick={close}>Close</Button>
        </>
      }
    >
      <div className="flex min-h-[320px] flex-col gap-3">
        <div role="tablist" aria-label="What to show of this record" className="flex flex-wrap gap-1 border-b border-line pb-2" onKeyDown={onKeys}>
          {TABS.map(([t, label]) => (
            <button key={t} id={`uses-tab-${t}`} type="button" role="tab" aria-selected={shown === t} aria-controls="uses-panel" tabIndex={shown === t ? 0 : -1} onClick={() => setTab(t)}
              className={cx("h-7 rounded-sm px-2.5 text-sm tabular", shown === t ? "bg-[var(--tint)] font-medium text-text-0" : "text-text-1 hover:bg-bg-3 hover:text-text-0")}>
              {label}
            </button>
          ))}
        </div>
        <div id="uses-panel" role="tabpanel" aria-labelledby={`uses-tab-${shown}`} className="flex flex-col gap-3">
          {(shown === "into" || shown === "out") && (
            <>
              {uses.reading && <p className="text-sm text-text-2" role="status">Reading the client's tables… It shows under Jobs, where Cancel stops it.</p>}
              {uses.problem && <p role="alert" className="text-sm break-words text-err">{uses.problem}</p>}
              {u && !u.node.there && <p className="text-xs text-warn">No row of this client is {seenName(u.node)}: what names it leads nowhere.</p>}
              {u && shown === "into" && (
                <>
                  <p className="text-sm font-medium text-text-0" aria-live="polite">{usesSaid(u.intoFound, u.into.length, u.complete, true)}</p>
                  <Lines lines={u.into} tables={u.tables} side="holder" open={open} explore={explore} />
                  {u.intoFound > 0 && (
                    <p>
                      <Button onClick={() => leaveForms() && (close(), askRepair({ archiveId: asked.archiveId, from: u.node }))}>Point these at another record…</Button>
                    </p>
                  )}
                </>
              )}
              {u && shown === "out" && (
                <>
                  <p className="text-sm font-medium text-text-0" aria-live="polite">{usesSaid(u.outFound, u.out.length, u.complete, false)}</p>
                  <States lines={u.out} />
                  <Lines lines={u.out} tables={u.tables} side="to" open={open} explore={explore} />
                </>
              )}
              {u && <NotLookedAt unread={u.unread} gaps={u.gaps} />}
            </>
          )}
          {shown === "files" && <FilesOf asked={asked} again={again} openRow={open} close={close} />}
          {shown === "texts" && <TextsOf asked={asked} again={again} openRow={open} />}
          {shown === "maps" && <MapsOf asked={asked} again={again} close={close} />}
          {shown === "impact" && <ImpactOf asked={asked} others={others} open={open} explore={explore} again={again} />}
          {shown === "compare" && !comparing && uses.problem && <p role="alert" className="text-sm break-words text-err">This client's own record was not read: {uses.problem}</p>}
          {shown === "compare" && !comparing && <Compare asked={asked} own={u?.node ?? null} others={others} again={again} fields={setFieldsOf} />}
          {shown === "compare" && comparing && fieldsOf !== null && <CompareFields key={`${asked.archiveId}-${fieldsOf}-${asked.target}-${asked.key}`} asked={asked} other={fieldsOf} names={{ here: nameOf(asked.archiveId), there: nameOf(fieldsOf) }} back={() => setFieldsOf(null)} swap={swap} again={again} changed={() => setAgain((n) => n + 1)} />}
        </div>
      </div>
    </Modal>
  );
}

/** The window, when a record was asked about (Find's Alt+Enter and Ctrl+Enter, a table's menu, a delete that asks). */
export default function UsesLayer() {
  const asked = useUsesAsk((s) => s.asked);
  if (!asked) return null;
  return <Window asked={asked} close={() => useUsesAsk.setState({ asked: null })} />;
}
