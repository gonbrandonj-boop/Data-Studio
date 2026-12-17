// Drop grades: every grade as a bag of item icons. An item goes in, comes out, a bag is emptied or a new one is
// started; each is one Undo step of the item table, and the table's own Save writes it. Loads in its own chunk.
import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { PackageOpen, Plus, Undo2 } from "lucide-react";
import { api, errorMessage, type TableInfo, type TableState } from "../../lib/api";
import { useApp } from "../../stores/app";
import { Button, cx, TextInput, WithReason } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { GradeItems, ItemName } from "./GradeItems";
import { IconSprite } from "./IconSprite";
import { quote } from "./filters";
import { bagsOf, countWords, gradeTyped, heldBy, itemId, markOf, type BagItem, type ItemGrades } from "./gradeBags";
import { GradeMarkFields, GradeName } from "./GradeName";
import { useGradeNames } from "./gradeMarks";
import type { Run } from "./useChange";

/** Icons of a bag on its card. */
const PREVIEW = 8;
/** Items found at once. */
const FOUND = 100;

export default function Grades({ info, run, undo, busy, onClose }: { info: TableInfo; run: Run; undo: () => void; busy: boolean; onClose: () => void }) {
  const { tableId, archiveId } = info;
  const names = useGradeNames(info.file ? undefined : archiveId); // a file of the disk has no folder that keeps them
  const revision = useApp((s) => s.tablesRevision);
  const asking = useApp((s) => s.confirm !== null);
  const [grades, setGrades] = useState<ItemGrades | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [open, setOpen] = useState<number | null>(null);
  const [typed, setTyped] = useState("");
  useEffect(() => {
    let live = true;
    invoke<ItemGrades>("item_grades", { tableId }).then((g) => live && (setGrades(g), setProblem(null)), (e: unknown) => live && setProblem(errorMessage(e)));
    return () => void (live = false);
  }, [tableId, revision]);

  /** Each goes with the grade shown for it (`was`): the change is refused when one of them has another by now. */
  const set = (items: BagItem[], was: number, grade: number) => run(() => invoke<TableState>("item_grades_set", { tableId, items: items.map((i) => [i.key, was]), grade: String(grade) }));
  const held = useMemo(() => heldBy(grades), [grades]);
  const bags = grades ? bagsOf(grades, open) : [];
  const bag = bags.find((b) => b.grade === open);
  const empty = () =>
    bag &&
    useApp.getState().askConfirm({
      title: `Empty grade ${bag.grade}?`,
      text: `${bag.items.length} item${bag.items.length === 1 ? " gets" : "s get"} no grade. Undo puts all of them back in one step.`,
      yes: "Empty it",
      onYes: () => void set(bag.items, bag.grade, 0),
    });
  const show = (grade: number) => (setOpen(grade), setTyped(""));
  const wanted = gradeTyped(typed);

  if (asking) return null; // the question has the screen and the keys; the bags come back after it
  return (
    <Modal
      title="Drop grades"
      width={1040}
      onClose={onClose}
      footer={
        <>
          <Button icon={Undo2} disabled={!info.state.canUndo || busy} onClick={undo}>Undo</Button>
          <Button tone="ghost" onClick={onClose}>Close</Button>
        </>
      }
    >
      <div className="flex flex-col gap-3">
        <p className="text-xs text-text-2">A monster&apos;s drop slot names a grade, and drops one random item of it. An item has one grade, or none. Changes are in this table until you save it. Your own names, colors and notes stay in the studio: the game does not see them.</p>
        {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
        {!grades && !problem && <p role="status" className="text-sm text-text-1">Reading the grades…</p>}
        {grades && (
          <>
            <p className="text-xs text-text-2">Which monsters drop a grade is in the old server&apos;s database, not in this file. A new grade is the first one no item here has: the database may use it already.</p>
            <form className="flex flex-wrap items-center gap-2" onSubmit={(e) => (e.preventDefault(), wanted !== null && show(wanted))}>
              <Button icon={Plus} onClick={() => show(grades.free)} title={`Grade ${grades.free} is the first that nothing uses`}>New bag ({grades.free})</Button>
              <TextInput aria-label="Grade to open" placeholder="Grade" inputMode="numeric" className="w-24" value={typed} onChange={(e) => setTyped(e.target.value)} />
              <WithReason reason={wanted === null ? "Type a grade from 1 to 65535 first" : null}>
                <Button type="submit" disabled={wanted === null}>Open</Button>
              </WithReason>
            </form>
            <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1.2fr)] gap-4">
              <ul aria-label="Grades" className="flex h-[52vh] flex-col gap-1.5 overflow-y-auto pr-1">
                {bags.length === 0 && <li className="text-sm text-text-1">No item has a grade yet: start a new bag.</li>}
                {bags.map((b) => (
                  <li key={b.grade} className="[contain-intrinsic-size:auto_66px] [content-visibility:auto]">
                    <button type="button" aria-pressed={b.grade === open} onClick={() => show(b.grade)} className={cx("w-full rounded-sm border px-2.5 py-1.5 text-left", b.grade === open ? "border-gold/50 bg-[var(--tint)]" : "border-line bg-bg-1 hover:border-line-strong hover:bg-bg-3")}>
                      <span className="block text-sm font-medium text-text-0">Grade {b.grade} <GradeName mark={markOf(names, b.grade)} /> <span className="text-xs text-text-2">{countWords(b.items.length)}</span></span>
                      <span aria-hidden="true" className="mt-1 flex h-7 items-center gap-1">
                        {b.items.slice(0, PREVIEW).map((i) => (i.icon ? <IconSprite key={i.key} cell={i.icon} size={26} label="" quiet /> : null))}
                        {b.items.length > PREVIEW && <span className="text-xs text-text-2">+{b.items.length - PREVIEW}</span>}
                      </span>
                    </button>
                  </li>
                ))}
              </ul>
              {bag ? (
                <section aria-label={`Grade ${bag.grade}`} className="flex h-[52vh] min-w-0 flex-col gap-2">
                  <header className="flex items-center gap-2">
                    <h3 className="flex-1 text-sm font-semibold text-text-0">Grade {bag.grade} <span className="font-normal text-text-2">{countWords(bag.items.length)}</span></h3>
                    <Button icon={PackageOpen} disabled={busy || bag.items.length === 0} onClick={empty}>Empty…</Button>
                  </header>
                  {!info.file && <GradeMarkFields key={bag.grade} archiveId={archiveId} grade={bag.grade} saved={markOf(names, bag.grade)} readOnly={names.readOnly} />}
                  <GradeItems key={`items ${bag.grade}`} grade={bag.grade} items={bag.items} busy={busy} takeOut={(i) => set([i], bag.grade, 0)} />
                  <PutIn tableId={tableId} revision={revision} held={held} grade={bag.grade} busy={busy} onPut={(i) => void set([i], held.get(i.key) ?? 0, bag.grade)} />
                </section>
              ) : (
                <p className="text-sm text-text-2">Open a grade to see its items, or to put items in it.</p>
              )}
            </div>
          </>
        )}
      </div>
    </Modal>
  );
}

