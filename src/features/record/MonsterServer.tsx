// The server's side of an old client's monster in its window: where its values come from, named once and changed here,
// then the groups (monsterGroups.ts). An Episode 8 list has them all itself, to edit as any other value, and a source
// then only says what is otherwise there. The source is only read; it is changed in its own editor, with that one's own
// save: a database's monster through MobEditor, a monsterEx.SData as the table it is. Loads in its own chunk.
import { lazy, Suspense, useState } from "react";
import { createPortal } from "react-dom";
import { Database, FileSearch, FolderOpen, Pencil, TriangleAlert } from "lucide-react";
import { api, errorMessage, type Step } from "../../lib/api";
import { databasesOf, goToMonster, type MonsterSource } from "../../lib/legacy/monsterExApi";
import { useSetups, type Connection } from "../../lib/legacy/setupApi";
import { useApp } from "../../stores/app";
import { Button, cx } from "../../components/ui/primitives";
import { SQLITE_EXTENSIONS } from "../legacy/db";
import { noItemsWhy } from "../legacy/dropRules";
import { databaseName, placeOf } from "../legacy/dbPairs";
import { DbConnect } from "../legacy/route";
import { fieldMatches, type Group } from "./form.ts";
import { FieldView, Groups, type Form } from "./FormFields";
import GradeBag from "./GradeBag";
import { oddsOf, oddsWords, rateScale } from "./dropOdds.ts";
import { dropFields, DROPS, dropPlaces, ofSource } from "./monsterGroups.ts";
import type { Source } from "./useMonsterSource.ts";

const MobEditor = lazy(() => import("../legacy/MobEditor"));
const WAIT = <div role="dialog" aria-busy="true" aria-label="Loading" />;
const shown = (n: string): string => (/^\d+$/.test(n) ? Number(n).toLocaleString("en-US") : n);

/** `leave`: closes the form first, asking for what is not applied. */
export default function MonsterServer({ form, groups, source, archiveId, leave }: { form: Form; groups: Group[]; source: Source; archiveId: number; leave: (go: () => void) => void }) {
  const own = !!form.head.ownColumns;
  const at = groups.findIndex((g) => g.name === DROPS);
  return (
    <>
      <From own={own} lacks={groups.some((g) => g.fields.some(ofSource))} source={source} archiveId={archiveId} leave={leave} />
      <Groups form={form} groups={groups.slice(0, at)} />
      <Drops key={form.row} own={!ofSource(groups[at]!.fields[0]!)} form={form} group={groups[at]!} from={source.from} />
      <Groups form={form} groups={groups.slice(at + 1)} />
    </>
  );
}

