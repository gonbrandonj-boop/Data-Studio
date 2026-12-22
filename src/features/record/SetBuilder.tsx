// A set of items in its record editor: the pieces slot by slot, with their icons, from the items of the same client
// (the merchant's slot list, MerchantGoods.tsx `ItemSlots`), and the bonuses, one place for each count of pieces worn,
// with what is wrong with either said beside it (setItem.ts). Nothing here writes: each change goes into the editor's
// draft. Every value stays reachable: the places past the last one in use open with one button, and "Open in the table"
// shows the two lists as they are stored.

import { useEffect, useRef, useState } from "react";
import { ListTree } from "lucide-react";
import type { Step } from "../../lib/api";
import { Button, cx } from "../../components/ui/primitives";
import { keyOf, type Field, type Group } from "./form.ts";
import { FieldView, Groups, lockReason, type Form } from "./FormFields";
import { goodsShown, PAIR, slotsOf, type Slot } from "./goods.ts";
import { ItemSlots, type SlotWords } from "./MerchantGoods";
import { BONUSES, closeGaps, givenBy, numbersOf, PIECES, pieceNote, piecesRead, piecesWord, presentAt, setSummary, textAt, tierNote, tiersOf, tiersShown, withNumber, type Tier } from "./setItem.ts";
import type { ItemTable } from "./useItemTable";

const PIECE_WORDS: SlotWords = {
  group: "Pieces", held: "Pieces of the set", slot: "Piece", item: "with an item",
  none: "This set has no places for pieces.",
  noneYet: "No pieces yet: add an item from the list.",
  full: ": a set has 13 pieces",
};
const isList = (g: Group, path: Step[]) => g.fields.length === 1 && g.fields[0]!.control === "list" && keyOf(g.fields[0]!.at[0] as Step[]) === keyOf(path);

/** A list inside the row, read once it is asked for. */
function useList(form: Form, path: Step[]) {
  const key = keyOf(path);
  const view = form.views.get(key);
  const failed = form.failed.get(key);
  const has = !!form.cell(path);
  const { load } = form;
  useEffect(() => {
    if (!view && failed === undefined && has) load(path);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `path` is made again each render; `key` says what it is
  }, [key, view, failed, has, load]);
  return { view, failed };
}

export default function SetBuilder({ form, groups, opened, items, leave }: { form: Form; groups: Group[]; opened?: string; items: ItemTable; leave: (go: () => void) => void }) {
  const pieces = useList(form, PIECES);
  const bonuses = useList(form, BONUSES);
  const slots = slotsOf(PIECES, (pieces.view?.rows ?? []).map((r) => r.step), form.get, (p) => form.typed.has(keyOf(p)), PAIR);
  const tiers = tiersOf(BONUSES, (bonuses.view?.rows ?? []).map((r) => r.step), form.get);
  const read = piecesRead(slots);
  return groups.map((g) =>
    isList(g, PIECES) ? (
      <ItemSlots key={g.name} form={form} f={g.fields[0]!} items={items} addSlot={null} leave={leave} shape={PAIR} words={PIECE_WORDS} note={pieceNote}>
        <PieceChecks form={form} slots={slots} summary={pieces.view && bonuses.view ? setSummary(slots, tiers) : ""} />
      </ItemSlots>
    ) : isList(g, BONUSES) ? (
      <Tiers key={g.name} form={form} f={g.fields[0]!} tiers={tiers} read={read} ready={!!pieces.view} failed={bonuses.failed} loaded={!!bonuses.view} />
    ) : (
      <Groups key={g.name} form={form} groups={[g]} opened={opened} />
    ),
  );
}

/** Under the pieces: how many the game reads, and the pieces it does not, with the way to move them up. */
function PieceChecks({ form, slots, summary }: { form: Form; slots: Slot[]; summary: string }) {
  const [why, setWhy] = useState<string | null>(null);
  const read = piecesRead(slots);
  const unread = slots.filter((s, i) => i >= read && (s.type !== 0 || s.id !== 0)).length;
  const locked = slots.length ? lockReason(form, [...PIECES, slots[0]!.step, PAIR.item[0]!]) : "It cannot be edited here";
  const close = () => {
    const done = closeGaps(PIECES, slots);
    if (!Array.isArray(done)) return setWhy(done.why);
    setWhy(null);
    form.fill(done);
  };
  return (
    <div className="flex flex-col gap-1.5 text-xs">
      {summary && <p role="status" className="text-text-1">{summary}.</p>}
      {unread > 0 && (
        <p className="flex flex-wrap items-center gap-2 text-warn">
          <span>{piecesWord(unread)} after an empty place {unread === 1 ? "is" : "are"} not read: the pieces end at the first 0, 0.</span>
          {!locked && <Button className="h-7 text-xs" onClick={close}>Move them up</Button>}
        </p>
      )}
      {why && <p role="alert" className="text-warn">{why}</p>}
    </div>
  );
}

