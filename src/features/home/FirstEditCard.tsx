// "Your first edit": Home's card in its first state (Direction D v31 `FirstEdit13`, home13.jsx and home16.css). The
// reference tries a level on a sample item. Here the item is the first of the front client's own items that has a
// level (firstEdit.ts, guidedStart.ts): its name, its level beside the one to try, what that level would mean, and
// its model as the game data draws it. "Preview in editor" shows that item with the trial open on its level. Nothing
// is written from Home, and nothing in the client changes until an edit is made and saved.
import { lazy, Suspense, useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { ArrowRight, Boxes, Minus, Plus, ShieldCheck } from "lucide-react";
import type { FieldEdit } from "../../lib/api";
import { useHeld } from "../../lib/useKept";
import { useApp } from "../../stores/app";
import { AS_DRAWN } from "../record/stageDisplay";
import { cardSays, LEVEL_MOST, nudged, suggestedLevel } from "./firstEdit.ts";
import { beginGuided, itemsOf, offerOf, openedBefore, type Offer } from "./guidedStart";

const RecordStage = lazy(() => import("../record/RecordStage"));
const NO_EDITS: FieldEdit[] = [];
/** The reference leans its equipment by this much on the card, the point up and to the right (Direction D v31 `eye9`,
 *  roll .68 of its own model; here the view is rolled, so the other way). */
const AFLOAT = { display: AS_DRAWN, afloat: true, lean: 0.68 };

/** The item Home offers of client `archiveId` (null: no card is wanted): read once the client's item table is open
 *  behind Home, and again when that table changes. Null while it is read and where the client has none to offer. */
export function useOffer(archiveId: number | null): Offer | null {
  const [offer, setOffer] = useState<Offer | null>(null);
  const [tableId, setTableId] = useState<number | null>(null);
  const info = useApp((s) => (tableId === null ? undefined : s.tables[tableId]));
  useEffect(() => {
    setOffer(null);
    setTableId(null);
    if (archiveId === null) return;
    // Home is drawn anew whenever it comes to the front: the table it opened before is the one, and where that was
    // closed since, the card stays away and nothing is opened a second time.
    const before = openedBefore(archiveId);
    if (before !== undefined) return void (before !== null && setTableId(before));
    let live = true;
    // A client without an item table, or one that cannot be read, has no card: Home is as it is without one.
    itemsOf(archiveId).then((t) => live && t && setTableId(t.tableId), () => {});
    return () => void (live = false);
  }, [archiveId]);
  const revision = info?.state.revision;
  useEffect(() => {
    // Closed meanwhile: the card goes with its table, and Home does not open it a second time (`openedBefore`).
    if (!info) return setOffer(null);
    let live = true;
    offerOf(info).then((o) => live && setOffer(o), () => live && setOffer(null));
    return () => void (live = false);
  }, [info?.tableId, revision]); // eslint-disable-line react-hooks/exhaustive-deps
  return offer;
}

/** The level typed on the card, kept by Home so that its "Try an edit" button starts from it too. */
export function useLevel(offer: Offer | null): { text: string; set: (text: string) => void } {
  // Kept while the studio runs: Home is drawn anew when it comes back to the front, and what was typed is still there.
  const [typed, setTyped] = useHeld<{ of: string; text: string } | null>("home:first-level", null);
  const of = offer ? `${offer.tableId}:${offer.focus.key}:${offer.level}` : "";
  return { text: typed && typed.of === of ? typed.text : offer ? String(suggestedLevel(offer.level)) : "", set: (text) => setTyped({ of, text }) };
}

/** Starts the guided edit from the level typed; with a level that cannot be tried, the box takes the keyboard. */
export function previewFrom(offer: Offer, text: string, box: HTMLElement | null): void {
  const says = cardSays(text, offer.level);
  if (says.invalid || says.unchanged || says.value === null) return void box?.focus();
  void beginGuided(offer, says.value);
}

/** The id of the card's level box: Home's "Try an edit" button stands the keyboard on it. */
export const LEVEL_BOX = "home-first-level";

export function FirstEditCard({ offer, client, badge, text, onText }: { offer: Offer; client: string; badge: string | null; text: string; onText: (text: string) => void }) {
  const hint = useId();
  const box = useRef<HTMLInputElement>(null);
  const says = cardSays(text, offer.level);
  const blocked = says.invalid || says.unchanged;
  const nudge = (by: number) => says.value !== null && onText(String(nudged(says.value, by)));
  const preview = () => previewFrom(offer, text, box.current);
  const onKeyDown = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "Enter") (e.preventDefault(), preview());
    // Escape puts the item's own level back. The keyboard stays in the box (the reference lets go of it, which
    // leaves a keyboard user nowhere on the page), with the level selected once it is drawn.
    else if (e.key === "Escape") (e.stopPropagation(), onText(String(offer.level)), requestAnimationFrame(() => box.current?.select()));
    else if ((e.key === "ArrowUp" || e.key === "ArrowDown") && !says.invalid) (e.preventDefault(), nudge(e.key === "ArrowUp" ? 1 : -1));
  };
  return (
    <section className="home-hero home-first" aria-label="Your first edit" data-home-first>
      <Crest />
      {/* The item as the client's own data draws it: a picture here, turned and looked at on its own page. */}
      <div className="home-first-model" aria-hidden inert>
        <Suspense fallback={null}>
          <RecordStage key={`${offer.tableId}:${offer.index}`} tableId={offer.tableId} list={offer.list} index={offer.index} edits={NO_EDITS} own={false} revision={offer.revision} bare={AFLOAT} />
        </Suspense>
      </div>
      <div className="home-first-words">
        <p className="home-first-of"><Boxes size={15} aria-hidden /><span>{client}{badge ? ` · ${badge}` : ""}</span><i /><span>{offer.file}</span></p>
        <h2 title={offer.name}>{offer.name}</h2>
        <div className="home-first-value">
          <label htmlFor={LEVEL_BOX}>Required level</label>
          <b><span className="sr-only">now </span>{offer.level}</b>
          <ArrowRight size={15} aria-hidden />
          <span className="home-first-stepper">
            <button type="button" title="Try one level lower" aria-label="Decrease the level to try" aria-disabled={says.invalid || (says.value ?? 0) <= 0 || undefined} onClick={() => nudge(-1)}><Minus size={14} aria-hidden /></button>
            <input ref={box} id={LEVEL_BOX} type="text" inputMode="numeric" autoComplete="off" spellCheck={false} value={text} aria-describedby={hint} aria-invalid={says.invalid || undefined}
              onChange={(e) => onText(e.target.value)} onFocus={(e) => e.target.select()} onKeyDown={onKeyDown} />
            <button type="button" title="Try one level higher" aria-label="Increase the level to try" aria-disabled={says.invalid || (says.value ?? LEVEL_MOST) >= LEVEL_MOST || undefined} onClick={() => nudge(1)}><Plus size={14} aria-hidden /></button>
          </span>
        </div>
        <p id={hint} aria-live="polite" className="home-first-hint" data-invalid={says.invalid || undefined}>{says.hint}</p>
        <button type="button" className="home-button studio-main home-first-go" aria-disabled={blocked || undefined} title={blocked ? says.hint : `Open ${offer.name} with level ${says.value} to try: nothing is written until you make the edit`} onClick={preview}>
          Preview in editor<ArrowRight size={15} aria-hidden />
        </button>
        <p className="home-first-safe"><ShieldCheck size={15} aria-hidden />Nothing is written from here · Your files stay untouched</p>
      </div>
    </section>
  );
}

