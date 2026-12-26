// A quest in the record editor as shStudio's "Quest Details" lays it out (quest.ts says what goes where): its lines, the
// items and mobs it asks for, every text with what it is for, and the six rewards, with a name beside every number that
// points at something. Every value is a FieldView of the editor's draft, as in any other form; nothing here writes.

import { useEffect, useRef, useState, type ReactNode } from "react";
import { ArrowUpRight, ChevronDown, ChevronRight, CopyCheck, ListTree, Search } from "lucide-react";
import { api, type ColumnView, type GridView, type Step } from "../../lib/api";
import { cx, IconButton } from "../../components/ui/primitives";
import RefPicker from "../table/RefPicker";
import { parseInteger } from "../table/numbers";
import { TABLE_NAMED } from "../../lib/recordRules";
import { columnAt, fieldMatches, keyOf, typeAt, type Field, type Group } from "./form.ts";
import { FieldView, FlagSet, Groups, idOf, lockReason, picksByName, type Form } from "./FormFields";
import QuestFlow from "./QuestFlowView";
import { countsOf, found, ITEM_COLUMNS, ITEMS, partName, QUEST, questLayout, REWARD_COLUMNS, REWARD_SAY, REWARDS, rewardOthers, TEXTS, TEXTS_SAY, type Line, type Named, type Part, type Text } from "./quest.ts";

const LISTS = ["start_items", "required_items", "results", "npc_texts"];
const OWN = [QUEST, ITEMS, TEXTS, REWARDS];
/** Lines that take two columns of the grid. */
const WIDE = ["Name of quest", "Type of quest", "Obtained", "Given by", "Received by", "Requires"];
const NOUN: Record<Named["kind"], string> = { item: "item", monster: "mob", npc: "NPC", quest: "quest" };
/** A box as wide as the numbers its type holds. */
const WIDTHS: Record<string, string> = { ubyte: "w-12", byte: "w-12", ushort: "w-16", short: "w-16" };
type Size = "table" | "line";

function widthOf(form: Form, f: Field, size: Size): string {
  const path = f.at[0] as Step[];
  const kind = form.cell(path)?.kind;
  if (f.options) return size === "table" ? "w-36" : f.options.some(([, name]) => name.length > 30) ? "w-[30rem] max-w-full" : "w-64";
  if (f.control === "flag") return "";
  if (kind === "utf8" || kind === "codePage") return "min-w-0 flex-1";
  return WIDTHS[typeAt(form.head, form.views, path) ?? ""] ?? (size === "table" ? "w-20" : "w-24");
}

/** The form without the backend's names and search buttons on its cells: a part shows one name and one button for them all. */
function plain(form: Form): Form {
  const strip = (v: GridView): GridView => (v.columns.some((c) => c.refers) ? { ...v, columns: v.columns.map((c) => (c.refers ? { ...c, refers: undefined } : c)) } : v);
  return { ...form, head: strip(form.head), views: new Map([...form.views].map(([k, v]) => [k, strip(v)])), nameOf: () => undefined };
}

const cellsIn = (lines: Line[]) => lines.flatMap((l) => l.parts.flatMap((p) => p?.cells ?? []));

interface View {
  form: Form;
  /** The same form without names and search buttons on its cells. */
  quiet: Form;
  quests: ReadonlyMap<number, string>;
  pick: (part: Part, el: HTMLElement) => void;
}