const HEAD = "px-2 py-1 text-left font-normal text-text-2";

function Tiers({ form, f, tiers, read, ready, loaded, failed }: { form: Form; f: Field; tiers: Tier[]; read: number; ready: boolean; loaded: boolean; failed: string | undefined }) {
  const [all, setAll] = useState(false);
  // The form as it is now, for a box drawn before the last change: typing a text switches its place on.
  const latest = useRef(form);
  latest.current = form;
  const most = useRef(0);
  if (!form.cell(BONUSES) || !goodsShown(f, form.views.get(keyOf(BONUSES)), form.query)) return null;
  const typing = (step: Step): Form => ({
    ...form,
    type: (field, text) => {
      const now = latest.current;
      now.type(field, text);
      if (text !== "" && !(now.get(presentAt(BONUSES, step)) ?? "").startsWith("true")) now.fill([{ path: presentAt(BONUSES, step), text: "true" }]);
    },
  });
  // Never fewer than were shown: a place whose last letter is deleted stays where the caret is.
  most.current = Math.max(most.current, loaded ? tiersShown(tiers, ready ? read : tiers.length) : 0);
  const shown = all || form.query !== "" ? tiers.length : most.current;
  const given = givenBy(tiers);
  return (
    <section data-group={f.label} data-field="bonuses" className="scroll-mt-2 border-b border-line py-4 last:border-b-0">
      <div className="mb-2 flex items-center gap-3">
        <h3 className="text-[15px] font-semibold text-text-0">Bonuses by pieces worn</h3>
        <button type="button" title="The 13 places as the file stores them" onClick={() => form.openList(BONUSES)} className="ml-auto inline-flex items-center gap-1 text-xs text-text-2 hover:text-gold-strong">
          <ListTree size={12} />
          Open in the table
        </button>
      </div>
      <p className="mb-3 max-w-[92ch] text-2xs text-text-2">
        One place for each count of pieces worn: place 2 is read as the bonus with 2 pieces, as the original sets number their own texts. This studio has not read the game's code for it.{" "}
        {f.hint}. A place of numbers with commas between is a server's own form.
      </p>
      {failed !== undefined ? (
        <p className="text-xs text-text-2">{failed}</p>
      ) : !loaded ? (
        <p className="text-xs text-text-2">Loading…</p>
      ) : (
        <div className="flex flex-col gap-2">
          <table className="w-full border-collapse text-xs">
            <thead>
              <tr>
                <th className={cx(HEAD, "w-24")}>Pieces worn</th>
                <th className={cx(HEAD, "w-24")}>On</th>
                <th className={HEAD}>Bonus</th>
              </tr>
            </thead>
            <tbody>
              {tiers.slice(0, shown).map((t, i) => <TierRow key={String(t.step)} form={typing(t.step)} fill={form.fill} locked={lockReason(form, textAt(BONUSES, t.step))} t={t} at={i} read={read} />)}
            </tbody>
          </table>
          {shown < tiers.length && (
            <div><Button tone="ghost" className="h-7 text-xs" onClick={() => setAll(true)}>Show the other {tiers.length - shown} places</Button></div>
          )}
          <Given rows={given.rows} uneven={given.uneven} />
        </div>
      )}
    </section>
  );
}

