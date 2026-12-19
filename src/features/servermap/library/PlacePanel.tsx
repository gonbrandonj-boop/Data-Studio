// The Place panel of a map's 3D view (the map tab's and the .wld page's): the client's art by kind, searched, with
// "on this map" and "in N maps" (counted over every map of the client once, legacy_art.rs), small pictures of the models
// drawn when shown, and each item placed by a drag into the view, or chosen and then a click on the ground. Loaded
// when the view is; its lists when it opens. In the workspace's dock (`dock`) it is three panels, each always open and
// filling its box: the whole library, what this map uses already, and what the user starred (workspace/favorites.ts).

import { useEffect, useMemo, useRef, useState } from "react";
import { Boxes, Star } from "lucide-react";
import { errorMessage } from "../../../lib/api";
import { libraryApi, type ArtUse, type Sequences } from "../../../lib/legacy/libraryApi";
import { formatCount } from "../../../lib/format";
import { Button, cx, IconButton, Switch } from "../../../components/ui/primitives";
import { favoriteKey, starredIn, starToggled, useFavorites } from "../../workspace/favorites";
import { DRAG_TYPE, endDrag, startDrag, usePlace, type PlaceArgs } from "./usePlace";
import { kindFiles } from "./kindFiles";
import { fileItems, filtered, KINDS, mapsWords, namesHere, sequenceItems, type Item, type Kind } from "./library";
import { THUMB, thumbnail } from "./thumbs";

/** The most items listed at once; a search finds the others. */
const SHOWN = 200;

export interface PlacePanelProps extends Omit<PlaceArgs, "say"> {
  archiveId: number;
  /** The map's `.wld` entry. */
  entry: number;
  say: (words: string) => void;
  /** In the workspace's dock: no button of its own, always open, filling the box it is in. "all": the whole library;
   *  "here": only what this map uses already; "favorites": only what the user starred. */
  dock?: Dock;
}

type Dock = "all" | "here" | "favorites";
/** What each panel is called to a screen reader, and its list after the kind's name. */
const NAMES: Record<Dock, readonly [string, string]> = {
  all: ["Place from the library", "in the client"],
  here: ["Place from what this map uses", "on this map"],
  favorites: ["Place from your favorites", "in your favorites"],
};

/** A model's picture, drawn once it is shown. */
function Thumb({ archiveId, entry }: { archiveId: number; entry: number | null }) {
  const ref = useRef<HTMLDivElement>(null);
  const [url, setUrl] = useState<string | null | undefined>(undefined);
  useEffect(() => {
    const box = ref.current;
    if (!box || entry === null) return;
    let live = true;
    const seen = new IntersectionObserver((at) => {
      if (!at.some((a) => a.isIntersecting)) return;
      seen.disconnect();
      void thumbnail(archiveId, entry).then((u) => live && setUrl(u));
    });
    seen.observe(box);
    return () => ((live = false), seen.disconnect());
  }, [archiveId, entry]);
  return (
    <div ref={ref} aria-hidden className="grid shrink-0 place-items-center overflow-hidden rounded-xs border border-line bg-bg-3 text-2xs text-text-3" style={{ width: THUMB / 2 + 8, height: THUMB / 2 + 8 }}>
      {url ? <img src={url} alt="" width={THUMB / 2 + 6} height={THUMB / 2 + 6} draggable={false} /> : url === null ? "—" : null}
    </div>
  );
}

