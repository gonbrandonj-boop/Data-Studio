// An old client's archive as a tree: its folders under one Data root with their counts, the
// open folder's folders and files as a list or as tiles with kind icons, offsets and sizes in hex. Its edits wait in a
// change list until Save (ClientChanges.tsx). The
// inspector beside it shows the selected file as for any archive. Loads in its own chunk.
import { Suspense, useDeferredValue, useEffect, useMemo, useRef, useState, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { AppWindow, ArrowLeft, ArrowRight, Archive, AudioLines, Binary, Box, ChevronDown, ChevronRight, CornerLeftUp, Download, ExternalLink, EyeOff, File, FileCog, FileText, Film, Folder, FolderOpen, Image, Info, LayoutGrid, List, Map as MapIcon, PanelLeft, Save, Sparkles, Table2, Waypoints, type LucideIcon } from "lucide-react";
import { api, errorMessage, type ArchiveView, type FormatCategory } from "../../lib/api";
import { legacyApi, type ClientRow, type FolderNode } from "../../lib/legacy/openApi";
import { formatBytes, formatCount } from "../../lib/format";
import { useApp } from "../../stores/app";
import { askFileUses } from "../uses/ask";
import { copyKey, dragRow, prepareEntries, type Prepare } from "../../lib/dragOut";
import { changed } from "../../lib/held";
import { keyedCache } from "../../lib/keyedCache";
import { newTurn } from "../../lib/turn";
import { useHeld, useKeptScroll } from "../../lib/useKept";
import { Badge, Button, cx, IconButton } from "../../components/ui/primitives";
import { EntryName } from "../../components/EntryName";
import { Banner } from "../../components/ui/Banner";
import { editorHint } from "../assets";
import { FilterBox, SortHeader, TypeFilter, typeQuery } from "../../components/ListControls";
import { perRowFor } from "../table/tiles";
import { chosenOf, type Chosen } from "./extract";
import { findFolder, namesTo, treeEdits } from "./changes";
import { useFileAsk } from "./shownRoots";
import { useClientEdits } from "./ClientChanges";
import { ExtractDialog, SpkCopyDialog } from "./route";
import { FolderHeader } from "./ExtractedHeader";
import { openClientFile, openLegacyFile } from "./openFile";
import { openOutside } from "./openOutside";
import { all, click, hex, itemsOf, keyOf, parentOf, pathText, pathTo, statusOf, totalsOf, type Item, type Selection } from "./tree";
import { findable, findIn, nextOrder, ofType, sortItems, whereOf, type Order, type Sort } from "./find";
import { entryWords, familyOfFile, familyOfName, folderSign, kindWords, sheetSign } from "./familyRules";
import { FolderMark, SheetMark } from "./FamilyMark";
import { TilePicture } from "../texture/TilePicture";

const KIND: Record<FormatCategory, LucideIcon> = {
  archive: Archive, table: Table2, text: FileText, model: Box, animation: Film, effect: Sparkles,
  world: MapIcon, texture: Image, audio: AudioLines, config: FileCog, other: File,
};
const ROW = 36;
const LIST_HEAD = 32;
// Direction D v31's gallery cell: 128 wide at least, a drawn mark over 104, the name and one more line under it, 9
// between cells. v31's cell is 152 high and grows with a name of two lines; this list is drawn row by row at one
// height, so every cell has the room for two lines: 164.
const TILE_WIDTH = 128, TILE_HEIGHT = 164, GAP = 9;
const NONE: Selection = { keys: new Set(), anchor: null };
const LIST_COLUMNS = "grid-cols-[minmax(0,1fr)_72px_90px] @min-[530px]/files:grid-cols-[minmax(0,1fr)_60px_80px_98px]";
const DISK_COLUMNS = "grid-cols-[minmax(0,1fr)_80px] @min-[530px]/files:grid-cols-[minmax(0,1fr)_60px_80px]";

/** What the studio's hold on the client's two files means for other programs. */
export const HELD =
  "Close the Shaiya Data File Tools before you open a client here, and do not use them on it until you close it here. While it is open here, other programs can read data.sah and data.saf but not change, move or delete them: the 2011 Data File Tool cannot open the client at all; a v2.2 extraction ends in an error, because v2.2 cannot rewrite data.sah; and v2.2 keeps a refused change in its memory and writes it with its next task once this tab is closed. If an old tool says data.sah or data.saf is in use, close that tool without doing anything else in it, close this tab, then open the client in the tool again.";

/** What opening a data.spk means: the studio reads it and never writes it. */
export const SPK_HELD =
  "A data.spk is read only here: nothing is changed or saved in it. While it is open here, other programs can read it but not change, move or delete it. To change it, extract its files, change them, and save a changed copy of it; or build a data.sah and data.saf from them.";

/** A folder's own folders and files, in words. */
const counts = (n: FolderNode) => `${formatCount(n.folders)} folder${n.folders === 1 ? "" : "s"}, ${formatCount(n.files)} file${n.files === 1 ? "" : "s"}`;

function KindIcon({ item, size }: { item: Item; size: number }) {
  const Icon = item.kind === "d" ? Folder : (KIND[item.row.category] ?? File);
  return <Icon size={size} strokeWidth={1.6} className={cx("shrink-0 text-text-2 group-aria-selected:text-gold", item.kind === "d" && "fill-current/10")} />;
}

/** What a tile's or a row's tooltip says: a folder's counts; a file's size and offset in hex (an extracted folder has
 *  none), its name's bytes, its mark. */
function tip(nodes: FolderNode[], totals: number[], item: Item, offsets = true): string {
  if (item.kind === "d") {
    const n = nodes[item.node]!;
    return [`${n.name}: ${counts(n)} here; ${formatCount(totals[item.node] ?? 0)} files in all`, n.nameBytes && `Name bytes: ${n.nameBytes}`].filter(Boolean).join("\n");
  }
  const r = item.row;
  return [r.name, `Size ${formatBytes(r.size)} (${hex(r.size)})${offsets ? ` at offset ${hex(r.offset)}` : ""}`, r.nameBytes && `Name bytes: ${r.nameBytes}`, r.mark, editorHint(r.formatId, r.name)].filter(Boolean).join("\n");
}

function Header({ archive }: { archive: ArchiveView }) {
  const c = archive.client!;
  if (c.folder) return <FolderHeader archive={archive} />;
  const spk = /\.spk$/i.test(archive.path);
  const [copying, setCopying] = useState(false);
  return (
    <div className="studio-heading shrink-0 border-b border-line px-3 py-1.5">
      <div className="flex min-h-9 items-center gap-3">
        <Archive className="shrink-0 text-gold" size={18} strokeWidth={1.65} />
        <h2 title={archive.path} className="shrink-0 text-md font-semibold tracking-tight">{spk ? "data.spk" : "data.sah"}</h2>
        {/* A data.spk has no version of its own: the one the studio gives it only routes its tables. */}
        {!spk && <span className="shrink-0 font-mono text-2xs text-text-2">Version {c.version}{c.keyed ? ` · keyed ${c.keyed}` : ""}</span>}
        {/* The folder gives up its room first: the file's own name is never the part cut. */}
        <span className="flex min-w-0 flex-1 justify-end" data-selectable><EntryName name={archive.path} className="text-2xs text-text-2" /></span>
        {spk && <Button icon={Save} className="shrink-0" title="Writes a new data.spk that holds the files you changed in a folder. This one is never changed." onClick={() => setCopying(true)}>Save a changed copy…</Button>}
        {spk ? (
          <Badge title={SPK_HELD}>Read only</Badge>
        ) : (
          <Badge title="Imports, replacements, renames, deletes and new folders wait in the change list under the tree, kept in the studio's own folder for this client. Only Save writes into the client: data.saf grows at its end, data.sah is written anew, and the one from before is kept beside it.">
            Edits wait for Save
          </Badge>
        )}
      </div>
      {/* The hold on data.sah and data.saf, in the words the user needs before using an old tool beside it. */}
      {/* One line that says the rule; the whole of it, with what the old tools do, opens under it. */}
      <details className="mt-1 text-2xs text-text-2">
        <summary className="flex cursor-pointer items-center gap-2 hover:text-text-0">
          <Info size={13} className="shrink-0" aria-hidden />
          {spk ? "Read only here: nothing in a data.spk is changed or saved." : "While it is open here, other programs can read these files but not change them."}
          <span className="underline decoration-dotted underline-offset-2">{spk ? "How to change one" : "Using the Shaiya Data File Tools too? Read this first"}</span>
        </summary>
        <p className="mt-1.5 max-w-[110ch] pl-[21px]" data-selectable>{spk ? SPK_HELD : HELD}</p>
      </details>
      {copying && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Save a changed copy" />}>
          <SpkCopyDialog archive={archive} onClose={() => setCopying(false)} />
        </Suspense>
      )}
    </div>
  );
}