export default function QuestForm({ form, groups, opened }: { form: Form; groups: Group[]; opened?: string }) {
  const layout = questLayout(countsOf(form.views), form.get.episode8);
  const results = form.views.get(keyOf(["results"]));

  // The lists inside the quest, and each reward's items, once each (`load` answers into `form.views`).
  const asked = useRef(new Set<string>());
  useEffect(() => {
    const want = [...LISTS.filter((l) => form.cell([l])).map((l): Step[] => [l]), ...(results?.rows ?? []).map((r): Step[] => ["results", r.step, "reward_items"])];
    for (const path of want) if (!asked.current.has(keyOf(path)) && !form.views.has(keyOf(path))) (asked.current.add(keyOf(path)), form.load(path));
  }, [form, results]);

  // The quests hg and vg name: the backend labels neither, so their names come from the quest list (id N is row N - 1).
  const [quests, setQuests] = useState<ReadonlyMap<number, string>>(new Map());
  const ids = layout.lines.flatMap((l) => l.parts.flatMap((p) => (p?.named?.byId ? [Number(form.get(p.named.at))] : []))).filter((id) => Number.isInteger(id) && id > 0);
  useEffect(() => {
    let live = true;
    for (const id of ids)
      if (!quests.has(id))
        api.tableView(form.tableId, form.head.path, id - 1, 1, "", []).then(
          (v) => live && setQuests((old) => new Map(old).set(id, v.rows[0]?.name || `No quest ${id}`)),
          () => live && setQuests((old) => new Map(old).set(id, `No quest ${id}`)),
        );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ids.join(), form.tableId]);

  // hg and vg have no picker in the backend: the quest picked by name goes in as if its id were typed.
  const [picking, setPicking] = useState<{ f: Field; column: ColumnView; anchor: DOMRect; from: HTMLElement } | null>(null);
  const pick = (part: Part, el: HTMLElement) => {
    const at = part.named!.at;
    const column = columnAt(form.head, form.views, at)?.column;
    if (!column) return;
    if (!part.named!.byId) return form.pickRef(at, el.getBoundingClientRect());
    setPicking({ f: part.cells[0]!, column: { ...column, refers: "quest" }, anchor: el.getBoundingClientRect(), from: el });
  };

  const view: View = { form, quiet: plain(form), quests, pick };
  const section = (name: string, body: ReactNode, links?: ReactNode) => (
    <section key={name} data-group={name} className="scroll-mt-2 border-b border-line py-4 last:border-b-0">
      <div className="mb-3 flex flex-wrap items-baseline gap-x-4 gap-y-1">
        <h3 className="text-md font-semibold text-text-0">{name}</h3>
        {links && <div className="ml-auto flex flex-wrap gap-x-4">{links}</div>}
      </div>
      {body}
    </section>
  );
  const open = (path: Step[], label: string) => (
    <button key={label} type="button" title="Add or remove rows in the table" onClick={() => form.openList(path)} className="inline-flex items-center gap-1 text-xs text-text-2 hover:text-gold-strong">
      <ListTree size={12} />
      {label}
    </button>
  );
  const { lines, texts, items, rewards } = found(form.query, layout, results?.columns ?? []);

  return (
    <>
      {groups.map((g) => {
        if (!OWN.includes(g.name)) return <Groups key={g.name} form={form} groups={[g]} opened={opened} />;
        // The flow follows the quest's own lines; a search narrows the form to its fields, which the flow has none of.
        if (g.name === QUEST)
          return [lines.length > 0 && section(QUEST, <LineGrid view={view} lines={lines} />), form.query === "" && <QuestFlow key="flow" form={form} texts={layout.texts} />];
        if (g.name === ITEMS)
          return items && section(
            ITEMS,
            <Listed form={form} lists={["start_items", "required_items"]}>
              <Table view={view} columns={ITEM_COLUMNS} rows={layout.items} />
            </Listed>,
            [open(["start_items"], "Received items in the table"), open(["required_items"], "Items to farm in the table")],
          );
        if (g.name === TEXTS)
          return texts.length > 0 && section(
            TEXTS,
            <Listed form={form} lists={["npc_texts", "results"]}>
              <p className="mb-3 text-xs text-text-2">{TEXTS_SAY}</p>
              <div className="flex flex-col gap-3.5">{texts.map((t) => <TextView key={t.label} form={form} quiet={view.quiet} t={t} />)}</div>
            </Listed>,
            [open(["npc_texts"], "NPC texts in the table")],
          );
        return rewards && section(
          REWARDS,
          <Listed form={form} lists={["results"]}>
            <Table view={view} columns={REWARD_COLUMNS} rows={layout.rewards} say={REWARD_SAY} actions={(row) => <RewardActions form={form} row={row} count={layout.rewards.length} />} />
            <div className="mt-3">
              <LineGrid view={view} lines={layout.footer} />
            </div>
            {results && <RewardOthers form={form} quiet={view.quiet} columns={results.columns} rows={layout.rewards.length} />}
          </Listed>,
          [open(["results"], "Rewards in the table")],
        );
      })}
      {picking && (
        <RefPicker
          // With onPick nothing is written by the picker: the row, the count and run are not used.
          tableId={form.tableId} column={picking.column} rowPath={form.head.path} count={form.head.count} anchor={picking.anchor} announce={() => undefined} run={() => Promise.resolve(false)}
          onPick={(hit) => form.type(picking.f, String(hit.key))}
          onClose={() => (setPicking(null), picking.from.focus())}
        />
      )}
    </>
  );
}

/** A list's rows on their way, or why they could not be read; then what is inside. */
function Listed({ form, lists, children }: { form: Form; lists: string[]; children: ReactNode }) {
  const here = lists.filter((l) => form.cell([l]));
  const failed = here.map((l) => form.failed.get(keyOf([l]))).find((x) => x !== undefined);
  if (failed !== undefined) return <p className="text-xs text-text-2">{failed}</p>;
  if (here.some((l) => !form.views.has(keyOf([l])))) return <p className="text-xs text-text-2">Loading…</p>;
  return <div data-field={here.join(" ")}>{children}</div>;
}

