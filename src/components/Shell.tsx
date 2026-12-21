import { Fragment, lazy, Suspense, useEffect, useRef, useState, type FocusEvent, type MouseEvent } from "react";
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
  Minus,
  Moon,
  RefreshCw,
  FolderX,
  KeyRound,
  Lightbulb,
  Settings,
  Sparkles,
  Square,
  Sun,
  Table2,
  X,
  Copy,
  PanelRight,
  PanelRightClose,
  PanelRightOpen,
  PanelLeftClose,
  PanelLeftOpen,
  Check,
  CircleHelp,
  ShieldAlert,
  TriangleAlert,
  type LucideIcon,
} from "lucide-react";
import { version } from "../../package.json";
import { aloneTabs, isMapTab, useApp, type Tab } from "../stores/app";
import { areaOf, shownIn } from "./panes";
import type { AssetType } from "../lib/api";
import { useTheme } from "../lib/useTheme.ts";
import { SahKeysDialog } from "../features/legacy/route";
import { frontClient, usePageAsk, useRootAsk, useShownBeside, useShownRoots } from "../features/legacy/shownRoots";
import { unsavedTabs, untabbed } from "../features/saveAll/documents";
import { useSetups } from "../lib/legacy/setupApi";
import { useLiveGuard } from "../lib/liveGuard";
import { indicators, type Go, type Tone } from "./statusRules";
import { isRailKey, labelOf, tipPlace } from "./railRules";
import { Brand } from "./Brand";
import { ClientList } from "./ClientList";
import { FindButton } from "./FindLayer";
import { NAV, type NavItem } from "./nav";
import { QuickEdit } from "./QuickEdit";
import type { TabMenuAt } from "./TabMenu";
import { isOpen, type Subject } from "../features/drawer/rules";
import { cx, IconButton } from "./ui/primitives";

const AboutDialog = lazy(() => import("../features/about/AboutDialog"));
const FeedbackDialog = lazy(() => import("../features/about/FeedbackDialog"));
const UpdatesDialog = lazy(() => import("../features/about/UpdatesDialog"));
const TabMenu = lazy(() => import("./TabMenu"));
const SaveAll = lazy(() => import("./SaveAll")); // what is unsaved, and Save all: outside the startup chunk

/** A gold dot on a tab holding work that is not saved. */
function PendingDot({ tabKey }: { tabKey: string }) {
  const what = useApp((s) => s.pending[tabKey]);
  return what ? <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-gold" title={what} /> : null;
}


const ASSET_ICON: Record<AssetType, LucideIcon> = { texture: Image, sound: AudioLines, model: Boxes, effect: Sparkles, world: Globe2 };

/** A gold dot on a table tab with unsaved edits. */
function DirtyDot({ tableId }: { tableId: number }) {
  const dirty = useApp((s) => s.tables[tableId]?.state.dirty);
  return dirty ? <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-gold" title="Unsaved edits" /> : null;
}