/** `own`: the list itself has the values, but, when it `lacks` some, those. */
function From({ own, lacks, source, archiveId, leave }: { own: boolean; lacks: boolean; source: Source; archiveId: number; leave: (go: () => void) => void }) {
  const { from } = source;
  const setup = useSetups((s) => s[archiveId]);
  const [open, setOpen] = useState<{ window: "connect"; of?: Connection } | { window: "edit"; index: number; mob: number } | null>(null);
  const toast = useApp((s) => s.toast);
  const now = from && from.chosen !== null ? from.sources[from.chosen] : undefined;
  const at = now?.source;
  const pickFile = (title: string, extensions: string[], kind: string, then: (path: string) => void) =>
    void api.pickFile(title, extensions, kind).then((path) => path && then(path), (e: unknown) => toast("error", errorMessage(e)));
  const edit = () => {
    if (at?.kind === "database") {
      const index = placeOf(setup, { ...at.connection, state: "readOnly" });
      return setOpen({ window: "edit", index, mob: from!.mob }); // kept: `from` is asked for again after an edit or a save
    }
    leave(() => void openFile(at!, archiveId, from!.entry, from!.row!));
  };
  const name = now && (at?.kind === "database" ? databaseName(now.label) : now.label);
  const canEdit = at?.kind === "database" ? !from!.problem : from?.row != null && (at?.kind === "file" || from.entry !== null);
  return (
    <section aria-label="Where these values come from" className="border-b border-line py-4">
      <h3 className="text-[16px] font-semibold tracking-tight text-text-0">{own || !from || from.ep8 ? "The monster's other values" : "What the server has"}</h3>
      <p className="mt-1 max-w-[78ch] text-xs text-text-2">
        {own
          ? `These values are in this DBMonsterData.SData${lacks ? "; it has no column for those without a box" : ""}. Change them here: Apply puts a change in the list, and Save writes it to that file. The old server reads its database, not this file: to change its fights and drops, save the server's script (monster.sql) from the list's More menu and run it there.`
          : now?.own
          ? "This DBMonsterData.SData holds all of these values, and they are shown as it was last saved. They cannot be changed here: the list is open without the file's own columns. The old server reads its database, not this file."
          : "The old server reads its database, not this file. Of these values the client's file holds a copy of the HP, the AI, the quest item, the attacks' skills and the obelisk mark: those have a box here. A change to them changes nothing on the server, and what the game does with them is not known for every value."}
      </p>
      <div className="mt-3 flex flex-wrap items-center gap-2">
        {from && from.sources.length > 0 && (
          <label className="flex min-w-0 items-center gap-2 text-sm text-text-1">
            {own ? "Compare with" : "The other values are from"}
            <select
              className="h-7 max-w-[340px] min-w-0 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0"
              title={now?.label} value={from.chosen ?? -1} onChange={(e) => source.choose(from.sources[Number(e.target.value)]!.source)}
            >
              {from.sources.map((s, i) => <option key={s.label} value={i}>{s.source.kind === "database" ? `${databaseName(s.label)} (database)` : s.own ? own ? "Nothing" : `This file (${s.label.split(/[\\/]/).pop()})` : s.label}</option>)}
            </select>
          </label>
        )}
        {canEdit && <Button icon={Pencil} title={at?.kind === "database" ? "Opens this monster of the database: every statement is shown before it is saved" : "Opens that file as a table at this monster, with its own Undo and Save"} onClick={edit}>{at?.kind === "database" ? "Edit in the database…" : "Edit in that file"}</Button>}
        {archiveId !== 0 && <Button icon={Database} onClick={() => setOpen({ window: "connect" })}>Connect…</Button>}
        {archiveId !== 0 && <Button icon={FileSearch} onClick={() => pickFile("Open a database file", SQLITE_EXTENSIONS, "SQLite database", (database) => setOpen({ window: "connect", of: { engine: "sqlite", host: "", port: 0, database, user: "", state: "offline" } }))}>Open a database file…</Button>}
        <Button icon={FolderOpen} title="A monsterEx.SData, or the DBMonsterData.SData of an Episode 8 client" onClick={() => pickFile("Open a monsterEx.SData or a DBMonsterData.SData", ["SData"], "The server's monsters", (path) => source.choose({ kind: "file", path }))}>Open monsterEx.SData…</Button>
      </div>
      <div role="status" className="mt-2 flex flex-col gap-1 text-xs text-warn empty:hidden">
        {!from && !own && <span className="text-text-2">Reading these values…</span>}
        {from && !now && !from.problem && <span className="text-text-1">The client's own file does not hold the fields left empty here: open a database, a monsterEx.SData or an Episode 8 client's DBMonsterData.SData to see them.</span>}
        {from?.waits && <span>The source chosen for this client is not used: {from.waits}.</span>}
        {from?.named != null && <Said>It is named {from.named ? `“${from.named}”` : "nothing"} there, as monster {from.mob}: check that it is the same monster.</Said>}
        {own && now && !now.own && !from?.problem && <span className="text-text-1">A value that {name} has otherwise is marked, with what it has there.</span>}
        {from?.problem && <Said>{name ? `${name} gave no values: ` : ""}{from.problem}</Said>}
      </div>
      {open && createPortal(
        <Suspense fallback={WAIT}>
          {open.window === "connect" ? (
            <DbConnect archiveId={archiveId} of={open.of} saved={!open.of && !!setup?.connections.length} onClose={() => setOpen(null)} />
          ) : (
            <MobEditor archiveId={archiveId} index={open.index} mob={open.mob} onClose={() => (setOpen(null), source.again())} />
          )}
        </Suspense>,
        document.body,
      )}
    </section>
  );
}

const Said = ({ children }: { children: React.ReactNode }) => (
  <span className="break-words text-err"><TriangleAlert size={11} aria-hidden className="mr-1 inline align-[-1px]" />{children}</span>
);

/** The monsterEx.SData as a table of its own, at the monster. */
async function openFile(at: MonsterSource, archiveId: number, entry: number | null, row: number) {
  const { openTable, toast } = useApp.getState();
  const id = at.kind === "file" ? await openTable(0, 0, undefined, at.path) : entry === null ? null : await openTable(archiveId, entry);
  if (id !== null) await goToMonster(id, row).catch((e: unknown) => toast("error", errorMessage(e)));
}

/** The drop places, a server's nine and those an Episode 8 file has past them: a grade is a bag of items, the rate what the
 *  source keeps. A list that has them itself (`own`) has a box for each. */
