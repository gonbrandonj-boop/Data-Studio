// The record editor: one row of any list as a form, with what the game draws for it. Typed values wait in a draft; Apply
// writes them all as one undo step, or none (`table_set_fields`). Nothing typed is lost: a refused draft stays open,
// leaving with changes asks, and an editor that goes away some other way leaves its values in a toast that stays.

import { Fragment, lazy, Suspense, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ChevronLeft, ChevronRight, CopyPlus, History, ListChecks, Search, Waypoints, X } from "lucide-react";
import { askClone } from "../table/cloneAsk";
import { formOf as createFormOf } from "../table/create.ts";
import { api, errorMessage, type ColumnView, type FieldEdit, type GridView, type IconCell, type RowView, type SortKey, type Step, type TableInfo, type TableState } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { isEpisode8 } from "../../lib/legacyTables";
import { isCharacterFile } from "../../lib/tableNames";
import { useApp } from "../../stores/app";
import { ErrorBoundary } from "../../components/ErrorBoundary";
import { Modal } from "../../components/Modal";
import { Button, cx, IconButton } from "../../components/ui/primitives";
import IconPicker from "../table/IconPicker";
import { IconSprite } from "../table/IconSprite";
import RefPicker from "../table/RefPicker";
import { readNames } from "../table/ownNames";
import { useOwnNames } from "../table/ownTypes";
import { useNpcAsk } from "../table/npcAsk";
import { typedSet } from "../table/useCellEdit";
import { draftTyped } from "../table/typedKeep";
import { keepTyped, typedDone } from "../table/typedSend";
import { seenAt, type Seen } from "../table/seen";
import { WAIT, type Run } from "../table/useChange";
import { cellAt, checkField, fixedLength, columnAt, isBound, keyOf, normal, placeKeys, placesOf, put, readField, typeAt, writeField, type Field, type Get, type Write } from "./form.ts";
import { subtitleOf } from "./forms.ts";
import { Shop } from "./GameTooltip";
import { FieldSearch, Groups, idOf, lockReason, rowGroups, type Form } from "./FormFields";
import { NpcLists } from "./MerchantGoods";
import { rowKey } from "../table/common";
import { isMerchant, newSlot, type Item } from "./goods.ts";
import { useItemTable } from "./useItemTable";
import { useModelPick } from "./useModelPick";
import { itemTooltip } from "./tooltip.ts";
import { useRemember } from "./useRemember";
import { NpcPortrait } from "./NpcPortrait";
import { pickFace } from "./npcPick.ts";
import { portraitText } from "./portrait.ts";
import { PAIRED } from "../legacy/pairedTables.ts";
import QuestForm from "./QuestForm";
import { FLOW, QUEST, questGroups } from "./quest.ts";
import { useDbRow } from "./useDbRow.ts";
import { placed, SERVER_GROUPS } from "./monsterGroups.ts";
import { useMonsterSource } from "./useMonsterSource.ts";
import { knownPlace, type Around } from "./neighbour.ts";
import { flushSync } from "react-dom";
import { useFront } from "../../components/paneFocus";
import { askShell } from "../../components/shellAsk";
import { followRef, goNamed } from "../drawer/followRef";
import { standsInTheWay } from "./giveWay";
import { askHistory } from "../history/ask";
import { askReview } from "../review/ask";
import { usesOfRow } from "../uses/ofRow";

const RecordStage = lazy(() => import("./RecordStage"));
const CompareChart = lazy(() => import("./CompareChart"));
const CompareItems = lazy(() => import("./CompareItems"));
const SkillLevels = lazy(() => import("./SkillLevels"));
const CopyFaction = lazy(() => import("./CopyFaction"));
const MonsterServer = lazy(() => import("./MonsterServer"));
const SetBuilder = lazy(() => import("./SetBuilder"));
const BlessingLadder = lazy(() => import("./BlessingLadder"));
const Storefront = lazy(() => import("./Storefront"));

/** `value`: what the user gave the field, which may be stored as several bytes. */
type DraftWrite = Write & { field: string; label: string; value: string };
type Draft = ReadonlyMap<string, DraftWrite>;
/** Text being typed, by field; `why` it cannot be written, or null. */
type Typed = ReadonlyMap<string, { text: string; label: string; why: string | null }>;
interface Loaded {
  head: GridView;
  row: RowView;
  /** Where the row is in the grid's filter and sort, and its neighbours there (document indexes). */
  position: number | null;
  matched: number;
  prev: number | null;
  next: number | null;
  /** The rows read beside it, so Next and Previous know their place. */
  around: Around | null;
}
type Picking = { path: Step[]; list: Step[]; row: RowView; count: number; column: ColumnView; anchor?: DOMRect };

const NONE: Draft = new Map();
const NO_VIEWS: ReadonlyMap<string, GridView> = new Map();
const NO_TEXT: ReadonlyMap<string, string> = new Map();
const NO_TYPED: Typed = new Map();
const NO_EDITS: FieldEdit[] = [];
/** Rows of a list inside the row that are shown; an item's record is 134 bytes. */
const NESTED = 100, BYTES = 200;
/** The lists inside a row whose values are fields of its form, by its type. */
const FORM_LISTS: Record<string, string[]> = { Item: ["fixed_record"], ModelRecord: ["animations", "sounds"] };
/** The types whose model gets nearly half of the window, beside their form. */
const STAGED = ["Item", "Monster", "DualLayerClothes", "TransformModel", "TransformWeaponModel", "WeaponSkin"];
/** The rows that name a model for each faction: their stage has the faction switch. */
const SIDED = ["TransformWeaponModel", "WeaponSkin"];
/** The types with another way to edit their lists, and the button that opens it. */
const ASIDE: Record<string, string> = { SkillGroup: "All levels beside each other", KillStatusCountry: "Copy the other faction…" };
const PLAYERS_SEE = "What players see";
const NPC_BODY = "Body in the world: an NpcQuest.SData keeps one number for both, so this is the Portrait model's body.";

interface RecordEditorProps {
  info: TableInfo;
  list: Step[];
  filter: string;
  sort: SortKey[];
  /** The row's document index, and the column that was double-clicked. */
  index: number;
  column: string | undefined;
  /** The list has models the game draws. */
  models: boolean;
  /** An old client's items and monsters: the window on a row's drops. */
  drops: ((index: number) => void) | null;
  run: Run;
  /** Another row is shown: its place in the grid. */
  onShow: (position: number) => void;
  onClose: () => void;
  /** Into a list inside the record; `scrollTop`: where the form was scrolled, to come back to (useRecordEditor.tsx). */
  navigate: (path: Step[], scrollTop?: number) => void;
  /** Where to scroll the form when it opens: back from one of its lists. */
  scrollTop?: number;
  /** Opens the form again on the row at `index` of its list: after a window that took its place has closed. */
  reopen: (index: number) => void;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string, sticky?: boolean) => void;
  announce: (text: string) => void;
}