/** The folders, Data first; a folder unfolds to show its own. Each counts the files in it and in all its folders. */
function FolderPane({ archiveId, nodes, totals, open, onOpen }: { archiveId: number; nodes: FolderNode[]; totals: number[]; open: number; onOpen: (folder: number) => void }) {
  const children = useMemo(() => {
    const grouped = nodes.map((): number[] => []);
    nodes.forEach(({ parent }, index) => {
      if (parent !== null) grouped[parent]?.push(index);
    });
    return grouped;
  }, [nodes]);
  const [unfolded, setUnfolded] = useHeld<Set<number>>(`${archiveId}:unfolded`, new Set(pathTo(nodes, open)));
  const pane = useRef<HTMLElement>(null);
  useKeptScroll(`client:${archiveId}:folders`, pane, true, useHeld);
  useEffect(() => setUnfolded((u) => new Set([...u, ...pathTo(nodes, open)])), [nodes, open, setUnfolded]);
  const shown: { node: number; depth: number }[] = [];
  const walk = (node: number, depth: number) => {
    shown.push({ node, depth });
    if (unfolded.has(node)) for (const child of children[node] ?? []) walk(child, depth + 1);
  };
  walk(0, 0);
  const toggle = (node: number) =>
    setUnfolded((u) => {
      const next = new Set(u);
      if (next.has(node)) next.delete(node);
      else next.add(node);
      return next;
    });
  return (
    <nav ref={pane} aria-label="Folders" className="w-[clamp(170px,23cqw,260px)] shrink-0 overflow-y-auto border-r border-line bg-bg-1 px-2 pb-2">
      <div className="sticky top-0 z-10 mb-1.5 flex h-[45px] items-center justify-between border-b border-line bg-bg-1 px-1.5 text-2xs font-medium text-text-2">
        <span className="text-xs font-semibold text-text-0">Folders</span>
        <span>Files in all</span>
      </div>
      {shown.map(({ node, depth }) => {
        const n = nodes[node]!;
        const Chevron = unfolded.has(node) ? ChevronDown : ChevronRight;
        return (
          <div key={node} className={cx("flex h-[31px] items-center gap-1 rounded-xs pr-2 text-xs transition-colors", node === open ? "bg-gold/10 font-medium text-text-0" : "text-text-1 hover:bg-bg-3")} style={{ paddingLeft: 2 + Math.min(depth * 9, 45) }}>
            {n.folders > 0 ? (
              <button type="button" aria-expanded={unfolded.has(node)} aria-label={`${unfolded.has(node) ? "Fold" : "Unfold"} ${n.name}`} className="flex h-6 w-4 shrink-0 items-center justify-center text-text-3 hover:text-text-0" onClick={() => toggle(node)}>
                <Chevron size={12} />
              </button>
            ) : (
              <span className="w-4 shrink-0" />
            )}
            <button type="button" aria-current={node === open ? "location" : undefined} className="flex h-full min-w-0 flex-1 items-center gap-1 text-left" title={tip(nodes, totals, { kind: "d", node })} onClick={() => onOpen(node)} {...dragRow(() => () => prepareEntries(archiveId, [], [node]))}>
              {node === open ? <FolderOpen size={15} className="shrink-0 text-gold" /> : <Folder size={15} className="shrink-0 text-text-2" />}
              <span className={cx("truncate", node === 0 && "font-medium")}>{n.name}</span>
              <span className="ml-auto shrink-0 text-2xs text-text-3 tabular">{formatCount(totals[node] ?? 0)}</span>
            </button>
          </div>
        );
      })}
    </nav>
  );
}

