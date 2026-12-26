// The quest as it is played (questFlow.ts), drawn under the quest's own lines: five stages down the page, the rewards
// side by side as its branches, each text as the player reads it, and what does not meet in the table said where it
// breaks. It reads the form's draft and writes nothing: "Edit" puts the cursor in the text's own box under Texts, so a
// text is typed in one place only, and a quest's name opens that quest.

import { useEffect, useState } from "react";
import { ChevronDown, ChevronRight, CircleAlert, Gift, MessageSquare, Pencil, Target, TriangleAlert } from "lucide-react";
import { api, type QuestLinks, type QuestRef, type Step } from "../../lib/api";
import { Badge, cx } from "../../components/ui/primitives";
import type { Form } from "./FormFields";
import { keyOf } from "./form.ts";
import { countsOf, FLOW, TEXTS, type Text } from "./quest.ts";
import { cardsOf, questFlow, questWords, runsOf, type Branch, type Fault, type Flow, type Said, type Stage, type Talk } from "./questFlow.ts";

/** The values the links are read from: one of them changed in the draft is checked once it is applied. */
const LINKED: Step[][] = [["start_npc_type"], ["start_npc_template_id"], ["end_npc_type"], ["end_npc_template_id"], ["previous_quest_id"], ["hg"], ["vg"]];

/** The lists of a quest the flow reads (QuestForm asks for them, and for each reward's items). */
const LISTS = ["required_items", "results", "npc_texts"];

/** Puts the cursor in the box of the text `label` under Texts (QuestForm's `data-text`); a text that cannot be changed
 *  has no box, and is shown and focused itself. */
function editText(from: HTMLElement, label: string) {
  const texts = from.closest("section")?.parentElement?.querySelector(`[data-group="${CSS.escape(TEXTS)}"]`);
  const text = texts?.querySelector<HTMLElement>(`[data-text="${CSS.escape(label)}"]`);
  const box = text?.querySelector<HTMLElement>("textarea, input") ?? text;
  box?.scrollIntoView({ block: "center" });
  box?.focus({ preventScroll: true });
}

function Faults({ faults }: { faults: Fault[] }) {
  if (faults.length === 0) return null;
  return (
    <ul className="flex flex-col gap-1">
      {faults.map((f) => (
        <li key={f.text} className={cx("flex items-start gap-1.5 text-xs leading-snug", f.level === "error" ? "text-err" : "text-warn")}>
          {f.level === "error" ? <CircleAlert size={13} className="mt-px shrink-0" aria-hidden /> : <TriangleAlert size={13} className="mt-px shrink-0" aria-hidden />}
          <span>
            <span className="sr-only">{f.level === "error" ? "Broken: " : "Check: "}</span>
            {f.text}
          </span>
        </li>
      ))}
    </ul>
  );
}

function Quests({ quests, open }: { quests: QuestRef[]; open?: (row: number) => void }) {
  return (
    <span className="inline-flex flex-wrap gap-x-2 gap-y-1">
      {quests.map((q) =>
        q.row !== null && open ? (
          <button key={q.id} type="button" title="Open this quest" onClick={() => open(q.row!)} className="rounded-xs text-gold underline-offset-2 hover:text-gold-strong hover:underline">
            {questWords(q)}
          </button>
        ) : (
          <span key={q.id} className={q.row === null ? "text-err" : "text-text-0"}>{questWords(q)}{q.row === null && " (not in the table)"}</span>
        ),
      )}
    </span>
  );
}

function SaidLine({ said, open }: { said: Said; open?: (row: number) => void }) {
  return (
    <p className="text-xs leading-snug text-text-1">
      {said.text} {said.quests && <Quests quests={said.quests} open={open} />}
      {(said.more ?? 0) > 0 && <span className="text-text-2"> and {said.more} more</span>}
    </p>
  );
}

function TalkView({ talk, editable }: { talk: Talk; editable: boolean }) {
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <div className="flex flex-wrap items-baseline gap-x-2 text-2xs text-text-2">
        <span>{talk.when}</span>
        {talk.label && (
          <button type="button" onClick={(e) => editText(e.currentTarget, talk.label!)} className="inline-flex items-center gap-1 text-text-2 hover:text-gold-strong" title={`${editable ? "Edit" : "Show"} "${talk.label}" under Texts`} aria-label={`${editable ? "Edit" : "Show"} ${talk.label} under Texts`}>
            <Pencil size={11} aria-hidden />
            {talk.label}
          </button>
        )}
      </div>
      {talk.label === null ? (
        <p className="text-xs text-text-2">This file has no such text.</p>
      ) : (
        <p className={cx("max-w-3xl rounded-sm border border-line bg-bg-2 px-2.5 py-1.5 text-sm leading-snug whitespace-pre-wrap", talk.shown.trim() === "" ? "text-text-2 italic" : "text-text-0")}>
          {talk.shown.trim() === ""
            ? "(no text)"
            : runsOf(talk.shown).map((run, i) =>
                run.code === null ? run.text : <span key={i} className="font-medium text-gold-strong" title={`Colour code ${run.code}: the game draws this stretch in another colour`}>{run.text}</span>,
              )}
        </p>
      )}
      {talk.cut > 0 && talk.label !== "Completion Msg" && <span className="text-2xs text-text-2">{talk.cut} more characters from the first &lt; on are not shown.</span>}
    </div>
  );
}

