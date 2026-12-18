// The Place panel of a map's 3D view (the map tab's and the .wld page's): the client's art by kind, searched, with
// "on this map" and "in N maps" (counted over every map of the client once, legacy_art.rs), small pictures of the models
// drawn when shown, and each item placed by a drag into the view, or chosen and then a click on the ground. Loaded
// when the view is; its lists when it opens.

import { useEffect, useMemo, useRef, useState } from "react";
import { Boxes } from "lucide-react";
import { errorMessage } from "../../../lib/api";
import { libraryApi, type ArtUse, type Sequences } from "../../../lib/legacy/libraryApi";
import { legacyApi, type ClientRow } from "../../../lib/legacy/openApi";
import { folderOf, foldersUnder } from "../../../lib/legacy/mapEditApi";
import { formatCount } from "../../../lib/format";
import { Button, cx, Switch } from "../../../components/ui/primitives";
import { DRAG_TYPE, endDrag, startDrag, usePlace, type PlaceArgs } from "./usePlace";
import { fileFits, fileItems, filtered, KINDS, mapsWords, namesHere, sequenceItems, type Item, type Kind } from "./library";
import { THUMB, thumbnail } from "./thumbs";

/** The most items listed at once; a search finds the others. */
const SHOWN = 200;

export interface PlacePanelProps extends Omit<PlaceArgs, "say"> {
  archiveId: number;
  /** The map's `.wld` entry. */
  entry: number;
  say: (words: string) => void;
}

/** Each kind's files below its folder, read once for the client while the studio runs. shortcut: a file staged into
 *  the folder later is not listed until the studio starts again; read again on the client's change list if that bites. */
const filesOf = new Map<string, Promise<{ name: string; entry: number }[] | null>>();
function kindFiles(archiveId: number, kind: Kind): Promise<{ name: string; entry: number }[] | null> {
  const key = `${archiveId}:${kind.folder}:${kind.source}`;
  let files = filesOf.get(key);
  if (!files) {
    files = (async () => {
      const nodes = await legacyApi.tree(archiveId), at = kind.folder ? folderOf(nodes, kind.folder) : null;
      if (at === null) return null;
      const folders = foldersUnder(nodes, at).filter((f) => !kind.skip || (f.path.toLowerCase() !== kind.skip.toLowerCase() && !f.path.toLowerCase().startsWith(`${kind.skip.toLowerCase()}\\`)));
      const rows = await Promise.all(folders.map(async (f) => (await legacyApi.folder(archiveId, f.index)).map((r: ClientRow) => ({ row: r, name: f.path ? `${f.path}\\${r.name}` : r.name }))));
      return rows.flat().filter((r) => !r.row.mark && fileFits(r.row, kind.source)).map((r) => ({ name: r.name, entry: r.row.index }));
    })();
    files.catch(() => filesOf.delete(key));
    filesOf.set(key, files);
  }
  return files;
}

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
  const [open, setOpen] = useState(false);
  const [kindId, setKind] = useState(KINDS[0]!.id);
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
  const shown = useMemo(() => filtered(items, { text, here, least }), [items, text, here, least]);
  const missing = kind.source === "sequences" ? sequences?.problem : files === null ? `This client has no ${kind.folder} folder.` : null;

  return (
    <div className="flex max-w-md flex-col gap-1.5">
      <Button icon={Boxes} aria-pressed={open} onClick={() => setOpen(!open)} title="The client's buildings, trees, objects, effects, music and sounds: drag one into the view, or choose one and click the ground">
        Place
      </Button>
      {open && (
        <div role="group" aria-label="Place from the library" className="flex max-h-[60vh] w-[22rem] flex-col gap-2 rounded-md border border-line bg-bg-0/95 p-2 text-xs text-text-1">
          <label className="flex items-center gap-2">
            <span className="shrink-0">Kind</span>
            <select aria-label="Kind" value={kind.id} onChange={(e) => (setKind(e.target.value), arm(null))} className="h-6 min-w-0 flex-1 rounded-sm border border-line bg-bg-0 px-1 text-xs">
              {KINDS.map((k) => (
                <option key={k.id} value={k.id}>{k.label}</option>
              ))}
            </select>
          </label>
          <input aria-label="Search the library" placeholder="Search" value={text} onChange={(e) => setText(e.target.value)} className="h-6 rounded-sm border border-line bg-bg-0 px-1.5 text-xs" />
          <div className="flex flex-wrap items-center gap-3">
            <Switch on={here} onChange={setHere} title="Only what this map uses already">On this map</Switch>
            {kind.source !== "sequences" && (
              <label className="flex items-center gap-1" title={use ? `Counted over the client's ${formatCount(use.maps)} maps` : "Counting the client's maps…"}>
                In at least
                <input type="number" min={0} max={999} value={least} onChange={(e) => setLeast(Math.max(0, Math.floor(Number(e.target.value) || 0)))} aria-label="In at least this many maps" className="h-6 w-12 rounded-sm border border-line bg-bg-0 px-1 text-xs tabular" />
                maps
              </label>
            )}
          </div>
          {kind.note && <p className="text-2xs text-text-2">{kind.note}</p>}
          {kind.source === "sequences" && sequences?.file && <p className="text-2xs text-text-2">The sequences of Effect\{sequences.file}, the map's effect file.</p>}
          {place.armed && (
            <p role="status" className="rounded-xs bg-gold/15 px-1.5 py-1 text-text-0">
              Click the ground to place {place.armed.item.label} (Shift keeps it chosen; Esc lets it go).
            </p>
          )}
          {(problem || missing || useProblem) && <p role="note" className="text-warn">{problem ?? missing ?? useProblem}</p>}
          <ul aria-label={`${kind.label} in the client`} className="min-h-0 flex-1 overflow-y-auto">
            {shown.slice(0, SHOWN).map((i) => (
              <ItemRow key={i.name} archiveId={archiveId} kind={kind} item={i} chosen={place.armed?.item.name === i.name} onChoose={() => arm(place.armed?.item.name === i.name ? null : { kind, item: i })} />
            ))}
          </ul>
          <p role="status" className="text-2xs text-text-2">
            {files === undefined && kind.source !== "sequences" && !problem ? "Reading the client's folder…" : `${formatCount(shown.length)} of ${formatCount(items.length)}${shown.length > SHOWN ? `; the first ${SHOWN} are listed, search for the others` : ""}`}
          </p>
        </div>
      )}
    </div>
  );
}

function ItemRow({ archiveId, kind, item, chosen, onChoose }: { archiveId: number; kind: Kind; item: Item; chosen: boolean; onChoose: () => void }) {
  const maps = mapsWords(item.maps);
  return (
    <li>
      <button
        type="button"
        draggable
        aria-pressed={chosen}
        title={`${item.label}: drag it into the view, or click here and then the ground`}
        onClick={onChoose}
        onDragStart={(e) => (e.dataTransfer.setData(DRAG_TYPE, item.name), (e.dataTransfer.effectAllowed = "copy"), startDrag(kind, item))}
        onDragEnd={endDrag}
        className={cx("flex w-full items-center gap-2 rounded-xs px-1 py-0.5 text-left hover:bg-bg-3", chosen && "bg-gold/20")}
      >
        {kind.source === "models" && <Thumb archiveId={archiveId} entry={item.entry} />}
        <span className="min-w-0 flex-1 truncate">{item.label}</span>
        <span className="shrink-0 text-2xs text-text-2">{[item.here ? "on this map" : null, maps].filter(Boolean).join(" · ")}</span>
      </button>
    </li>
  );
}