type ViewProps = {
  nodes: FolderNode[];
  totals: number[];
  items: Item[];
  sel: Selection;
  onClick: (e: MouseEvent, at: number) => void;
  onOpen: (item: Item) => void;
  /** What a drag out of the window, or a copy, takes from this item. */
  take: (item: Item, at: number) => Prepare;
  scroll: React.RefObject<HTMLDivElement | null>;
  /** A sortable column's header; a found item's folder. */
  head: (key: Sort, label: string, className?: string) => ReactNode;
  where: (item: Item) => string | null;
  /** An extracted folder's files have no offset in a data.saf. */
  offsets: boolean;
  /** The client and its index as the items were listed: a texture's tile reads its own picture from them. */
  of: { archiveId: number; sha: string };
};

function Name({ item, nodes, where }: { item: Item; nodes: FolderNode[]; where: string | null }) {
  const name = item.kind === "d" ? nodes[item.node]!.name : item.row.name;
  const bytes = item.kind === "d" ? nodes[item.node]!.nameBytes : item.row.nameBytes;
  const mark = item.kind === "f" ? item.row.mark : null;
  return (
    <span className="flex min-w-0 items-center gap-2">
      <KindIcon item={item} size={16} />
      <span className={cx("truncate text-sm font-medium", mark ? "text-text-2" : "text-text-0")}>{name}</span>
      {where !== null && <span className="min-w-0 shrink-[99999] truncate font-mono text-2xs text-text-2">in {where}</span>}
      {/* The name is cut last. */}
      {bytes && <span className="min-w-0 shrink-[99999] truncate font-mono text-2xs text-text-3">{bytes}</span>}
      {mark && <span className="min-w-0 shrink-[99999] truncate text-2xs text-warn">{mark}</span>}
      {item.kind === "d" && <span className="min-w-0 shrink-[99999] truncate text-2xs text-text-3">{counts(nodes[item.node]!)}</span>}
    </span>
  );
}

