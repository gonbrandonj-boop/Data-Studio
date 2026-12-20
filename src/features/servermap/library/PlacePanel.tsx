// The Place panel of a map's 3D view (the map tab's and the .wld page's): the client's art by kind, searched, with
// "on this map" and "in N maps" (counted over every map of the client once, legacy_art.rs), small pictures of the models
// drawn when shown, and each item placed by a drag into the view, or chosen and then a click on the ground. Loaded
// when the view is; its lists when it opens. In the workspace's dock (`dock`) it is three panels, each always open and
// filling its box: the whole library, what this map uses already, what the user starred (workspace/favorites.ts) and
// what was placed last (workspace/recents.ts). Docked it is the Content Browser: a grid of pictures or a list, the
// folders below the kind's folder to walk, the kind's figures, and a preview of the item last clicked.

import { lazy, Suspense, useEffect, useMemo, useState } from "react";
import { BarChart3, Boxes, Eye, FileWarning, Folder, LayoutGrid, List, Upload } from "lucide-react";
import { errorMessage } from "../../../lib/api";
import { libraryApi, type ArtUse, type Sequences } from "../../../lib/legacy/libraryApi";
import { formatCount } from "../../../lib/format";
import { held as heldNow } from "../../../lib/held";
import { useHeld } from "../../../lib/useKept";
import { Button, cx, IconButton, Switch } from "../../../components/ui/primitives";
import { favoriteKey, starredIn, starToggled, useFavorites } from "../../workspace/favorites";
import { recentOf, useRecents } from "../../workspace/recents";
import { usePlace, type PlaceArgs } from "./usePlace";
import { importedBeside, noteImported } from "./imported";
import { forgetFiles, kindFiles } from "./kindFiles";
import { crumbs, foldersBelow, inFolder, leafOf, rowsHere, statsOf, VIEW_KEY, viewKept, viewOf, type View } from "./browse";
import { fileItems, filtered, KINDS, namesHere, sequenceItems, type Item } from "./library";
import type { MapRef } from "../../../lib/legacy/worldApi";
import { IMPORT_LISTS, importedWords, pickAndImport } from "../stamps/importModel";
import { ItemSide, type MapActs } from "./ItemSide";
import { ItemTile } from "./ItemTile";

const MissingReport = lazy(() => import("./MissingReport"));

/** The most items listed at once; a search finds the others. */
const SHOWN = 200;

export interface PlacePanelProps extends Omit<PlaceArgs, "say"> {
  archiveId: number;
  /** The map's `.wld` entry. */
  entry: number;
  say: (words: string) => void;
  /** In the workspace's dock: no button of its own, always open, filling the box it is in. "all": the whole library;
   *  "here": only what this map uses already; "favorites": only what the user starred; "recent": what was placed
   *  last, the newest first. */
  dock?: Dock;
  /** The page's hands on the map: with them the docked panel finds an item's rows and replaces rows with it. */
  acts?: MapActs;
  /** The map, in words, for the missing-dependency report. */
  title?: string;
  /** The map and its client, for a model of the user's own imported into the client (stamps/importModel.ts). */
  map?: MapRef;
}

type Dock = "all" | "here" | "favorites" | "recent";
/** What each panel is called to a screen reader, and its list after the kind's name. */
const NAMES: Record<Dock, readonly [string, string]> = {
  all: ["Place from the library", "in the client"],
  here: ["Place from what this map uses", "on this map"],
  favorites: ["Place from your favorites", "in your favorites"],
  recent: ["Place from what you placed last", "placed last"],
};
const CHIP = "flex h-5.5 shrink-0 items-center gap-1 rounded-xs border border-line px-1.5 text-2xs text-text-1 hover:bg-bg-3";

/** The view a panel was left in (the browser's store; a grid when none is kept). */
function useView(panel: string): [View, (v: View) => void] {
  const [view, setView] = useState<View>(() => {
    try {
      return viewOf(localStorage.getItem(VIEW_KEY), panel);
    } catch {
      return "grid";
    }
  });
  return [view, (v) => {
    setView(v);
    try {
      localStorage.setItem(VIEW_KEY, viewKept(localStorage.getItem(VIEW_KEY), panel, v));
    } catch {
      // Held until the panel closes only.
    }
  }];
}