/** Goes to the record a part names, as the table holds it. A quest found by its id alone is gone to by the number
 *  shown, so not while that number is typed and not applied. */
function GoTo({ form, part, named }: { form: Form; part: Part; named: Named }) {
  const target = named.byId ? "quest" : columnAt(form.head, form.views, named.at)?.column.refers;
  const value = form.get(named.at);
  const number = parseInteger(value ?? "");
  if (!target || !TABLE_NAMED[target]) return null;
  const waits = !!named.byId && part.cells.some(form.changed);
  const label = waits ? `Apply the typed number first, then go to the ${NOUN[named.kind]}` : `Go to the ${NOUN[named.kind]}, in ${TABLE_NAMED[target]}`;
  return <IconButton icon={ArrowUpRight} label={label} disabled={number === null || waits} onClick={() => form.goRef(named.at, NOUN[named.kind], value ?? "", target, named.byId ? (number ?? undefined) : undefined)} />;
}

/** Values shown together, then the name of what they point at, and one button to pick it by name. */
function PartView({ view, part, size }: { view: View; part: Part; size: Size }) {
  const { form, quiet } = view;
  const named = part.named;
  const value = named && form.get(named.at);
  const name = partName(part, form.get, form.changed, form.nameOf, (id) => view.quests.get(id));
  const canPick = !!named && form.editable && value !== undefined && lockReason(form, named.at) === null && picksByName(form.tableId, named.byId ? "quest" : columnAt(form.head, form.views, named.at)?.column.refers);
  const picker = named && canPick && <IconButton icon={Search} label={`Pick the ${NOUN[named.kind]} by name`} onClick={(e) => view.pick(part, e.currentTarget)} />;
  const button = (picker || named) && <>{picker}{named && <GoTo form={form} part={part} named={named} />}</>;
  const shown = name !== null && (
    <span className={cx("min-w-0 text-xs", name ? "text-gold" : "text-text-2", size === "table" ? "truncate" : "break-words")} title={name}>
      {name ?? "No name found"}
    </span>
  );
  // In a table the button goes beside the name, under the values, and the name takes no more room than they do: the rows
  // are wide enough as they are.
  return (
    <div className={cx("flex min-w-0 flex-col gap-1", size === "line" && "flex-1", size === "table" && named && part.cells.length === 1 && "min-w-36")}>
      <div className={cx("flex items-start", size === "table" ? "gap-1" : "gap-1.5")}>
        {part.title && <span className="shrink-0 pt-1.5 text-xs text-text-1">{part.title}</span>}
        {part.cells.map((f) => (
          // A refusal is wider than a box of a table: it may run on under the next ones.
          <div key={idOf(f)} className={cx(widthOf(form, f, size), size === "table" && "[&_[role=alert]]:w-max [&_[role=alert]]:max-w-56")}>
            <FieldView form={quiet} f={f} bare />
          </div>
        ))}
        {size === "line" && button}
      </div>
      {size === "table" ? (button || shown) && <div className="flex min-h-7 w-0 min-w-full items-center gap-1">{button}{shown}</div> : shown}
    </div>
  );
}

/** Lines of the form, each with its label above its values, as in every other form. */
function LineGrid({ view, lines }: { view: View; lines: Line[] }) {
  return (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-x-5 gap-y-3.5">
      {lines.map((l) => {
        const cells = cellsIn([l]);
        if (cells[0]?.set) return <FlagSet key={l.label} form={view.form} fields={cells} />;
        const wide = WIDE.includes(l.label);
        return (
          <div key={l.label} className={cx("flex min-w-0 flex-col gap-1", wide && "col-span-2", l.parts.some((p) => p?.cells.some((f) => widthOf(view.form, f, "line").startsWith("w-[30rem]"))) && "col-span-full")}>
            <span className={cx("text-xs", cells.some((f) => view.form.changed(f)) ? "text-gold-strong" : "text-text-1")}>{l.label}</span>
            <div className="flex flex-wrap items-start gap-x-3 gap-y-1">
              {l.parts.map((p, i) => p && <PartView key={i} view={view} part={p} size="line" />)}
            </div>
            {l.hint && <span className="text-2xs leading-snug text-text-2">{l.hint}</span>}
          </div>
        );
      })}
    </div>
  );
}

