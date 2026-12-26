// The old server's Data folder under a client's Server root: its folders and files,
// nothing above it, found, filtered by type and sorted as the Client folder's lists are. A double-click opens a .svmap
// in the Server maps editor, an .SData through the built-in layout, the text kinds in the text editor and the rest in
// hex. A save of a file here, however it was opened, writes it in place, the old one kept in the client's place first;
// on a PC that runs the live game every write here is refused (the setting is switched here). Loads in its own chunk.

import { noteLiveGuard } from "../../lib/liveGuard";
import { useEffect, useMemo, useRef, useState } from "react";
import { Binary, CornerLeftUp, FileText, Folder, FolderOpen, Map as MapIcon, RefreshCw, Table2, type LucideIcon } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { formatBytes, formatCount } from "../../lib/format";
import { serverApi, type Opens, type ServerFiles } from "../../lib/legacy/serverApi";
import { useApp } from "../../stores/app";
import { useHeld, useKeptScroll } from "../../lib/useKept";
import { cx, EmptyState, IconButton, Switch } from "../../components/ui/primitives";
import { Banner } from "../../components/ui/Banner";
import { FilterBox, SortHeader, TypeFilter } from "../../components/ListControls";
import { openLegacyFile } from "./openFile";
import { allRows, extensionsOf, OPENS_WORDS, parentOf, rowsOf, type ServerRow, type ServerSort } from "./serverList";

const ICON: Record<Opens, LucideIcon> = { map: MapIcon, table: Table2, text: FileText, hex: Binary };
const COLUMNS = "grid-cols-[minmax(140px,1fr)_64px_80px]";
const FOUND_COLUMNS = "grid-cols-[minmax(140px,1fr)_minmax(60px,160px)_64px_80px]";
const LIVE =
  "This PC runs the live game, so nothing that could change a live game is written from here: saves into the old server's Data folder are refused. Its files still open and read. Switch it off only on a PC that runs no live game.";

/** Opens the server's file `row` of the client open as `archiveId`, whose Data folder is `folder`. */
async function open(archiveId: number, folder: string, row: ServerRow): Promise<void> {
  const full = folder.startsWith("/") ? `${folder}/${row.path.replace(/\\/g, "/")}` : `${folder}\\${row.path}`;
  if (row.opens === "map" || row.opens === "table") {
    try {
      const shown = await serverApi.table(archiveId, full);
      await useApp.getState().openTable(0, 0, undefined, shown);
    } catch (e) {
      useApp.getState().toast("error", `${row.path} did not open: ${errorMessage(e)}`, "message");
    }
    return;
  }
  openLegacyFile(archiveId, { server: full }, row.path, row.opens === "hex");
}

/** "This PC runs the live game": on until switched off; switching it off asks first. */
function LiveSwitch({ live, setLive }: { live: boolean | null; setLive: (on: boolean) => void }) {
  const { askConfirm, toast } = useApp.getState();
  const write = (on: boolean) =>
    void api
      .prefsSetLiveGamePc(on)
      .then((p) => (noteLiveGuard(p.liveGamePc), setLive(p.liveGamePc)))
      .catch((e) => toast("error", `The setting was not changed: ${errorMessage(e)}`, "message"));
  const change = (on: boolean) =>
    on
      ? write(true)
      : askConfirm({
          title: "This PC runs no live game?",
          text: "Switched off, this PC is taken to run no live game: what the studio refuses on a live game's PC is allowed here, saves into the old server's Data folder among them (the old file kept in the client's place first). Leave it on if this PC runs a live server.",
          yes: "Switch off",
          onYes: () => write(false),
        });
  return (
    <Switch on={live ?? true} onChange={change} disabled={live === null} title="While it is on, nothing that could change a live game is written from this PC">
      This PC runs the live game
    </Switch>
  );
}