const SIDES = [-1, 1], PLUMES = [0, 1, 2, 3, 4];
/** The card's crest (v31 `Crest13`): fine silver lines behind the model, in the card's own ink. */
function Crest() {
  const id = useId().replace(/:/g, "");
  const silver = `url(#silver${id})`;
  return (
    <svg aria-hidden className="home-first-crest" fill="none" viewBox="-270 -180 540 360" preserveAspectRatio="xMidYMid meet">
      <defs>
        <linearGradient id={`silver${id}`} x1="0" y1="0" x2="1" y2=".84">
          <stop stopColor="currentColor" stopOpacity=".1" /><stop offset=".23" stopColor="currentColor" stopOpacity=".94" /><stop offset=".48" stopColor="var(--color-gold)" stopOpacity=".46" /><stop offset=".85" stopColor="currentColor" stopOpacity=".85" /><stop offset="1" stopColor="currentColor" stopOpacity="0" />
        </linearGradient>
        <path id={`plume${id}`} d="M107 74Q149 63 191 -32Q201 -52 208 -89Q179 -18 139 -4L145 -22Q131 40 107 74Z" />
        <path id={`cut${id}`} d="M109 73Q157 34 195 -52M142 23L145 11 165 -4" />
        <path id={`glass${id}`} d="M0 -15L6 -2 0 15 -6 -2ZM0 -15V15M-6 -2H6" />
      </defs>
      <g stroke={silver} strokeWidth=".85">
        <circle r="129" /><circle r="134" strokeDasharray="1 5" /><path d="M-109 -79L0 -152 109 -79M-109 79L0 152 109 79" />
        {SIDES.map((side) => (
          <g key={side} transform={`scale(${side} 1)`}>
            {PLUMES.map((i) => (
              <g key={i} transform={`rotate(${i * 10 - 20}) scale(${1 - i * 0.019})`}>
                <use href={`#plume${id}`} stroke="currentColor" strokeOpacity=".47" fill={silver} fillOpacity={0.45 - 0.07 * i} />
                <use href={`#cut${id}`} stroke="currentColor" strokeOpacity=".7" />
              </g>
            ))}
            <path d="M18 -134Q119 -129 127 -35L156 -95 144 -83 144 -110 131 -78Q92 -145 18 -134Z" fill={silver} fillOpacity=".32" />
            <path d="M135 -22C162 -69 217 -79 226 -133M143 -12Q215 -42 247 -111M137 46Q179 63 199 33" />
            <path d="M12 143Q104 127 146 76L141 94Q93 135 12 143Z" fill={silver} fillOpacity=".62" />
            <use href={`#glass${id}`} transform="translate(119 94) rotate(-40) scale(.7)" />
            <path d="M143 0H239M219 -5L226 0 219 5 212 0Z" />
          </g>
        ))}
        <use href={`#glass${id}`} y="148" fill={silver} /><use href={`#glass${id}`} y="-148" fill={silver} />
      </g>
    </svg>
  );
}