function ListView({ nodes, totals, items, sel, onClick, onOpen, take, scroll, head, where, offsets }: ViewProps) {
  const virtualizer = useVirtualizer({ count: items.length, getScrollElement: () => scroll.current, estimateSize: () => ROW, overscan: 20 });
  return (
    <>
      <div style={{ height: LIST_HEAD }} className={cx("sticky top-0 z-10 grid shrink-0 items-center gap-2 border-b border-line bg-[var(--grid-head)] px-3 text-2xs font-semibold text-text-1", offsets ? LIST_COLUMNS : DISK_COLUMNS)}>
        {head("name", "Name")}
        <span className="hidden @min-[530px]/files:block">{head("type", "Type")}</span>
        {head("size", "Size", "justify-end")}
        {offsets && head("offset", "Offset", "justify-end")}
      </div>
      <div style={{ height: virtualizer.getTotalSize(), position: "relative" }}>
        {virtualizer.getVirtualItems().map((vi) => {
          const item = items[vi.index]!;
          const chosen = sel.keys.has(keyOf(item));
          return (
            <div
              key={keyOf(item)}
              role="option"
              aria-selected={chosen}
              title={tip(nodes, totals, item, offsets)}
              onClick={(e) => onClick(e, vi.index)}
              onDoubleClick={() => onOpen(item)}
              {...dragRow(() => take(item, vi.index))}
              className={cx("file-line group absolute right-0 left-0 grid cursor-default items-center gap-2 border-b border-line/60 px-3 text-xs", offsets ? LIST_COLUMNS : DISK_COLUMNS, chosen ? "bg-gold/10 shadow-[inset_2px_0_var(--color-gold)]" : "hover:bg-bg-3")}
              style={{ top: vi.start, height: ROW }}
            >
              <Name item={item} nodes={nodes} where={where(item)} />
              <span className="hidden truncate font-mono text-text-2 @min-[530px]/files:block">{item.kind === "d" ? "folder" : item.row.extension && `.${item.row.extension}`}</span>
              <span className="text-right font-mono text-2xs text-text-1 tabular">{item.kind === "f" ? formatBytes(item.row.size) : ""}</span>
              {offsets && <span className="text-right font-mono text-2xs text-text-2 tabular">{item.kind === "f" ? hex(item.row.offset) : ""}</span>}
            </div>
          );
        })}
      </div>
    </>
  );
}

function TilesView({ nodes, totals, items, sel, onClick, onOpen, take, scroll, where, offsets, of }: ViewProps) {
  const [width, setWidth] = useState(0);
  useEffect(() => {
    const el = scroll.current;
    if (!el) return;
    const seen = new ResizeObserver(() => setWidth(el.clientWidth - 24));
    seen.observe(el);
    return () => seen.disconnect();
  }, [scroll]);
  const perRow = perRowFor(width, TILE_WIDTH, GAP);
  const rows = Math.ceil(items.length / perRow);
  const virtualizer = useVirtualizer({ count: rows, getScrollElement: () => scroll.current, estimateSize: () => TILE_HEIGHT + GAP, overscan: 4 });
  return (
    <div className="relative mx-3 my-2" style={{ height: virtualizer.getTotalSize() }}>
      {virtualizer.getVirtualItems().map((vr) => (
        <div key={vr.index} className="absolute right-0 left-0 flex" style={{ top: vr.start, gap: GAP }}>
          {items.slice(vr.index * perRow, (vr.index + 1) * perRow).map((item, k) => {
            const at = vr.index * perRow + k;
            const chosen = sel.keys.has(keyOf(item));
            const name = item.kind === "d" ? nodes[item.node]!.name : item.row.name;
            const mark = item.kind === "f" && item.row.mark;
            const found = where(item);
            return (
              <div
                key={keyOf(item)}
                role="option"
                aria-selected={chosen}
                title={found === null ? tip(nodes, totals, item, offsets) : `${tip(nodes, totals, item, offsets)}\nIn ${found}`}
                onClick={(e) => onClick(e, at)}
                onDoubleClick={() => onOpen(item)}
                {...dragRow(() => take(item, at))}
                className={cx("files-tile group relative flex shrink-0 cursor-default flex-col overflow-hidden rounded-sm border text-left", chosen ? "border-gold bg-bg-4" : "border-line bg-bg-0 hover:border-text-3 hover:bg-bg-2")}
                style={{ width: width ? (width - (perRow - 1) * GAP) / perRow : TILE_WIDTH, height: TILE_HEIGHT }}
              >
                <span className="files-tile-art">
                  {item.kind === "d"
                    ? <FolderMark family={familyOfName(name)} sign={folderSign(name)} />
                    : item.row.category === "texture"
                      // A texture shows itself; its kind's mark until it is read, and where it cannot be drawn.
                      ? <TilePicture archiveId={of.archiveId} sha={of.sha} entry={item.row.index}><SheetMark family={familyOfFile(item.row.category, name)} sign={sheetSign(item.row.category, name)} /></TilePicture>
                      : <SheetMark family={familyOfFile(item.row.category, name)} sign={sheetSign(item.row.category, name)} />}
                </span>
                <span className="flex min-h-0 flex-1 flex-col justify-center gap-px px-2">
                  <span className={cx("line-clamp-2 text-sm leading-4 font-semibold break-all", chosen ? "text-gold" : mark ? "text-text-2" : "text-text-0")}>{name}</span>
                  <span className="truncate text-2xs text-text-2">{item.kind === "d" ? entryWords(nodes[item.node]!.folders, nodes[item.node]!.files) : kindWords(item.row.category, item.row.extension)}</span>
                </span>
                {mark && <EyeOff size={13} aria-label={mark} className="absolute top-1.5 right-1.5 rounded-xs bg-bg-0 text-warn" />}
              </div>
            );
          })}
        </div>
      ))}
    </div>
  );
}