/** The items whose name or number has the words typed; a click puts one in the bag, out of the one it was in. */
function PutIn({ tableId, revision, held, grade, busy, onPut }: { tableId: number; revision: number; held: ReadonlyMap<string, number>; grade: number; busy: boolean; onPut: (item: BagItem) => void }) {
  const [words, setWords] = useState("");
  const [found, setFound] = useState<{ items: BagItem[]; matched: number } | { why: string } | null>(null);
  useEffect(() => {
    let live = true;
    const timer = setTimeout(() => {
      api.tableView(tableId, ["items"], 0, FOUND, words.trim() && quote(words.trim()), [{ key: "key", descending: false }]).then(
        (view) => {
          const key = view.columns.findIndex((c) => c.key === "key");
          const items = view.rows.map((r) => ({ key: itemId(Number(r.cells[key]?.text)), name: r.name ?? r.label, icon: r.icon ?? null }));
          if (live) setFound({ items, matched: view.matched });
        },
        (e: unknown) => live && setFound({ why: errorMessage(e) }),
      );
    }, 150);
    return () => void (live = false, clearTimeout(timer));
  }, [tableId, revision, words]);
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-1.5 border-t border-line pt-2">
      <div className="flex items-center gap-2">
        <TextInput value={words} onChange={(e) => setWords(e.target.value)} placeholder="Find an item to put in" aria-label="Find an item to put in" className="w-56" />
        <span className="text-xs text-text-2" aria-live="polite">
          {!found ? "Loading…" : "why" in found ? found.why : found.matched > found.items.length ? `The first ${found.items.length} of ${found.matched.toLocaleString("en-US")}` : `${found.matched} found`}
        </span>
      </div>
      <ul aria-label="Items to put in" className="grid min-h-0 flex-1 auto-rows-min grid-cols-2 gap-1 overflow-y-auto">
        {found && "items" in found && found.items.map((i) => ({ ...i, grade: held.get(i.key) ?? 0 })).map((i) => (
          <li key={i.key}>
            <button type="button" disabled={busy || i.grade === grade} onClick={() => onPut(i)} title={i.grade === grade ? "In this bag" : `Put it in grade ${grade}`} className="flex w-full items-center gap-1.5 rounded-sm border border-line bg-bg-1 px-1.5 py-0.5 text-left hover:border-line-strong hover:bg-bg-3 disabled:opacity-50 disabled:hover:border-line">
              <ItemName item={i} />
              <span className="shrink-0 text-2xs text-text-2">{i.grade === grade ? "in this bag" : i.grade ? `grade ${i.grade}` : ""}</span>
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}
