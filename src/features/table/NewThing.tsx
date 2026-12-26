// "Create new Item / Skill / Monster": the kind first (an item's type), its number (the next free one, or one chosen), a row of
// that kind to copy the values of, and a name; then the new row's editor opens. The backend decides and checks the rest
// (session/create.rs). Loaded when the button is pressed.

import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { api, errorMessage, type NewRowForm, type NewRowPlan, type RowTemplate, type Step } from "../../lib/api";
import { Button, Field, TextInput } from "../../components/ui/primitives";
import { useApp } from "../../stores/app";
import { keepInside } from "./common";
import { boxEdits, boxHint, contentsWhy, lookLater, samplesWith, type BoxStart, type Looked } from "./newRowCheck.ts";
import { NewRowLooked } from "./NewRowLooked";
import { copyShown, freeType, idText, itemKey, itemKinds, kindCount, kindsShown, numberWhy, sampleText, samplesFor, startType, takenIds, typeChoices, type ItemKind, type Thing } from "./newRowWords.ts";
import { useOwnNames } from "./ownTypes";
import { RowNumber } from "./RowNumber";
import { TemplatePick } from "./TemplatePick";
import type { Seen } from "./seen";

const KIND = "flex w-full items-center justify-between rounded-sm px-2 py-1 text-left hover:bg-bg-3";
const SELECT = "h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs text-text-0 focus:border-gold/70 focus:outline-none";
const WORDS: Record<Thing, string> = { item: "Item", skill: "Skill", monster: "Monster" };
/** Why a skill's or monster's id cannot be chosen. */
const ID_WHY: Record<Exclude<Thing, "item">, string> = {
  skill: "A skill's id is its place in the list + 1, so a new skill is the last one.",
  monster: "A monster's id is its place in the list (from 0), so a new monster is the last one.",
};
/** No row to copy: an item or monster starts empty; a skill needs one (its 15 levels). */
const NONE = -1;
/** How long the form rests before the row it describes is looked at. */
const LOOK_AFTER_MS = 300;