export default function PlacePanel(p: PlacePanelProps) {
  const docked = p.dock !== undefined;
  const [opened, setOpen] = useState(false);
  const open = docked || opened;
  const stars = useFavorites(), recents = useRecents();
  const starred = useMemo(() => new Set(stars), [stars]);
  // The favorites and the ones placed last open on a kind that has some.
  // A save reads the map again and the panel is built anew: what it showed is held by the map and the dock.
  const held = `library:${p.archiveId}:${p.entry}:${p.dock ?? "panel"}`;
  const [kindId, setKind] = useHeld(
    `${held}:kind`,
    (p.dock === "favorites" ? KINDS.find((k) => starredIn(stars, k.id) > 0)?.id : p.dock === "recent" ? KINDS.find((k) => recentOf(recents, k.id).length > 0)?.id : undefined) ?? KINDS[0]!.id,
  );
  const [view, setView] = useView(p.dock ?? "panel");
  /** The folder walked to below the kind's own; null: every folder at once. */
  const [at, setAt] = useHeld<string | null>(`${held}:at`, null);
  const [figures, setFigures] = useHeld(`${held}:figures`, false), [previewing, setPreviewing] = useHeld(`${held}:side`, true), [report, setReport] = useHeld(`${held}:report`, false);
  /** How many more items than the first `SHOWN` are listed. */
  const [more, setMore] = useHeld(`${held}:more`, 0);
  const [seenName, setSeenName] = useHeld<string | null>(`${held}:seen`, null);
  const kind = KINDS.find((k) => k.id === kindId) ?? KINDS[0]!;
  const [text, setText] = useHeld(`${held}:text`, ""), [here, setHere] = useHeld(`${held}:here`, false), [least, setLeast] = useHeld(`${held}:least`, 0);
  const [files, setFiles] = useState<{ name: string; entry: number }[] | null | undefined>(undefined);
  const [use, setUse] = useState<ArtUse | null>(null), [useProblem, setUseProblem] = useState<string | null>(null);
  const [sequences, setSequences] = useState<Sequences | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const { archiveId, entry } = p;
  /** Counts the models imported here, so the list is read again after one. */
  const [imports, setImports] = useState(0);
  /** The placement list a model can be imported for with this kind; null: none. */
  const importList = /^place\d$/.test(kind.list) && Number(kind.list.slice(5)) < IMPORT_LISTS ? Number(kind.list.slice(5)) : null;
  const importModel = async () => {
    if (!p.map || importList === null) return;
    try {
      const made = await pickAndImport(p.map, importList);
      if (!made) return;
      (noteImported(archiveId, kind.id, made.name), forgetFiles(archiveId, kind));
      setImports((n) => n + 1);
      // Shown at once: the folder, the search and the side are its own. The change list's new file has the page read
      // the map again and build this panel anew, so what it shows is held first (lib/held.ts), then set.
      const shown: [string, unknown, (v: never) => void][] = [["at", null, setAt], ["text", made.name, setText], ["here", false, setHere], ["least", 0, setLeast], ["seen", made.name, setSeenName]];
      for (const [key, value, set] of shown) (heldNow.set(`${held}:${key}`, value), set(value as never));
      p.say(`${importedWords(made)}. Click it, then the ground, to place it`);
    } catch (e) {
      p.say(errorMessage(e));
    }
  };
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
  }, [open, kind, archiveId, entry, imports]);
  // Closed, nothing stays chosen.
  useEffect(() => void (open || arm(null)), [open, arm]);

  const items = useMemo(() => {
    if (!p.doc) return [];
    const inMap = namesHere(p.doc, kind);
    if (kind.source === "sequences") return sequenceItems(sequences?.names ?? [], inMap);
    // A model imported in this run is in the client's change list: it is listed, and placed by its name.
    const beside = importedBeside(archiveId, kind.id, files ?? []).map((name) => ({ name, label: name, entry: null, here: inMap.has(name.toLowerCase()), maps: 0 }));
    return [...fileItems(files ?? [], inMap, use?.lists[kind.list]), ...beside];
  }, [p.doc, kind, files, sequences, use, archiveId, imports]);
  /** The item last clicked: what the side shows, as the lists have it now. */
  const seen = useMemo(() => (seenName === null ? null : (items.find((i) => i.name === seenName) ?? null)), [items, seenName]);
  const lately = useMemo(() => recentOf(recents, kind.id), [recents, kind]);
  const shown = useMemo(() => {
    const mine = p.dock === "favorites" ? items.filter((i) => starred.has(favoriteKey(kind.id, i.name))) : p.dock === "recent" ? items.filter((i) => lately.includes(i.name.toLowerCase())) : items;
    const left = filtered(inFolder(mine, at), { text, here: here || p.dock === "here", least });
    // What was placed last is read from the newest; the others from the most used.
    return p.dock === "recent" ? left.sort((a, b) => lately.indexOf(a.name.toLowerCase()) - lately.indexOf(b.name.toLowerCase())) : left;
  }, [items, text, here, least, p.dock, starred, kind, at, lately]);
  const counts = useMemo(() => (p.doc ? rowsHere(p.doc, kind) : new Map<string, number>()), [p.doc, kind]);
  const stats = useMemo(() => (figures ? statsOf(items, counts) : null), [figures, items, counts]);
  const below = useMemo(() => (kind.folder ? foldersBelow(items, at ?? "") : []), [kind, items, at]);
  const walked = kind.folder !== null;
  const missing = kind.source === "sequences" ? sequences?.problem : files === null ? `This client has no ${kind.folder} folder.` : null;
  const reading = !p.doc || (!problem && (kind.source === "sequences" ? sequences === null : files === undefined));
  // A docked panel with nothing to list says why.
  const none = reading
    ? null
    : p.dock === "here"
      ? items.some((i) => i.here) ? null : `This map uses nothing under ${kind.label} yet.`
      : p.dock === "recent"
        ? shown.length > 0 ? null : lately.length === 0 ? `Nothing under ${kind.label} was placed yet: what you place from any panel is listed here, the newest first.` : `None of what you placed last under ${kind.label} is listed: this client does not have it, or the search and filters leave it out.`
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
      {files === undefined && kind.source !== "sequences" && !problem ? "Reading the client's folder…" : `${formatCount(shown.length)} of ${formatCount(items.length)}${shown.length > SHOWN + more ? `; the first ${formatCount(SHOWN + more)} are listed` : ""}`}
    </p>
  );
  const main = open && (
    <div role="group" aria-label={name} className={docked ? "flex h-full min-h-0 min-w-0 flex-1 flex-col gap-1.5 text-xs text-text-1" : "flex max-h-[60vh] w-[22rem] flex-col gap-2 rounded-md border border-line bg-bg-0/95 p-2 text-xs text-text-1"}>
      {/* Docked, the box is wide and low: the controls are one line, and the count is at its end. */}
      <div className={docked ? "flex flex-wrap items-center gap-x-3 gap-y-1" : "contents"}>
        <label className="flex items-center gap-2">
          <span className="shrink-0">Category</span>
          <select aria-label="Category" value={kind.id} onChange={(e) => (setKind(e.target.value), setAt(null), setSeenName(null), setMore(0), arm(null))} className="h-6 min-w-0 flex-1 rounded-sm border border-line bg-bg-0 px-1 text-xs">
            {KINDS.map((k) => (
              <option key={k.id} value={k.id}>{p.dock === "favorites" ? `${k.label} (${starredIn(stars, k.id)})` : p.dock === "recent" ? `${k.label} (${recentOf(recents, k.id).length})` : k.label}</option>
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
        {docked && (
          <div className="flex items-center gap-0.5" role="group" aria-label="How the items are shown">
            <IconButton icon={LayoutGrid} label="Show pictures in a grid" aria-pressed={view === "grid"} onClick={() => setView("grid")} className={cx("h-6! w-6!", view === "grid" && "text-gold!")} />
            <IconButton icon={List} label="Show a list with what is known of each" aria-pressed={view === "list"} onClick={() => setView("list")} className={cx("h-6! w-6!", view === "list" && "text-gold!")} />
            <IconButton icon={BarChart3} label="The figures of this category: how much of it this map and the client's maps use" aria-pressed={figures} onClick={() => setFigures(!figures)} className={cx("h-6! w-6!", figures && "text-gold!")} />
            <IconButton icon={Eye} label="The side for the item last clicked: its preview, the rows and maps that name it, and replacing with it" aria-pressed={previewing} onClick={() => setPreviewing(!previewing)} className={cx("h-6! w-6!", previewing && "text-gold!")} />
            {p.map && importList !== null && <IconButton icon={Upload} label={`Import a .glb or an .obj of your own as one of the ${kind.label.toLowerCase()}: it goes into the client's change list and is listed here`} onClick={() => void importModel()} className="h-6! w-6!" />}
            {p.doc && <IconButton icon={FileWarning} label="The missing-dependency report: what this map names that the client does not have" aria-pressed={report} onClick={() => setReport(!report)} className={cx("h-6! w-6!", report && "text-gold!")} />}
          </div>
        )}
        {docked && count}
      </div>
      {docked && walked && (
        <nav aria-label="Folders" className="flex shrink-0 flex-wrap items-center gap-1">
          <button type="button" aria-pressed={at === null} onClick={() => setAt(null)} className={cx(CHIP, at === null && "border-gold/70 text-text-0")} title="The items of every folder below this category's, together">Every folder</button>
          {crumbs(kind.folder ?? "", at ?? "").map((c, n, all) => (
            <button key={c.path} type="button" aria-current={at !== null && n === all.length - 1 ? "location" : undefined} onClick={() => setAt(c.path)} className={cx(CHIP, at !== null && n === all.length - 1 && "border-gold/70 text-text-0")} title={`The items in ${c.path ? `${kind.folder}\\${c.path}` : kind.folder} itself`}>
              {n > 0 && <span aria-hidden className="text-text-3">›</span>}
              {c.name}
            </button>
          ))}
          {below.map((f) => (
            <button key={f.path} type="button" onClick={() => setAt(f.path)} className={CHIP} title={`Open ${f.path}: ${formatCount(f.count)} in it and below`}>
              <Folder aria-hidden className="size-3 text-text-2" />
              {f.name}
              <span className="text-text-3 tabular">{formatCount(f.count)}</span>
            </button>
          ))}
        </nav>
      )}
      {stats && (
        <section aria-label={`Figures of ${kind.label}`} className="shrink-0 rounded-xs border border-line bg-bg-1 px-2 py-1 text-2xs text-text-1">
          <p>
            {formatCount(stats.files)} in the client · {formatCount(stats.here)} on this map, in {formatCount(stats.rows)} {stats.rows === 1 ? "row" : "rows"}
            {stats.unused !== null && <> · {formatCount(stats.unused)} in no map of the client</>}
            {stats.strays > 0 && <span className="text-warn"> · {formatCount(stats.strays)} {stats.strays === 1 ? "row names" : "rows name"} something the client does not have</span>}
          </p>
          {stats.top.length > 0 && (
            <p className="text-text-2">
              Most placed on this map: {stats.top.map(([label, n]) => `${leafOf(label)} (${formatCount(n)})`).join(", ")}
            </p>
          )}
        </section>
      )}
      {kind.note && <p title={docked ? kind.note : undefined} className={cx("text-2xs text-text-2", docked && "shrink-0 truncate")}>{kind.note}</p>}
      {kind.source === "sequences" && sequences?.file && <p className="text-2xs text-text-2">The sequences of Effect\{sequences.file}, the map's effect file.</p>}
      {place.armed && (
        <p role="status" className="rounded-xs bg-gold/15 px-1.5 py-1 text-text-0">
          Click the ground to place {place.armed.item.label} (Shift keeps it chosen; Esc lets it go).
        </p>
      )}
      {(problem || missing || useProblem) && <p role="note" className="text-warn">{problem ?? missing ?? useProblem}</p>}
      {none && <p className="text-text-2">{none}</p>}
      {docked && report && p.doc ? (
        <Suspense fallback={<p className="text-2xs text-text-2">Loading the report…</p>}>
          <MissingReport archiveId={archiveId} entry={p.entry} doc={p.doc} title={p.title ?? "This map"} take={p.acts?.take} say={p.say} />
        </Suspense>
      ) : (
        <ul aria-label={`${kind.label} ${listed}`} className={cx("min-h-0 flex-1 overflow-y-auto", docked && view === "grid" && "grid grid-cols-[repeat(auto-fill,minmax(5.75rem,1fr))] content-start gap-1", docked && view === "list" && "flex flex-col")}>
          {shown.slice(0, SHOWN + more).map((i) => (
            <ItemTile
              key={i.name} archiveId={archiveId} kind={kind} item={i} view={docked ? view : "narrow"} rows={counts.get(i.name.toLowerCase()) ?? 0} seen={docked && seen?.name === i.name}
              chosen={place.armed?.item.name === i.name} onChoose={() => (setSeenName(i.name), arm(place.armed?.item.name === i.name ? null : { kind, item: i }))}
              starred={starred.has(favoriteKey(kind.id, i.name))} onStar={() => star(i)}
            />
          ))}
          {shown.length > SHOWN + more && (
            <li className="col-span-full py-1">
              <Button tone="ghost" onClick={() => setMore(more + SHOWN)}>Show {formatCount(Math.min(SHOWN, shown.length - SHOWN - more))} more of {formatCount(shown.length)}</Button>
            </li>
          )}
        </ul>
      )}
      {!docked && count}
    </div>
  );
  // Docked, the item last clicked has a side of the box's whole height: the box is wide and low.
  if (docked)
    return (
      <div className="flex h-full min-h-0 w-full gap-2 p-2">
        {main}
        {previewing && seen && <ItemSide archiveId={archiveId} kind={kind} item={seen} doc={p.doc} read={p.read} acts={p.acts} say={p.say} />}
        {previewing && !seen && (
          <aside aria-label="The item last clicked" className="w-56 shrink-0 border-l border-line pl-2 text-2xs text-text-2">
            Click an item to see it here: its preview to turn and zoom, the rows and maps that name it, and the buttons that replace rows with it.
          </aside>
        )}
      </div>
    );
  return (
    <div className="flex max-w-md flex-col gap-1.5">
      <Button icon={Boxes} aria-pressed={open} onClick={() => setOpen(!open)} title="The client's buildings, trees, objects, effects, music and sounds: drag one into the view, or choose one and click the ground">
        Place
      </Button>
      {main}
    </div>
  );
}
