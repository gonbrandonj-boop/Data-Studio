import { lazy, Suspense, useEffect, useMemo, useRef, useState, type FocusEvent, type MouseEvent } from "react";
import { createPortal } from "react-dom";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  FileText,
  FolderOpen,
  ListChecks,
  Terminal,
  FileSpreadsheet,
  Archive,
  AudioLines,
  Boxes,
  Bug,
  ChevronDown,
  ChevronUp,
  Globe2,
  House,
  Image,
  Info,
  Moon,
  RefreshCw,
  FolderX,
  KeyRound,
  Lightbulb,
  Settings,
  Sparkles,
  Sun,
  Table2,
  X,
  PanelRight,
  Pin,
  PanelRightClose,
  PanelRightOpen,
  PanelLeftClose,
  PanelLeftOpen,
  Check,
  CircleHelp,
  ShieldAlert,
  TriangleAlert,
  MessageSquareText,
  BookOpenText,
  LayoutPanelLeft,
  type LucideIcon,
} from "lucide-react";
import { version } from "../../package.json";
import { aloneTabs, isMapTab, useApp, type Tab } from "../stores/app";
import { AREA_NAMES, areaOf, areasOn, shownAll } from "./panes";
import type { AssetType } from "../lib/api";
import { useTheme } from "../lib/useTheme.ts";
import { SahKeysDialog } from "../features/legacy/route";
import { frontClient, usePageAsk, useRootAsk, useShownBeside, useShownRoots } from "../features/legacy/shownRoots";
import { unsavedTabs, untabbed } from "../features/saveAll/documents";
import { DockCommands } from "./frame/DockCommands";
import { unreadOf, unreadSaid } from "./messageRules";
import { waitingCount, waitingLists } from "../features/saveAll/waiting";
import { useChanges } from "../lib/legacy/changeLists";
import { useSetups } from "../lib/legacy/setupApi";
import { useLiveGuard } from "../lib/liveGuard";
import { indicators, type Go, type Tone } from "./statusRules";
import { isRailKey, isRecordsKey, labelOf, tipPlace } from "./railRules";
import { isKeysKey } from "./studioKeys";
import { isFileShowKey } from "../features/table/fileShow.ts";
import { useShellAsked } from "./shellAsk";
import { toggleSurface } from "./surface";
import { useTabDrag } from "./tabDrag";
import { ClientList } from "./ClientList";
import { setSlim, useFrame } from "./frame/frame";
import { RAIL, railWhy, type RailItem } from "./frame/rail";
import { goClientPage, railGo, useActiveClient, useListShown, useRailCurrent } from "./frame/railGo";
import { RailMark } from "./frame/RailMark";
import { runCommand } from "./frame/run";
import { WriteTarget } from "./frame/WriteTarget";
import { NAV, type NavItem } from "./nav";
import type { TabMenuAt } from "./TabMenu";
import { isOpen, type Subject } from "../features/drawer/rules";
import { cx, IconButton } from "./ui/primitives";

const AboutDialog = lazy(() => import("../features/about/AboutDialog"));
const FeedbackDialog = lazy(() => import("../features/about/FeedbackDialog"));
const StudioKeys = lazy(() => import("./KeysOfStudio"));
const RecordsNav = lazy(() => import("../features/records/RecordsNav"));
const UpdatesDialog = lazy(() => import("../features/about/UpdatesDialog"));
const TabMenu = lazy(() => import("./TabMenu"));

/** A dot on a tab holding work that is not saved: amber, the design's colour of a draft. */
function PendingDot({ tabKey }: { tabKey: string }) {
  const what = useApp((s) => s.pending[tabKey]);
  return what ? <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-draft" title={what} /> : null;
}


const ASSET_ICON: Record<AssetType, LucideIcon> = { texture: Image, sound: AudioLines, model: Boxes, effect: Sparkles, world: Globe2 };

/** The same dot on a table tab with unsaved edits. */
function DirtyDot({ tableId }: { tableId: number }) {
  const dirty = useApp((s) => s.tables[tableId]?.state.dirty);
  return dirty ? <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-draft" title="Unsaved edits" /> : null;
}

/** A press on an empty part (`data-drag`) moves the window, a double one maximises it. */
export function dragWindow(e: MouseEvent) {
  const at = e.target as HTMLElement;
  // A press on a button or a tab is its own, not a drag of the window, which takes its click away.
  if (e.buttons !== 1 || !at.closest("[data-drag]") || at.closest("button, [role=dialog], [role=tab]")) return;
  const win = getCurrentWindow();
  if (e.detail === 2) void win.toggleMaximize();
  else void win.startDragging();
}

/** What the top row is told of the right drawer (App.tsx): what it would be about, whether it is on screen, and
 *  whether it is open but gave its room to two tabs side by side. */