function TierRow({ form, fill, locked, t, at, read }: { form: Form; fill: Form["fill"]; locked: string | null; t: Tier; at: number; read: number }) {
  const n = at + 1;
  const note = tierNote(t, at, read);
  const numbers = t.present ? numbersOf(t.text) : null;
  const on: Field = { label: `On, ${piecesWord(n)}`, at: [presentAt(BONUSES, t.step)] };
  const text: Field = { label: `Bonus with ${piecesWord(n)}`, at: [textAt(BONUSES, t.step)], control: "long" };
  return (
    <tr data-tier={n} className={cx("border-t border-line align-top", !t.present && t.text === "" && "text-text-3")}>
      <td className="px-2 py-2">
        <span className={cx("font-medium", t.present ? "text-text-0" : "text-text-2")}>{piecesWord(n)}</span>
        <span className="block text-2xs text-text-2">place {n}</span>
      </td>
      <td className="px-2 py-1.5"><FieldView form={form} f={on} bare /></td>
      <td className="py-1.5 pr-1">
        <FieldView form={form} f={text} bare />
        {numbers && (
          <div role="group" aria-label={`The numbers with ${piecesWord(n)}`} className="mt-1.5 flex flex-wrap gap-1.5">
            {numbers.map((value, k) => (
              <NumberBox key={k} n={k + 1} label={`Number ${k + 1} with ${piecesWord(n)}`} value={value} locked={locked} onNumber={(to) => fill([{ path: textAt(BONUSES, t.step), text: withNumber(t.text, k, to) }])} />
            ))}
          </div>
        )}
        {note && <p className="pt-1 text-2xs text-warn">{note}</p>}
      </td>
    </tr>
  );
}

const WHOLE = /^-?\d{1,9}$/;
/** One number of a server's bonus. What is typed stays in the box as typed until the box is left; the bonus's text
 *  changes whenever the box holds a whole number, and not for "-" or nothing, which are on the way to one. */
function NumberBox({ n, label, value, locked, onNumber }: { n: number; label: string; value: number; locked: string | null; onNumber: (to: number) => void }) {
  const [typed, setTyped] = useState<string | null>(null);
  const bad = typed !== null && !WHOLE.test(typed);
  return (
    <label className="flex flex-col items-center gap-0.5 text-2xs text-text-2">
      {n}
      <input
        aria-label={label} aria-invalid={bad || undefined} inputMode="numeric" value={typed ?? String(value)} disabled={!!locked} title={locked ?? (bad ? "A whole number: the bonus keeps the last one until this is one" : undefined)}
        onFocus={(e) => e.target.select()}
        onBlur={() => setTyped(null)}
        onChange={(e) => {
          setTyped(e.target.value);
          if (WHOLE.test(e.target.value)) onNumber(Number(e.target.value));
        }}
        className={cx("studio-input h-7 w-16 rounded-sm border bg-bg-2 px-1.5 text-center font-mono text-sm text-text-0 tabular focus:outline-none", bad ? "border-err" : "border-line focus:border-gold/70")}
      />
    </label>
  );
}

/** What each count of pieces gives where the bonuses are numbers: its place alone, and the places up to it added up. */
function Given({ rows, uneven }: { rows: ReturnType<typeof givenBy>["rows"]; uneven: number[] }) {
  if (rows.length === 0) return null;
  const width = rows[0]!.alone.length;
  const line = (label: string, numbers: number[], strong: boolean) => (
    <tr className={cx(strong && "text-text-0")}>
      <td className="px-2 py-1 text-text-2">{label}</td>
      {numbers.map((n, k) => <td key={k} className={cx("px-2 py-1 text-right font-mono tabular", n === 0 && "text-text-3")}>{n}</td>)}
    </tr>
  );
  return (
    <div className="mt-2 flex flex-col gap-1.5">
      <h4 className="text-sm font-semibold text-text-0">What the numbers come to</h4>
      <p className="max-w-[92ch] text-2xs text-text-2">
        Whether a server gives the place of the count worn alone, or every place up to it added up, is that server's own code, and so is which stat each number is: this studio has proof of neither, so both are shown and no number is named.
      </p>
      <div className="overflow-x-auto">
        <table className="border-collapse text-xs">
          <thead>
            <tr>
              <th className={HEAD}>Pieces worn</th>
              {Array.from({ length: width }, (_, k) => <th key={k} className={cx(HEAD, "text-right")}>{k + 1}</th>)}
            </tr>
          </thead>
          {rows.map((r) => (
            <tbody key={r.pieces} data-given={r.pieces} className="border-t border-line">
              {line(`${r.pieces}, this place alone`, r.alone, true)}
              {line(`${r.pieces}, added up`, r.summed, false)}
            </tbody>
          ))}
        </table>
      </div>
      {uneven.length > 0 && <p className="text-2xs text-warn">Left out, for they hold another count of numbers than the first: the {uneven.length === 1 ? "place" : "places"} for {uneven.join(", ")} pieces.</p>}
    </div>
  );
}