export default function RecordEditor(p: RecordEditorProps) {
  const { info, list, filter, sort, run, toast, announce } = p;
  const tableId = info.tableId;
  const revision = useApp((s) => s.tablesRevision); // a file saved meanwhile is drawn
  const [index, setIndex] = useState(p.index);
  const [rec, setRec] = useState<Loaded | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [views, setViews] = useState(NO_VIEWS);
  const [failed, setFailed] = useState(NO_TEXT);
  const [draft, setDraft] = useState(NONE);
  const [typed, setTyped] = useState(NO_TYPED);
  const [seen, setSeen] = useState<{ edits: FieldEdit[]; row: RowView | null; problems: ReadonlyMap<string, string> } | null>(null);
  const [query, setQuery] = useState("");
  // `closing`: the question is for closing the editor; `asked` tells each new press from the last, so the bar shows it.
  const [leave, setLeave] = useState<{ go: () => void; closing: boolean; asked: number } | null>(null);
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null); // why Apply wrote nothing, until the next change
  const [picking, setPicking] = useState<Picking | null>(null);
  const [comparing, setComparing] = useState(false); // Compare items is open
  const [aside, setAside] = useState(false); // `ASIDE`'s way is open
  const [reread, setReread] = useState(0);
  const box = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  // Back from a list: scrolled there again as the form's lists load and it grows, until the user scrolls themself.
  const scrollTo = useRef(p.scrollTop);
  const inFlight = useRef(false);
  const picks = useRef(0); // picks whose values are still on their way to the draft
  const hold = (work: Promise<void>) => (picks.current++, work.finally(() => picks.current--));
  const opener = useRef<HTMLElement | null>(null); // what opened the picker
  const picked = useRef({ names: new Map<string, string>(), icons: new Map<string, IconCell>() }); // by path and value
  useEffect(() => setAside(false), [index]);
  const latest = useRef(p);
  latest.current = p;
  const shown = useRef(p.index); // the row the grid has selected
  const now = useRef(rec); // a late answer about another row is dropped
  now.current = rec;
  const at = useRef(index);
  at.current = index;

  // ---- the row ---------------------------------------------------------------------------------------------------------

  useEffect(() => {
    let live = true;
    setError(null);
    void (async () => {
      // The independent reads go together; Next and Previous know their row's place and step from the rows read beside.
      const was = now.current;
      const under = { revision: `${info.state.revision}|${revision}`, filter, sort: JSON.stringify(sort) };
      const known = was && was.row.index !== index ? knownPlace(was.around, index, under) : null;
      // The item form reads the record's bytes; an item without them shows its columns.
      const forms = (typeName: string, step: Step) =>
        Promise.all((FORM_LISTS[typeName] ?? []).map((name) => api.tableView(tableId, [...list, step, name], 0, BYTES, "", []).then((v) => [keyOf([name]), v] as const, () => null)));
      const headAsk = api.tableView(tableId, list, index, 1, "", []);
      const formsAsk = known && was ? forms(was.head.typeName, known.step) : headAsk.then((h) => (h.rows[0] ? forms(h.typeName, h.rows[0].step) : []));
      const placeAsk = known ? Promise.resolve(known.position) : api.tablePositions(tableId, list, filter, sort, [index]).then(([at]) => at ?? null);
      const nearAsk = placeAsk.then((at) => (at === null ? null : api.tableView(tableId, list, Math.max(0, at - 1), 3, filter, sort)));
      const [head, lists, position, near] = await Promise.all([headAsk, formsAsk, placeAsk, nearAsk]);
      const row = head.rows[0];
      if (!row) throw new Error("That row is no longer in the list");
      const inside = new Map<string, GridView>(lists.flatMap((l) => (l ? [l] : [])));
      const from = Math.max(0, (position ?? 0) - 1);
      if (!live) return;
      const beside = (by: number) => near?.rows[position! + by - from]?.index ?? null;
      const around = near && { from, rows: near.rows.map((r) => ({ index: r.index, step: r.step })), ...under };
      setViews(inside);
      setFailed(NO_TEXT);
      setRec({ head, row, position, matched: near?.matched ?? 0, prev: position ? beside(-1) : null, next: beside(1), around });
      if (position !== null && index !== shown.current) latest.current.onShow(position);
      shown.current = index;
      if (head.namesLate && (await readNames(tableId)) && live) setReread((n) => n + 1);
    })().catch((e: unknown) => live && setError(errorMessage(e)));
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tableId, index, reread]);

  const remember = useRemember(info, list, rec);
  const npc = info.schemaId === "NPCQ" && list.length === 1 && list[0] === "npcs";
  // The item table a merchant sells from; a merchant lists the items to sell also before it sells any (goods.ts `isMerchant`).
  const merchant = isMerchant(rec?.row.cells[rec.head.columns.findIndex((c) => c.key === "key")]?.text);
  // A set's pieces and a mall product's items are items of the Item.SData beside their own file.
  const ofItems = rec?.head.typeName === "SetItem" || rec?.head.typeName === "CashProduct";
  const items = useItemTable(ofItems || (npc && ((views.get(keyOf(["shop_items"]))?.count ?? 0) > 0 || merchant)), info, ofItems);
  const episode8 = useApp((s) => isEpisode8(s, info));
  const loading = rec?.row.index !== index;
  const beside = useDbRow(tableId, info.archiveId !== 0 && Object.hasOwn(PAIRED, info.schemaId), list, rec?.row.index ?? null, rec?.head.typeName === "SkillGroup", info.state.revision);
  const source = useMonsterSource(tableId, info.archiveId, rec?.head.typeName === "Monster" ? rec.row.index : null, beside, info.state);
  const rowPath = useMemo(() => (rec ? [...list, rec.row.step] : list), [rec, list]);
  // What the form's writes say they saw of the table: the row's read, and after a change the form itself made to a
  // list inside the row, the table right after it. Rust took that change on the read before it and answers with the
  // counts from under the same lock (commands/tables.rs `rows_still`), so no other change of the rows lies between:
  // the form's own second row, or its Apply after one, is not taken for a change made elsewhere.
  const sight = useRef<Seen | undefined>(undefined);
  useLayoutEffect(() => void (sight.current = rec ? seenAt(rec.head) : undefined), [rec]);
  const sawOwn = (done: { state: TableState }) => ((sight.current = seenAt(done.state)), done.state);
  const load = useCallback(
    (path: Step[]) => {
      const key = keyOf(path);
      return api.tableView(tableId, [...rowPath, ...path], 0, NESTED, "", []).then(
        (v) => now.current === rec && setViews((old) => new Map(old).set(key, v)),
        (e: unknown) => now.current === rec && setFailed((old) => new Map(old).set(key, errorMessage(e))),
      );
    },
    [tableId, rowPath, rec],
  );

  /** A merchant's new slot with its item, written to the table at once as one undo step (MerchantGoods.tsx). */
  const addSlot = (item: Item) =>
    run(async () => sawOwn(await api.tableInsertRow(tableId, [...rowPath, "shop_items"], null, null, newSlot(item), undefined, undefined, sight.current)), `Added a slot selling item ${item.type}, ${item.id}`);

  // One add or remove of a list inside the record at a time, until the list is read again: a click on the rows shown
  // before would go to other rows.
  const listBusy = useRef<string | null>(null); // the keys under that list start with it
  const [listDone, setListDone] = useState(0);
  useLayoutEffect(() => void (listBusy.current = null), [listDone]); // the rows as they are now are on screen
  /** Text for a row of the list being changed would go to the row that comes to stand at its place. */
  const changing = (key: string) => listBusy.current !== null && key.startsWith(listBusy.current) && (toast("warn", WAIT), true);
  const changeList = (at: Step[], work: () => Promise<TableState>, ok: string) => {
    if (listBusy.current !== null) return;
    listBusy.current = keyOf(at).slice(0, -1) + ",";
    void run(work, ok)
      .then(async (done) => {
        if (!done) return;
        // Lists deeper in its rows were read at the places before: read again when shown.
        const under = keyOf(at).slice(0, -1) + ",";
        const fresh = <T,>(old: ReadonlyMap<string, T>): ReadonlyMap<string, T> => new Map([...old].filter(([k]) => !k.startsWith(under)));
        setViews(fresh);
        setFailed(fresh);
        await load(at);
      })
      .finally(() => setListDone((n) => n + 1));
  };
  /** A list inside the record grows here, a row at its end, written at once as one undo step (FormFields.tsx). */
  const addRow = (at: Step[]) => changeList(at, async () => sawOwn(await api.tableInsertRow(tableId, [...rowPath, ...at], null, null, undefined, undefined, undefined, sight.current)), "Added a row");
  /** A row of a list inside the record goes, at once as one undo step. Never while the list has values in the draft:
   *  the rows after it move up, and a typed value would then go to the wrong row. */
  const removeRow = (at: Step[], step: Step) => {
    if (form?.changedUnder(at)) return toast("warn", "Apply or undo the changes in this list first: removing a row moves the rows after it.");
    if (typeof step !== "number") return;
    changeList(at, async () => sawOwn(await api.tableRemoveRows(tableId, [...rowPath, ...at], [step], sight.current)), `Removed row ${step + 1}`);
  };

  // ---- the draft ---------------------------------------------------------------------------------------------------------

  const edits = useMemo(() => (draft.size === 0 ? NO_EDITS : [...draft.values()].map(({ path, text }) => ({ path, text }))), [draft]);
  // What the row would be: its name and icon, and what the table's own rules refuse.
  useEffect(() => {
    if (!rec || edits.length === 0) return setSeen(null);
    let live = true;
    const timer = setTimeout(() => {
      api.tableDraft(tableId, rowPath, edits).then(
        (d) => live && setSeen({ edits, row: d.row, problems: new Map(d.problems.map(([i, why]) => [edits[i] ? keyOf(edits[i].path) : "", why])) }),
        (e: unknown) => live && setSeen({ edits, row: null, problems: new Map([["", errorMessage(e)]]) }),
      );
    }, 200);
    return () => (live = false, clearTimeout(timer));
  }, [tableId, rowPath, rec, edits]);

  const cell = (path: Step[]) => rec ? (source?.cell(path) ?? cellAt(rec.head.columns, rec.row.cells, views, path)) : undefined;
  const own = useOwnNames(info.archiveId);
  const stored: Get = (path) => cell(path)?.text;
  const get: Get = Object.assign((path: Step[]) => draft.get(keyOf(path))?.text ?? stored(path), { own, episode8 });
  const typeOf = (path: Step[]) => (rec ? typeAt(rec.head, views, path) : undefined);
  // The places a field writes: they stay while the row and its lists do (a draft never adds or takes a place).
  const placeCache = useMemo(() => new WeakMap<Field, string[]>(), [rec, views, source?.from]); // eslint-disable-line react-hooks/exhaustive-deps
  const keysOf = (f: Field) => {
    let keys = placeCache.get(f);
    if (!keys) placeCache.set(f, (keys = placesOf(f, get).flatMap(placeKeys)));
    return keys;
  };
  const write = (f: Field, text: string) => setDraft((d) => put(d, stored, writeField(f, get, text).map((w) => ({ ...w, field: idOf(f), label: f.label, value: text }))));
  const forget = (f: Field) => setTyped((t) => (t.has(idOf(f)) ? new Map([...t].filter(([k]) => k !== idOf(f))) : t));

  // What the form holds and has not applied is kept on every change, so a stop before Apply loses none of it: after a
  // stop it is shown to be copied, never put in the table by itself.
  const storedNow = useRef(stored);
  storedNow.current = stored;
  useEffect(() => {
    if (!rec) return;
    const kept = draftTyped(rowPath, draft.values(), (path) => storedNow.current(path));
    if (kept.length > 0) keepTyped(tableId, "record", kept);
    else typedDone(tableId, "record");
  }, [tableId, rec, rowPath, draft]);
  useEffect(() => () => typedDone(tableId, "record"), [tableId]);

  const bad = [...typed].filter(([, t]) => t.why !== null);
  // A quest has its own form (QuestForm.tsx); the grid keeps forms.ts for its titles.
  // Built again when a value changes, not when only typed text does (a value may change which fields there are).
  const groups = useMemo(() => {
    const all = rec ? (rec.head.typeName === "Quest" ? questGroups(rec.head, views, get.episode8) : rowGroups(rec.head, get)) : [];
    return rec && source ? placed(all, rec.head.columns, source.from?.others) : all;
  }, [rec, views, draft, own, episode8, source?.from, !source]); // eslint-disable-line react-hooks/exhaustive-deps
  const modelField = groups.flatMap((g) => g.fields).find((f) => f.control === "model");
  const leaveFor = (go: () => void) => request(() => (go(), p.onClose()));
  const modelAt = rec && modelField ? { tableId, list, row: rec.row.index, model: modelField.at.flatMap(placeKeys), client: info.archiveId !== 0 } : null;
  const models = useModelPick(modelAt, edits, seen?.edits, revision, leaveFor);
  // A transformation's weapon and a weapon skin's row have a model for each faction: the stage draws the one picked,
  // the Alliance of Light's first.
  const [furySide, setFurySide] = useState<boolean | null>(null);
  useEffect(() => setFurySide(null), [tableId, rec?.row.index]);
  const skinModel = SIDED.includes(rec?.head.typeName ?? "") ? { model: null, fury: furySide, both: true, side: setFurySide } : models.skinModel;
  // What a field shows besides the draft and the typed text: a new `base` draws every field again.
  const base = useMemo(() => ({}), [rec, views, failed, query, own, episode8, info.editable, source?.from, models.choices, models.reading]); // eslint-disable-line react-hooks/exhaustive-deps
  // The fields' handlers stay the same objects, so a field that is not drawn again still acts on the form as it is now.
  const acts = useRef<Form | null>(null);
  const [left, setLeft] = useState(0); // counts a bound number's box being left
  const steady = useMemo((): Pick<Form, "type" | "settle" | "reset" | "same" | "wait" | "pickIcon" | "pickRef"> => ({
    type: (f, text) => acts.current?.type(f, text),
    settle: (f) => acts.current?.settle(f),
    reset: (f) => acts.current?.reset(f),
    same: (f) => acts.current?.same(f),
    wait: (work) => acts.current?.wait(work) ?? work,
    pickIcon: (path) => acts.current?.pickIcon(path),
    pickRef: (path, anchor) => acts.current?.pickRef(path, anchor),
  }), []);
  const live: Form | null = rec && {
    base, tableId: info.tableId, row: rec.row.index, head: rec.head, views, failed, editable: info.editable, get, stored, cell, typed, load, query: query.trim(), models,
    nameOf: (path) => {
      const text = get(path) ?? "";
      const column = path.length === 1 ? rec.head.columns.findIndex((c) => c.key === path[0]) : -1;
      const drafted = column >= 0 ? seen?.row?.cells[column] : undefined; // it may lag behind the typing
      return picked.current.names.get(keyOf([...path, text])) ?? (drafted?.text === text ? drafted.label : text === stored(path) ? cell(path)?.label : undefined);
    },
    iconOf: (path) => {
      const text = get(path) ?? "";
      const row = path.length === 1 ? (seen?.row ?? rec.row) : text === stored(path) ? views.get(keyOf(path.slice(0, -2)))?.rows.find((r) => r.step === path.at(-2)) : undefined;
      return picked.current.icons.get(keyOf([...path, text])) ?? row?.icon;
    },
    none: source?.none,
    besideOf: (f) => (source?.besideOf ?? beside)(f, get),
    problem: (f) => {
      const why = typed.get(idOf(f))?.why;
      return why ?? keysOf(f).map((k) => (draft.has(k) ? seen?.problems.get(k) : undefined)).find((x) => x !== undefined) ?? null;
    },
    // A number bound to another's (an item's highest attack, stored as how far it is above the lowest) is changed
    // when what it shows is: its place alone moves with the other number.
    changed: (f) => typed.has(idOf(f)) ? typed.get(idOf(f))?.text !== readField(f, stored) : isBound(f) ? readField(f, get) !== readField(f, stored) : keysOf(f).some((k) => draft.has(k)),
    type: (f, text) => {
      if (changing(idOf(f))) return;
      const place = placesOf(f, get)[0];
      const value = !place || f.range ? text : Array.isArray(place) ? normal(typeOf(place), text) : normal("uint", text);
      const why = checkField(f, get, text, typeOf);
      if (why === null) write(f, value);
      // Text that reads back as it was typed needs no copy.
      if (why !== null || value !== text) setTyped((t) => new Map(t).set(idOf(f), { text, label: f.label, why }));
      else forget(f);
    },
    settle: (f) => {
      if (typed.get(idOf(f))?.why === null) forget(f);
      if (isBound(f)) setLeft((n) => n + 1);
    },
    reset: (f) => {
      // A bound number goes back to what it showed, typed as any other value: its own place put back alone would
      // leave it wherever the other number has taken it. What cannot be typed now is said on the field.
      const was = isBound(f) ? readField(f, stored) : undefined;
      if (was !== undefined) return acts.current?.type(f, was);
      const keys = keysOf(f);
      setDraft((d) => new Map([...d].filter(([k]) => !keys.includes(k))));
      forget(f);
    },
    same: (f) => changing(idOf(f)) || write(f, readField(f, get) ?? ""),
    fill: (writes) => {
      if (rec.row.index !== at.current) return; // a late answer: another row is shown, or on its way
      const ids = writes.map((w) => keyOf(w.path));
      if (ids.some(changing)) return;
      setDraft((d) => put(d, stored, writes.map((w, i): DraftWrite => ({ ...w, field: ids[i]!, label: String(w.path[0]), value: w.text }))));
      setTyped((t) => new Map([...t].filter(([k]) => !ids.includes(k))));
    },
    wait: hold,
    pickIcon: (path) => pick(path),
    pickRef: (path, anchor) => pick(path, anchor),
    goRef: (path, name, value, target, key) =>
      request(() => {
        p.onClose();
        if (key === undefined) return void followRef(tableId, [...rowPath, ...path.slice(0, -1)], { key: String(path[path.length - 1]), name, target, value, label: null });
        goNamed(tableId, { target, key }, name, `${name} ${value}`).catch((e: unknown) => toast("error", errorMessage(e)));
      }),
    openList: (path) => request(() => (p.onClose(), p.navigate([...rowPath, ...path], scroller.current?.scrollTop))),
    showRow: (row) => void show(row),
    copyToAll: (at, from, skip) => {
      if (changing(keyOf([...at, from]))) return;
      const under = [...draft.values()].filter((w) => keyOf(w.path.slice(0, at.length + 1)) === keyOf([...at, from]));
      const others = (views.get(keyOf(at))?.rows ?? []).filter((r) => r.step !== from && !skip.includes(r.step));
      const writes = others.flatMap((r) => under.map((w): DraftWrite => {
        const path = [...at, r.step, ...w.path.slice(at.length + 1)];
        return { ...w, path, field: keyOf(path) };
      })).filter((w) => stored(w.path) !== undefined);
      setDraft((d) => put(d, stored, writes));
      announce(`Copied to ${others.length} rows`);
    },
    changedUnder: (path) => {
      const under = keyOf(path).slice(0, -1) + ","; // `["levels",3` then a comma
      return new Set([...[...draft.values()].map((w) => w.field), ...bad.map(([id]) => id)].filter((id) => id.startsWith(under))).size;
    },
    rows: info.editable ? { add: addRow, remove: removeRow, grows: (at) => !fixedLength(info.schemaId, at) } : null,
  };
  acts.current = live;
  // A number refused against another (an item's highest attack typed under its lowest) is read again when the draft
  // moves: what stands in its box is written once it can be, and until then says the reason it has now. One at a time:
  // each is checked against the draft as the one before left it. Never while the other number's box has the
  // keyboard: "120" passes 1 and 12 on its way, and neither is a number to write the waiting one against. It is read
  // when that box is left (`settle`).
  useEffect(() => {
    if (!rec || document.activeElement?.hasAttribute("data-bound")) return;
    for (const f of groups.flatMap((g) => g.fields)) {
      const t = isBound(f) ? typed.get(idOf(f)) : undefined;
      if (!t || t.why === null || checkField(f, get, t.text, typeOf) === t.why) continue;
      acts.current?.type(f, t.text);
      break;
    }
  }, [draft, left]); // eslint-disable-line react-hooks/exhaustive-deps
  const form: Form | null = live && { ...live, ...steady };
  function pick(path: Step[], anchor?: DOMRect) {
    const at = rec && columnAt(rec.head, views, path);
    const row = path.length === 1 ? rec?.row : at?.list.rows.find((r) => r.step === path.at(-2));
    opener.current = document.activeElement as HTMLElement | null;
    if (at && row) setPicking({ path, list: path.length === 1 ? list : [...rowPath, ...path.slice(0, -2)], row, count: at.list.count, column: at.column, anchor });
  }
  const closePicker = () => (setPicking(null), opener.current?.focus());
  /** A pick goes to every place of its field, as a typed value does. */
  const fieldAt = (path: Step[]): Field =>
    (path.length === 1 ? groups.flatMap((g) => g.fields).find((f) => f.at.some((x) => keyOf(x as Step[]) === keyOf(path))) : undefined) ?? { label: String(path.at(-1)), at: [path] };

  // ---- leaving and applying ----------------------------------------------------------------------------------------------

  const changed = new Map([...[...draft.values()].map((w): [string, string] => [w.field, `${w.label}: ${w.value}`]), ...bad.map(([id, t]): [string, string] => [id, `${t.label}: ${t.text}`])]);
  const changes = changed.size;
  const summary = [...changed.values()].join("; ");
  const held = useRef<string | null>(null); // what would be lost if the editor went away now
  held.current = changes > 0 ? summary : null;
  useEffect(() => {
    const el = box.current;
    return () => {
      // StrictMode runs this once with the editor still on the page.
      // An Apply on its way says itself how it ended.
      if (!el?.isConnected && held.current !== null && !inFlight.current) latest.current.toast("error", `The record editor closed. Not applied: ${held.current}`, true);
    };
  }, []);
  useEffect(() => {
    if (changes === 0) return;
    const key = `record:${tableId}`;
    useApp.getState().setPending(key, "a record has changes that are not applied");
    return () => useApp.getState().setPending(key, null);
  }, [changes === 0, tableId]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => setRefusal(null), [draft, typed]);

  const asking = changes > 0 ? leave : null;
  if (leave && !asking) setLeave(null); // nothing left to ask about: a later change must not bring the question back
  const stay = () => (setLeave(null), box.current?.focus());
  const clear = () => (setDraft(NONE), setTyped(NO_TYPED), setSeen(null), setLeave(null), (held.current = null));
  const request = (go: () => void, closing = false) => {
    if (inFlight.current || picks.current > 0) return;
    if (changes > 0) setLeave((was) => ({ go, closing, asked: (was?.asked ?? 0) + 1 }));
    else go();
  };
  const close = () => request(p.onClose, true);
  const show = (to: number | null) => to !== null && !loading && request(() => setIndex(to));
  const apply = async (then: () => void) => {
    if (inFlight.current || picks.current > 0 || loading || !rec) return;
    if (listBusy.current !== null) return toast("warn", WAIT);
    const refused = seen?.edits === edits ? [...seen.problems].find(([key]) => key !== "") : undefined;
    const wrong = bad[0] ? `${bad[0][1].label} ${bad[0][1].why}` : refused ? `${draft.get(refused[0])?.label}: ${refused[1]}` : undefined;
    if (wrong) {
      setLeave(null);
      setRefusal(`Nothing applied yet. ${wrong}`); // in the footer: a toast would cover the buttons
      const field = box.current?.querySelector<HTMLElement>("[data-bad]");
      field?.scrollIntoView({ block: "center" });
      field?.querySelector<HTMLElement>("input, textarea")?.focus({ preventScroll: true });
      return;
    }
    if (draft.size === 0) return then();
    inFlight.current = true;
    setBusy(true);
    // The form's row as it was read (`rec.head`): a draft is never written into another row that sits at its place now.
    const at = { path: rowPath, rows: { list, count: rec.head.count }, seen: sight.current ?? seenAt(rec.head) };
    let why = WAIT; // `run` refuses without a word to the write while another change runs
    const set = typedSet(tableId, at, summary, undefined, (seen) => api.tableSetFields(tableId, rowPath, edits, seen));
    const question = useNpcAsk.getState().ask;
    const done = await run(() => set().catch((e: unknown) => ((why = errorMessage(e)), Promise.reject(e))), undefined, true, true);
    inFlight.current = false;
    setBusy(false);
    if (!done) {
      // The number typed is asked about (NpcNumbers.tsx): once that is done it leaves the draft, and the rest stays in it.
      const asked = useNpcAsk.getState().ask;
      if (asked && asked !== question) useNpcAsk.setState({ done: () => (setDraft((d) => new Map([...d].filter(([, w]) => !rec.head.oneNumber?.includes(String(w.path[0]))))), setRefusal(null), setReread((n) => n + 1)) });
      // What was not written is still here, unless the editor is gone: the words stay in the footer, as run's toast fades.
      setRefusal(why);
      if (!box.current) toast("error", `The record editor closed. Not applied: ${summary}`, true);
      return setLeave(null);
    }
    void remember();
    announce(`${changes} ${changes === 1 ? "change" : "changes"} applied`);
    clear();
    then();
  };
  // ---- from the record to the windows on it ---------------------------------------------------------------------------
  // What closes the form goes through `request`: values not applied are asked about first, so none is lost on the
  // way. What uses it only reads and lies over the form, which stays as it is beneath.

  const client = useApp((s) => !!s.archives[info.archiveId]?.client);
  const usesList = client && list.length === 1 ? list[0]! : null;
  const toUses = rec && usesList !== null ? () => void usesOfRow(tableId, usesList, rec.row.index) : null;
  const toFind = () => request(() => (p.onClose(), askShell("find")));
  const here = rec?.row.index;
  const toReview = client && !info.file && here !== undefined ? () => request(() => (p.onClose(), void askReview(tableId, () => p.reopen(here), useApp.getState().activeTab ?? undefined))) : null;
  const toHistory = () => request(() => (p.onClose(), askHistory(tableId)));
  // The Clone window is of the table (table/useRowTemplate.tsx): the form closes for it, so the copy is of values applied.
  const toClone = rec && info.editable && createFormOf(info.schemaId, list) !== null && here !== undefined ? () => request(() => (p.onClose(), askClone(tableId, here))) : null;
  // A window over the form that opens something elsewhere (giveWay.ts): the form closes for it when nothing in it
  // waits to be applied, and stays, with all of it, when something does.
  const idle = useRef(false);
  idle.current = changes === 0 && !busy;
  const closeNow = useRef(p.onClose);
  closeNow.current = p.onClose;
  useEffect(
    () =>
      standsInTheWay(() => {
        if (!idle.current || inFlight.current || picks.current > 0) return false;
        flushSync(() => closeNow.current());
        return true;
      }),
    [],
  );

  const applyAndNext = () => void apply(() => (rec?.next === null || !rec ? p.onClose() : setIndex(rec.next)));

  // ---- keys and focus ----------------------------------------------------------------------------------------------------

  const onKey = (e: KeyboardEvent) => {
    // A picker or a question on top has the keys, also one that this key closed.
    if (e.defaultPrevented || document.querySelectorAll('[role="dialog"]').length > 1) return;
    if (e.key === "Escape") return e.preventDefault(), asking ? stay() : close();
    if (e.ctrlKey && e.key === "Enter") return e.preventDefault(), void apply(p.onClose);
    if (e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "k") return e.preventDefault(), toFind();
    if (e.altKey && !e.ctrlKey && e.key.toLowerCase() === "u" && toUses) return e.preventDefault(), toUses();
    if (e.ctrlKey && (e.key === "PageDown" || e.key === "PageUp")) return e.preventDefault(), void show((e.key === "PageDown" ? rec?.next : rec?.prev) ?? null);
    if (e.key !== "Tab" || !box.current) return;
    const all = [...box.current.querySelectorAll<HTMLElement>("button, input, select, textarea, [role=slider]")].filter((el) => !el.matches(":disabled") && !el.closest("[inert]") && el.offsetParent !== null);
    const at = all.indexOf(document.activeElement as HTMLElement);
    if (at !== -1 && at !== (e.shiftKey ? 0 : all.length - 1)) return;
    e.preventDefault();
    (e.shiftKey ? all.at(-1) : all[0])?.focus();
  };
  const keys = useRef(onKey);
  keys.current = onKey;
  const front = useFront();
  useEffect(() => {
    // With two areas another tab can be in front: its keys are not this form's.
    const listen = (e: KeyboardEvent) => front() && keys.current(e);
    window.addEventListener("keydown", listen);
    return () => window.removeEventListener("keydown", listen);
  }, []);
  // Another row took the focused field away.
  useEffect(() => void (document.activeElement === document.body && box.current?.focus()), [rec]);
  useEffect(() => box.current?.focus(), []);
  const ready = rec !== null;
  useEffect(() => {
    const field = ready && p.column ? box.current?.querySelector<HTMLElement>(`[data-field~="${CSS.escape(p.column)}"]`) : null;
    if (!field) return;
    field.scrollIntoView({ block: "nearest" });
    (field.matches("button") ? field : field.querySelector<HTMLElement>("input, textarea, button"))?.focus({ preventScroll: true });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ready]);

  useEffect(() => {
    const el = scroller.current, want = scrollTo.current;
    if (!el || want === undefined) return;
    el.scrollTop = want;
    if (Math.abs(el.scrollTop - want) < 2) scrollTo.current = undefined;
  }, [rec, views]);

  // ---- the window --------------------------------------------------------------------------------------------------------

  const type = rec?.head.typeName ?? "";
  const row = seen?.row ?? rec?.row;
  const tip = type === "Item" ? itemTooltip(get) : null;
  const name = row ? row.name || `${info.title} ${row.label}` : "";
  const general = refusal ?? seen?.problems.get("");
  const levels = type === "SkillGroup" && aside; // all levels: they take the whole window
  const staged = p.models && STAGED.includes(type);
  const glow = tip?.color === "#000000" ? undefined : tip?.color; // black would hide the name
  const seeBelow = p.models ? null : tip; // no stage to show it on
  return (
    <>
      {/* The padding leaves the sidebar and the tab row in sight: the window lies on the card (App.tsx, Shell.tsx).
          A press beside it takes no focus, or "Stay here" would lose it at once. */}
      <div className="fixed inset-0 z-40 bg-bg-1/60 pt-10 pr-2 pb-2 pl-[228px]" onMouseDown={(e) => e.target === e.currentTarget && (e.preventDefault(), close())}>
        <div ref={box} tabIndex={-1} role="dialog" aria-modal="true" aria-label={`Edit ${name}`} className="flex h-full flex-col overflow-hidden rounded-md border border-line bg-bg-0 float-shadow outline-none">
          <header className="relative flex shrink-0 items-center gap-4 border-b border-line bg-bg-1 px-5 py-3" style={glow ? { background: `linear-gradient(90deg, color-mix(in oklab, ${glow} var(--glow-head), transparent), transparent 62%)` } : undefined}>
            {row?.icon && (
              <div className="flex h-12 w-12 shrink-0 items-center justify-center rounded-sm border border-line-strong bg-bg-0">
                <IconSprite cell={row.icon} size={40} label="" />
              </div>
            )}
            <div className="min-w-0 flex-1">
              <h2 className="flex items-center gap-2.5 text-lg leading-tight font-semibold tracking-tight text-text-0" title={name}>
                {glow && <span aria-hidden className="h-2.5 w-2.5 shrink-0 rounded-full ring-1 ring-line-strong" style={{ background: glow }} />}
                <span className="truncate" style={glow ? { color: `color-mix(in oklab, ${glow} var(--glow-name), var(--color-text-0))` } : undefined}>{name || "…"}</span>
              </h2>
              {rec && <p className="truncate text-sm text-text-2">{subtitleOf(type, get) || info.title}</p>}
            </div>
            <div className="flex items-center gap-3">
              {rec?.position != null && <span className="text-xs whitespace-nowrap text-text-2 tabular"><strong className="font-medium text-text-0">{formatCount(rec.position + 1)}</strong> of {formatCount(rec.matched)}</span>}
              <div role="group" aria-label="This record elsewhere" className="flex divide-x divide-line rounded-sm border border-line bg-bg-0">
                {toUses && <IconButton icon={Waypoints} label="What uses it, what it uses, and what a change reaches (Alt+U)" disabled={loading} onClick={toUses} />}
                <IconButton icon={Search} label="Find (Ctrl+K): closes this form first" onClick={toFind} />
                {toReview && <IconButton icon={ListChecks} label={info.state.dirty ? "Review this table's unsaved changes, then come back here" : "Review changes: this table has none that are not saved"} disabled={!info.state.dirty || loading} onClick={toReview} />}
                <IconButton icon={History} label="History: this table's named snapshots" onClick={toHistory} />
                {toClone && <IconButton icon={CopyPlus} label="Clone this record: the copy is shown before it is made. Closes this form first" disabled={loading} onClick={toClone} />}
              </div>
              <div role="group" aria-label="Browse records" className="flex divide-x divide-line rounded-sm border border-line bg-bg-0">
                <IconButton icon={ChevronLeft} label="Previous row (Ctrl+PageUp)" disabled={rec?.prev == null || loading} onClick={() => show(rec?.prev ?? null)} />
                <IconButton icon={ChevronRight} label="Next row (Ctrl+PageDown)" disabled={rec?.next == null || loading} onClick={() => show(rec?.next ?? null)} />
              </div>
              <IconButton icon={X} label="Close (Escape)" onClick={close} />
            </div>
          </header>

          {error ? (
            <p role="alert" className="flex-1 p-6 text-sm text-err">{error}</p>
          ) : !form || !rec ? (
            <p className="flex-1 p-6 text-sm text-text-2">Loading…</p>
          ) : (
            <div className="flex min-h-0 flex-1" inert={loading || busy}>
              {p.models && !levels && (
                <aside aria-label="Preview" className={cx("flex shrink-0 flex-col border-r border-line", staged ? "w-[clamp(440px,47%,820px)]" : isCharacterFile(info.schemaId) ? "w-[52%]" : "w-[360px]")}>
                  {npc && <p className="shrink-0 border-b border-line px-4 py-2 text-xs text-text-1">{NPC_BODY}</p>}
                  <Suspense fallback={<div className="min-h-0 flex-1" />}>
                    <RecordStage tableId={tableId} list={list} index={rec.row.index} edits={models.stage ?? seen?.edits ?? NO_EDITS} skinModel={skinModel} own={isCharacterFile(info.schemaId)} revision={revision} glow={glow} beside={tip && <Shop tip={tip} />} />
                  </Suspense>
                  {npc && (
                    <NpcPortrait
                      client={info.archiveId !== 0 ? info.archiveId : null}
                      text={portraitText(typed.get(idOf(fieldAt(["model"]))), get(["model"]))}
                      note="The Portrait model: this picture and the body above."
                      locked={lockReason(form, ["model"])}
                      onPick={pickFace(groups, write, forget)}
                    />
                  )}
                  {staged && type === "Item" && (
                    <div className="h-[38%] min-h-[250px] shrink-0 border-t border-line empty:hidden">
                      <ErrorBoundary retry={rec.row.index}>
                        <Suspense fallback={null}>
                          <CompareChart form={form} groups={groups} list={list} live={!loading && !busy} asking={asking !== null} />
                        </Suspense>
                      </ErrorBoundary>
                    </div>
                  )}
                </aside>
              )}
              <div className={cx("@container/form flex min-w-0 flex-1 flex-col", staged && "[--field:160px] [--long:span_2]")}>
                <div className="flex shrink-0 flex-wrap items-center gap-2 border-b border-line px-4 py-2">
                  <FieldSearch value={query} onChange={setQuery} />
                  {!levels && !query && (groups.length > 1 || seeBelow) && (
                    <select
                      aria-label="Jump to group"
                      className="h-7 w-36 rounded-sm border border-line-strong bg-bg-2 px-2 text-xs text-text-1"
                      defaultValue=""
                      onChange={(e) => {
                        scrollTo.current = undefined;
                        scroller.current?.querySelector(`[data-group="${CSS.escape(e.target.value)}"]`)?.scrollIntoView({ block: "start" });
                        e.target.value = ""; // the same group can be chosen again
                      }}
                    >
                      <option value="" disabled>Jump to group</option>
                      {[...groups.flatMap((g) => (rec?.head.typeName === "Quest" && g.name === QUEST && form?.query === "" ? [g.name, FLOW] : [g.name])), ...(seeBelow ? [PLAYERS_SEE] : [])].map((group) => (
                        <option key={group} value={group}>{group}</option>
                      ))}
                    </select>
                  )}
                  {ASIDE[type] && (type === "SkillGroup" || info.editable) && <Button tone="ghost" aria-pressed={type === "SkillGroup" ? undefined : aside} className="h-7 shrink-0 text-xs" onClick={() => setAside((on) => !on)}>{levels ? "Back to the form" : ASIDE[type]}</Button>}
                  {type === "Item" && <Button tone="ghost" className="h-7 shrink-0 text-xs" title="This item beside others, value by value" onClick={() => setComparing(true)}>Compare with…</Button>}
                </div>
                <div key={rec.row.index} ref={scroller} onWheel={() => (scrollTo.current = undefined)} onPointerDown={() => (scrollTo.current = undefined)} className={cx("min-h-0 flex-1 overflow-y-auto px-4 @min-[650px]/form:px-5", levels && "flex flex-col")}>
                  {form.query && !levels && <p role="status" className="pt-5 text-sm text-text-2 has-[~[data-group]:not([data-preview])]:hidden">No matching fields</p>}
                  {!info.editable && <p className="pt-3 text-xs text-warn">{info.readOnlyReason ?? "This file is read-only"}</p>}
                  {type === "KillStatusCountry" && aside && (
                    <Suspense fallback={<p aria-busy="true" className="pt-3 text-sm text-text-2">Reading the other faction…</p>}><CopyFaction form={form} list={list} onClose={() => setAside(false)} announce={announce} /></Suspense>
                  )}
                  {type === "KillStatusCountry" && <Suspense fallback={null}><BlessingLadder form={form} /></Suspense>}
                  {npc ? (
                    <>
                      <Groups form={form} groups={groups.slice(0, 1)} opened={p.column} />
                      <NpcLists form={form} groups={groups.slice(1)} opened={p.column} items={items} addSlot={merchant ? addSlot : null} leave={leaveFor} />
                    </>
                  ) : levels ? (
                    <Suspense fallback={<p aria-busy="true" className="pt-3 text-sm text-text-2">Loading the levels…</p>}><SkillLevels form={form} announce={announce} /></Suspense>
                  ) : type === "Quest" ? (
                    <QuestForm form={form} groups={groups} opened={p.column} />
                  ) : type === "CashProduct" ? (
                    <Suspense fallback={<p aria-busy="true" className="pt-3 text-sm text-text-2">Loading the product…</p>}><Storefront form={form} groups={groups} opened={p.column} items={items} leave={leaveFor} list={list} episode8={episode8} /></Suspense>
                  ) : type === "SetItem" ? (
                    <Suspense fallback={<p aria-busy="true" className="pt-3 text-sm text-text-2">Loading the set…</p>}><SetBuilder form={form} groups={groups} opened={p.column} items={items} leave={leaveFor} /></Suspense>
                  ) : (
                    <Groups form={form} groups={source ? groups.filter((g) => !SERVER_GROUPS.has(g.name)) : groups} opened={p.column} />
                  )}
                  {source && (
                    <Suspense fallback={<p aria-busy="true" className="py-4 text-sm text-text-2">Loading the server's values…</p>}>
                      <MonsterServer form={form} groups={groups.filter((g) => SERVER_GROUPS.has(g.name))} source={source} archiveId={info.archiveId} leave={leaveFor} />
                    </Suspense>
                  )}
                  {seeBelow && (
                    <section data-group={PLAYERS_SEE} data-preview className="scroll-mt-2 py-4">
                      <h3 className="mb-3 text-md font-semibold text-text-0">{PLAYERS_SEE}</h3>
                      <Shop tip={seeBelow} />
                    </section>
                  )}
                </div>
              </div>
            </div>
          )}

          <footer className="flex min-h-13 shrink-0 items-center gap-2 border-t border-line bg-bg-1 px-5 py-2">
            <p role="status" className={`line-clamp-4 min-w-0 flex-1 text-sm break-words ${general ? "text-err" : asking ? "text-warn" : changes ? "text-gold-strong" : "text-text-2"}`} title={summary || undefined}>
              {general ?? (changes === 0 ? "No changes" : `${changes} ${changes === 1 ? "change" : "changes"} not applied yet`)}
            </p>
            {asking && !asking.closing ? (
              <Fragment key={`ask${asking.asked}`}>
                <Button tone="ghost" autoFocus onClick={stay}>Stay here</Button>
                <Button tone="danger" disabled={busy} onClick={() => picks.current === 0 && (clear(), asking.go())}>Discard them</Button>
                <Button tone="primary" disabled={busy} onClick={() => void apply(asking.go)}>Apply and go on</Button>
              </Fragment>
            ) : (
              <Fragment key="do">
                {p.drops && rec && <Button tone="ghost" disabled={busy || loading} onClick={() => request(() => (p.onClose(), p.drops!(rec.row.index)))}>{type === "Item" ? "Monsters that drop it…" : "Drops…"}</Button>}
                <Button tone="ghost" disabled={busy} onClick={close}>{changes ? "Cancel" : "Close"}</Button>
                {info.editable && (
                  <>
                    <Button disabled={busy || loading || changes === 0 || rec?.next == null} onClick={applyAndNext}>Apply and next</Button>
                    <Button tone="primary" disabled={busy || loading || changes === 0} title="Ctrl+Enter" onClick={() => void apply(p.onClose)}>Apply and close</Button>
                  </>
                )}
              </Fragment>
            )}
          </footer>
        </div>
      </div>
      {asking?.closing && (
        // The X, Close or Escape with changes not applied: a box asks, over the editor.
        <Modal
          key={`close${asking.asked}`}
          title="Close the record editor?"
          width={440}
          onClose={stay}
          footer={
            <>
              <Button tone="ghost" autoFocus onClick={stay}>Stay here</Button>
              <Button tone="danger" disabled={busy} onClick={() => picks.current === 0 && (clear(), asking.go())}>Discard and close</Button>
              <Button tone="primary" disabled={busy} onClick={() => void apply(asking.go)}>Apply and close</Button>
            </>
          }
        >
          <p className="text-sm text-text-1">
            {changes} {changes === 1 ? "change is" : "changes are"} not applied yet. Apply {changes === 1 ? "it" : "them"}, or discard {changes === 1 ? "it" : "them"} and close?
          </p>
        </Modal>
      )}
      {comparing && rec && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Compare items" />}>
          <CompareItems table={info} list={list} keys={[rowKey(rec.head, rec.row)]} draft={{ key: rowKey(rec.head, rec.row), edits }} take={info.editable ? run : undefined} onTook={() => setReread((n) => n + 1)} onClose={() => setComparing(false)} onOpen={(to) => (setComparing(false), to !== rec.row.index && show(to))} />
        </Suspense>
      )}
      {picking &&
        (picking.anchor ? (
          <RefPicker
            tableId={tableId} column={picking.column} rowPath={[...picking.list, picking.row.step]} count={picking.count} anchor={picking.anchor} run={run} onClose={closePicker} announce={announce}
            onPick={(hit) => {
              const { path } = picking;
              const at = [...picking.list, picking.row.step];
              // A reference may be two fields (an item's type and id): all of them go in together.
              void hold(api.tableRefValues(tableId, at, picking.column.key, Number(hit.key)).then(
                (values) => {
                  if (now.current !== rec) return;
                  for (const [field, text] of values) {
                    const to = [...path.slice(0, -1), field];
                    if (field === path.at(-1)) picked.current.names.set(keyOf([...to, text]), hit.name);
                    write(fieldAt(to), text);
                    forget(fieldAt(to));
                  }
                },
                (e: unknown) => toast("warn", errorMessage(e)),
              ));
            }}
          />
        ) : (
          <IconPicker
            tableId={tableId} list={picking.list} row={picking.row} field={picking.column.key} count={picking.count} run={run} onClose={closePicker} announce={announce} toast={toast}
            onPick={(value, icon) => {
              picked.current.icons.set(keyOf([...picking.path, String(value)]), icon);
              write(fieldAt(picking.path), String(value));
              forget(fieldAt(picking.path));
            }}
          />
        ))}
    </>
  );
}
