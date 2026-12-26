// "Clone" in Quick edit: a copy of the record shown, named, as one undo step. As a new row with the next free number
// where the list has one; an item whose type is full (the official clients' types are) is written over a row of the
// type that looks unused, which the user chooses. The table decides and checks everything (session/create.rs,
// session/copy_over.rs); the copy is then the record shown.
//
// Either copy is shown before it is made: other values can be typed for it, every value that is not
// the original's is listed before and after (CloneValues.tsx; the table makes the copy as a draft and takes it back),
// and an item's copy can be put where the original is (CloneFollow.tsx). The copy, its typed values and those places
// are one action (commands/clone.rs): one Undo takes all of it back, and a refusal changes nothing. A weapon's or a
// shield's copy can also get files of its own (CloneLook.tsx): a model list entry and copies of the original's files,
// made with the copy in the same action.
import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { api, errorMessage, type CloneForm, type ClonePreview, type GridView, type NewRowPlan, type RowView } from "../lib/api";
import { keepChanges, useChanges } from "../lib/legacy/editApi";
import { openTableBehind, useApp } from "../stores/app";
import { seenOf } from "../features/legacy/OwnFormat";
import { idText, type Thing } from "../features/table/newRowWords";
import { useIconChanges } from "../features/table/iconSource";
import { runningChange, track } from "../features/table/pending";
import { seenAt } from "../features/table/seen";
import CloneFollow from "./CloneFollow";
import { follows, othersLine } from "./cloneLinks";
import { planFollows, sameLines, type FollowLine } from "./cloneLinksRead";
import CloneIcon from "./CloneIcon";
import { iconBlocked, iconMade, iconOf, type Offered as IconOffered } from "./cloneIconRules";
import CloneLook from "./CloneLook";
import { followOffer, isCostume, listsKey, lookMade, lookWanted, noLook, openLists, shutList, skinOf, type Look, type LookOffer } from "./cloneLookRules";
import { cloneName, cloneOf, cloneWhere, extraEdits, extraFields, OVER_WORDS, overWords, SERVER_WORDS, type Extra } from "./cloneRules";
import { CloneExtras, ClonePreviewTable } from "./CloneValues";
import { quickFields, rowKey } from "./quickFields";
import { tableName, type Used } from "./usedRules";
import { Button } from "./ui/primitives";

/** Closes the tab of a table that was opened behind for a read, once nothing of it is on its way, if it is unchanged
 *  and not the tab in front: a change still running (a copy just sent) says first whether the table changed. */
function closeUnchanged(id: number): void {
  const settled = Promise.resolve(runningChange(id)).catch(() => undefined);
  void settled.then(() => {
    const s = useApp.getState();
    const table = s.tables[id];
    if (table && !table.state.dirty && !table.fromStaged && s.activeTab !== `table:${id}`) s.closeTab(`table:${id}`);
  });
}

/** How long the form waits after a key before it asks what the copy would be. */
const PREVIEW_WAIT_MS = 250;

const BOX = "h-7 min-w-0 flex-1 rounded-sm border border-line-strong bg-bg-0 px-2 font-mono text-text-0 focus:border-gold/70 focus:outline-none";