/** Rows and columns as shStudio has them; a column's cell headings come from its first row that has it. */
function Table({ view, columns, rows, say, actions }: { view: View; columns: string[]; rows: Line[]; say?: Record<string, string>; actions?: (row: Line) => ReactNode }) {
  const firsts = columns.map((_, c) => rows.find((r) => r.parts[c])?.parts[c] ?? undefined);
  return (
    <div className="overflow-x-auto pb-1">
      <table className="border-collapse text-xs">
        <thead>
          <tr className="text-left">
            <th className="w-8"><span className="sr-only">Row</span></th>
            {columns.map((c) => (
              <th key={c} scope="col" title={say?.[c]} className={cx("pr-3 align-bottom font-semibold text-text-1", say?.[c] && "cursor-help underline decoration-dotted underline-offset-2")}>{c}</th>
            ))}
          </tr>
          <tr className="text-left text-text-2">
            <th />
            {firsts.map((p, c) => (
              <th key={c} className="pr-3 pb-1 font-normal">
                {p?.heads && <div className="flex gap-1">{p.heads.map((x, i) => <span key={x} className={p.cells[i] && widthOf(view.form, p.cells[i], "table")}>{x}</span>)}</div>}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.label} className="border-t border-line align-top">
              <th scope="row" className="py-1 pr-2 text-right align-top font-normal text-text-2 tabular">
                <div className="pt-1">{r.label}</div>
                {actions?.(r)}
              </th>
              {columns.map((_, c) => {
                const p = r.parts[c];
                return <td key={c} className="py-1 pr-3">{p && <PartView view={view} part={p} size="table" />}</td>;
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** What the old one-reward-at-a-time tabs offered: copy a reward's changes to the others, its items in the table. */
function RewardActions({ form, row, count }: { form: Form; row: Line; count: number }) {
  const at = row.at!;
  return (
    <div className="flex flex-col items-end">
      {form.changedUnder(at) > 0 && count > 1 && <IconButton icon={CopyCheck} label={`Copy reward ${row.label}'s changes to every reward`} onClick={() => form.copyToAll(["results"], at[1]!, [])} />}
      <IconButton icon={ListTree} label={`Reward ${row.label}'s items in the table`} onClick={() => form.openList([...at, "reward_items"])} />
    </div>
  );
}

/** A text with shStudio's name and what it is for, and what the client does otherwise. */
function TextView({ form, quiet, t }: { form: Form; quiet: Form; t: Text }) {
  return (
    <div data-text={t.label} tabIndex={-1} className="flex min-w-0 flex-col gap-1 rounded-sm focus-visible:outline focus-visible:outline-gold/70">
      <div className="flex flex-wrap items-baseline gap-x-1.5 text-xs">
        <span className={form.changed(t.field) ? "text-gold-strong" : "text-text-1"}>{t.label}</span>
        {t.for && <span className="text-text-2">({t.for})</span>}
      </div>
      <FieldView form={quiet} f={t.field} bare />
      {t.note && <span className="text-2xs leading-snug text-text-2">{t.note}</span>}
    </div>
  );
}

/** The rewards' values shStudio does not show, row by row, folded as the form's own "Other values" are. */
function RewardOthers({ form, quiet, columns, rows }: { form: Form; quiet: Form; columns: ColumnView[]; rows: number }) {
  const [open, setOpen] = useState(false);
  const all = Array.from({ length: rows }, (_, r) => rewardOthers(columns, r));
  const heads = (all[0] ?? []).map((f) => f.label.replace(/^Reward 1, /, ""));
  if (heads.length === 0) return null;
  const shown = open || (form.query !== "" && all.some((fs) => fs.some((f) => fieldMatches(f, form.query))));
  return (
    <div className="mt-4">
      <button type="button" aria-expanded={shown} onClick={() => setOpen((x) => !x)} className="inline-flex items-center gap-1 text-sm font-semibold text-text-0 hover:text-gold-strong">
        {shown ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
        Other values of the rewards
        <span className="font-normal text-text-2">({heads.length})</span>
      </button>
      {shown && (
        <table className="mt-2 border-collapse text-xs">
          <thead>
            <tr className="text-left text-text-2">
              <th className="w-6"><span className="sr-only">Reward</span></th>
              {heads.map((h) => <th key={h} className="pr-5 pb-1 font-normal">{h}</th>)}
            </tr>
          </thead>
          <tbody>
            {all.map((fs, r) => (
              <tr key={r} className="border-t border-line align-top">
                <th scope="row" className="py-2 pr-2 text-right font-normal text-text-2 tabular">{r + 1}</th>
                {fs.map((f) => (
                  <td key={idOf(f)} className="w-28 py-1 pr-5"><FieldView form={quiet} f={f} bare /></td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}