export default function PlacePanel(p: PlacePanelProps) {
  const docked = p.dock !== undefined;
  const [opened, setOpen] = useState(false);
  const open = docked || opened;
  const stars = useFavorites();
  const starred = useMemo(() => new Set(stars), [stars]);
  // The favorites open on a kind that has some.
  const [kindId, setKind] = useState(() => (p.dock === "favorites" ? KINDS.find((k) => starredIn(stars, k.id) > 0)?.id : undefined) ?? KINDS[0]!.id);
  const kind = KINDS.find((k) => k.id === kindId) ?? KINDS[0]!;
  const [text, setText] = useState(""), [here, setHere] = useState(false), [least, setLeast] = useState(0);
  const [files, setFiles] = useState<{ name: string; entry: number }[] | null | undefined>(undefined);
  const [use, setUse] = useState<ArtUse | null>(null), [useProblem, setUseProblem] = useState<string | null>(null);
  const [sequences, setSequences] = useState<Sequences | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const { archiveId, entry } = p;
  const place = usePlace(p);
  const { arm } = place;

  useEffect(() => {
    if (!open || use) return;
    let live = true;
    libraryApi.use(archiveId).then((u) => live && setUse(u), (e: unknown) => live && setUseProblem(`The maps that use each file cannot be counted: ${errorMessage(e)}`));
    return () => void (live = false);
  }, [open, use, archiveId]);
  useEffect(() => {
    if (!open) return;
    let live = true;
    setProblem(null);
    if (kind.source === "sequences") {
      setFiles(undefined);
      libraryApi.sequences(archiveId, entry).then((s) => live && setSequences(s), (e: unknown) => live && setProblem(errorMessage(e)));
    } else {
      setFiles(undefined);
      kindFiles(archiveId, kind).then((f) => live && setFiles(f), (e: unknown) => live && setProblem(errorMessage(e)));
    }
    return () => void (live = false);
  }, [open, kind, archiveId, entry]);
  // Closed, nothing stays chosen.
  useEffect(() => void (open || arm(null)), [open, arm]);

  const items = useMemo(() => {
    if (!p.doc) return [];
    const inMap = namesHere(p.doc, kind);
    if (kind.source === "sequences") return sequenceItems(sequences?.names ?? [], inMap);
    return fileItems(files ?? [], inMap, use?.lists[kind.list]);
  }, [p.doc, kind, files, sequences, use]);
  const shown = useMemo(
    () => filtered(p.dock === "favorites" ? items.filter((i) => starred.has(favoriteKey(kind.id, i.name))) : items, { text, here: here || p.dock === "here", least }),
    [items, text, here, least, p.dock, starred, kind],
  );
  const missing = kind.source === "sequences" ? sequences?.problem : files === null ? `This client has no ${kind.folder} folder.` : null;
  const reading = !p.doc || (!problem && (kind.source === "sequences" ? sequences === null : files === undefined));
  // A docked panel with nothing to list says why.
  const none = reading
    ? null
    : p.dock === "here"
      ? items.some((i) => i.here) ? null : `This map uses nothing under ${kind.label} yet.`
      : p.dock !== "favorites" || shown.length > 0
        ? null
        : starredIn(stars, kind.id) === 0
          ? `Nothing under ${kind.label} is a favorite yet: the star beside an item in the library keeps it here.`
          : `None of your favorites under ${kind.label} is listed: this client does not have them, or the search and filters leave them out.`;
  const star = (i: Item) => {
    const said = starToggled(favoriteKey(kind.id, i.name));
    if (said) p.say(said);
  };
  const [name, listed] = NAMES[p.dock ?? "all"];

  const count = (
    <p role="status" className={cx("text-2xs text-text-2", docked && "ml-auto shrink-0")}>
      {files === undefined && kind.source !== "sequences" && !problem ? "Reading the client's folder…" : `${formatCount(shown.length)} of ${formatCount(items.length)}${shown.length > SHOWN ? `; the first ${SHOWN} are listed, search for the others` : ""}`}
    </p>
  );
  const body = open && (
    <div role="group" aria-label={name} className={docked ? "flex h-full min-h-0 w-full flex-col gap-1.5 p-2 text-xs text-text-1" : "flex max-h-[60vh] w-[22rem] flex-col gap-2 rounded-md border border-line bg-bg-0/95 p-2 text-xs text-text-1"}>
      {/* Docked, the box is wide and low: the controls are one line, and the count is at its end. */}
      <div className={docked ? "flex flex-wrap items-center gap-x-3 gap-y-1" : "contents"}>
        <label className="flex items-center gap-2">
          <span className="shrink-0">Kind</span>
          <select aria-label="Kind" value={kind.id} onChange={(e) => (setKind(e.target.value), arm(null))} className="h-6 min-w-0 flex-1 rounded-sm border border-line bg-bg-0 px-1 text-xs">
            {KINDS.map((k) => (
              <option key={k.id} value={k.id}>{p.dock === "favorites" ? `${k.label} (${starredIn(stars, k.id)})` : k.label}</option>
            ))}
          </select>
        </label>
        <input aria-label="Search the library" placeholder="Search" value={text} onChange={(e) => setText(e.target.value)} className={cx("h-6 rounded-sm border border-line bg-bg-0 px-1.5 text-xs", docked && "min-w-32 flex-1")} />
        {(p.dock !== "here" || kind.source !== "sequences") && (
          <div className="flex flex-wrap items-center gap-3">
            {p.dock !== "here" && <Switch on={here} onChange={setHere} title="Only what this map uses already">On this map</Switch>}
            {kind.source !== "sequences" && (
              <label className="flex items-center gap-1" title={use ? `Counted over the client's ${formatCount(use.maps)} maps` : "Counting the client's maps…"}>
                In at least
                <input type="number" min={0} max={999} value={least} onChange={(e) => setLeast(Math.max(0, Math.floor(Number(e.target.value) || 0)))} aria-label="In at least this many maps" className="h-6 w-12 rounded-sm border border-line bg-bg-0 px-1 text-xs tabular" />
                maps
              </label>
            )}
          </div>
        )}
        {docked && count}
      </div>
      {kind.note && <p title={docked ? kind.note : undefined} className={cx("text-2xs text-text-2", docked && "shrink-0 truncate")}>{kind.note}</p>}
      {kind.source === "sequences" && sequences?.file && <p className="text-2xs text-text-2">The sequences of Effect\{sequences.file}, the map's effect file.</p>}
      {place.armed && (
        <p role="status" className="rounded-xs bg-gold/15 px-1.5 py-1 text-text-0">
          Click the ground to place {place.armed.item.label} (Shift keeps it chosen; Esc lets it go).
        </p>
      )}
      {(problem || missing || useProblem) && <p role="note" className="text-warn">{problem ?? missing ?? useProblem}</p>}
      {none && <p className="text-text-2">{none}</p>}
      <ul aria-label={`${kind.label} ${listed}`} className={cx("min-h-0 flex-1 overflow-y-auto", docked && "grid grid-cols-[repeat(auto-fill,minmax(15rem,1fr))] content-start gap-x-3")}>
        {shown.slice(0, SHOWN).map((i) => (
          <ItemRow
            key={i.name} archiveId={archiveId} kind={kind} item={i} dock={p.dock} chosen={place.armed?.item.name === i.name} onChoose={() => arm(place.armed?.item.name === i.name ? null : { kind, item: i })}
            starred={starred.has(favoriteKey(kind.id, i.name))} onStar={() => star(i)}
          />
        ))}
      </ul>
      {!docked && count}
    </div>
  );
  if (docked) return body;
  return (
    <div className="flex max-w-md flex-col gap-1.5">
      <Button icon={Boxes} aria-pressed={open} onClick={() => setOpen(!open)} title="The client's buildings, trees, objects, effects, music and sounds: drag one into the view, or choose one and click the ground">
        Place
      </Button>
      {body}
    </div>
  );
}

function ItemRow({ archiveId, kind, item, dock, chosen, onChoose, starred, onStar }: { archiveId: number; kind: Kind; item: Item; dock: Dock | undefined; chosen: boolean; onChoose: () => void; starred: boolean; onStar: () => void }) {
  const maps = mapsWords(item.maps);
  return (
    <li className="flex min-w-0 items-center gap-0.5">
      <button
        type="button"
        draggable
        aria-pressed={chosen}
        title={`${item.label}: drag it into the view, or click here and then the ground`}
        onClick={onChoose}
        onDragStart={(e) => (e.dataTransfer.setData(DRAG_TYPE, item.name), (e.dataTransfer.effectAllowed = "copy"), startDrag(kind, item))}
        onDragEnd={endDrag}
        className={cx("flex min-w-0 flex-1 items-center gap-2 rounded-xs px-1 py-0.5 text-left hover:bg-bg-3", chosen && "bg-gold/20")}
      >
        {kind.source === "models" && <Thumb archiveId={archiveId} entry={item.entry} />}
        {/* Docked, an item is a tile: its name over what is known of it. In the "here" panel every item is on this map. */}
        <span className={dock ? "flex min-w-0 flex-1 flex-col" : "contents"}>
          <span className="min-w-0 flex-1 truncate">{item.label}</span>
          <span className={cx("shrink-0 text-2xs text-text-2", dock && "truncate")}>{[item.here && dock !== "here" ? "on this map" : null, maps].filter(Boolean).join(" · ")}</span>
        </span>
      </button>
      {/* Beside the item, not in it: a button holds no button. */}
      <IconButton icon={Star} label={starred ? `Remove ${item.label} from favorites` : `Add ${item.label} to favorites`} aria-pressed={starred} onClick={onStar} className={cx("h-6! w-6! shrink-0", starred && "text-gold! [&>svg]:fill-current")} />
    </li>
  );
}
