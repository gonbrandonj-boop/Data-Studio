// Home, as Direction D v31 draws it (docs/REDESIGN.md, section 0 and D1): the studio's mark and name over the ways
// in; the thing to go on with in a lit card, with what waits for a save beside it; the tools under it; and at the
// right what was opened lately and the clients that are open. Everything it lists is the studio's own: open tabs,
// unsaved work, change lists, and the places and projects opened before (features/home/homeRules.ts).
import { Fragment, Suspense, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { useShellAsked } from "../components/shellAsk";
import {
  AppWindow, ArrowRight, ArrowUpRight, Box, FileArchive, FileLock2, FileSpreadsheet, FileText, Folder, FolderOpen, FolderPlus, Footprints,
  Image, LayoutGrid, Layers, ListChecks, Map as MapIcon, MousePointer2, Plus, Search, Sparkles, Zap, type LucideIcon,
} from "lucide-react";
import { api, type ProjectView, type RecentProject } from "../lib/api";
import { formatDate } from "../lib/format";
import { dropSecondClick } from "../lib/secondClick";
import { saidNotOpened, useApp, type Tab } from "../stores/app";
import { Mark } from "../components/Brand";
import { EntryName } from "../components/EntryName";
import { RailMark, type RailPage } from "../components/frame/RailMark";
import { activeClient, clientName, goClientPage, railGo } from "../components/frame/railGo";
import { runCommand } from "../components/frame/run";
import { OpenLocalMenu } from "../components/frame/TitleMenu";
import { askShell } from "../components/shellAsk";
import { useChanges } from "../lib/legacy/editApi";
import { legacyApi, type RecentPlace } from "../lib/legacy/openApi";
import { keepClient, openClient, openExtractedFolder, openPicture } from "./legacy/actions";
import { OpenFromWindowsDialog, SDataTool } from "./legacy/route";
import { unsavedTabs } from "./saveAll/documents";
import { waitingLists } from "./saveAll/waiting";
import { SessionOffer } from "./workspace/SessionOffer";
import { newScene, openScene } from "./legacy/scene/actions";
import { SceneKeptOffer } from "./legacy/scene/SceneKeptOffer";
import { TablesKeptOffer } from "./table/TablesKeptOffer";
import {
  RECENT_KINDS, TOOL_GROUPS, counted, emptyWords, goneParts, kindWords, recentRows, shownRows, subjectOf, toolWhy,
  type RecentKind, type RecentRow, type Subject, type ToolGroup,
} from "./home/homeRules";
import { lastDocument } from "./home/lastDocument";
import { editSeen, isFirst } from "./home/firstEdit.ts";
import { FirstEditCard, LEVEL_BOX, previewFrom, useLevel, useOffer } from "./home/FirstEditCard";
import { firstEditDone, useFirstEdit } from "./home/firstDone";
import { beginGuided, beginGuidedFor } from "./home/guidedStart";
import { ToolMark, type ToolArt } from "./home/ToolMark";

/** A strip of tabs: Left and Right move, Home and End go to the ends; the chosen one is the only stop of Tab. */
function Strip<T extends string>({ label, tabs, value, onChange, small, children }: {
  label: string;
  tabs: readonly { id: T; label: string; count?: number; warn?: boolean }[];
  value: T;
  onChange: (id: T) => void;
  small?: boolean;
  children?: ReactNode;
}) {
  const row = useRef<HTMLDivElement>(null);
  const onKeyDown = (e: KeyboardEvent) => {
    const at = tabs.findIndex((t) => t.id === value);
    const to = e.key === "ArrowRight" ? at + 1 : e.key === "ArrowLeft" ? at - 1 : e.key === "Home" ? 0 : e.key === "End" ? tabs.length - 1 : -2;
    if (to === -2 || !(e.target as HTMLElement).matches("[role=tab]")) return;
    e.preventDefault();
    const next = tabs[(to + tabs.length) % tabs.length]!;
    onChange(next.id);
    row.current?.querySelector<HTMLElement>(`[data-tab="${next.id}"]`)?.focus();
  };
  return (
    <div ref={row} role="tablist" aria-label={label} className="home-strip" data-size={small ? "small" : undefined} onKeyDown={onKeyDown}>
      {tabs.map((t) => (
        <button key={t.id} type="button" role="tab" data-tab={t.id} aria-selected={t.id === value} tabIndex={t.id === value ? 0 : -1} data-warn={t.warn || undefined} onClick={() => onChange(t.id)}>
          {t.label}
          {t.count !== undefined && t.count > 0 && <b>{t.count.toLocaleString("en-US")}</b>}
        </button>
      ))}
      {children && <div className="home-strip-end">{children}</div>}
    </div>
  );
}

/** One of Home's tools: its drawn mark (or an icon where the design has no drawing for it), its name, and what it
 *  does in a few words. One that works on a client says so in place of those words while none is open, and a press
 *  says it again. */
/** Why a recent row cannot be opened: the path gives its room up before the reason loses a word (seen in the window
 *  2026-12-26: "… is not there a…" in a row 432 wide). The whole of it is the tooltip. */
function GoneWords({ path, gone }: { path: string; gone: string }) {
  const parts = goneParts(path, gone);
  return (
    <span className="flex min-w-0 text-err" title={gone} data-gone-words>
      {parts.path && <span className="shrink-[99999] truncate">{parts.path}</span>}
      {/* The space is text, so the words read as one sentence where they are read out or copied. */}
      <span className="overflow-hidden text-ellipsis whitespace-pre">{parts.path ? ` ${parts.why}` : parts.why}</span>
    </span>
  );
}

function Start({ art, icon: Icon = AppWindow, hint, title, why, onClick, children }: { art?: ToolArt; icon?: LucideIcon; hint?: string; title: string; why?: string | null; onClick: () => void; children: string }) {
  return (
    <button type="button" className="home-tool" title={why ?? title} aria-disabled={why ? true : undefined} onClick={() => (why ? useApp.getState().toast("info", why) : onClick())}>
      <span className="home-tool-art">{art ? <ToolMark art={art} /> : <Icon size={34} strokeWidth={1.4} aria-hidden />}</span>
      <span className="home-tool-copy">
        {children}
        <small>{why ?? hint}</small>
      </span>
      <ArrowUpRight size={13} className="home-tool-go" aria-hidden />
    </button>
  );
}

const TILE: Record<RecentRow["kind"], LucideIcon> = { client: FileArchive, folder: Folder, project: Layers };
const KIND_NAME: Record<RecentRow["kind"], string> = { client: "Client archive", folder: "Extracted folder", project: "Project" };
const TAB_ICON: Record<string, LucideIcon> = { archive: FileArchive, table: FileSpreadsheet, scene: Box, asset: Image, legacyfile: FileText, servermap: MapIcon };
/** The drawn mark of the lit card, by what it is about. */
const TAB_MARK: Record<string, RailPage> = { archive: "clients", table: "grid", scene: "asset", asset: "asset", legacyfile: "files", servermap: "asset" };

type StudioStartProps = {
  recent: RecentProject[];
  places: RecentPlace[];
  loading: boolean;
  unavailable: boolean;
  open: (dir: string, name: string) => Promise<void>;
  setFromWindows: (on: boolean) => void;
  setSDataTool: (on: boolean) => void;
};

/** The parts of a line that are there, with the design's small dot between two of them. */
const dotted = (parts: (ReactNode | false | null | undefined | "")[]): ReactNode =>
  parts.filter(Boolean).map((part, i) => (
    <Fragment key={i}>
      {i > 0 && <i />}
      {part}
    </Fragment>
  ));

/** A place opened before, opened again: a folder as a folder, an archive as a client. */
const openPlace = (p: { kind: "client" | "folder"; path: string }) => (dropSecondClick(), void (p.kind === "folder" ? openExtractedFolder : openClient)(p.path));

function StudioStart({ recent, places, loading, unavailable, open, setFromWindows, setSDataTool }: StudioStartProps) {
  const [filter, setFilter] = useState("");
  const [kind, setKind] = useState<RecentKind>("recent");
  // Null until one is chosen: the first card where Home has one, else what to go on with.
  const [left, setLeft] = useState<"first" | "continue" | "pending" | null>(null);
  const [group, setGroup] = useState<ToolGroup | "all">("quick");
  const tools = useRef<HTMLDivElement>(null);

  const tabs = useApp((s) => s.tabs);
  const tables = useApp((s) => s.tables);
  const pending = useApp((s) => s.pending);
  const archives = useApp((s) => s.archives);
  const front = useApp((s) => activeClient(s));
  const frontName = useApp((s) => clientName(s, activeClient(s)));
  const kept = useApp((s) => s.clients);
  const changes = useChanges();

  const rows = recentRows(places, recent);
  const unsaved = unsavedTabs({ tabs, tables, pending });
  const subject = subjectOf(tabs, lastDocument(), new Set(unsaved.map((t) => t.key)), rows);
  const clients = tabs.flatMap((t) => (t.kind === "archive" && t.archiveId !== undefined && archives[t.archiveId] ? [{ tab: t, id: t.archiveId, archive: archives[t.archiveId]! }] : []));
  const staged = waitingLists({ tabs }, changes);
  const waiting = unsaved.length + staged.reduce((n, c) => n + c.rows, 0);
  const list = shownRows(rows, kind, filter);
  const why = toolWhy(true, frontName);
  // "Your first edit" (home/firstEdit.ts): a studio that has opened one place at most and has seen no edit offers
  // the first item of the client in front to try a level on. The card stands first in the strip, and "Continue
  // working" stays beside it. Once Home has seen an edit it never comes back.
  const firstDone = useFirstEdit((s) => s.done);
  const first = !loading && !unavailable && isFirst({ done: firstDone, client: front !== null, unsaved: unsaved.length, waiting, places: places.length + recent.length });
  const offer = useOffer(first ? front : null);
  const level = useLevel(offer);
  const edited = editSeen({ unsaved: unsaved.length, waiting });
  useEffect(() => void (edited && firstEditDone()), [edited]);
  // The item is read after Home is drawn. Where the pointer or the keyboard is in the column by then, the card is
  // not put under it: it stands as a tab beside "Continue working" (before the picture is drawn, so nothing jumps).
  const leftBox = useRef<HTMLDivElement>(null);
  const offered = offer !== null;
  useLayoutEffect(() => void (offered && left === null && leftBox.current?.matches(":hover, :focus-within") && setLeft("continue")), [offered]); // eslint-disable-line react-hooks/exhaustive-deps
  const shownLeft = left === null || (left === "first" && !offer) ? (offer ? "first" : "continue") : left;
  const tryEdit = () => {
    if (why || front === null) return useApp.getState().toast("info", why ?? "");
    if (offer && shownLeft === "first") return previewFrom(offer, level.text, document.getElementById(LEVEL_BOX));
    void (offer ? beginGuided(offer, null) : beginGuidedFor(front));
  };
  // The names the Clients list shows; `kept` (a rename there) draws this again.
  const nameOf = (id: number | undefined, title: string) => (id === undefined || !kept ? null : (clientName(useApp.getState(), id) ?? title));

  const openRow = (r: RecentRow) => (r.kind === "project" ? (dropSecondClick(), void open(r.path, r.name)) : openPlace({ kind: r.kind, path: r.path }));
  const activate = (key: string) => useApp.getState().activate(key);
  const allTools = () => {
    setGroup("all");
    tools.current?.scrollIntoView({ block: "nearest", behavior: "smooth" });
    tools.current?.querySelector<HTMLElement>("[role=tab][aria-selected=true]")?.focus({ preventScroll: true });
  };

  // Every tool once, by a short name; the lists under them say which stand in which group.
  const tool: Record<string, ReactNode> = {
    scene: <Start art="blade" hint="Build a model from boxes, planes and spheres" title="Build a model from nothing: boxes, planes, cylinders and spheres as separate objects, edited, arranged and exported as a mesh file of the game. It needs no client and no project." onClick={() => void newScene()}>New 3D scene</Start>,
    project: <Start art="solid" hint="A model's objects, steps and checkpoints" title="Open a model's source project (.shmodel): its objects, its steps and its checkpoints." onClick={() => void openScene()}>Open a 3D project…</Start>,
    picture: <Start icon={Image} hint="Inspect or convert a texture" title="Inspect or convert an image or texture." onClick={() => void openPicture()}>Open a picture…</Start>,
    table: <Start art="sheet" hint="Item.SData or another table on disk" title="Choose Item.SData or another client table on disk" onClick={() => void useApp.getState().openTableFile()}>Open a table file…</Start>,
    items: <Start art="cards" hint="Every item of the client in front" why={why} title={`The items of ${frontName ?? "the client in front"}, as its Tables page opens them`} onClick={() => void railGo("items")}>Items</Start>,
    monsters: <Start art="shield" hint="Every monster of the client in front" why={why} title={`The monsters of ${frontName ?? "the client in front"}, as its Tables page opens them`} onClick={() => void railGo("monsters")}>Monsters</Start>,
    maps: <Start icon={MapIcon} hint="The client's maps and the map editor" why={why} title="The maps of the client in front: each opens in the map editor, in 2D, in 3D, with its environment, or to edit" onClick={() => front !== null && goClientPage(front, "maps")}>Maps</Start>,
    effects: <Start icon={Sparkles} hint="The client's effects, played and edited" why={why} title="The effect files of the client in front" onClick={() => front !== null && goClientPage(front, "effects")}>Effects</Start>,
    quick: <Start icon={Zap} hint="A record by its name or number (Ctrl+E)" why={why} title="Quick edit: find a record of the client in front by its name or number and open it to edit" onClick={() => askShell("quick")}>Quick Edit</Start>,
    find: <Start icon={Search} hint="A name, a number, a file or a command (Ctrl+K)" title="Find a command, a file or a record" onClick={() => askShell("find")}>Find</Start>,
    sdata: <Start icon={FileLock2} hint="Writes a new file beside the original" title="Write a new .SData file beside the original, leaving the original unchanged." onClick={() => setSDataTool(true)}>Encrypt or decrypt an SData…</Start>,
    windows: <Start icon={AppWindow} hint="A double click in Windows opens it here" title="A double click on a .sah or .patch in Windows opens it in the studio. Off until you turn it on. This applies to this Windows user only." onClick={() => setFromWindows(true)}>Open .sah and .patch from Windows…</Start>,
  };
  const GROUPS: Record<ToolGroup | "all", string[]> = {
    quick: ["scene", "table", "picture", "items", "maps", "find"],
    creative: ["scene", "project", "picture", "maps", "effects"],
    data: ["table", "quick", "items", "monsters", "sdata", "windows"],
    all: Object.keys(tool),
  };

  const hero = (s: Subject<Tab>) => {
    if (s.kind === "document") {
      const archive = s.tab.archiveId === undefined ? undefined : archives[s.tab.archiveId];
      const own = s.tab.kind === "archive";
      const name = nameOf(s.tab.archiveId, s.tab.title);
      const badge = archive?.client?.profile?.name ?? null;
      // A client's own tab is named by the client, with where it is under it. A document of a client carries its
      // client's name over its own (the tab's title is "client · file" where the two are told apart by it).
      const head = name ? name.replace(/ · data\.sa[hf]$/i, "") : null;
      const of = own ? null : head;
      const cut = own ? (head ?? s.tab.title) : head && s.tab.title.startsWith(`${head} · `) ? s.tab.title.slice(head.length + 3) : s.tab.title;
      const waits = s.tab.archiveId === undefined ? 0 : (changes[s.tab.archiveId]?.rows.length ?? 0);
      const where = own ? archive?.path : s.tab.file;
      return (
        <section className="home-hero" aria-label="Continue working">
          <div className="home-hero-art"><RailMark page={TAB_MARK[s.tab.kind] ?? "files"} /></div>
          <p className="home-hero-of">
            {of ? <b>{of}</b> : <span>{kindWords(s.tab.kind)}</span>}
            {badge && <small>{badge}</small>}
          </p>
          <h2 className="home-hero-title" title={s.tab.title}>{cut}</h2>
          <p className="home-hero-meta">
            {dotted([
              !own && <span>{kindWords(s.tab.kind)}</span>,
              s.unsaved && <span className="home-hero-warn">Unsaved work</span>,
              own && waits > 0 && <span className="home-hero-warn">{counted(waits, "change")} in its change list</span>,
              where && <EntryName name={where} className="min-w-0 text-2xs" />,
            ])}
          </p>
          <div className="home-hero-actions">
            <button type="button" className="home-button studio-main" onClick={() => activate(s.tab.key)}>Continue editing<ArrowRight size={15} aria-hidden /></button>
            {s.tab.archiveId !== undefined && <button type="button" className="home-button" data-kind="quiet" title="The files of this document's client" onClick={() => void railGo("files")}>Browse client</button>}
            <button type="button" className="home-button" data-kind="quiet" title="Find a command, a file or a record (Ctrl+K)" onClick={() => askShell("find")}><Search size={15} aria-hidden />Find</button>
          </div>
          {s.others.length > 0 && (
            <div className="home-hero-others" aria-label="Other open documents">
              {s.others.map((t) => {
                const Icon = TAB_ICON[t.kind] ?? FileText;
                return <button key={t.key} type="button" title={t.title} onClick={() => activate(t.key)}><Icon size={15} aria-hidden /><span>{t.title}</span></button>;
              })}
            </div>
          )}
        </section>
      );
    }
    if (s.kind === "recent") {
      return (
        <section className="home-hero" aria-label="Continue working">
          <div className="home-hero-art"><RailMark page={s.row.kind === "project" ? "shelf" : s.row.kind === "folder" ? "files" : "clients"} /></div>
          <p className="home-hero-of"><span>{KIND_NAME[s.row.kind]} · opened {formatDate(s.row.openedMs)}</span></p>
          <h2 className="home-hero-title" title={s.row.name}>{s.row.name}</h2>
          <p className="home-hero-meta"><EntryName name={s.row.path} className="min-w-0 text-2xs" /></p>
          <div className="home-hero-actions">
            <button type="button" className="home-button studio-main" title={s.row.path} onClick={() => openRow(s.row)}>Open again<ArrowRight size={15} aria-hidden /></button>
            <button type="button" className="home-button" data-kind="quiet" title="An old Shaiya client's data.sah or data.saf. It opens without a project: what you change waits for Save, which writes it into the client." onClick={() => void openClient()}>Open another client…</button>
          </div>
          {s.others.length > 0 && (
            <div className="home-hero-others" aria-label="Opened before">
              {s.others.map((r) => {
                const Icon = TILE[r.kind];
                return <button key={r.key} type="button" title={r.path} onClick={() => openRow(r)}><Icon size={15} aria-hidden /><span>{r.name}</span></button>;
              })}
            </div>
          )}
        </section>
      );
    }
    return (
      <section className="home-hero" aria-label="Start here">
        <div className="home-hero-art"><Mark size={200} /></div>
        <p className="home-hero-of"><span>Start here</span></p>
        <h2 className="home-hero-title">Open a client</h2>
        <p className="home-hero-text">{"Your game's data, opened and edited: an old Shaiya client's data.sah, an extracted Data folder, or one table. Nothing is written until you save."}</p>
        <div className="home-hero-actions">
          <button type="button" className="home-button studio-main" title="An old Shaiya client's data.sah or data.saf. It opens without a project: what you change waits for Save, which writes it into the client." onClick={() => void openClient()}>Open a client archive…</button>
          <button type="button" className="home-button" data-kind="quiet" title="Open an old client's extracted Data folder without a project. Save writes changes to the folder and keeps the old files in the studio's own folder." onClick={() => void openExtractedFolder()}>Open an extracted folder…</button>
        </div>
      </section>
    );
  };

  return (
    <div className="home-page">
      <div className="home-body">
        <header className="home-head">
          <Mark size={60} className="home-brand" />
          <div className="home-name">
            <small>SHAIYA</small>
            <h1>Data Studio</h1>
          </div>
          <div className="home-commands">
            <button type="button" className="home-button" data-kind="accent" title="Every tool of Home in one list" onClick={allTools}><LayoutGrid size={16} aria-hidden />All tools</button>
            <button type="button" className="home-button" data-kind="quiet" data-home-try aria-disabled={why ? true : undefined} title={why ?? "Try a guided edit: an item's level, checked before anything is written"} onClick={tryEdit}><Footprints size={16} aria-hidden />Try an edit</button>
            <button type="button" className="home-button" title="Build a model from nothing: it needs no client and no project" onClick={() => void newScene()}><Plus size={16} aria-hidden />New 3D scene</button>
            <button type="button" className="home-button" data-kind="tinted" aria-disabled={why ? true : undefined} title={why ?? `The files of ${frontName}`} onClick={() => (why ? useApp.getState().toast("info", why) : void railGo("files"))}><FileArchive size={16} aria-hidden />Browse files</button>
            <OpenLocalMenu />
          </div>
        </header>

        <div className="home-left" ref={leftBox}>
          <SessionOffer />
          <TablesKeptOffer />
          <SceneKeptOffer />
          <Strip label="What to go on with" tabs={[...(offer ? [{ id: "first" as const, label: "Your first edit" }] : []), { id: "continue" as const, label: "Continue working" }, { id: "pending" as const, label: "Pending changes", count: waiting, warn: waiting > 0 }]} value={shownLeft} onChange={setLeft} />
          {shownLeft === "first" && offer ? (
            <FirstEditCard offer={offer} client={(frontName ?? "Client").replace(/ · data\.sa[hf]$/i, "")} badge={archives[offer.archiveId]?.client?.profile?.name ?? null} text={level.text} onText={level.set} />
          ) : shownLeft !== "pending" ? hero(subject) : (
            <section className="home-rows" aria-label="Pending changes">
              {waiting === 0 && <p className="home-empty">Nothing waits for a save: every open document is saved, and no open client has a change in its list.</p>}
              {unsaved.map((t) => {
                const Icon = TAB_ICON[t.kind] ?? FileText;
                return (
                  <div key={t.key} className="home-row">
                    <button type="button" className="home-row-main" title={t.file ?? t.title} onClick={() => activate(t.key)}>
                      <span className="home-row-tile"><Icon size={18} aria-hidden /></span>
                      <span className="home-row-words"><b>{t.title}</b><span>{kindWords(t.kind)}</span></span>
                      <span className="home-row-state" data-tone="warn">Unsaved work</span>
                      <ArrowUpRight size={13} className="home-row-go" aria-hidden />
                    </button>
                  </div>
                );
              })}
              {staged.map((c) => (
                <div key={c.key} className="home-row">
                  <button type="button" className="home-row-main" title={`${archives[c.id]?.path ?? c.title}\nIts Files page has the list and Save, which writes it into the client`} onClick={() => goClientPage(c.id, null)}>
                    <span className="home-row-tile"><FileArchive size={18} aria-hidden /></span>
                    <span className="home-row-words"><b>{nameOf(c.id, c.title)}</b><span>Saved in its change list, not in the client yet</span></span>
                    <span className="home-row-state">{counted(c.rows, "change")}</span>
                    <ArrowUpRight size={13} className="home-row-go" aria-hidden />
                  </button>
                </div>
              ))}
              {waiting > 0 && (
                <div className="home-hero-actions">
                  <button type="button" className="home-button" title="Review all changes, in every table and client" onClick={() => void runCommand("review.all")}><ListChecks size={16} aria-hidden />Review all…</button>
                </div>
              )}
            </section>
          )}

          <div ref={tools}>
            <Strip label="Tools" tabs={group === "all" ? [...TOOL_GROUPS, { id: "all" as const, label: "All tools" }] : TOOL_GROUPS} value={group} onChange={setGroup} />
          </div>
          <div className="home-tools">
            {GROUPS[group].map((id) => <div key={id} className="contents">{tool[id]}</div>)}
          </div>
          <p className="home-drop"><MousePointer2 size={15} aria-hidden />Drop a table, image, data.sah or data.saf anywhere in this window to open it.</p>
        </div>

        <aside className="home-right" aria-label="Recent work" aria-busy={loading}>
          <Strip label="Opened lately" small tabs={RECENT_KINDS} value={kind} onChange={setKind}>
            {rows.length > 5 && (
              <label className="home-filter">
                <Search size={13} aria-hidden />
                <input type="search" aria-label="Filter recent projects and clients" placeholder="Filter…" value={filter} onChange={(e) => setFilter(e.target.value)} />
              </label>
            )}
          </Strip>
          {unavailable && <p role="status" className="text-xs text-warn">Some recent entries could not be loaded. You can still open files directly.</p>}
          <div className="home-rows">
            {loading ? <p className="home-empty">Loading recent work…</p> : list.length === 0 ? <p className="home-empty">{emptyWords(kind, filter, rows.length > 0)}</p> : list.map((r) => {
              const Icon = TILE[r.kind];
              return (
                <div key={r.key} className="home-row">
                  <button type="button" className="home-row-main" title={r.kept ? `${r.path}\nKept as a project in ${r.kept}` : r.path} onClick={() => openRow(r)}>
                    <span className="home-row-tile"><Icon size={18} aria-hidden /></span>
                    <span className="home-row-words">
                      <b data-gone={r.gone ? "" : undefined}>{r.name}</b>
                      {r.gone ? <GoneWords path={r.path} gone={r.gone} /> : <EntryName name={r.path} />}
                    </span>
                    {r.kept && <span className="home-row-state">project</span>}
                    <span className="home-row-when">{formatDate(r.openedMs)}</span>
                  </button>
                  {r.kind === "client" && !r.gone && !r.kept && (
                    <button type="button" className="home-row-more" aria-label={`Keep ${r.name} as a project…`} title={"Keep as a project…\nMove this client's change list and settings to a project you can open from Recent projects. The client's own files are not touched."} onClick={() => void keepClient(r.path)}>
                      <FolderPlus size={16} aria-hidden />
                    </button>
                  )}
                </div>
              );
            })}
          </div>

          {clients.length > 0 && (
            <section aria-label="Open clients">
              <div className="home-section-head">
                <h2>Clients</h2>
                <span>{clients.length}</span>
                <button type="button" title="The Clients list, beside the client in front (Ctrl+B)" onClick={() => void railGo("clients")}>View all <ArrowRight size={13} className="inline" aria-hidden /></button>
              </div>
              {clients.map((c) => {
                const waits = changes[c.id]?.rows.length ?? 0;
                return (
                  <button key={c.tab.key} type="button" className="home-client" title={c.archive.path} onClick={() => activate(c.tab.key)}>
                    <FolderOpen size={16} aria-hidden />
                    <b>{nameOf(c.id, c.tab.title)}</b>
                    {c.archive.client?.profile?.name && <small>{c.archive.client.profile.name}</small>}
                    {waits > 0 && <em data-tone="warn">{counted(waits, "change")} waiting</em>}
                    <em data-active={c.id === front ? "" : undefined}>{c.id === front ? "Active" : "Open"}</em>
                  </button>
                );
              })}
            </section>
          )}
        </aside>
      </div>
    </div>
  );
}

export default function Welcome() {
  const switchProject = useApp((s) => s.switchProject);
  const [recent, setRecent] = useState<RecentProject[]>([]);
  const [places, setPlaces] = useState<RecentPlace[]>([]);
  const [loading, setLoading] = useState(true);
  const [unavailable, setUnavailable] = useState(false);
  const [sdataTool, setSDataTool] = useState(false);
  const [fromWindows, setFromWindows] = useState(false);
  useShellAsked("sdata", () => setSDataTool(true));
  useShellAsked("fromWindows", () => setFromWindows(true));

  useEffect(() => {
    void Promise.all([
      api.projectRecent().then(setRecent).catch(() => setUnavailable(true)),
      legacyApi.places().then(setPlaces).catch(() => setUnavailable(true)),
    ]).then(() => setLoading(false));
  }, []);

  const open = async (dir: string, name: string) => {
    try {
      let view!: ProjectView;
      // Asked first: a project's opening closes the tabs of files opened from a client, with what they hold.
      if (!(await switchProject(async () => (view = await api.projectOpen(dir)), undefined, true))) return;
      // A project brings its client's tab to the front, with the list kept in the project.
      const sah = view.manifest.archives[0];
      if (sah) await openClient(sah);
    } catch (e) {
      saidNotOpened(name, e);
    }
  };

  const dialogs = (
    <>
      {sdataTool && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading …" />}>
          <SDataTool onClose={() => setSDataTool(false)} />
        </Suspense>
      )}
      {fromWindows && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading …" />}>
          <OpenFromWindowsDialog onClose={() => setFromWindows(false)} />
        </Suspense>
      )}
    </>
  );

  return (
    <>
      <StudioStart recent={recent} places={places} open={open} loading={loading} unavailable={unavailable} setFromWindows={setFromWindows} setSDataTool={setSDataTool} />
      {dialogs}
    </>
  );
}