function BranchView({ branch, editable, open }: { branch: Branch; editable: boolean; open?: (row: number) => void }) {
  return (
    <li className="flex min-w-0 flex-col gap-2 rounded-sm border border-line p-2.5">
      <div className="text-xs font-semibold text-text-0">Reward {branch.reward + 1}</div>
      <p className="text-xs leading-snug text-text-1">{branch.gives.length > 0 ? branch.gives.join(", ") : "Gives nothing."}</p>
      {branch.opens && <SaidLine said={{ text: "Opens", quests: [branch.opens] }} open={open} />}
      {branch.talk && <TalkView talk={branch.talk} editable={editable} />}
      <Faults faults={branch.faults} />
    </li>
  );
}

const CARD_MARK = { offer: MessageSquare, running: Target, end: Gift } as const;

/** The three steps a player takes, over the stages: a press goes to that stage below. */
function Cards({ flow }: { flow: Flow }) {
  const [at, setAt] = useState<Stage["key"] | null>(null);
  const cards = cardsOf(flow);
  if (cards.length === 0) return null;
  const go = (from: HTMLElement, stage: Stage["key"]) => {
    setAt(stage);
    const to = from.closest("section")?.querySelector<HTMLElement>(`[data-stage="${stage}"]`);
    to?.scrollIntoView({ block: "start", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
    to?.focus({ preventScroll: true });
  };
  return (
    <ul data-flow-cards aria-label="The quest's three steps" className="mb-4 grid grid-cols-1 gap-2 @min-[650px]/form:grid-cols-3">
      {cards.map((c) => {
        const Mark = CARD_MARK[c.stage as keyof typeof CARD_MARK];
        return (
          <li key={c.stage} className="min-w-0">
            <button
              type="button" data-card={c.stage} aria-current={at === c.stage ? "step" : undefined} title={`${c.title}: go to this stage below`} onClick={(e) => go(e.currentTarget, c.stage)}
              className={cx("flex h-[68px] w-full items-center gap-3 rounded-md border px-3 text-left", at === c.stage ? "border-[var(--home-tint-edge)] bg-bg-4" : "border-line bg-bg-1 hover:border-line-strong hover:bg-bg-2")}
            >
              <Mark size={20} strokeWidth={1.6} aria-hidden className={cx("shrink-0", c.broken ? "text-err" : c.faults > 0 ? "text-warn" : "text-text-2")} />
              <span className="flex min-w-0 flex-1 flex-col">
                <span className="text-2xs text-text-2">{c.step}{c.faults > 0 && <span className={c.broken ? "text-err" : "text-warn"}> · {c.faults} to check</span>}</span>
                <span className="truncate text-sm font-semibold text-text-0">{c.title}</span>
                <span className="truncate text-2xs text-text-2">{c.note}</span>
              </span>
            </button>
          </li>
        );
      })}
    </ul>
  );
}

function StageView({ stage, index, last, editable, open }: { stage: Stage; index: number; last: boolean; editable: boolean; open?: (row: number) => void }) {
  return (
    <li data-stage={stage.key} tabIndex={-1} className="flex scroll-mt-3 gap-3 rounded-sm outline-none focus-visible:outline-1 focus-visible:outline-gold/60">
      <div className="flex flex-col items-center" aria-hidden>
        <span className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full border border-line-strong bg-bg-2 text-xs text-text-1 tabular">{index + 1}</span>
        {!last && <span className="w-px flex-1 bg-line" />}
      </div>
      <div className={cx("flex min-w-0 flex-1 flex-col gap-2", !last && "pb-5")}>
        <div className="flex flex-wrap items-baseline gap-x-2">
          <h4 className="text-sm font-semibold text-text-0">{stage.title}</h4>
          {stage.at && <span className="text-xs text-text-1">at {stage.at}</span>}
        </div>
        {stage.says.map((s) => <SaidLine key={s.text} said={s} open={open} />)}
        <Faults faults={stage.faults} />
        {stage.talks.map((t) => <TalkView key={t.when} talk={t} editable={editable} />)}
        {stage.branches && stage.branches.length > 0 && (
          <ul className="grid grid-cols-[repeat(auto-fill,minmax(15rem,1fr))] gap-2" aria-label="Rewards">
            {stage.branches.map((b) => <BranchView key={b.reward} branch={b} editable={editable} open={open} />)}
          </ul>
        )}
      </div>
    </li>
  );
}

/** The flow of the quest the form shows; `texts` are the form's own (quest.ts `questLayout`). */
export default function QuestFlow({ form, texts }: { form: Form; texts: readonly Text[] }) {
  const [links, setLinks] = useState<{ row: number; links: QuestLinks } | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const [open, setOpen] = useState(true);
  // The links are the table's: read again whenever the row is (after Apply, Undo, or another row).
  useEffect(() => {
    let live = true;
    api.tableQuestLinks(form.tableId, form.row).then(
      (l) => live && (setLinks({ row: form.row, links: l }), setFailed(null)),
      (e: unknown) => live && setFailed(e instanceof Error ? e.message : String(e)),
    );
    return () => void (live = false);
  }, [form.tableId, form.row, form.head]);

  // The texts, rewards and items are in lists read after the row: until they are here, nothing of them is said.
  const results = form.views.get(keyOf(["results"]));
  const lists: Step[][] = [...LISTS.filter((l) => form.cell([l])).map((l): Step[] => [l]), ...(results?.rows ?? []).map((r): Step[] => ["results", r.step, "reward_items"])];
  const unread = lists.filter((path) => !form.views.has(keyOf(path)));
  const listFailed = unread.map((path) => form.failed.get(keyOf(path))).find((why) => why !== undefined);
  // An item's name is the stored one's: with its type changed and not applied, the number says more than a wrong name.
  const name = (path: Step[]): string | undefined => {
    const type = [...path.slice(0, -1), "type"];
    return path.at(-1) === "type_id" && form.get(type) !== form.stored(type) ? undefined : form.nameOf(path);
  };
  const now = links?.row === form.row && unread.length === 0 ? links.links : null;
  const flow = now ? questFlow({ get: form.get, name, links: now, counts: countsOf(form.views), texts }) : null;
  const drafted = LINKED.some((path) => form.get(path) !== form.stored(path)) || Array.from({ length: countsOf(form.views).results }, (_, r): Step[] => ["results", r, "next_quest_id"]).some((path) => form.get(path) !== form.stored(path));
  const errors = flow?.faults.filter((f) => f.level === "error").length ?? 0;
  const warns = (flow?.faults.length ?? 0) - errors;
  return (
    <section data-group={FLOW} className="scroll-mt-2 border-b border-line py-4 last:border-b-0">
      <div className="mb-3 flex flex-wrap items-center gap-x-3 gap-y-1">
        <h3 className="text-md font-semibold text-text-0">
          <button type="button" aria-expanded={open} onClick={() => setOpen((x) => !x)} className="inline-flex items-center gap-1 hover:text-gold-strong">
            {open ? <ChevronDown size={15} aria-hidden /> : <ChevronRight size={15} aria-hidden />}
            {FLOW}
          </button>
        </h3>
        {flow?.state && <Badge tone="neutral">{flow.state.kind === "empty" ? "Empty row" : "Switched off"}</Badge>}
        {flow && errors > 0 && <Badge tone="err">{errors} broken</Badge>}
        {flow && warns > 0 && <Badge tone="warn">{warns} to check</Badge>}
        {flow && !flow.state && flow.faults.length === 0 && <Badge tone="ok">Every link meets</Badge>}
        <span className="text-xs text-text-2">The quest as it is played, with each text as the player reads it.</span>
      </div>
      {open && failed && <p role="alert" className="text-xs text-err">The quest's links could not be read: {failed}</p>}
      {open && !failed && listFailed !== undefined && <p role="alert" className="text-xs text-err">A list of the quest could not be read, so its flow is not drawn: {listFailed}</p>}
      {open && !failed && listFailed === undefined && !flow && <p className="text-xs text-text-2">Reading the quest's links…</p>}
      {open && flow && (
        <>
          {flow.state && <p className="mb-3 text-xs leading-snug text-text-1">{flow.state.text}</p>}
          {drafted && <p className="mb-3 text-xs text-warn">An NPC or quest number is changed and not applied yet: the links below are checked as the table is now, and again once the change is applied.</p>}
          <Cards flow={flow} />
          <ol className="flex flex-col" aria-label="The quest's stages">
            {flow.stages.map((s, i) => <StageView key={s.key} stage={s} index={i} last={i === flow.stages.length - 1} editable={form.editable} open={form.showRow} />)}
          </ol>
        </>
      )}
    </section>
  );
}