export interface Details {
  subject: Subject;
  shown: boolean;
  noRoom: boolean;
}

const NO_ROOM = "Details are open, but two tabs side by side need the room: make the window wider, or show one tab";

/** Shows or hides the right drawer for what is in front; says why when it has nothing to show or no room. */
export function DetailsButton({ subject, shown, noRoom }: Details) {
  const why = subject === "none" ? "Details are of a client's files or a table: bring one to the front" : noRoom ? NO_ROOM : null;
  // Switched on and without room is still on: a press switches it off.
  const on = shown || noRoom;
  return (
    // The reason sits on a span: a disabled button gets no pointer events of its own in every browser.
    <span title={why ?? undefined} className="shrink-0">
      <IconButton
        icon={on ? PanelRightClose : PanelRightOpen}
        // One name, on or off: `aria-pressed` says which.
        label={why ?? "Details: Properties, References, Changes, Problems (Ctrl+Alt+B)"}
        aria-pressed={on}
        disabled={subject === "none"}
        active={on}
        onClick={() => {
          const s = useApp.getState();
          s.setDrawer({ open: !isOpen(s.drawer, subject) });
        }}
      />
    </span>
  );
}

/** The open tabs. They stand in the title line itself (TitleLine.tsx), as Direction D v31 draws them: each a rounded
 *  plane that rests on the line's lower edge, the one in front joined to its document below. */