/** A press on an empty part (`data-drag`) moves the window, a double one maximises it. */
function dragWindow(e: MouseEvent) {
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
function DetailsButton({ subject, shown, noRoom }: Details) {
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

/** The window's one top row: the tabs, what is not saved, the right drawer's button and the window buttons. */
export function TopRow({ details }: { details: Details }) {
  const tabs = useApp((s) => s.tabs);
  const activeTab = useApp((s) => s.activeTab);
  const activate = useApp((s) => s.activate);
  const closeTab = useApp((s) => s.closeTab);
  const layout = useApp((s) => s.layout);
  const tables = useApp((s) => s.tables);
  const narrow = useApp((s) => s.narrow);
  const alone = aloneTabs(tabs, tables, narrow);
  const shown = shownIn(tabs, activeTab, layout, alone);
  const [maximized, setMaximized] = useState(false);
  const win = getCurrentWindow();
  const strip = useRef<HTMLDivElement>(null);
  const [menu, setMenu] = useState<TabMenuAt | null>(null);

  useEffect(() => {
    void win.isMaximized().then(setMaximized);
    const un = win.onResized(() => void win.isMaximized().then(setMaximized));
    return () => {
      void un.then((f) => f());
    };
  }, [win]);
  // A tab opened or chosen from elsewhere can lie outside a full row, and the row gets narrower with the window or a longer
  // text at its right. The observer also runs once when it starts.
  useEffect(() => {
    const row = strip.current!;
    const seen = new ResizeObserver(() => row.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest", inline: "nearest" }));
    seen.observe(row);
    return () => seen.disconnect();
  }, [activeTab, tabs.length]);

  return (
    <header className="flex h-10 shrink-0 items-center" onMouseDown={dragWindow}>
      <div
        ref={strip}
        role="tablist"
        aria-label="Open editors"
        className="studio-tabs flex h-full min-w-0 items-center gap-0.5 overflow-x-auto overflow-y-hidden [scrollbar-width:none]"
        onWheel={(e) => {
          if (!e.shiftKey) e.currentTarget.scrollLeft += e.deltaY;
        }}
      >
        {tabs.map((t) => {
          const active = t.key === activeTab;
          const beside = areaOf(layout, t.key) === 1;
          // On screen in the other area: shown, but keys and commands go to the tab in front.
          const behind = !active && shown.includes(t.key);
          return (
            <div
              key={t.key}
              role="tab"
              aria-selected={active}
              data-shown={behind ? "" : undefined}
              tabIndex={active ? 0 : -1}
              title={`${t.file ?? t.title}${beside ? "\nIn the second area" : ""}${behind ? "\nOn screen; keys go to the tab in front" : ""}`}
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
              // A middle press on a strip wider than its place starts the browser's scrolling, which takes the click away.
              onMouseDown={(e) => e.button === 1 && e.preventDefault()}
              onAuxClick={(e) => e.button === 1 && closeTab(t.key)}
              onContextMenu={(e) => {
                e.preventDefault();
                setMenu({ key: t.key, x: e.clientX, y: e.clientY, from: document.activeElement as HTMLElement | null });
              }}
              className={cx(
                "group flex h-7 max-w-[240px] shrink-0 cursor-pointer items-center gap-2 rounded-sm border pr-1.5 pl-3 text-sm",
                active ? "border-line bg-bg-0 text-text-0" : "border-transparent text-text-2 hover:bg-bg-3 hover:text-text-0",
              )}
            >
              {t.kind === "dashboard" && <House size={14} className={active ? "text-gold" : "text-text-3"} />}
              {t.kind === "settings" && <Settings size={14} className={active ? "text-gold" : "text-text-3"} />}
              {t.kind === "legacyfile" && <FileText size={14} className={active ? "text-gold" : "text-text-3"} />}
              {t.kind === "archive" && <Archive size={13} className={active ? "text-gold" : "text-text-3"} />}
              {t.kind === "table" && <Table2 size={13} className={active ? "text-gold" : "text-text-3"} />}
              {t.kind === "table" && t.tableId !== undefined && <DirtyDot tableId={t.tableId} />}
              {t.asset &&
                (() => {
                  const Icon = ASSET_ICON[t.asset.type];
                  return <Icon size={13} className={active ? "text-gold" : "text-text-3"} />;
                })()}
              {t.kind !== "table" && <PendingDot tabKey={t.key} />}
              {beside && <PanelRight size={12} aria-label="In the second area" className="shrink-0 text-text-3" />}
              <span className={cx("truncate", (t.kind === "archive" || t.kind === "table" || t.kind === "asset") && "font-mono text-xs")}>{t.title}</span>
              {t.key !== "dashboard" ? (
                <button
                  type="button"
                  aria-label={`Close ${t.title}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    closeTab(t.key);
                  }}
                  className="flex h-5 w-5 items-center justify-center rounded-xs text-text-3 opacity-0 group-hover:opacity-100 hover:bg-bg-4 hover:text-text-0 aria-selected:opacity-100"
                  style={active ? { opacity: 1 } : undefined}
                >
                  <X size={12} />
                </button>
              ) : (
                <span className="w-1.5" />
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
      <div className="h-full min-w-12 flex-1" data-drag />
      <Suspense fallback={<span className="w-7 shrink-0" />}>
        <SaveAll />
      </Suspense>
      <DetailsButton {...details} />
      <div data-window className="ml-2 flex h-full shrink-0 items-stretch">
        <button type="button" aria-label="Minimize" className="flex w-11 items-center justify-center text-text-2 hover:bg-bg-3 hover:text-text-0" onClick={() => void win.minimize()}>
          <Minus size={14} />
        </button>
        <button type="button" aria-label={maximized ? "Restore" : "Maximize"} className="flex w-11 items-center justify-center text-text-2 hover:bg-bg-3 hover:text-text-0" onClick={() => void win.toggleMaximize()}>
          {maximized ? <Copy size={12} /> : <Square size={12} />}
        </button>
        <button type="button" aria-label="Close" className="flex w-11 items-center justify-center text-text-2 hover:bg-err hover:text-bg-0" onClick={() => void win.close()}>
          <X size={15} />
        </button>
      </div>
    </header>
  );
}

const NAV_ICON: Record<string, LucideIcon> = {
  home: House,
  settings: Settings,
  keys: KeyRound,
};

const NAV_ROW = "nav-row flex h-9 w-full shrink-0 items-center gap-[11px] rounded-sm border px-2.5 text-left text-sm font-medium";

function NavRow({ item, onDialog }: { item: NavItem; onDialog: (dialog: "keys") => void }) {
  const { id, label } = item;
  const project = useApp((s) => s.project);
  const openScreen = useApp((s) => s.openScreen);
  const selected = useApp((s) => "kind" in item && s.tabs.find((t) => t.key === s.activeTab)?.kind === item.kind);
  const why = item.needsProject && !project ? `${label} needs a project: open or create one first` : undefined;
  const Icon = NAV_ICON[id]!;
  return (
    // The reason sits on a span: a disabled button gets no pointer events of its own in every browser.
    <span title={why} className="block">
      <button
        type="button"
        // Home and Settings are commands of their own (features/commandRules.ts); the Keys dialog opens from here only.
        data-find={"dialog" in item ? "" : undefined}
        disabled={!!why}
        aria-current={selected ? "page" : undefined}
        onClick={() => ("kind" in item ? openScreen(item.kind, label) : onDialog(item.dialog))}
        className={cx(
          NAV_ROW,
          selected ? "border-line bg-bg-2 text-text-0 in-[.light]:bg-bg-0" : "border-transparent",
          why ? "cursor-not-allowed text-text-3" : !selected && "text-text-1 hover:bg-bg-3 hover:text-text-0",
        )}
      >
        <Icon size={17} strokeWidth={1.75} className={cx("shrink-0", selected && "text-gold", why && "opacity-50")} />
        {label}
      </button>
    </span>
  );
}

/** Check for updates. It checks once when the app starts: a newer version gets a toast, and a gold dot
 *  here for the rest of the run. */
function UpdatesButton() {
  const [open, setOpen] = useState(false);
  const [newer, setNewer] = useState<string | null>(null);
  useEffect(() => {
    const tell = (v: string) => useApp.getState().toast("info", `Version ${v} is available: open Check for updates at the bottom of the sidebar`);
    void import("../features/about/updates").then((u) => u.checkAtStart(u.UPDATES_URL, version, tell)).then(setNewer);
  }, []);
  return (
    <span className="relative inline-flex">
      <IconButton icon={RefreshCw} label={newer ? `Check for updates: version ${newer} is available` : "Check for updates"} aria-haspopup="dialog" onClick={() => setOpen(true)} />
      {newer && <span className="pointer-events-none absolute top-1 right-1 h-1.5 w-1.5 rounded-full bg-gold" />}
      {open && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading …" />}>
          <UpdatesDialog onClose={() => setOpen(false)} />
        </Suspense>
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

export function Sidebar() {
  const project = useApp((s) => s.project);
  const rail = useApp((s) => s.rail);
  const [theme, setTheme] = useTheme();
  const [keys, setKeys] = useState(false);
  const [dialog, setDialog] = useState<"about" | "feature" | "bug" | null>(null);
  const { shown, tip, hide } = useRailTip(rail === "icons");
  const documents = useApp((s) => s.tabs.length > 1);
  const clients = useApp((s) => s.tabs.some((t) => t.kind === "archive"));
  // Ctrl+B: the rail wide, or collapsed to icons.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!isRailKey(e) || document.querySelector('[role="dialog"], [aria-modal]')) return;
      e.preventDefault();
      const s = useApp.getState();
      s.setRail(s.rail === "wide" ? "icons" : "wide");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <nav aria-label="Studio" data-rail={rail} className={cx("studio-sidebar flex shrink-0 flex-col", rail === "wide" ? "w-[228px]" : "w-[52px]")} onMouseOver={tip} onFocus={tip} onMouseLeave={hide} onBlur={hide}>
      <div className={rail === "wide" ? "px-2 pt-[18px] pb-3.5" : "flex justify-center pt-[18px] pb-3.5"} onMouseDown={dragWindow} data-drag>
        <Brand compact={rail === "icons"} />
      </div>
      <FindButton />
      <QuickEdit />
      {/* Home and Open above, Studio below, the Clients list between them: it scrolls by itself, so those stay in
          reach however many clients are open. In a window too low for all of it, the whole of this scrolls. */}
      <div className="studio-links -mx-3 flex min-h-0 flex-1 flex-col overflow-y-auto px-3 pb-2">
        {NAV.map((g) => (
          <Fragment key={g.title}>
            <div className="flex shrink-0 flex-col gap-0.5">
              {g.title && <h2 className="nav-heading">{g.title}</h2>}
              {g.items.map((item) => (
                <NavRow key={item.id} item={item} onDialog={() => setKeys(true)} />
              ))}
              {!g.title && documents && <OpenFiles compact={clients && rail === "wide"} />}
            </div>
            {!g.title && <ClientList wide={rail === "wide"} />}
          </Fragment>
        ))}
      </div>
      <div className="studio-foot shrink-0 border-t border-line py-2">
        {/* With no project there is nothing to do on this line: in a low window its room goes to the lists above. */}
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
        <button
          type="button"
          aria-pressed={rail === "icons"}
          data-label={rail === "wide" ? undefined : "Show the labels (Ctrl+B)"}
          title={rail === "wide" ? "Leaves the icons and gives the room to your work (Ctrl+B)" : undefined}
          onClick={() => useApp.getState().setRail(rail === "wide" ? "icons" : "wide")}
          className={cx(NAV_ROW, "border-transparent text-text-1 hover:bg-bg-3 hover:text-text-0")}
        >
          {rail === "wide" ? <PanelLeftClose size={17} strokeWidth={1.75} /> : <PanelLeftOpen size={17} strokeWidth={1.75} />}
          Collapse
          <kbd aria-hidden="true" className="ml-auto font-mono text-2xs whitespace-nowrap">
            Ctrl B
          </kbd>
        </button>
        <button
          type="button"
          onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
          className={cx(NAV_ROW, "border-transparent text-text-1 hover:bg-bg-3 hover:text-text-0")}
        >
          {theme === "dark" ? <Sun size={17} strokeWidth={1.75} /> : <Moon size={17} strokeWidth={1.75} />}
          {theme === "dark" ? "Switch to light" : "Switch to dark"}
        </button>
        <div className="mt-1 flex items-center gap-1 pl-1">
          <IconButton icon={Info} label="About" aria-haspopup="dialog" onClick={() => setDialog("about")} />
          <IconButton icon={Lightbulb} label="Suggest a feature" aria-haspopup="dialog" onClick={() => setDialog("feature")} />
          <IconButton icon={Bug} label="Report a bug" aria-haspopup="dialog" onClick={() => setDialog("bug")} />
          <UpdatesButton />
          <span className="ml-auto mr-2 font-mono text-2xs text-text-3">v{version}</span>
        </div>
      </div>
      {dialog && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading …" />}>
          {dialog === "about" ? <AboutDialog onClose={() => setDialog(null)} /> : <FeedbackDialog key={dialog} kind={dialog} onClose={() => setDialog(null)} />}
        </Suspense>
      )}
      {keys && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading …" />}>
          <SahKeysDialog onClose={() => setKeys(false)} />
        </Suspense>
      )}
      {shown && (
        <div role="tooltip" style={{ left: shown.left, top: shown.top }} className="pointer-events-none fixed z-50 -translate-y-1/2 rounded-xs border border-line-strong bg-bg-3 px-2 py-1 text-xs whitespace-nowrap text-text-0 shadow-lg">
          {shown.text}
        </div>
      )}
    </nav>
  );
}

const SessionPanel = lazy(() => import("./jobs/SessionPanel"));

/** The line at the bottom: Output and Jobs, which open above it, and what is open. */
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
export function follow(go: Go, id: number | null): void {
  const s = useApp.getState();
  if (go === "changes") {
    // The drawer is of a table or of a client's files: from any other tab the first unsaved table comes to the front.
    const front = s.tabs.find((t) => t.key === s.activeTab);
    if (!hasDetails(s, front)) {
      const first = unsavedTabs(s).find((t) => hasDetails(s, t));
      if (first) s.activate(first.key);
      else if (front?.kind === "archive" && front.archiveId !== undefined) showClient(s, front.archiveId);
      else return void s.toast("info", "Save all (Ctrl+Shift+S) lists what is not saved; a gold dot marks each tab that holds it");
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
  if (shownIn(now.tabs, now.activeTab, now.layout, aloneTabs(now.tabs, now.tables, now.narrow))[1] !== null && !now.roomy) now.toast("warn", NO_ROOM);
}

/** The client in front, in the status line: itself, its profile, its server folder, its databases, the live guard and
 *  the unsaved work (statusRules.ts). Each is a button that goes where it speaks of. */
function Indicators() {
  const id = useApp(frontClient);
  const archive = useApp((s) => (id === null ? undefined : s.archives[id]));
  const setup = useSetups((s) => (id === null ? undefined : s[id]));
  const live = useLiveGuard((s) => s.live);
  const unsaved = useApp((s) => unsavedTabs(s).length + untabbed(s).length);
  const facts = archive?.client;
  const client = facts ? { name: facts.name, path: archive.path, profile: facts.profile?.name ?? null, version: facts.version } : null;
  const list = indicators({ client, setup, live, unsaved });
  if (!list.length) return null;
  return (
    <div role="group" aria-label={client ? "The client in front" : "Unsaved work"} className="flex min-w-0 items-center gap-0.5 overflow-hidden border-l border-line pl-2">
      {list.map((i) => {
        const Mark = TONE_MARK[i.tone];
        return (
          <button
            key={i.id}
            type="button"
            title={i.title}
            aria-label={`${i.text}. ${i.title}`}
            onClick={() => follow(i.go, id)}
            className={cx(
              "flex h-[22px] min-w-0 items-center gap-1 rounded-xs px-1.5 text-xs hover:bg-bg-3 hover:text-text-0",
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
  // With two tabs on screen: which one keys and commands go to, in words (the gold line says it too).
  const target = useApp((s) => (shownIn(s.tabs, s.activeTab, s.layout, aloneTabs(s.tabs, s.tables, s.narrow))[1] === null ? null : (s.tabs.find((t) => t.key === s.activeTab)?.title ?? null)));
  return (
    <footer className="studio-status relative shrink-0 border-t border-line">
      {open && (
        <Suspense fallback={<div className="h-[156px] p-4 text-sm text-text-2">Loading…</div>}>
          <SessionPanel tab={tab} />
        </Suspense>
      )}
      {/* A press here takes no focus, so a cell being edited keeps its editor and its text. */}
      <div className={cx("flex h-8 items-center gap-2 px-2 text-2xs text-text-3", open && "border-t border-line")} onMouseDown={(e) => e.preventDefault()}>
        {(["logs", "jobs"] as const).map((t) => (
          <button
            key={t}
            type="button"
            aria-pressed={open && tab === t}
            onClick={() => setBottom(!(open && tab === t), t)}
            className={cx(
              "flex h-[22px] shrink-0 items-center gap-1.5 rounded-xs px-2 text-xs",
              open && tab === t ? "bg-bg-3 text-text-0" : "text-text-2 hover:text-text-0",
            )}
          >
            {t === "logs" ? <Terminal size={14} /> : <ListChecks size={14} />}
            {t === "logs" ? "Output" : "Jobs"}
            {t === "logs" && errors > 0 && <span className="rounded-xs bg-err/10 px-1 text-2xs text-err">{errors === 1 ? "1 error" : `${errors} errors`}</span>}
            {t === "jobs" && running > 0 && <span className="rounded-xs bg-gold/10 px-1 text-2xs text-gold">{running} running</span>}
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
        <IconButton icon={open ? ChevronDown : ChevronUp} label={open ? "Collapse panel" : "Expand panel"} className="h-[22px]! shrink-0" onClick={() => setBottom(!open)} />
      </div>
    </footer>
  );
}