function Drops({ own, form, group, from }: { own: boolean; form: Form; group: Group; from: Source["from"] }) {
  const [all, setAll] = useState(false);
  const archiveId = useApp((s) => s.tables[form.tableId]?.archiveId ?? 0);
  const setups = useSetups();
  if (form.query && !group.fields.some((f) => fieldMatches(f, form.query))) return null;
  const keys = own ? form.head.columns.map((c) => c.key) : Object.keys(from?.values ?? {});
  // A place emptied just now stays until that is applied.
  const { places, last } = dropPlaces(keys, (key) => (own ? [form.get([key]), form.stored([key])] : [from?.values[key]]), all);
  const listed = places.length, hidden = keys.filter((k) => /^grade\d+$/.test(k) && !places.includes(Number(k.slice(5)))).length;
  const dropped = places.some((n) => Number(form.get(dropFields(group, n)[0].at[0] as Step[])) > 0);
  const why = dropped ? noItemsWhy(databasesOf(setups, archiveId), archiveId) : null;
  // Odds only where the rate's scale is the 2011 server's (dropOdds.ts): a file's own number may be on another.
  const scaled = !(own || from?.ep8);
  const heads = ["Place", "Grade", "Items of the grade", "Rate", ...(scaled ? ["Odds of the grade"] : [])];
  return (
    <section data-group={group.name} className="scroll-mt-2 border-b border-line py-4">
      <h3 className="mb-1 text-[16px] font-semibold tracking-tight text-text-0">{group.name}</h3>
      <p className="mb-3 max-w-[78ch] text-xs text-text-2">A place drops one item of its grade; grade 0 drops nothing. {own || from?.ep8 ? "The rate is the number in the file; a server may count it on another scale." : "The 2011 server reads the rate of places 1 to 6 as times in 100, of places 7 to 9 as times in 1,000,000."}{last > listed && ` This file has ${last} places: those past 9 that are not listed are empty.`}{why && ` ${why}`}</p>
      <table className="w-full max-w-[720px] border-collapse text-sm">
        <thead className="text-left text-xs text-text-2">
          <tr>{heads.map((h) => <th key={h} scope="col" title={h === "Odds of the grade" ? "The share of kills on which this place drops an item of its grade, and how many kills one drop takes on average when every kill is rolled alone" : undefined} className={cx("py-1 pr-4 font-normal last:pr-0", !own && "last:text-right")}>{h}</th>)}</tr>
        </thead>
        <tbody>
          {places.map((n) => {
            const fields = dropFields(group, n), [grade, rate] = fields.map((f) => form.get(f.at[0] as Step[]) ?? "") as [string, string];
            const empty = grade === "0";
            const bag = empty ? <span className="text-xs text-text-2">Drops nothing</span> : <GradeBag tableId={form.tableId} grade={grade} />;
            const scale = rateScale(n, scaled);
            const odds = empty || scale === null ? "" : oddsWords(oddsOf(rate, scale));
            return (
              <tr key={n} className="border-t border-line align-baseline text-text-0">
                <td className="py-1.5 pr-4 text-text-1 tabular">{n}</td>
                {ofSource(fields[0]) ? (
                  <>
                    <td className="py-1.5 pr-4 font-mono tabular" data-selectable>{empty ? <span className="text-text-2">0</span> : shown(grade) || <span className="font-sans text-xs text-text-2">{form.none}</span>}</td>
                    <td className="w-full min-w-0 py-1.5 pr-4">{bag}</td>
                    <td className={cx("py-1.5 font-mono tabular", scaled ? "pr-4" : "text-right")} data-selectable>{shown(rate)}</td>
                    {scaled && <td className="py-1.5 text-right text-xs whitespace-nowrap text-text-1 tabular" data-selectable>{odds || <span className="text-text-3">–</span>}</td>}
                  </>
                ) : (
                  <>
                    <td className="min-w-28 py-1.5 pr-4"><FieldView bare form={form} f={fields[0]} /></td>
                    <td className="w-full min-w-0 py-1.5 pr-4">{bag}</td>
                    <td className={cx("min-w-32 py-1.5", scaled && "pr-4")}><FieldView bare form={form} f={fields[1]} /></td>
                    {scaled && <td className="py-1.5 text-right text-xs whitespace-nowrap text-text-1 tabular" data-selectable>{odds || <span className="text-text-3">–</span>}</td>}
                  </>
                )}
              </tr>
            );
          })}
        </tbody>
      </table>
      {scaled && dropped && <p className="mt-2 max-w-[78ch] text-2xs text-text-2">The odds are of the grade dropping, counted from the rate on the 2011 server's scale. Which item of the grade it is, is the server's choice: how the server picks one is not known here, so no odds are given for one item.</p>}
      {own && hidden > 0 && <Button className="mt-3" onClick={() => setAll(true)}>Show the {hidden} empty places too</Button>}
    </section>
  );
}