export function TopRow() {
  const tabs = useApp((s) => s.tabs);
  const activeTab = useApp((s) => s.activeTab);
  const activate = useApp((s) => s.activate);
  const closeTab = useApp((s) => s.closeTab);
  const layout = useApp((s) => s.layout);
  const tables = useApp((s) => s.tables);
  const narrow = useApp((s) => s.narrow);
  const alone = aloneTabs(tabs, tables, narrow);
  const shown = shownAll(tabs, activeTab, layout, alone);
  const strip = useRef<HTMLDivElement>(null);
  const [menu, setMenu] = useState<TabMenuAt | null>(null);
  const drag = useTabDrag();

  // A tab opened or chosen from elsewhere can lie outside a full row, and the row gets narrower with the window or a longer
  // text at its right. The observer also runs once when it starts.
  useEffect(() => {
    const row = strip.current!;
    // A strip too full for its place fades at the side more tabs lie behind, so a tab cut by the edge reads as cut.
    const cut = () => {
      const left = row.scrollLeft > 1, right = row.scrollLeft + row.clientWidth < row.scrollWidth - 1;
      const side = left && right ? "both" : left ? "left" : right ? "right" : null;
      if (side) row.dataset.cut = side;
      else delete row.dataset.cut;
    };
    const seen = new ResizeObserver(() => {
      row.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest", inline: "nearest" });
      cut();
    });
    seen.observe(row);
    row.addEventListener("scroll", cut, { passive: true });
    cut();
    return () => {
      seen.disconnect();
      row.removeEventListener("scroll", cut);
    };
  }, [activeTab, tabs.length]);

  return (
    <>
      <div
        ref={strip}
        role="tablist"
        aria-label="Open editors"
        className="studio-tabs flex h-full min-w-0 items-end overflow-x-auto overflow-y-hidden [scrollbar-width:none]"
        onWheel={(e) => {
          if (!e.shiftKey) e.currentTarget.scrollLeft += e.deltaY;
        }}
      >
        {tabs.map((t) => {
          const active = t.key === activeTab;
          const area = areaOf(layout, t.key);
          const beside = area !== 0;
          const where = `In the ${AREA_NAMES[area]} area`;
          // On screen in the other area: shown, but keys and commands go to the tab in front.
          const behind = !active && shown.includes(t.key);
          return (
            <div
              key={t.key}
              role="tab"
              aria-selected={active}
              data-shown={behind ? "" : undefined}
              data-key={t.key}
              data-look={t.preview ? "" : undefined}
              data-dragged={drag.dragged === t.key ? "" : undefined}
              tabIndex={active ? 0 : -1}
              title={`${t.file ?? t.title}${beside ? `\n${where}` : ""}${behind ? "\nOn screen; keys go to the tab in front" : ""}${t.pinned ? "\nPinned: closing the others leaves it open" : ""}${t.preview ? "\nA look: the next file opened from a document takes its place. Its menu keeps it open" : ""}`}
              onPointerDown={(e) => drag.onPointerDown(t.key, e)}
              onPointerMove={drag.onPointerMove}
              onPointerUp={drag.onPointerUp}
              onPointerCancel={drag.onPointerCancel}
              onKeyDown={(e) => {
                if (e.target !== e.currentTarget || e.altKey || e.ctrlKey || e.metaKey) return;
                const keys = ["ArrowLeft", "ArrowRight", "Home", "End", "Delete"];
                if (!keys.includes(e.key)) return;
                e.preventDefault();
                e.stopPropagation();
                if (e.key === "Delete") {
                  if (t.key !== "dashboard" && !e.repeat) closeTab(t.key);
                  return;
                }
                const step = e.key === "ArrowRight" ? 1 : -1;
                const next = e.key === "Home" ? 0 : e.key === "End" ? tabs.length - 1 : (tabs.indexOf(t) + step + tabs.length) % tabs.length;
                activate(tabs[next]!.key);
                strip.current?.querySelectorAll<HTMLElement>("[role=tab]")[next]?.focus();
              }}
              onClick={() => activate(t.key)}
              // A double click gives the document the whole window, and gives the panels back (surface.ts).
              onDoubleClick={(e) => (e.target as HTMLElement).closest("button") || toggleSurface()}
              // A middle press on a strip wider than its place starts the browser's scrolling, which takes the click away.
              onMouseDown={(e) => e.button === 1 && e.preventDefault()}
              onAuxClick={(e) => e.button === 1 && closeTab(t.key)}
              onContextMenu={(e) => {
                e.preventDefault();
                setMenu({ key: t.key, x: e.clientX, y: e.clientY, from: document.activeElement as HTMLElement | null });
              }}
              className="group flex max-w-[240px] shrink-0 cursor-pointer items-center"
            >
              {t.kind === "dashboard" && <House size={15} strokeWidth={1.65} />}
              {t.kind === "settings" && <Settings size={15} strokeWidth={1.65} />}
              {t.kind === "legacyfile" && <FileText size={15} strokeWidth={1.65} />}
              {t.kind === "archive" && <Archive size={15} strokeWidth={1.65} />}
              {t.kind === "table" && <Table2 size={15} strokeWidth={1.65} />}
              {t.kind === "scene" && <Boxes size={15} strokeWidth={1.65} />}
              {t.kind === "table" && t.tableId !== undefined && <DirtyDot tableId={t.tableId} />}
              {t.asset &&
                (() => {
                  const Icon = ASSET_ICON[t.asset.type];
                  return <Icon size={15} strokeWidth={1.65} />;
                })()}
              {t.kind !== "table" && <PendingDot tabKey={t.key} />}
              {beside && <PanelRight size={12} aria-label={where} className="shrink-0 text-text-3" />}
              <span className="truncate">{t.title}</span>
              {t.pinned ? (
                // A pinned tab has its pin where the others have their close button: one press lets it go.
                <button
                  type="button"
                  aria-label={`Let ${t.title} go: it is pinned`}
                  title="Pinned. Press to let it go"
                  onClick={(e) => {
                    e.stopPropagation();
                    useApp.getState().pinTab(t.key, false);
                  }}
                  className="tab-close text-gold"
                >
                  <Pin size={12} />
                </button>
              ) : t.key !== "dashboard" ? (
                <button
                  type="button"
                  aria-label={`Close ${t.title}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    closeTab(t.key);
                  }}
                  className="tab-close opacity-0 group-hover:opacity-100"
                  style={active ? { opacity: 1 } : undefined}
                >
                  <X size={13} />
                </button>
              ) : (
                <span className="w-1" />
              )}
            </div>
          );
        })}
      </div>
      {menu && (
        <Suspense fallback={null}>
          <TabMenu key={`${menu.key} ${menu.x} ${menu.y}`} at={menu} onClose={() => setMenu(null)} />
        </Suspense>
      )}
    </>
  );
}

const NAV_ICON: Record<string, LucideIcon> = {
  home: House,
  settings: Settings,
  keys: KeyRound,
};

const NAV_ROW = "nav-row flex h-7 w-full shrink-0 items-center gap-2.5 rounded-sm border px-2.5 text-left text-sm font-medium";

/** One of the rail's pages (frame/rail.ts): its drawn mark over its name. Off, it says why and keeps its place. */
function RailEntry({ item, current, client }: { item: RailItem; current: boolean; client: string | null }) {
  const records = useFrame((f) => f.records);
  const shelf = useApp((s) => s.bottomOpen && s.bottomTab === "shelf");
  // The Records list stands in the Clients list's place while it is switched on.
  const list = useListShown() && !records;
  const why = railWhy(item, client);
  return (
    // The reason sits on a span: a disabled button gets no pointer events of its own in every browser.
    <span title={why ?? item.title} className="block">
      <button
        type="button"
        data-label={item.label}
        disabled={!!why}
        aria-current={current ? "page" : undefined}
        aria-expanded={item.id === "clients" ? list : undefined}
        aria-pressed={item.id === "records" ? records : item.id === "shelf" ? shelf : undefined}
        onClick={() => void railGo(item.id)}
        className="rail-item"
      >
        {item.mark === "records" ? <BookOpenText className="rail-mark" size={21} strokeWidth={1.6} aria-hidden /> : <RailMark page={item.mark} />}
        <span>{item.label}</span>
      </button>
    </span>
  );
}

/** One of the studio's own entries under the pages (nav.ts): Settings, a tab of its own, and Keys, a dialog. */
function NavRow({ item, onDialog }: { item: NavItem; onDialog: (dialog: "keys") => void }) {
  const { id, label } = item;
  const project = useApp((s) => s.project);
  const openScreen = useApp((s) => s.openScreen);
  const selected = useApp((s) => "kind" in item && s.tabs.find((t) => t.key === s.activeTab)?.kind === item.kind);
  const why = item.needsProject && !project ? `${label} needs a project: open or create one first` : undefined;
  const Icon = NAV_ICON[id]!;
  return (
    // The reason sits on a span: a disabled button gets no pointer events of its own in every browser.
    <span title={why ?? ("dialog" in item ? "The keys that open a client's encrypted archive" : label)} className="block">
      <button
        type="button"
        // Home and Settings are commands of their own (features/commandRules.ts); the Keys dialog opens from here only.
        data-find={"dialog" in item ? "" : undefined}
        data-label={label}
        disabled={!!why}
        aria-current={selected ? "page" : undefined}
        aria-haspopup={"dialog" in item ? "dialog" : undefined}
        onClick={() => ("kind" in item ? openScreen(item.kind, label) : onDialog(item.dialog))}
        className="rail-tool"
      >
        <Icon size={17} strokeWidth={1.6} />
        <span>{label}</span>
      </button>
    </span>
  );
}

/** Check for updates. Nothing is asked of the update server until this is pressed: the dialog it opens reads the
 *  list of versions then, and only then. */
function UpdatesButton() {
  const [open, setOpen] = useState(false);
  useShellAsked("updates", () => setOpen(true));
  return (
    <span className="relative inline-flex">
      <IconButton icon={RefreshCw} label="Check for updates" aria-haspopup="dialog" onClick={() => setOpen(true)} />
      {/* On the page itself, not in the list: Help's "Check for updates" opens it while the list is hidden. */}
      {open &&
        createPortal(
          <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading …" />}>
            <UpdatesDialog onClose={() => setOpen(false)} />
          </Suspense>,
          document.body,
        )}
    </span>
  );
}

/** The ways to open another document without leaving a working tab. With clients open and the rail wide they are one
 *  row of icons, so the Clients list under them keeps the room. */
function OpenFiles({ compact }: { compact: boolean }) {
  const actions = [
    { icon: Archive, label: "Client archive", open: async () => (await import("../features/legacy/actions")).openClient() },
    { icon: FolderOpen, label: "Extracted folder", open: async () => (await import("../features/legacy/actions")).openExtractedFolder() },
    { icon: FileSpreadsheet, label: "Table file", open: () => useApp.getState().openTableFile() },
    { icon: Image, label: "Picture", open: async () => (await import("../features/legacy/actions")).openPicture() },
  ];
  if (compact)
    return (
      // The heading and its four ways on one line, as a list's header carries its actions.
      <div role="group" aria-label="Open" className="flex shrink-0 items-center">
        <h2 className="nav-heading min-w-0 flex-1">Open</h2>
        {actions.map(({ icon, label, open }) => (
          <IconButton key={label} icon={icon} label={`Open: ${label}`} className="mt-3" onClick={() => void open()} />
        ))}
      </div>
    );
  return (
    <>
      <h2 className="nav-heading">Open</h2>
      {actions.map(({ icon: Icon, label, open }) => (
        <button key={label} type="button" className={cx(NAV_ROW, "border-transparent text-text-1 hover:bg-bg-3 hover:text-text-0")} onClick={() => void open()}>
          <Icon size={17} strokeWidth={1.75} /> {label}
        </button>
      ))}
    </>
  );
}

/** The label of the collapsed rail's row under the pointer or with the keyboard's focus, drawn beside it. Wide, the
 *  rows show their own words and there is none. */
function useRailTip(collapsed: boolean) {
  const [shown, setShown] = useState<{ text: string; left: number; top: number } | null>(null);
  useEffect(() => {
    if (!collapsed) setShown(null);
  }, [collapsed]);
  const tip = (e: MouseEvent<HTMLElement> | FocusEvent<HTMLElement>) => {
    if (!collapsed) return;
    const row = (e.target as Element).closest<HTMLElement>("button");
    // A press gives a row the focus too: its label is for the pointer over it, or for the keyboard's focus.
    if (!row || (e.type === "focus" && !row.matches(":focus-visible"))) return setShown(null);
    const text = labelOf({ label: row.dataset.label ?? row.getAttribute("aria-label") ?? undefined, texts: [...row.childNodes].map((n) => n.textContent ?? "") });
    setShown(text ? { text, ...tipPlace(row.getBoundingClientRect(), window.innerHeight) } : null);
  };
  return { shown, tip, hide: () => setShown(null) };
}

/** The window's left side, as Direction D v31 has it: the rail of pages, each a drawn mark over its name, and beside
 *  it the Clients list while a client's own page is in front (frame/railGo.ts `useListShown`). The list is hidden, not
 *  removed: its dialogs, its keys and what it remembers stay. */
export function Sidebar() {
  const project = useApp((s) => s.project);
  const rail = useApp((s) => s.rail);
  const slim = useFrame((f) => f.slim);
  const clients = useListShown();
  const records = useFrame((f) => f.records);
  // The Records list stands in the Clients list's place while it is switched on.
  const list = clients && !records;
  const [theme, setTheme] = useTheme();
  const [keys, setKeys] = useState(false);
  const [dialog, setDialog] = useState<"about" | "feature" | "bug" | "shortcuts" | null>(null);
  const { shown, tip, hide } = useRailTip(slim);
  useShellAsked("shortcuts", () => setDialog("shortcuts"));
  // F1 lists the studio's keys wherever no view took the key for a list of its own (a table does, and the 3D map).
  // Asked after every other listener has had the press: whoever handled it has said so by then.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!isKeysKey(e)) return;
      setTimeout(() => {
        if (e.defaultPrevented || document.querySelector('[role="dialog"], [aria-modal]')) return;
        setDialog("shortcuts");
      });
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  useShellAsked("about", () => setDialog("about"));
  useShellAsked("feature", () => setDialog("feature"));
  useShellAsked("bug", () => setDialog("bug"));
  const current = useRailCurrent();
  const client = useActiveClient();
  const clientName = useApp((s) => (client === null ? null : (s.archives[client]?.client?.name ?? null)));
  const open = useApp((s) => s.tabs.filter((t) => t.kind === "archive").length);
  // Ctrl+B: the Clients list, shown or hidden. From a table or a picture it brings the client's own page with it.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!isRailKey(e) || document.querySelector('[role="dialog"], [aria-modal]')) return;
      e.preventDefault();
      void railGo("clients");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  // Ctrl+Alt+D: the Records list, shown or hidden. Not with AltGr, which is Ctrl+Alt on Windows and types a character.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!isRecordsKey(e) || e.defaultPrevented || e.getModifierState("AltGraph") || document.querySelector('[role="dialog"], [aria-modal]')) return;
      e.preventDefault();
      void railGo("records");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  // Ctrl+Alt+R: the file of the table in front, shown in its client's Files. Not with AltGr, nor while text is typed.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!isFileShowKey(e) || e.defaultPrevented || e.getModifierState("AltGraph") || document.querySelector('[role="dialog"], [aria-modal]')) return;
      if (e.target instanceof Element && e.target.closest("input, textarea, select, [contenteditable]")) return;
      e.preventDefault();
      void runCommand("file.show");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  // The list asked for with nothing open has done its work once a client is.
  useEffect(() => {
    if (open) useFrame.setState({ listAsked: false });
  }, [open]);

  return (
    <nav aria-label="Studio" data-rail={rail} className="studio-sidebar flex shrink-0">
      <div className="studio-rail" data-slim={slim ? "" : undefined} onMouseOver={tip} onFocus={tip} onMouseLeave={hide} onBlur={hide}>
        {RAIL.map((item, i) => (item ? <RailEntry key={item.id} item={item} current={current === item.id} client={clientName} /> : <span key={i} aria-hidden className="rail-rule" />))}
        <div className="min-h-2 flex-1" />
        <button type="button" data-label={theme === "dark" ? "Switch to light" : "Switch to dark"} title="Switch between light and dark" onClick={() => setTheme(theme === "dark" ? "light" : "dark")} className="rail-tool">
          {theme === "dark" ? <Sun size={17} strokeWidth={1.6} /> : <Moon size={17} strokeWidth={1.6} />}
          <span>{theme === "dark" ? "Light" : "Dark"}</span>
        </button>
        <button type="button" aria-pressed={slim} data-label={slim ? "Show the rail's labels" : "Slim"} title="Slim: the rail as icons alone, and the room to your work" onClick={() => setSlim(!slim)} className="rail-tool">
          {slim ? <PanelLeftOpen size={17} strokeWidth={1.6} /> : <PanelLeftClose size={17} strokeWidth={1.6} />}
          <span>Slim</span>
        </button>
        {NAV.filter((g) => g.title).flatMap((g) => g.items).map((item) => (
          <NavRow key={item.id} item={item} onDialog={() => setKeys(true)} />
        ))}
        <button type="button" data-label="Workspace layouts" aria-haspopup="dialog" title="Workspace layouts: arrange the open documents in areas, keep an arrangement under a name" onClick={() => void runCommand("view.layouts")} className="rail-tool">
          <LayoutPanelLeft size={17} strokeWidth={1.6} />
          <span>Layout</span>
        </button>
      </div>
      {records && (
        <div className="studio-list studio-records flex min-h-0 flex-col">
          <Suspense fallback={null}>
            <RecordsNav />
          </Suspense>
        </div>
      )}
      {/* Open above, the Clients list under it: it scrolls by itself, so the ways to open stay in reach however many
          clients are open. */}
      <div className={cx("studio-list min-h-0 flex-col", list ? "flex" : "hidden")}>
        <div className="studio-links flex min-h-0 flex-1 flex-col overflow-y-auto pb-2">
          <OpenFiles compact />
          <ClientList wide />
        </div>
        <div className="studio-foot shrink-0 border-t border-line py-1.5">
          {/* With no project there is nothing to do on this line: in a low window its room goes to the list above. */}
          <div className={cx("flex h-8 items-center gap-1 pl-2.5 text-xs text-text-2", !project && "[@media(max-height:760px)]:hidden")}>
            {project ? (
              <>
                <span className="min-w-0 flex-1 truncate" title={project.manifest.clientRoot}>
                  {project.manifest.name}
                </span>
                <IconButton icon={FolderX} label="Close project" onClick={() => void useApp.getState().closeProject()} />
              </>
            ) : (
              "No project open"
            )}
          </div>
          <div className="flex items-center gap-1 pl-1">
            <IconButton icon={Info} label="About" aria-haspopup="dialog" onClick={() => setDialog("about")} />
            <IconButton icon={Lightbulb} label="Suggest a feature" aria-haspopup="dialog" onClick={() => setDialog("feature")} />
            <IconButton icon={Bug} label="Report a bug" aria-haspopup="dialog" onClick={() => setDialog("bug")} />
            <UpdatesButton />
            <span className="mr-2 ml-auto font-mono text-2xs text-text-3">v{version}</span>
          </div>
        </div>
      </div>
      {dialog && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading …" />}>
          {dialog === "about" ? <AboutDialog onClose={() => setDialog(null)} /> : dialog === "shortcuts" ? <StudioKeys onClose={() => setDialog(null)} /> : <FeedbackDialog key={dialog} kind={dialog} onClose={() => setDialog(null)} />}
        </Suspense>
      )}
      {keys && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading …" />}>
          <SahKeysDialog onClose={() => setKeys(false)} />
        </Suspense>
      )}
      {shown && (
        <div role="tooltip" style={{ left: shown.left, top: shown.top }} className="pointer-events-none fixed z-50 -translate-y-1/2 rounded-xs border border-line-strong bg-bg-3 px-2 py-1 text-xs whitespace-nowrap text-text-0 float-shadow">
          {shown.text}
        </div>
      )}
    </nav>
  );
}

const SessionPanel = lazy(() => import("./jobs/SessionPanel"));

/** The line at the bottom: Jobs, Output and Messages, which open above it, and what is open. */
// A tone is never colour alone: each that says more than "as usual" has its own mark.
const TONE_MARK: Record<Tone, LucideIcon | null> = { plain: null, ok: Check, warn: TriangleAlert, risk: ShieldAlert, unknown: CircleHelp };
const TONE_TEXT: Record<Tone, string> = {
  plain: "text-text-2",
  ok: "text-text-2 [&>svg]:text-ok",
  warn: "text-warn",
  risk: "bg-err/10 font-semibold text-err",
  unknown: "text-text-3 italic",
};

/** Whether the right drawer has something to show beside `tab`: a table that is no map's, or a client's tab on its
 *  files or its tables (App.tsx `showInspector`). */
export function hasDetails(s: ReturnType<typeof useApp.getState>, tab: Tab | undefined): boolean {
  if (tab?.kind === "table") return tab.tableId !== undefined && !isMapTab(tab, s.tables);
  if (tab?.kind !== "archive" || tab.archiveId === undefined) return false;
  return (useShownRoots.getState()[tab.archiveId] ?? "client") === "client" && useShownBeside.getState()[tab.archiveId] !== "effects";
}

/** Brings a client's tab to the front on its own files, where its facts stand beside it. */
function showClient(s: ReturnType<typeof useApp.getState>, id: number): void {
  const tab = s.tabs.find((t) => t.kind === "archive" && t.archiveId === id);
  if (tab) s.activate(tab.key);
  if ((useShownRoots.getState()[id] ?? "client") !== "client") useRootAsk.setState({ asked: { id, root: "client" } });
  else if (useShownBeside.getState()[id] === "effects") usePageAsk.setState({ asked: { id, to: null } });
}

/** Where a press on an indicator goes: the client's tab and the root it speaks of, or the right drawer. A press
 *  always shows something: where the drawer cannot, it says why. */
export function follow(go: Go, id: number | null, tab?: string): void {
  if (go === "here") return;
  const s = useApp.getState();
  // Recovery: the table that is not kept comes to the front, where its own page says what to do; while all is
  // kept, the Checkpoints page.
  if (go === "recovery") return void (tab && s.tabs.some((t) => t.key === tab) ? s.activate(tab) : runCommand("review.checkpoints"));
  if (go === "waiting") {
    // The Files page of the first client whose change list holds something: the list and its Save are there.
    const first = waitingLists(s, useChanges.getState())[0];
    return void (first && goClientPage(first.id, null));
  }
  if (go === "changes") {
    // The drawer is of a table or of a client's files: from any other tab the first unsaved table comes to the front.
    const front = s.tabs.find((t) => t.key === s.activeTab);
    if (!hasDetails(s, front)) {
      const first = unsavedTabs(s).find((t) => hasDetails(s, t));
      if (first) s.activate(first.key);
      else if (front?.kind === "archive" && front.archiveId !== undefined) showClient(s, front.archiveId);
      else return void s.toast("info", "Review all, in the title line, lists what is not saved; a dot marks each tab that holds it");
    }
  } else if (id !== null) {
    if (go === "server" || go === "databases") {
      const tab = s.tabs.find((t) => t.kind === "archive" && t.archiveId === id);
      if (tab) s.activate(tab.key);
      return void useRootAsk.setState({ asked: { id, root: go === "databases" ? "databases" : "server" } });
    }
    showClient(s, id);
    if (go === "client") return;
  }
  s.setDrawer({ open: true, tab: go === "changes" ? "changes" : "properties" });
  const now = useApp.getState();
  if (areasOn(shownAll(now.tabs, now.activeTab, now.layout, aloneTabs(now.tabs, now.tables, now.narrow))) > 1 && !now.roomy) now.toast("warn", NO_ROOM);
}

/** The client in front, in the status line: itself, its profile, its server folder, its databases, the live guard and
 *  the unsaved work (statusRules.ts). Each is a button that goes where it speaks of. */
function Indicators() {
  const id = useApp(frontClient);
  const archive = useApp((s) => (id === null ? undefined : s.archives[id]));
  const setup = useSetups((s) => (id === null ? undefined : s[id]));
  const live = useLiveGuard((s) => s.live);
  const unsaved = useApp((s) => unsavedTabs(s).length + untabbed(s).length);
  const tabs = useApp((s) => s.tabs);
  const waiting = waitingCount({ tabs }, useChanges());
  const facts = archive?.client;
  const client = facts ? { name: facts.name, path: archive.path, profile: facts.profile?.name ?? null, version: facts.version } : null;
  // The table in front: where a save of it writes. A map's tab has a save of its own, said on its own button.
  const front = useApp((s) => {
    const tab = s.tabs.find((t) => t.key === s.activeTab);
    const info = tab?.tableId === undefined ? undefined : s.tables[tab.tableId];
    return info && !isMapTab(tab!, s.tables) ? info : undefined;
  });
  const table = front ? { title: front.title, file: front.file, editable: front.editable, why: front.readOnlyReason } : null;
  // The open tables' unsaved edits against a crash. One string from the store, so the line is drawn again only when it differs.
  const keptSaid = useApp((s) =>
    JSON.stringify(s.tabs.flatMap((t) => {
      const info = t.tableId === undefined || isMapTab(t, s.tables) ? undefined : s.tables[t.tableId];
      return info?.state.dirty ? [[t.key, t.title, info.archiveId === 0, info.state.stepsTrouble ?? null]] : [];
    })),
  );
  const recovery = useMemo(() => {
    const rows = JSON.parse(keptSaid) as [string, string, boolean, string | null][];
    if (!rows.length) return undefined;
    return {
      kept: rows.filter(([, , file, why]) => !file && why === null).length,
      trouble: rows.flatMap(([tab, title, file, why]) => (!file && why !== null ? [{ tab, title, why }] : [])),
      unkept: rows.flatMap(([tab, title, file]) => (file ? [{ tab, title }] : [])),
    };
  }, [keptSaid]);
  // Where a save writes is the bar's last word, at its right end (frame/WriteTarget.tsx): said once, not here too.
  const list = indicators({ client, setup, live, unsaved, waiting, table, recovery }).filter((i) => i.id !== "target");
  if (!list.length) return null;
  return (
    <div role="group" aria-label={client ? "The client in front" : table ? "The table in front" : "Unsaved work"} className="status-group flex min-w-0 items-center gap-1.5 overflow-hidden">
      {list.map((i) => {
        const Mark = TONE_MARK[i.tone];
        return (
          <button
            key={i.id}
            type="button"
            title={i.title}
            aria-label={`${i.text}. ${i.title}`}
            onClick={() => follow(i.go, id, i.tab)}
            className={cx(
              "status-item flex min-w-0 items-center hover:bg-bg-3 hover:text-text-0",
              TONE_TEXT[i.tone],
              i.keep ? "shrink-0" : "shrink",
              !i.keep && "max-[1279px]:hidden",
            )}
          >
            {Mark && <Mark size={12} aria-hidden className="shrink-0" />}
            <span className="truncate">{i.text}</span>
          </button>
        );
      })}
    </div>
  );
}

export function StatusLine() {
  const documents = useApp((s) => s.tabs.filter((t) => t.kind !== "dashboard" && t.kind !== "settings").length);
  const archives = documents ? `${documents} open ${documents === 1 ? "document" : "documents"}` : "Ready";
  const open = useApp((s) => s.bottomOpen);
  const tab = useApp((s) => s.bottomTab);
  const setBottom = useApp((s) => s.setBottom);
  const logs = useApp((s) => s.logs);
  const jobs = useApp((s) => s.jobs);
  const running = Object.values(jobs).filter((j) => !j.finished).length;
  const errors = logs.filter((l) => l.level === "error").length;
  // What Messages holds that was not looked at: counted until the panel is opened, and while it is open nothing is unread.
  const said = useApp((s) => s.said);
  const [readTo, setReadTo] = useState<number | null>(null);
  const newest = said.at(-1)?.id ?? null, reading = open && tab === "said";
  useEffect(() => void (reading && newest !== null && setReadTo(newest)), [reading, newest]);
  const unread = reading ? 0 : unreadOf(said, readTo);
  // With two tabs on screen: which one keys and commands go to, in words (the gold line says it too).
  const target = useApp((s) => (areasOn(shownAll(s.tabs, s.activeTab, s.layout, aloneTabs(s.tabs, s.tables, s.narrow))) < 2 ? null : (s.tabs.find((t) => t.key === s.activeTab)?.title ?? null)));
  return (
    <footer className="studio-status relative shrink-0 border-t border-line">
      {open && (
        <Suspense fallback={<div className="h-[156px] p-4 text-sm text-text-2">Loading…</div>}>
          <SessionPanel tab={tab} />
        </Suspense>
      )}
      {/* A press here takes no focus, so a cell being edited keeps its editor and its text. */}
      <div className={cx("studio-baseline flex items-center gap-0.5 text-2xs text-text-3", open && "border-t border-line")} onMouseDown={(e) => e.preventDefault()}>
        <DockCommands />
        {(["jobs", "logs", "said", "shelf"] as const).map((t) => (
          <button
            key={t}
            type="button"
            aria-pressed={open && tab === t}
            onClick={() => setBottom(!(open && tab === t), t)}
            className="dock-tab"
          >
            {t === "logs" ? <Terminal size={16} strokeWidth={1.7} /> : t === "jobs" ? <ListChecks size={16} strokeWidth={1.7} /> : t === "said" ? <MessageSquareText size={16} strokeWidth={1.7} /> : <span aria-hidden className="flex h-4 w-4 items-center justify-center [&>svg]:h-4 [&>svg]:w-4"><RailMark page="shelf" /></span>}
            {t === "logs" ? "Output" : t === "jobs" ? "Jobs" : t === "said" ? "Messages" : "Shelf"}
            {t === "logs" && errors > 0 && <span className="rounded-xs bg-err/10 px-1 text-2xs text-err">{errors === 1 ? "1 error" : `${errors} errors`}</span>}
            {t === "jobs" && running > 0 && <span className="rounded-xs bg-gold/10 px-1 text-2xs text-gold">{running} running</span>}
            {t === "said" && unread > 0 && <span data-unread title={unreadSaid(unread)} className="rounded-xs bg-warn/10 px-1 text-2xs text-warn tabular"><span aria-hidden>{unread}</span><span className="sr-only">, {unreadSaid(unread)}</span></span>}
          </button>
        ))}
        <Indicators />
        <div className="flex-1" />
        {target !== null && (
          <span role="status" className="min-w-0 shrink truncate text-text-2" title={`Two tabs are on screen. Keys and commands go to ${target}. Ctrl+1 and Ctrl+2 choose the other; Ctrl+\\ moves the tab back.`}>
            Keys go to <span className="text-text-0">{target}</span>
          </span>
        )}
        {/* The first to give way in a narrow window. */}
        <span
          className="inline-flex min-w-28 shrink-[999] items-center justify-end gap-2 truncate text-right"
          title={archives}
        >
          <span aria-hidden className={cx("size-1.5 rounded-full", running ? "bg-gold" : "bg-ok")} />
          {archives}
        </span>
        <IconButton icon={open ? ChevronDown : ChevronUp} label={open ? "Collapse panel" : "Expand panel"} className="shrink-0" onClick={() => setBottom(!open)} />
        <WriteTarget follow={follow} />
      </div>
    </footer>
  );
}