/** `near`: the selected item, whose type and row the choice starts at. */
export default function NewThing({ tableId, path, thing, near, seen, onCreate, onClose }: { tableId: number; path: Step[]; thing: Thing; near: { row: number; type: number } | null; seen: () => Seen | undefined; onCreate: (form: NewRowForm, read: Seen | undefined) => void; onClose: () => void }) {
  // The read of the table as the form opened: the row it copies is named by its place in that one.
  const [read] = useState(() => seen());
  const panel = useRef<HTMLFormElement>(null);
  useLayoutEffect(() => keepInside(panel.current));
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    const down = (e: MouseEvent) => {
      if (!panel.current?.parentElement?.contains(e.target as Node)) close.current();
    };
    document.addEventListener("mousedown", down);
    return () => document.removeEventListener("mousedown", down);
  }, []);

  const item = thing === "item";
  const own = useOwnNames(useApp((s) => s.tables[tableId]?.archiveId ?? 0));
  const first = item ? near?.type || null : null;
  const kindOf = (t: number): ItemKind | null => itemKinds(true).find((k) => k.types.includes(t)) ?? null;
  const [kind, setKind] = useState<ItemKind | null>(first === null ? null : kindOf(first));
  /** The type the form would have started at, which is full. */
  const [full, setFull] = useState<number | null>(null);
  const started = useRef(first === null);
  const [type, setType] = useState<number | null>(first);
  const [plan, setPlan] = useState<NewRowPlan | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [id, setId] = useState<string | null>(null);
  /** The id chosen in another type, which is taken in this one. */
  const [lost, setLost] = useState<string | null>(null);
  const [copy, setCopy] = useState(NONE);
  const [template, setTemplate] = useState<RowTemplate | null>(null);
  const [search, setSearch] = useState("");
  const [name, setName] = useState("");
  /** A random box's contents as typed: the number of the server's list. */
  const [contents, setContents] = useState("");
  /** The row as it would be made, looked at; `why`: it would be refused, or could not be looked at. */
  const [looked, setLooked] = useState<Looked | null>(null);
  const hintId = useId();
  const valued = useApp((s) => s.tables[tableId]?.schemaId === "MONX"); // its number is a value of the row, not its place
  const chosenId = useRef(id);
  chosenId.current = id;
  // The plan of the type chosen (an item's; type 1 until a kind is chosen: its counts and episode list the kinds).
  useEffect(() => {
    let live = true;
    setTemplate(null); // it is of one type
    setPlan(null); // a plan of another type must not be created from while this one loads
    api
      .tableNewRowPlan(tableId, path, item ? (type ?? 1) << 8 : undefined)
      .then((p) => {
        if (!live) return;
        const from = type ?? 1;
        const room = !started.current && kind ? startType(kind, p.kinds, from) : from;
        started.current = true;
        if (room !== from) {
          setFull(from);
          setType(room);
          return;
        }
        setPlan(p);
        setError(null);
        // A chosen id stays while it is free in the new type.
        const gone = chosenId.current !== null && numberWhy(chosenId.current, 1, 255, takenIds(from, p.samples)) !== null;
        setLost(gone ? chosenId.current : null);
        if (gone) setId(null);
        setCopy((p.samples.find((s) => s.row === near?.row) ?? p.samples[0])?.row ?? NONE);
      })
      .catch((e) => live && setError(errorMessage(e)));
    return () => {
      live = false;
    };
    // `path` is the toolbar's list: the same while the form is open, as `near` is meant to be.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tableId, type, item]);

  /** A kind made by its items' use (a random box): only the rows with that use are copied. */
  const use = kind?.special;
  const shown = plan ? samplesFor(thing, samplesWith(plan.samples, use), search) : [];
  const chosen = copyShown(copy, shown, thing !== "skill");
  const taken = takenIds(type ?? 1, plan?.samples ?? []);
  const idWhy = item && id !== null ? numberWhy(id, 1, 255, taken) : null;
  const boxStart: BoxStart = template ? "template" : chosen === NONE ? "empty" : "box";
  const boxWhy = use === undefined ? null : contentsWhy(contents, boxStart);
  const why = !plan ? null : plan.free === 0 ? (item ? `Every id of type ${type ?? 1} is taken` : "None free: every id this can take is used") : idWhy ? idWhy : !name.trim() ? "Give it a name" : thing === "skill" && !template && chosen === NONE ? "Choose a skill to copy: a skill needs its 15 levels" : boxWhy;
  const nextType = item && kind && plan ? freeType(kind, plan.kinds, type ?? 1) : null;
  /** The name as it is sent: a space typed after it asks for no new look. */
  const sent = name.trim();
  /** What Create sends, once the form can be sent. */
  const form = useMemo((): NewRowForm | null => {
    if (!plan || why || (item && !kind)) return null;
    const like = item ? (type ?? 1) << 8 : undefined;
    return { like, key: item && id !== null ? itemKey(type ?? 1, Number(id)) : undefined, copy: template || chosen === NONE ? undefined : chosen, template: template ?? undefined, name: sent, edits: use === undefined ? undefined : boxEdits(contents) };
  }, [plan, why, item, kind, type, id, template, chosen, sent, use, contents]);
  // The row is looked at as Create would make it, once the form rests: nothing is changed by it.
  useEffect(() => {
    // A form that cannot be sent has no row to tell of.
    if (!form || !read) return setLooked(null);
    return lookLater(LOOK_AFTER_MS, () => api.tableNewRowCheck(tableId, path, form, read), setLooked, errorMessage);
    // `path` is the toolbar's list: the same while the form is open.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [form, read, tableId]);
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!form) return;
    onCreate(form, read);
    onClose();
  };
  const note = own.types[type ?? 1]?.note;
  const changeType = (t: number) => {
    setFull(null);
    setType(t);
    setSearch("");
  };
  /** A kind chosen: its first type with items, else its first type. */
  const pick = (k: ItemKind) => {
    setKind(k);
    setSearch("");
    const from = k.types.find((t) => plan?.kinds.some((c) => c.kind === t)) ?? k.types[0] ?? 1;
    const room = startType(k, plan?.kinds ?? [], from);
    setFull(room === from ? null : from);
    setType(room);
  };
  /** Escape and Cancel: closed, and the keys go back to the add button (the first button of the form's parent). */
  const cancel = () => {
    const button = panel.current?.parentElement?.querySelector("button");
    onClose();
    button?.focus();
  };
  /** Enter in a search does not create the row: only Create and Enter in the name or the number do. */
  const noEnter = (e: React.KeyboardEvent) => e.key === "Enter" && e.preventDefault();

  return (
    <form
      ref={panel}
      role="dialog"
      aria-label={`Create new ${WORDS[thing]}`}
      onSubmit={submit}
      onKeyDown={(e) => e.key === "Escape" && cancel()}
      className="absolute top-full right-0 z-30 mt-1 flex max-h-[calc(100vh-100px)] w-80 flex-col gap-2 overflow-y-auto *:shrink-0 rounded-md border border-line-strong bg-bg-2 p-3 text-xs text-text-0 float-shadow"
    >
      <p className="text-sm text-text-0">Create new {WORDS[thing]}</p>
      {item && !kind ? (
        <div role="menu" aria-label="Kind of item" className="flex flex-col">
          {!plan && !error && <p className="text-2xs text-text-2">Reading the items…</p>}
          {plan &&
            kindsShown(plan.newer, own, plan.kinds).map((k, i) => (
              <button key={k.id} type="button" role="menuitem" autoFocus={i === 0} className={KIND} onClick={() => pick(k)}>
                <span>{k.name}</span>
                <span className="tabular text-text-2">{kindCount(k, plan.kinds)}</span>
              </button>
            ))}
          {plan && !plan.newer && <p className="mt-1 text-2xs text-text-2">Pets, wings and costumes come with Episode 6: this item.SData is Episode 4 or 5.</p>}
        </div>
      ) : (
        <>
          {item && kind && (
            <Field
              label="Type"
              hint={
                <>
                  {kind.name}. {note && `${note}. `}
                  <button type="button" className="text-gold hover:underline" onClick={() => setKind(null)}>
                    Another kind
                  </button>
                </>
              }
            >
              <select className={SELECT} value={type ?? 1} onChange={(e) => changeType(Number(e.target.value))}>
                {typeChoices(kind, plan?.kinds ?? [], own).map((c) => (
                  <option key={c.type} value={c.type}>
                    {c.text}
                  </option>
                ))}
              </select>
            </Field>
          )}
          {item && (
            <div className="flex items-center justify-between gap-2">
              <span className="text-2xs text-text-2" aria-live="polite">
                {full !== null && `Type ${full} is full, so this starts at type ${type}. `}
                {plan && (nextType === null ? `Every type of ${kind?.name} is full` : `${plan.free} of 255 ids free`)}
              </span>
              <Button tone="ghost" type="button" disabled={nextType === null || nextType === type} title={nextType === null ? `Every type of ${kind?.name} is full` : nextType === type ? "No other type of this kind has room" : `The next type of this kind with room: ${nextType}`} onClick={() => nextType !== null && changeType(nextType)}>
                Find a free type
              </Button>
            </div>
          )}
          {item ? (
            <RowNumber label="Type ID" next={!plan ? "…" : plan.free === 0 ? null : String(plan.id & 255)} value={id} onChange={(v) => (setId(v), setLost(null))} least={1} most={255} why={idWhy} hint={plan && plan.free > 0 && !idWhy ? `${lost === null ? "" : `${lost || "The one chosen"} is taken in type ${type}. `}Key ${id === null ? plan.id : itemKey(type ?? 1, Number(id))}` : undefined} />
          ) : (
            <Field label="ID" hint={valued ? "The number after the highest one; it can be changed in the table." : ID_WHY[thing]}>
              <span className="tabular text-sm">{plan ? idText(thing, plan.id) : "…"}</span>
            </Field>
          )}
          <Field label="Copy the values of" hint={use !== undefined ? "A random box of this type; with none, an empty item is made a random box" : item ? "An item of this type; a new type starts empty" : "Its name changes; every other value is copied"}>
            <TextInput aria-label="Search the rows to copy" placeholder="Search by name or number" value={search} onKeyDown={noEnter} onChange={(e) => setSearch(e.target.value)} />
            <select aria-label="Row to copy" className={`${SELECT} h-auto`} size={6} value={chosen} disabled={template !== null} onChange={(e) => setCopy(Number(e.target.value))}>
              {thing !== "skill" && <option value={NONE}>Nothing: an empty {thing}</option>}
              {shown.map((s) => (
                <option key={s.row} value={s.row}>
                  {sampleText(thing, s)}
                </option>
              ))}
            </select>
          </Field>
          {plan && <TemplatePick tableId={tableId} path={path} of={plan.of} kinds={[item ? (type ?? 1) : 0]} row={chosen === NONE ? null : chosen} chosen={template} onChoose={setTemplate} className={SELECT} />}
          <Field label="Name">
            <TextInput autoFocus value={name} onChange={(e) => setName(e.target.value)} />
          </Field>
          {use !== undefined && (
            <Field label="Box contents" hint={<span id={hintId}>{boxHint(boxStart)}</span>}>
              <TextInput aria-label="Box contents" aria-describedby={hintId} inputMode="numeric" value={contents} onChange={(e) => setContents(e.target.value)} />
            </Field>
          )}
          <NewRowLooked looked={looked} box={use !== undefined} />
        </>
      )}
      {error && <p className="text-2xs text-err">{error}</p>}
      {plan && why && (!item || kind) && (
        <p className="text-2xs text-text-2" aria-live="polite">
          {why}
        </p>
      )}
      <div className="flex justify-end gap-2">
        <Button tone="ghost" type="button" onClick={cancel}>
          Cancel
        </Button>
        <Button tone="primary" type="submit" disabled={!plan || why !== null || (item && !kind)} title="Create it, then edit it">
          Create
        </Button>
      </div>
    </form>
  );
}