// A folder's files, read once per client index: a folder clicked again, a find's second pass or a tab shown again asks
// nothing. A save gives the client a new index, and with it new listings.
const folders = keyedCache<ClientRow[]>();
const folderOf = (archiveId: number, sha: string, folder: number) => folders.get(String(archiveId), sha, String(folder), () => legacyApi.folder(archiveId, folder));

export default function ClientTree({ archiveId }: { archiveId: number }) {
  const archive = useApp((s) => s.archives[archiveId]);
  const setInspector = useApp((s) => s.setInspector);
  const toast = useApp((s) => s.toast);
  const [nodes, setNodes] = useState<FolderNode[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [folder, setOpen] = useHeld(`${archiveId}:folder`, 0);
  const [showTree, setShowTree] = useHeld(`${archiveId}:tree`, true);
  const [view, setView] = useHeld<"list" | "tiles">(`${archiveId}:view`, "list");
  // A find in the whole client, the archive browser's type filter, and the columns' order (held
  // across folders); the client's files of every folder, read for a find once per index.
  const [text, setText] = useHeld(`${archiveId}:find`, "");
  const [typeFilter, setTypeFilter] = useHeld<string | null>(`${archiveId}:type`, null);
  const [order, setOrder] = useHeld<Order>(`${archiveId}:order`, { key: null, descending: false });
  const finding = useDeferredValue(text).trim();
  const [every, setEvery] = useState<{ sha: string; lists: ClientRow[][] } | null>(null);
  // Positions are valid only for this index. Refresh can renumber the folders.
  const sha = archive?.client?.indexSha256 ?? "";
  const [trail, setTrail] = useHeld<{ sha: string; back: number[]; forward: number[] }>(`${archiveId}:history`, { sha, back: [], forward: [] });
  const history = trail.sha === sha ? trail : { sha, back: [], forward: [] };
  const visit = (move: "back" | "forward") => {
    const next = history[move].at(-1);
    if (next === undefined || !nodes?.[next] || treeSha !== sha) return;
    const opposite = move === "back" ? "forward" : "back";
    setTrail({ ...history, [move]: history[move].slice(0, -1), [opposite]: [...history[opposite], folder] });
    setText("");
    setOpen(next);
  };
  /** Going to a folder leaves the find. */
  const setFolder = (f: number) => {
    if (f !== folder) setTrail({ sha, back: [...history.back.slice(-49), folder], forward: [] });
    setText("");
    setOpen(f);
  };
  const [listed, setListed] = useState<{ folder: number; rows: ClientRow[]; sha: string } | null>(null);
  const [sel, setSel] = useHeld<Selection>(`${archiveId}:sel`, NONE);
  const [extracting, setExtracting] = useState<Chosen | null>(null);
  const scroll = useRef<HTMLDivElement>(null);
  /** `folder`: the folder it was asked in (once another is shown it is no longer asked); `focus`: the list takes the keyboard. */
  const reveal = useRef<{ key: string; sha: string; miss?: string; folder?: number; focus?: boolean } | null>(null);
  // Counts the asks: a file asked for in the folder already shown changes no list, and is selected all the same.
  const [revealed, setRevealed] = useState(0);
  // The focus end moves while Shift keeps the other end of the range anchored.
  const cursor = useRef<number | null>(null);
  // A save opens the client again with a new index; its tree is read again, and the
  // open folder is found again by its names (else Data) before a folder is listed.
  const [treeSha, setTreeSha] = useState<string | null>(null);
  const openNames = useRef<string[]>([]);
  useEffect(() => void (nodes && (openNames.current = namesTo(nodes, folder))), [nodes, folder]);

  useEffect(() => {
    let live = true;
    legacyApi.tree(archiveId).then(
      (n) => {
        if (!live) return;
        setNodes(n);
        setError(null);
        setOpen((f) => (openNames.current.length ? findFolder(n, openNames.current) : f < n.length ? f : 0));
        setTreeSha(sha);
      },
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId, sha, setOpen]);
  useEffect(() => {
    if (treeSha !== sha) return;
    let live = true;
    // A new folder or index starts at the top; a tab shown again keeps its place and selection.
    if (changed(`${archiveId}:listed`, `${folder}|${sha}`)) {
      setSel(NONE);
      if (!reveal.current) setInspector(null);
      scroll.current?.scrollTo({ top: 0 });
    }
    folderOf(archiveId, sha, folder).then(
      (rows) => {
        if (!live) return;
        setListed({ folder, rows, sha });
        setError(null);
      },
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId, folder, sha, treeSha, setSel, setInspector]);
  // A find reads every folder's files, from the index the tree was read from.
  const wanted = finding !== "";
  useEffect(() => {
    if (!wanted || !nodes || treeSha !== sha || every?.sha === sha) return;
    let live = true;
    Promise.all(nodes.map((n, i) => (n.files ? folderOf(archiveId, sha, i) : []))).then(
      (lists) => live && setEvery({ sha, lists }),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [wanted, nodes, archiveId, sha, treeSha, every?.sha]);
  useEffect(() => {
    if (!changed(`${archiveId}:shown`, JSON.stringify([finding, typeFilter, order]))) return;
    setSel(NONE);
    if (!reveal.current) setInspector(null);
    scroll.current?.scrollTo({ top: 0 });
  }, [archiveId, finding, typeFilter, order, setSel, setInspector]);

  // I-a: the rows show, and the actions run, only once they were listed from the client's index; a failed listing keeps
  // them off, with words.
  const edit = treeEdits(treeSha, listed, folder, sha, error);
  const fresh = edit.seen !== null;
  const finds = useMemo(() => (nodes && every?.sha === sha ? findable(nodes, every.lists) : null), [nodes, every, sha]);
  const items = useMemo(() => {
    if (!nodes || !fresh || !listed) return [];
    const type = typeQuery(typeFilter);
    const shown = finding ? (finds ? findIn(finds, finding) : []) : itemsOf(nodes, folder, listed.rows);
    return sortItems(nodes, shown.filter((i) => i.kind === "d" || ofType(i.row, type)), order);
  }, [nodes, fresh, listed, folder, finding, finds, typeFilter, order]);
  useKeptScroll(`client:${archiveId}`, scroll, fresh && items.length > 0, useHeld);
  // Show in its folder selects the item there, in view: once, and only on the index it was found in.
  useEffect(() => {
    const target = reveal.current;
    if (!target) return;
    if (target.folder !== undefined && target.folder !== folder) return void (reveal.current = null);
    if (finding || !fresh) return;
    reveal.current = null;
    const at = target.sha === sha ? items.findIndex((i) => keyOf(i) === target.key) : -1;
    if (at < 0) return void (target.miss && toast("warn", target.miss)); // the folder stays shown, and it is said
    setSel({ keys: new Set([target.key]), anchor: at });
    const el = scroll.current;
    cursor.current = at;
    el?.scrollTo({ top: view === "list" ? at * ROW : Math.floor(at / perRowFor(el.clientWidth - 24, TILE_WIDTH, GAP)) * (TILE_HEIGHT + GAP) });
    // Come from another tab, the keyboard has no place here yet: the list takes it, on the file shown.
    if (target.focus) el?.focus({ preventScroll: true });
  }, [items, finding, fresh, sha, view, revealed, folder]); // eslint-disable-line react-hooks/exhaustive-deps
  // "Show in Files" from a table's head: its folder, and the file selected there. Asked while the tree is read again,
  // it waits for the tree.
  const fileAsked = useFileAsk((s) => (s.asked?.id === archiveId ? s.asked : null));
  useEffect(() => {
    if (!fileAsked) return;
    // Folders that cannot be read show no file: the ask ends here, with words, and does not wait for a later visit.
    if (error && (!nodes || treeSha !== sha)) {
      useFileAsk.setState({ asked: null });
      return void toast("warn", `The table's file is not shown: this client's folders could not be read (${error})`);
    }
    if (!nodes || treeSha !== sha) return;
    useFileAsk.setState({ asked: null });
    const to = findFolder(nodes, ["", ...fileAsked.names]);
    reveal.current = { key: `f${fileAsked.entry}`, sha, folder: to, focus: true, miss: "The table's file was not found in this folder: the client's files may have changed since the table was opened" };
    setInspector(null); // Details is of what is selected: never still of the file selected before
    setTypeFilter(null);
    setFolder(to);
    setRevealed((n) => n + 1);
  }, [fileAsked, nodes, treeSha, sha, error]); // eslint-disable-line react-hooks/exhaustive-deps
  const totals = useMemo(() => (nodes ? totalsOf(nodes) : []), [nodes]);
  // The edits carry the index the tree was read from, and none runs while it is read again (or failed to be).
  const edits = useClientEdits({ archiveId, sha, seen: edit.seen, offWhy: edit.why, folder, nodes, items, sel });

  const inspect = async (row: ClientRow) => {
    const last = newTurn();
    try {
      const detail = await api.archiveEntryDetail(archiveId, row.index);
      if (last()) setInspector({ archiveId, detail });
    } catch (e) {
      toast("error", errorMessage(e));
    }
  };
  const choose = (at: number, ctrl: boolean, shift: boolean) => {
    const next = click(sel, items, at, ctrl, shift);
    cursor.current = at;
    setSel(next);
    const item = items[at];
    if (item?.kind === "f" && next.keys.has(keyOf(item))) void inspect(item.row);
    else setInspector(null);
  };
  const onClick = (e: MouseEvent, at: number) => {
    scroll.current?.focus({ preventScroll: true });
    choose(at, e.ctrlKey || e.metaKey, e.shiftKey);
  };
  const prepare = (from: Selection): Prepare => {
    const { files, folders } = chosenOf(items, from);
    return () => prepareEntries(archiveId, files, folders);
  };
  const take = (item: Item, at: number) => {
    if (sel.keys.has(keyOf(item))) return prepare(sel);
    const only = { keys: new Set([keyOf(item)]), anchor: at };
    setSel(only);
    return prepare(only);
  };
  const onOpen = (item: Item) => {
    if (item.kind === "d") return setFolder(item.node);
    openClientFile(archiveId, item.row);
  };
  const onKey = (e: KeyboardEvent) => {
    // Keys on a column's header are the header's.
    if (!nodes || e.target !== e.currentTarget) return;
    if (copyKey(e, sel.keys.size ? prepare(sel) : null)) return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
      e.preventDefault();
      setSel(all(items));
      cursor.current = 0;
      setInspector(null);
    } else if (e.key === "Escape") {
      setSel(NONE);
      setInspector(null);
    } else if (items.length && ["ArrowUp", "ArrowDown", "Home", "End", "ArrowRight", "ArrowLeft"].includes(e.key)) {
      const el = scroll.current;
      if (!el || (view === "list" && (e.key === "ArrowRight" || e.key === "ArrowLeft"))) return;
      e.preventDefault();
      const columns = view === "list" ? 1 : perRowFor(el.clientWidth - 24, TILE_WIDTH, GAP);
      const from = sel.anchor === null || sel.keys.size === 1 ? sel.anchor : cursor.current ?? sel.anchor;
      const delta = e.key === "ArrowUp" ? -columns : e.key === "ArrowDown" ? columns : e.key === "ArrowRight" ? 1 : -1;
      const at = e.key === "Home" ? 0 : e.key === "End" ? items.length - 1 : Math.max(0, Math.min(items.length - 1, from === null ? 0 : from + delta));
      choose(at, false, e.shiftKey);
      const inset = view === "list" ? LIST_HEAD : 8;
      const height = view === "list" ? ROW : TILE_HEIGHT + GAP;
      const top = Math.floor(at / columns) * height;
      if (top < el.scrollTop) el.scrollTop = top;
      else if (top + height + inset > el.scrollTop + el.clientHeight) el.scrollTop = top + height + inset - el.clientHeight;
    } else if (e.key === "Backspace") {
      e.preventDefault();
      if (text) setText("");
      else setFolder(parentOf(nodes, folder));
    } else if (e.key === "Enter" && sel.keys.size === 1) {
      const item = items.find((i) => sel.keys.has(keyOf(i)));
      if (item) onOpen(item);
    }
  };

  if (!archive?.client) return null;
  const picked = sel.keys.size === 1 ? items.find((i) => sel.keys.has(keyOf(i))) : undefined;
  const onlyFile = picked?.kind === "f" ? picked : undefined;
  // The headers sort; a found item names its folder, and Show in its folder goes there.
  const head = (key: Sort, label: string, className = "") => <SortHeader sortKey={key} label={label} className={className} sort={order.key} descending={order.descending} onSort={(k) => setOrder(nextOrder(order, k))} />;
  const where = (item: Item) => (finding && nodes ? pathText(nodes, whereOf(nodes, item)) : null);
  const home = finding && picked && nodes ? whereOf(nodes, picked) : -1;
  const props: ViewProps | null = nodes && { nodes, totals, items, sel, onClick, onOpen, take, scroll, head, where, offsets: !archive.client?.folder, of: { archiveId, sha } };
  // The selected file opened outside the studio, from a copy.
  const outside = (how: "own" | "openWith") => onlyFile && edit.seen !== null && void openOutside(archiveId, edit.seen, onlyFile.row.index, onlyFile.row.name, how);
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="max-h-[40%] shrink-0 overflow-y-auto">
        <Header archive={archive} />
      </div>
      {error && (
        <div className="p-3">
          <Banner tone="err" title="The client's folders could not be read">{error}</Banner>
        </div>
      )}
      <div className="@container flex min-h-0 flex-1">
        {nodes && showTree && <FolderPane archiveId={archiveId} nodes={nodes} totals={totals} open={folder} onOpen={setFolder} />}
        <div className="@container/files flex min-w-0 flex-1 flex-col">
          <div className="studio-toolstrip flex min-h-[45px] shrink-0 items-center gap-1 border-b border-line px-2 py-1.5 @max-[380px]/files:[&_button[aria-label]]:w-6">
            <IconButton icon={PanelLeft} label={showTree ? "Hide folders" : "Show folders"} aria-pressed={showTree} onClick={() => setShowTree(!showTree)} />
            <IconButton icon={ArrowLeft} label="Previous folder" disabled={!history.back.length || !fresh} onClick={() => visit("back")} />
            <IconButton icon={ArrowRight} label="Next folder" disabled={!history.forward.length || !fresh} onClick={() => visit("forward")} />
            <IconButton icon={CornerLeftUp} label="Up one folder (Backspace)" disabled={folder === 0} onClick={() => nodes && setFolder(parentOf(nodes, folder))} />
            <div className="flex min-w-0 flex-1 items-center gap-0.5 overflow-x-auto text-xs font-medium [scrollbar-width:thin]">
              {nodes &&
                pathTo(nodes, folder).map((f, i) => (
                  <span key={f} className="flex min-w-0 shrink items-center gap-0.5">
                    {i > 0 && <ChevronRight size={13} className="shrink-0 text-text-3" />}
                    <button type="button" title={nodes[f]!.name} className={cx("truncate rounded-xs px-1 py-1 hover:bg-bg-3", f === folder ? "text-text-0" : "text-text-2")} onClick={() => setFolder(f)}>
                      {nodes[f]!.name}
                    </button>
                  </span>
                ))}
            </div>
            <div className="flex items-center rounded-sm border border-line bg-bg-1 p-0.5">
              <IconButton icon={List} label="List" aria-pressed={view === "list"} active={view === "list"} onClick={() => setView("list")} />
              <IconButton icon={LayoutGrid} label="Tiles" aria-pressed={view === "tiles"} active={view === "tiles"} onClick={() => setView("tiles")} />
            </div>
          </div>
          <div className="flex shrink-0 flex-wrap items-center gap-1 border-b border-line px-2 py-1.5 @max-[410px]/files:[&_button[aria-label]]:w-6">
            <div role="group" aria-label="File changes" className="flex items-center gap-px pr-1">{edits.bar}</div>
            <div role="group" aria-label="Open selected file" className="mr-auto flex items-center gap-px border-l border-line pl-1">
              <IconButton
                icon={Binary}
                label="Show the selected file in hex"
                disabled={onlyFile === undefined}
                onClick={() => onlyFile && openLegacyFile(archiveId, { entry: onlyFile.row.index }, onlyFile.row.name, true)}
              />
              <IconButton icon={ExternalLink} label={onlyFile ? `Open ${onlyFile.row.name} in its Windows program, from a copy` : "Open in its Windows program (select one file)"} disabled={onlyFile === undefined || edit.seen === null} onClick={() => outside("own")} />
              <IconButton icon={AppWindow} label={onlyFile ? `Open ${onlyFile.row.name} with…, from a copy` : "Open with… (select one file)"} disabled={onlyFile === undefined || edit.seen === null} onClick={() => outside("openWith")} />
              <IconButton icon={Waypoints} label={onlyFile ? `What names ${onlyFile.row.name}: the rows of this client's tables that lead to it` : "What names this file (select one file)"} disabled={onlyFile === undefined} onClick={() => onlyFile && askFileUses(archiveId, onlyFile.row.index, onlyFile.row.name)} />
            </div>
            <Button icon={Download} aria-haspopup="dialog" title="All the client's files, or the selected files and folders, into a new folder" onClick={() => setExtracting(chosenOf(items, sel))}>
              Extract…
            </Button>
          </div>
          {/* Find in the whole client, and filter by type, as the archive browser does. */}
          <div className="flex shrink-0 flex-wrap items-center gap-2 border-b border-line px-3 py-2 [&>div]:flex-1 [&>select]:max-w-[38%]">
            <FilterBox text={text} setText={setText} />
            <TypeFilter value={typeFilter} onChange={setTypeFilter} formats={archive.formats ?? []} extensions={archive.extensions.filter(([e]) => e !== "(unnamed)")} />
            {finding && (
              <Button
                icon={FolderOpen}
                disabled={home < 0}
                title="Open the folder the selected item is in, and select it there"
                onClick={() => {
                  reveal.current = picked ? { key: keyOf(picked), sha } : null;
                  setFolder(home);
                }}
              >
                Show in its folder
              </Button>
            )}
          </div>
          <div
            ref={scroll}
            role="listbox"
            aria-multiselectable
            aria-label={nodes ? `${finding ? "Found in the whole client" : `In ${nodes[folder]?.name ?? "Data"}`}: Ctrl and Shift select, Ctrl+A selects all, Backspace goes ${finding ? "back to the folder" : "up"}` : "Folders"}
            tabIndex={0}
            onKeyDown={onKey}
            className="min-h-0 flex-1 overflow-y-auto outline-none focus-visible:shadow-[inset_0_0_0_1px_var(--color-line-strong)] [scrollbar-gutter:stable]"
          >
            {props && (view === "list" ? <ListView {...props} /> : <TilesView {...props} />)}
            {nodes && fresh && items.length === 0 && <div className="p-6 text-center text-xs text-text-3">{finding ? (finds ? `Nothing in this client has "${finding}" in its name or folder${typeFilter ? " and is of this type" : ""}.` : "Reading every folder to find in…") : typeFilter ? "No file of this type in this folder." : "This folder is empty."}</div>}
            {(!nodes || !fresh) && !error && <div className="p-6 text-xs text-text-2">Reading the folder…</div>}
          </div>
          <div className={cx("shrink-0 truncate border-t border-line px-3 py-1.5 font-mono text-2xs", sel.keys.size ? "bg-gold/5 text-text-1" : "bg-bg-1 text-text-2")} aria-live="polite">
            {nodes ? (finding && finds && sel.keys.size === 0 ? `${formatCount(items.length)} found in the whole client` : statusOf(nodes, folder, items, sel, !archive.client?.folder)) : ""}
          </div>
          {edits.panel}
        </div>
      </div>
      {extracting && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Extract" />}>
          <ExtractDialog archiveId={archiveId} chosen={extracting} onClose={() => setExtracting(null)} />
        </Suspense>
      )}
      {edits.dialogs}
    </div>
  );
}