export default function QuickClone({ archiveId, tableId, list, thing, view, row, name, onDone, onClose, onTouched }: {
  /** The client the table is of: an item's copy can follow the original into its other tables. */
  archiveId?: number;
  tableId: number;
  list: string;
  thing: Thing;
  /** The read the record shown is of: the copy is of the row at its place in that read. */
  view: GridView;
  row: RowView;
  name: string;
  /** The copy's place in the list. */
  onDone: (row: number) => void;
  onClose: () => void;
  /** Told whether anything was typed for the copy: a window of its own asks before it closes on that. */
  onTouched?: (touched: boolean) => void;
}) {
  const [plan, setPlan] = useState<NewRowPlan | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [typed, setTyped] = useState(() => cloneName(name));
  const [over, setOver] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const nameBox = useRef<HTMLInputElement>(null);
  // An item's copy is of its own type: the type is in its key.
  const like = thing === "item" ? (rowKey(view, row) ?? undefined) : undefined;
  useEffect(() => {
    let live = true;
    api.tableNewRowPlan(tableId, [list], like).then(
      (p) => live && setPlan(p),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [tableId, list, like, view.tableRevision]);
  const said = plan ? cloneOf(thing, plan, row.index, like) : null;
  const target = said?.way === "over" ? (said.rows.find((s) => s.row === over) ?? said.rows[0]!) : null;
  /** A copy can be made: as a new row, or over the row chosen. */
  const can = said?.way === "new" || !!target;
  const overRow = target?.row;
  const overKey = target?.key;
  /** The copy asked for, as both the preview and Create send it. */
  const form = (name: string, edits: CloneForm["edits"], key?: number): CloneForm =>
    overRow !== undefined && overKey !== undefined ? { copy: row.index, name, edits, over: { row: overRow, key: overKey } } : { like, key, copy: row.index, name, edits };

  // The values typed for the copy, and the copy as the table would make it.
  const [extras, setExtras] = useState<Extra[]>([]);
  const touched = typed !== cloneName(name) || extras.length > 0;
  // Once the copy is sent, closing loses nothing: it is made, and said when it is (see `closed`).
  useEffect(() => onTouched?.(touched && !busy), [touched, busy, onTouched]);
  const [preview, setPreview] = useState<ClonePreview | null>(null);
  const [refusal, setRefusal] = useState<string | null>(null);
  const [reading, setReading] = useState(false);
  const fields = useMemo(() => extraFields(quickFields(view, row)), [view, row]);
  const typedFor = useMemo(() => extraEdits(extras, fields), [extras, fields]);

  // A weapon's, a shield's or an armour's copy: files of its own, as a model of its own in the lists the game reads
  // (the type's one, or one per body that wears the armour), whose tables are opened behind once a box is ticked. A
  // costume's rows go into the client's change list, so no table is opened for one.
  const looked = thing === "item" && archiveId !== undefined && can;
  const [offer, setOffer] = useState<LookOffer | { why: string } | null>(null);
  const [look, setLook] = useState<Look>(() => noLook(null));
  /** The lists' tables, once every one is open. */
  const [lookTables, setLookTables] = useState<number[] | null>(null);
  const [lookProblem, setLookProblem] = useState<string | null>(null);
  const lastOffer = useRef<LookOffer | null>(null);
  // The client's index as the change list has it now, else as it was opened: a look is asked for against it.
  const listSha = useChanges((s) => (archiveId === undefined ? undefined : s[archiveId]?.indexSha256));
  /** Counts the copies refused with a box ticked: the files and the icon are read again after each, as what was
   *  shown is stale. */
  const [again, setAgain] = useState(0);
  // Read again when the table changes (the original's model may be another one by then), when the client's files do
  // (a costume's numbers and a free ending are the change list's too) and after a refused copy. The ticks stay, and so does
  // a name that was typed; a name still as it was suggested follows the new suggestion.
  useEffect(() => {
    if (!looked) return;
    let live = true;
    api.tableCloneSkinOffer(tableId, [list], row.index).then(
      (o) => {
        if (!live) return;
        const before = lastOffer.current;
        lastOffer.current = o;
        setOffer(o);
        setLook((was) => followOffer(was, o, before));
      },
      (e: unknown) => live && setOffer({ why: errorMessage(e) }),
    );
    return () => void (live = false);
  }, [looked, tableId, list, row.index, view.tableRevision, listSha, again]);
  // A row whose model is in no list any more (its type or model was changed meanwhile) gets no files of its own:
  // the form says why in place of the boxes, and the copy shares the original's files.
  const wanted = lookWanted(look) && !(offer && "why" in offer);
  const costume = isCostume(offer);
  const listEntries = listsKey(offer);
  // The lists' tables as the store has them: one closed in its tab, they are opened again; one changed there, the
  // copy is asked anew.
  const lookRevision = useApp((s) => (lookTables === null ? null : lookTables.map((t) => s.tables[t]?.state.revision ?? "closed").join(",")));
  useEffect(() => {
    if (lookRevision?.includes("closed")) setLookTables(null);
  }, [lookRevision]);
  // Another row's lists, or other bodies' once the row's wearers changed: the tables open are not the ones asked for.
  useEffect(() => setLookTables(null), [listEntries]);
  useEffect(() => {
    setLookProblem(null);
    if (!wanted || listEntries === "" || archiveId === undefined || lookTables !== null) return;
    let live = true;
    const unshared = "Untick the boxes to make a copy that shares the original's files.";
    openLists(listEntries.split(",").map(Number), (entry) => openTableBehind(archiveId, entry), keepOpened).then(
      (opened) => {
        if (!live) return;
        const shut = shutList(opened);
        if (shut === null) setLookTables(opened.map((o) => o.info.tableId));
        else setLookProblem(`${shut} ${unshared}`);
      },
      (e: unknown) => live && setLookProblem(`${errorMessage(e)} ${unshared}`),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the tabs opened are kept by a ref
  }, [wanted, listEntries, archiveId, lookTables]);
  const skin = useMemo(
    () => skinOf(look, lookTables, archiveId === undefined ? null : seenOf(archiveId), undefined, costume),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `seenOf` reads the index that `listSha` names
    [look, lookTables, archiveId, listSha, costume],
  );
  /** A box is ticked and its lists are not open yet: what the copy would be cannot be asked. */
  const lookWaits = wanted && !skin;

  // An item's copy: an icon of its own, a free one of the original's sheet. Read again when the table changes (the
  // icons its rows draw may be others by then) or a change of the client's icon files does (a sheet may hold other
  // pictures: the client's index stays the same for those).
  const [iconOffer, setIconOffer] = useState<IconOffered>(null);
  const [ownIcon, setOwnIcon] = useState(false);
  const iconFiles = useIconChanges((s) => (archiveId === undefined ? "" : (s[archiveId] ?? "")));
  useEffect(() => {
    if (!looked) return;
    let live = true;
    api.tableCloneIconOffer(tableId, [list], row.index).then(
      (o) => live && setIconOffer(o),
      (e: unknown) => live && setIconOffer({ why: errorMessage(e) }),
    );
    return () => void (live = false);
  }, [looked, tableId, list, row.index, view.tableRevision, listSha, iconFiles, again]);
  const icon = useMemo(
    () => iconOf(ownIcon, iconOffer, archiveId === undefined ? null : seenOf(archiveId)),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `seenOf` reads the index that `listSha` names
    [ownIcon, iconOffer, archiveId, listSha],
  );
  /** Unticked where the row gets no icon of its own, the box goes: the keyboard goes on from the name. */
  const tickIcon = (on: boolean) => {
    setOwnIcon(on);
    if (!on && iconOffer && "why" in iconOffer) window.setTimeout(() => nameBox.current?.focus(), 0);
  };
  /** The box is ticked and this row gets no icon of its own: no copy is made that would share one unasked. */
  const iconStops = iconBlocked(ownIcon, iconOffer, icon);

  useEffect(() => {
    setPreview(null);
    setRefusal("why" in typedFor ? typedFor.why : null);
    if (can && !typed.trim() && !("why" in typedFor)) setRefusal("give the copy a name");
    if (!can || !typed.trim() || "why" in typedFor || lookWaits) return;
    let live = true;
    setReading(true);
    const timer = window.setTimeout(() => {
      api.tableClonePreview(tableId, [list], form(typed.trim(), typedFor.edits), seenAt(view), skin, icon).then(
        (p) => live && (setPreview(p), setReading(false)),
        (e: unknown) => live && (setRefusal(errorMessage(e)), setReading(false)),
      );
    }, PREVIEW_WAIT_MS);
    return () => {
      live = false;
      window.clearTimeout(timer);
      setReading(false);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the view is named by its revision
  }, [can, overRow, overKey, tableId, list, like, row.index, typed, typedFor, view.tableRevision, skin, icon, iconFiles, again, lookWaits, lookRevision]);

  // An item: where the original is, and where in each ticked place the copy would go.
  const [used, setUsed] = useState<Used | null>(null);
  const [usedProblem, setUsedProblem] = useState<string | null>(null);
  const [chosen, setChosen] = useState<ReadonlySet<number>>(new Set());
  const [lines, setLines] = useState<Record<number, FollowLine>>({});
  const [planning, setPlanning] = useState(false);
  // The tables that got a tab for the places' reads: one this form leaves unchanged is closed with it, or at once
  // when its read answers a form that is gone already.
  const opened = useRef(new Set<number>());
  const keepOpened = (ids: number[]) => ids.forEach((id) => (shownNow.current === false ? closeUnchanged(id) : opened.current.add(id)));
  const followed = thing === "item" && archiveId !== undefined && like !== undefined && can;
  useEffect(() => {
    if (!followed) return;
    let live = true;
    invoke<Used>("legacy_item_used", { id: archiveId, key: like }).then(
      (u) => live && setUsed(u),
      (e: unknown) => live && setUsedProblem(errorMessage(e)),
    );
    return () => void (live = false);
  }, [followed, archiveId, like]);
  const places = useMemo(() => (used ? follows(used) : null), [used]);
  const picked = useMemo(() => (places ?? []).filter((f) => chosen.has(f.at)), [places, chosen]);
  const copyKey = preview?.id;
  useEffect(() => {
    setLines({});
    if (!picked.length || copyKey === undefined || archiveId === undefined || like === undefined) return;
    let live = true;
    setPlanning(true);
    void planFollows(archiveId, picked, like, copyKey).then((p) => {
      keepOpened(p.opened);
      if (live) (setLines(p.lines), setPlanning(false));
    });
    return () => {
      live = false;
      setPlanning(false);
    };
  }, [picked, copyKey, archiveId, like]);

  // The form as it is (false once it is gone): a Create that waited for a read goes on only for the form it began with.
  const asked = JSON.stringify([typed, extras, overRow ?? null, [...chosen].sort(), row.index, view.tableRevision, look.texture && look.textureName, look.mesh && look.meshName, lookRevision]);
  const shownNow = useRef<string | false>(asked);
  // What a Create said of the form as it was is not said of what was typed or ticked since. A read that only follows
  // a refusal (the files and the icon are read again after one) leaves the message where it is.
  const edited = JSON.stringify([typed, extras, overRow ?? null, [...chosen].sort(), look, ownIcon]);
  useEffect(() => {
    if (can) setError(null);
  }, [edited, can]);
  useEffect(() => {
    shownNow.current = asked;
  });
  const closed = () => shownNow.current === false;
  useEffect(
    () => () => {
      shownNow.current = false;
      for (const id of opened.current) closeUnchanged(id);
    },
    [],
  );

  /** The copy with its typed values and its ticked places, read once more as they are now: all of it, or nothing.
   *  Null: the form was closed while the places were read, and nothing was made. */
  const clone = async (): Promise<number | null> => {
    if ("why" in typedFor) throw new Error(typedFor.why);
    if (!preview) throw new Error(refusal ?? "What the copy would be is still being read: try again in a moment.");
    const seen = seenAt(view);
    const planned = picked.length && archiveId !== undefined && like !== undefined ? await planFollows(archiveId, picked, like, preview.id) : { linked: [], lines: {}, opened: [] };
    keepOpened(planned.opened);
    // Nothing is written for a form that was closed or changed meanwhile.
    if (closed()) return null;
    if (shownNow.current !== asked) throw new Error("The form changed while its places were read: nothing was made. Create it again.");
    const cannot = picked.filter((f) => !planned.lines[f.at] || "why" in planned.lines[f.at]!).length;
    const moved = !sameLines(planned.lines, lines, picked);
    setLines(planned.lines);
    if (cannot) throw new Error(`${cannot === 1 ? "A ticked place" : `${cannot} ticked places`} cannot take the copy, as said there: untick ${cannot === 1 ? "it" : "them"} or make room first. Nothing was changed.`);
    if (moved) throw new Error("The places changed since they were shown: where the copy goes is said again above. Nothing was made yet: create it once that is right.");
    // The look is made as the preview showed it: another entry of the list by now refuses the copy.
    const own = wanted ? skinOf(look, lookTables, archiveId === undefined ? null : seenOf(archiveId), preview.skin?.entry, costume) : null;
    if (wanted && (!own || !preview.skin)) throw new Error("What the copy's own files would be is still being read: try again in a moment.");
    // So is the icon: another one free by now refuses the copy.
    const ownedIcon = iconOf(ownIcon, iconOffer, archiveId === undefined ? null : seenOf(archiveId), preview.icon);
    const stops = iconBlocked(ownIcon, iconOffer, ownedIcon);
    if (stops) throw new Error(`${stops} Nothing was changed.`);
    if (ownedIcon && !preview.icon) throw new Error("What the copy's own icon would be is still being read: try again in a moment.");
    const all = api.tableClone(tableId, [list], form(typed.trim(), typedFor.edits, preview.id), seen, planned.linked, own, ownedIcon);
    planned.linked.forEach((l) => void track(l.tableId, all).catch(() => undefined));
    own?.tables.forEach((t) => void track(t, all).catch(() => undefined));
    const made = await track(tableId, all);
    const { setTableState, toast } = useApp.getState();
    setTableState(tableId, made.state);
    made.linked.forEach((l) => setTableState(l.tableId, l.state));
    if (made.changes) keepChanges(made.changes);
    const tables = [...new Set(picked.map((f) => tableName(f.table.title)))];
    const also = picked.length ? ` and put into ${picked.length === 1 ? "1 place" : `${picked.length} places`} of ${tables.join(" and ")}, not saved yet` : "";
    const where = target ? `${target.key >> 8}:${target.key & 255}, over ${(target.name ?? "").trim() || "a row with no name"}` : idText(thing, preview.id);
    const files = own && preview.skin ? lookMade(look, preview.skin) : "";
    const drawn = ownedIcon && preview.icon ? iconMade(preview.icon) : "";
    toast("ok", `${typed.trim()} was made as ${where}${also}. One Undo takes ${picked.length || own || ownedIcon ? "all of it" : "it"} back.${files}${drawn}`);
    // The form was closed after the copy was sent: it is made and said, and the record shown stays the one shown.
    return closed() ? null : made.value;
  };
  const create = async () => {
    if (!said || said.way === "none" || busy) return;
    if (!typed.trim()) return setError("Give the copy a name.");
    setBusy(true);
    setError(null);
    try {
      const at = await clone();
      if (at !== null) onDone(at);
    } catch (e) {
      if (closed()) return useApp.getState().toast("error", `The copy was not made: ${errorMessage(e)}`, "message");
      setError(errorMessage(e));
      setBusy(false);
      if (ownIcon || wanted) setAgain((n) => n + 1);
      // The boxes were off while it ran, and the keyboard with them: it comes back to the name.
      window.setTimeout(() => nameBox.current?.focus(), 0);
    }
  };
  return (
    <form
      aria-label="Clone this record"
      className="mt-2 flex flex-col gap-1.5 rounded-sm border border-line-strong bg-bg-2 p-2 text-xs"
      onSubmit={(e) => (e.preventDefault(), void create())}
      onKeyDown={(e) => {
        // Escape closes this, not Quick edit; the record's own keys (Alt+arrows, Ctrl+Enter) are not for the copy's form.
        // Tab is the window's: it goes round the window's controls and never out of it (ui/focusTrap).
        if (e.key !== "Tab") e.stopPropagation();
        if (e.key === "Escape") onClose();
      }}
    >
      {/* While a Create runs, what it was asked for is not changed under it. */}
      <fieldset disabled={busy} className="contents">
        {!said && !error && <p className="text-text-1">Reading the next free number…</p>}
        {said?.way === "none" && <p className="text-text-1">{said.why}</p>}
        {said?.way === "new" && <p className="text-text-1">A copy of every value of this {thing}, as <span className="font-mono text-text-0">{said.id}</span>. {cloneWhere(thing)}</p>}
        {said?.way === "over" && target && (
          <>
            <p className="text-text-1">{OVER_WORDS}</p>
            <label className="flex items-center gap-2">
              <span className="w-36 shrink-0 text-text-1">Write it over</span>
              <select aria-label="The row the copy is written over" value={target.row} onChange={(e) => setOver(Number(e.target.value))} className={BOX}>
                {said.rows.map((s) => <option key={s.row} value={s.row}>{overWords(s)}</option>)}
              </select>
            </label>
          </>
        )}
        {said && said.way !== "none" && (
          <>
            <label className="flex items-center gap-2">
              <span className="w-36 shrink-0 text-text-1">The copy's name</span>
              <input ref={nameBox} autoFocus aria-label="The copy's name" value={typed} spellCheck={false} onChange={(e) => setTyped(e.target.value)} className={BOX} />
            </label>
            {can && (
              <>
                <CloneExtras fields={fields} extras={extras} onChange={setExtras} />
                <ClonePreviewTable thing={thing} columns={view.columns} preview={preview} reading={reading} over={target ? overWords(target) : undefined} />
                {looked && <CloneLook offer={offer} look={look} plan={wanted ? (preview?.skin ?? null) : null} opening={lookWaits && !lookProblem && !costume} problem={lookProblem} onChange={setLook} />}
                {looked && <CloneIcon offer={iconOffer} ticked={ownIcon} plan={icon ? (preview?.icon ?? null) : null} blocked={iconStops} stamp={`${listSha ?? ""}|${iconFiles}`} onChange={tickIcon} />}
                {refusal && <p role="alert" className="break-words text-err">The copy would be refused: {refusal}</p>}
                {followed && (
                  <CloneFollow
                    places={places}
                    chosen={chosen}
                    lines={lines}
                    others={used ? othersLine(used) : null}
                    unread={used?.unread.length ? `Not read, so what they hold is not known: ${used.unread.map((u) => `${tableName(u.title)} (${u.why})`).join("; ")}` : null}
                    problem={usedProblem}
                    reading={planning}
                    onChoose={(at, on) => setChosen((now) => new Set(on ? [...now, at] : [...now].filter((x) => x !== at)))}
                  />
                )}
              </>
            )}
            <p className="text-text-2">{SERVER_WORDS}</p>
          </>
        )}
      </fieldset>
      {error && <p role="alert" className="break-words text-err">{error}</p>}
      <div className="flex justify-end gap-1.5">
        <Button tone="ghost" onClick={onClose}>Cancel</Button>
        {/* The form's own button, so Enter in any of its boxes creates the copy. */}
        <Button type="submit" tone="primary" disabled={busy || !can || !!refusal || !preview || lookWaits || (wanted && !preview.skin) || (!!icon && !preview.icon) || !!iconStops || picked.some((f) => !lines[f.at])}>{target ? `Copy over ${target.key >> 8}:${target.key & 255}` : "Create the copy"}</Button>
      </div>
    </form>
  );
}
