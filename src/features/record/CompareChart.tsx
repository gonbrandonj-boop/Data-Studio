// "How strong is it?", under the record editor's stage: the item among the others of its kind, by level. Its dot writes
// the form's own field, so the draft, "was X" and Revert are the form's.

import { memo, useEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { flushSync } from "react-dom";
import { api, errorMessage, type Step } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { useApp } from "../../stores/app";
import { cx } from "../../components/ui/primitives";
import { idOf, lockReason, pathOf, type Form } from "./FormFields";
import { endsOf, fieldSays, kindName, limitsOf, measure, peersOf, pulled, statField, ticksOf, verdict, type Peer, type Verdict } from "./compare.ts";
import { placesOf, readField, typeAt, type Field, type Group } from "./form.ts";
import { itemCategory, itemType, typesOf } from "./item.ts";

/** `live`: the row shown is the one being edited, and no Apply is on its way. */
type Props = { form: Form; groups: Group[]; list: Step[]; live: boolean; asking: boolean };
/** The most rows `table_view` gives; a kind has four types of 255 items at most. */
const ROWS = 2000;
/** What the list answered, asked at `row`: what to compare with, or why there is none. */
type Answer<T> = { revision: number; row: number; got: T | null; why: string | null };
/** `turn`: the moment it belongs to. `says`: what the field said at the press, then what the drag wrote. `ends`: the chart does not move under the pointer. */
type Drag = { turn: string; says: string; pointer: number; y: number; from: number; height: number; ends: { top: number; last: number } };

const share = (part: number): string => `${part * 100}%`;

/** What `ask` answers for `key`, asked again after every change of a table. An answer that is out of date by then is dropped: the next one is on its way. */
function useAnswer<T>({ form, list }: Props, key: number | null, ask: () => Promise<T>): Answer<T> | undefined {
  const revision = useApp((s) => s.tablesRevision);
  const [answers, setAnswers] = useState<ReadonlyMap<number, Answer<T>>>(() => new Map());
  const answer = key === null ? undefined : answers.get(key);
  const retry = answer && answer.why !== null && answer.row !== form.row ? form.row : null; // after a failure the next row asks again
  useEffect(() => {
    if (key === null || (answer?.revision === revision && retry === null)) return;
    let wanted = true;
    const current = () => wanted && useApp.getState().tablesRevision === revision;
    const put = (got: T | null, why: string | null) => current() && setAnswers((old) => new Map(old).set(key, { revision, row: form.row, got, why }));
    ask().then((got) => put(got, null), (e: unknown) => put(null, errorMessage(e)));
    return () => void (wanted = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [form.tableId, list, key, revision, retry]);
  return answer;
}

/** Nothing for an item that is not measured. */
export default function CompareChart(p: Props) {
  const { form, list } = p;
  const type = itemType(form.get);
  const stat = measure(type);
  const field = stat ? statField(p.groups, form.get, stat) : undefined;
  const kind = field ? itemCategory(type) : null;
  const answer = useAnswer(p, kind, async () => peersOf(await api.tableView(form.tableId, list, 0, ROWS, `type@${typesOf(kind!).join("|")}`, []), stat!));
  if (!stat || !field) return null;
  return (
    <Section answer={answer}>
      {(peers) => (
        <Chart
          {...p} field={field} what={stat} peers={peers} judge={(value, level, others) => verdict(value, level, others, kindName(type))}
          dots={(others, top, last) => <Others peers={others} top={top} last={last} stat={stat} />}
          foot="The server uses its own copy."
        />
      )}
    </Section>
  );
}

function Section<T>({ answer, children }: { answer: Answer<T> | undefined; children: (got: T) => ReactNode }) {
  return (
    <section aria-label="How strong is it?" className="@container flex h-full flex-col px-6 pt-3 pb-2">
      {answer?.got ? (
        children(answer.got)
      ) : (
        <p role="status" className="text-sm text-text-2">{answer ? `The other items could not be read, so there is nothing to compare with: ${answer.why}` : "Loading the items to compare with…"}</p>
      )}
    </section>
  );
}

/** `what`: the value's name in a sentence. */
interface ChartProps extends Props {
  field: Field;
  what: string;
  peers: Peer[];
  judge: (value: number, level: number, others: Peer[]) => Verdict;
  dots: (others: Peer[], top: number, last: number) => ReactNode;
  foot: string;
}

function Chart({ form, live, asking, field, what, peers, judge, dots, foot }: ChartProps) {
  const plot = useRef<HTMLDivElement>(null);
  const [drag, setDrag] = useState<Drag | null>(null);
  const revision = useApp((s) => s.tablesRevision);
  const turn = [form.row, live, asking, revision, what].join();
  const others = useMemo(() => peers.filter((p) => p.index !== form.row), [peers, form.row]);
  const value = Number(readField(field, form.get)) || 0, was = Number(readField(field, form.stored)) || 0;
  const says = fieldSays(value, form.typed.get(idOf(field))?.text);
  // Another row or value, an Apply, a question or a changed table ends it, and so does a key, typing or Revert meanwhile.
  if (drag && (drag.turn !== turn || drag.says !== says)) setDrag(null);
  const level = Math.max(0, Number(form.get(["required_level"])) || 0);
  const { top, last } = drag?.ends ?? endsOf([value, was, ...others.map((p) => p.value)], [level, ...others.map((p) => p.level)]);
  const { lead, rest, near } = judge(value, level, others);
  const limits = limitsOf(field, form.get, (path) => typeAt(form.head, form.views, path));
  const locked = lockReason(form, pathOf(placesOf(field, form.get)[0]!)) !== null;
  const left = share(Math.min(1, level / last)), high = (n: number) => share(1 - n / top);

  const to = (next: number, by: Drag | null = null) => {
    // Rendered at once, so an Apply that comes right after has it.
    if (live && !locked && next !== value) flushSync(() => (form.type(field, String(next)), by && setDrag({ ...by, says: String(next) })));
  };
  const grab = (e: PointerEvent<HTMLDivElement>) => {
    if (!live || locked || e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    setDrag({ turn, says, pointer: e.pointerId, y: e.clientY, from: value, height: plot.current?.clientHeight ?? 0, ends: { top, last } });
  };
  const move = (e: PointerEvent) => {
    if (!drag || e.pointerId !== drag.pointer) return;
    if (!(e.buttons & 1)) return setDrag(null); // it was let go where the window did not see it
    to(pulled(drag.from, e.clientY - drag.y, drag.height, top, limits), drag);
  };
  const onKey = (e: KeyboardEvent) => {
    const by = e.key === "ArrowUp" || e.key === "ArrowRight" ? 1 : e.key === "ArrowDown" || e.key === "ArrowLeft" ? -1 : 0;
    if (!by || e.altKey || e.ctrlKey || e.metaKey) return;
    e.preventDefault();
    e.stopPropagation();
    to(Math.max(limits[0], Math.min(limits[1], value + by * (e.shiftKey ? 10 : 1))));
  };

  return (
    <>
      <p className="text-[15px] leading-snug font-medium text-text-0 @lg:text-[17px]"><b className="font-semibold text-gold">{lead}</b> {rest}</p>
      <p className="text-xs text-text-2 @lg:text-sm">{near > 0 && `${formatCount(near)} to compare with. `}{!locked && `Drag the dot up or down to change its ${what}.`}</p>
      <div ref={plot} className="relative mt-3 mr-2.5 mb-7 ml-13 min-h-0 flex-1">
        <svg aria-hidden className="absolute inset-0 h-full w-full overflow-visible font-mono text-xs">
          {ticksOf(top).map((n) => (
            <g key={n} className="fill-text-2">
              <line x1="0" x2="100%" y1={high(n)} y2={high(n)} className="stroke-line" />
              <text x="-12" y={high(n)} dy="4" textAnchor="end">{formatCount(n)}</text>
            </g>
          ))}
          {[0, 0.25, 0.5, 0.75, 1].map((part) => (
            <text key={part} x={share(part)} y="100%" dy="24" textAnchor="middle" className="fill-text-2">{part === 0 ? "level" : Math.round(last * part)}</text>
          ))}
          {dots(others, top, last)}
          <line x1={left} x2={left} y1="0" y2="100%" strokeDasharray="3 5" className="stroke-gold" />
          {value !== was && <circle cx={left} cy={high(was)} r="8" strokeWidth="2" className="fill-none stroke-gold-strong" />}
        </svg>
        <div
          role="slider"
          tabIndex={0}
          aria-label={`${what[0]!.toUpperCase()}${what.slice(1)}, on the chart`}
          aria-orientation="vertical"
          aria-valuemin={limits[0]}
          aria-valuemax={limits[1]}
          aria-valuenow={value}
          aria-valuetext={`${formatCount(value)}. ${lead} ${rest}`}
          aria-readonly={locked || undefined}
          onPointerDown={grab}
          onPointerMove={move}
          onLostPointerCapture={(e) => e.pointerId === drag?.pointer && setDrag(null)}
          onKeyDown={onKey}
          style={{ left, top: high(value) }}
          className={cx("absolute flex h-9 w-9 -translate-x-1/2 -translate-y-1/2 touch-none items-center justify-center rounded-full bg-gold/15 @lg:h-12 @lg:w-12", !locked && "cursor-ns-resize")}
        >
          <span className="h-5 w-5 rounded-full bg-gold ring-3 ring-bg-0 @lg:h-[22px] @lg:w-[22px]" />
          <span className={cx("pointer-events-none absolute rounded-sm bg-bg-0/85 px-1 font-mono text-[15px] leading-tight font-semibold text-gold tabular", level / last < 0.5 ? "left-full ml-0.5" : "right-full mr-0.5")}>{formatCount(value)}</span>
        </div>
      </div>
      <p className="text-xs text-text-2">{foot}</p>
    </>
  );
}

/** Up to a thousand dots, left alone while the item's own moves. */
const Others = memo(function Others({ peers, top, last, stat }: { peers: Peer[]; top: number; last: number; stat: string }) {
  return peers.map((p) => (
    <circle key={p.index} cx={share(p.level / last)} cy={share(1 - p.value / top)} r="4.5" className="fill-text-0/50 hover:fill-text-0">
      <title>{`${p.name}, level ${p.level}, ${stat} ${formatCount(p.value)}`}</title>
    </circle>
  ));
});