export default function ServerTree({ archiveId }: { archiveId: number }) {
  const [list, setList] = useState<ServerFiles | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  // A tab shown again is where it was left: its folder, find, order and place.
  const [at, setAt] = useHeld(`server:${archiveId}:at`, "");
  const [find, setFind] = useHeld(`server:${archiveId}:find`, "");
  const [type, setType] = useHeld<string | null>(`server:${archiveId}:type`, null);
  const [sort, setSort] = useHeld<ServerSort>(`server:${archiveId}:sort`, "name");
  const [descending, setDescending] = useHeld(`server:${archiveId}:descending`, false);
  const scroll = useRef<HTMLUListElement>(null);
  const [live, setLive] = useState<boolean | null>(null);

  useEffect(() => {
    let alive = true;
    setError(null);
    serverApi
      .files(archiveId)
      .then((l) => alive && setList(l))
      .catch((e) => alive && setError(errorMessage(e)));
    return () => void (alive = false);
  }, [archiveId, revision]);

  useEffect(() => {
    let alive = true;
    api
      .prefsGet()
      .then((p) => (noteLiveGuard(p.liveGamePc), alive && setLive(p.liveGamePc)))
      .catch(() => (noteLiveGuard(null), alive && setLive(null)));
    return () => void (alive = false);
  }, []);

  const rows = useMemo(() => (list ? allRows(list) : []), [list]);
  const found = find.trim() !== "" || type !== null;
  const shown = useMemo(() => rowsOf(rows, at, find, type, sort, descending), [rows, at, find, type, sort, descending]);
  const extensions = useMemo(() => (list ? extensionsOf(list) : []), [list]);
  useKeptScroll(`server:${archiveId}`, scroll, shown.length > 0, useHeld);
  const go = (folder: string) => {
    setAt(folder);
    setFind("");
    setType(null);
  };
  const onSort = (key: ServerSort) => (key === sort ? setDescending((d) => !d) : (setSort(key), setDescending(false)));
  const activate = (row: ServerRow) => (row.opens === null ? go(row.path) : list && void open(archiveId, list.folder, row));

  if (error) return <Banner tone="err" title="The server's Data folder could not be listed">{error}</Banner>;
  if (!list) return <EmptyState icon={FolderOpen} title="Listing the server's Data folder…" />;
  const columns = found ? FOUND_COLUMNS : COLUMNS;
  const files = shown.filter((r) => r.opens !== null).length;

  return (
    <div className="flex min-h-[320px] flex-1 flex-col overflow-hidden rounded-md border border-line">
      <div className="studio-toolstrip flex flex-wrap items-center gap-2 border-b border-line px-3 py-2">
        <IconButton icon={CornerLeftUp} label="Up one folder" disabled={!at || found} onClick={() => go(parentOf(at))} />
        <nav aria-label="Folder" className="flex min-w-24 flex-1 items-center gap-0.5 overflow-x-auto font-mono text-xs">
          {["", ...at.split("\\").filter(Boolean).map((_, i, parts) => parts.slice(0, i + 1).join("\\"))].map((path) => (
            <button key={path || "Data"} type="button" className="shrink-0 rounded-sm px-1 py-1 text-text-1 last:font-semibold last:text-text-0 hover:bg-bg-3 hover:text-text-0" onClick={() => go(path)}>
              {path ? `› ${path.split(/[\\/]/).pop()}` : "Data"}
            </button>
          ))}
        </nav>
        <FilterBox text={find} setText={setFind} />
        <TypeFilter value={type === null ? null : `e:${type}`} onChange={(v) => setType(v?.startsWith("e:") ? v.slice(2) : null)} formats={[]} extensions={extensions} />
        <IconButton icon={RefreshCw} label="List the folder again" onClick={() => setRevision((r) => r + 1)} />
        <LiveSwitch live={live} setLive={setLive} />
      </div>
      {live !== false && (
        <p className="border-b border-line bg-bg-1 px-3 py-1.5 text-2xs text-text-2">{live === null ? "This PC's preferences cannot be read, so saves into the old server's Data folder are refused here." : LIVE}</p>
      )}
      {list.unread.length > 0 && (
        <Banner tone="warn" title="Folders that could not be read">
          They are left out of this list, with everything in them: {list.unread.join(", ")}
        </Banner>
      )}
      {list.leftovers.length > 0 && (
        <Banner tone="warn" title="Left by a studio save that did not finish">
          The server never reads these; the studio leaves them as they are: {list.leftovers.join(", ")}
        </Banner>
      )}
      <div className={cx("grid shrink-0 gap-3 border-b border-line bg-bg-1 px-3 py-1.5 text-2xs", found && "mr-9", columns)}>
        <SortHeader sortKey="name" label="Name" className="" sort={sort} descending={descending} onSort={onSort} />
        {found && <SortHeader sortKey={null} label="Folder" className="" sort={sort} descending={descending} onSort={onSort} />}
        <SortHeader sortKey="type" label="Type" className="" sort={sort} descending={descending} onSort={onSort} />
        <SortHeader sortKey="size" label="Size" className="justify-end" sort={sort} descending={descending} onSort={onSort} />
      </div>
      <ul ref={scroll} className="min-h-0 flex-1 overflow-y-auto py-0.5" aria-label={found ? "Found in the server's Data folder" : `In ${at || "Data"}`}>
        {shown.length === 0 && <li className="p-6 text-center text-xs text-text-3">{found ? "Nothing found in the server's Data folder." : "This folder is empty."}</li>}
        {shown.map((row) => {
          const Icon = row.opens ? ICON[row.opens] : Folder;
          return (
            <li key={row.path} className="group flex items-center border-b border-line/60 hover:bg-bg-3 focus-within:bg-bg-3">
              <button
                type="button"
                className={cx("grid min-w-0 flex-1 items-center gap-3 px-3 py-2 text-left text-xs focus-visible:outline-offset-[-2px]", columns)}
                title={row.opens ? OPENS_WORDS[row.opens] : `Double-click opens ${row.name}`}
                onDoubleClick={() => activate(row)}
                onKeyDown={(e) => e.key === "Enter" && activate(row)}
              >
                <span className="flex min-w-0 items-center gap-2">
                  <Icon size={14} strokeWidth={1.6} className={cx("shrink-0", row.opens ? "text-text-2" : "text-text-1 group-hover:text-gold")} />
                  <span className="truncate font-medium text-text-0">{row.name}</span>
                </span>
                {found && <span className="truncate font-mono text-2xs text-text-3">{row.folder || "Data"}</span>}
                <span className="truncate text-2xs text-text-3">{row.opens ? row.extension.toUpperCase() || "—" : "Folder"}</span>
                <span className="text-right font-mono text-2xs text-text-3 tabular">{row.opens ? formatBytes(row.size) : ""}</span>
              </button>
              {found && <IconButton icon={FolderOpen} label={`Show ${row.name} in its folder`} className="mr-2 opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 focus:opacity-100" onClick={() => go(row.folder)} />}
            </li>
          );
        })}
      </ul>
      <div className="truncate border-t border-line bg-bg-1 px-3 py-1 font-mono text-2xs text-text-1" aria-live="polite">
        {formatCount(shown.length - files)} folders, {formatCount(files)} files {found ? "found" : `in ${at || "Data"}`} · {list.folder}
      </div>
    </div>
  );
}
