import { Suspense, lazy, useEffect, useRef, type RefObject } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import { cancelLogFlush, losses, runningWrites, stillWorking } from "./stores/app";
import { api, errorMessage, events } from "./lib/api";
import { aloneTabs, isMapTab, useApp, type Tab } from "./stores/app";
import { noteLiveGuard } from "./lib/liveGuard";
import { MAX_SPLIT, MIN_SPLIT, SPLIT_STEP, areaOf, shownIn } from "./components/panes";
import { PaneTab } from "./components/paneFocus";
import { cx } from "./components/ui/primitives";
import { Announcer } from "./features/table/Announcer";
import { closeWaits } from "./features/table/pending";
import { autoSaveFromPrefs, typedToasts, valueBeingEdited } from "./features/table/autoSave";
import { Messages } from "./components/Messages";
import { Sidebar, StatusLine, TopRow } from "./components/Shell";
import { Dashboard } from "./features/Dashboard";
import { isDrawerKey, isOpen, subjectOf, type Subject } from "./features/drawer/rules";
import { ConfirmDialog } from "./components/Modal";
import { useReviewAsk } from "./features/review/ask";
import { TableEditor } from "./features/TableEditor";
import { AssetTab, Loading } from "./features/AssetTab";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { FileDrop } from "./components/FileDrop";
import { FindLayer } from "./components/FindLayer";
import { isServerMap } from "./lib/tableNames";
import { LegacyFile, LegacyHome } from "./features/legacy/route";
import { useShownBeside, useShownRoots } from "./features/legacy/shownRoots";

// The screens load on first use, so they do not weigh on startup.
const MapTab = lazy(() => import("./features/servermap/MapTab"));
const ChangelogPage = lazy(() => import("./features/about/ChangelogPage"));
const Settings = lazy(() => import("./features/Settings").then((m) => ({ default: m.Settings })));
// The file the studio was started with opens through its own chunk, after first paint. A chunk that does not load names
// the file (taken once, as Launched takes it) and says so.
const Launched = lazy(() =>
  import("./features/legacy/Launched").then(
    (m) => ({ default: m.Launched }),
    (e: unknown) => {
      const said = (path: string | null) => useApp.getState().toast("error", `${path ?? "The file the studio was started with"} did not open: its code did not load (${errorMessage(e)})`, "message");
      void invoke<string | null>("legacy_launched").then((path) => path && said(path), () => said(null));
      return { default: () => null };
    },
  ),
);

// The right drawer, with the client's file details in it: after first paint, on first use.
const ReviewLayer = lazy(() => import("./features/review/ReviewChanges"));
const Drawer = lazy(() => import("./features/drawer/Drawer"));
const DragOut = lazy(() => import("./features/dragOut/DragOut").then((m) => ({ default: m.DragOut })));

function TableTab({ tabKey, tableId }: { tabKey: string; tableId: number }) {
  const schemaId = useApp((s) => s.tables[tableId]?.schemaId);
  const run = useApp((s) => s.projectRun);
  if (schemaId !== undefined && isServerMap(schemaId))
    return (
      <Suspense fallback={<Loading />}>
        <MapTab key={`${tabKey}|${run}`} tableId={tableId} />
      </Suspense>
    );
  return <TableEditor key={`${tabKey}|${run}`} tableId={tableId} />;
}

/** What one tab shows. */
function TabView({ tab }: { tab: Tab }) {
  switch (tab.kind) {
    case "dashboard":
      return <Dashboard />;
    case "archive":
      if (tab.archiveId === undefined) return null;
      return (
        <Suspense fallback={<Loading />}>
          <LegacyHome key={tab.key} archiveId={tab.archiveId} />
        </Suspense>
      );
    case "table":
      return tab.tableId !== undefined ? <TableTab key={tab.key} tabKey={tab.key} tableId={tab.tableId} /> : null;
    case "asset":
      return tab.asset && tab.archiveId !== undefined ? (
        <AssetTab key={`${tab.key}|${tab.opened ?? 0}`} tabKey={tab.key} type={tab.asset.type} archiveId={tab.archiveId} entry={tab.asset.entry} alpha={tab.asset.alpha} look={tab.asset.look} parts={tab.asset.parts} client={tab.asset.client} />
      ) : null;
    case "legacyfile":
      return (
        <Suspense fallback={<Loading />}>
          <LegacyFile key={tab.key} tabKey={tab.key} />
        </Suspense>
      );
    case "settings":
      return (
        <Suspense fallback={<Loading />}>
          <Settings />
        </Suspense>
      );
    case "changelog":
      return (
        <Suspense fallback={<Loading />}>
          <ChangelogPage />
        </Suspense>
      );
  }
}

/** The line between the two areas: dragged, or moved with the arrow keys; a double click or Enter puts it in the middle. */
function Divider({ box }: { box: RefObject<HTMLDivElement | null> }) {
  const split = useApp((s) => s.layout.split);
  const moveSplit = useApp((s) => s.moveSplit);
  const from = useRef<number | null>(null);
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label="The line between the two areas: the arrow keys move it, Enter puts it in the middle"
      aria-valuenow={Math.round(split * 100)}
      aria-valuemin={Math.round(MIN_SPLIT * 100)}
      aria-valuemax={Math.round(MAX_SPLIT * 100)}
      tabIndex={0}
      className="studio-divider"
      style={{ gridColumn: 2, gridRow: 1 }}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault(); // no text is selected by the drag, and a cell being edited keeps its focus
        e.currentTarget.setPointerCapture(e.pointerId);
        from.current = e.clientX;
      }}
      onPointerMove={(e) => {
        const width = box.current?.getBoundingClientRect().width ?? 0;
        if (from.current === null || width <= 0) return;
        moveSplit((e.clientX - from.current) / width);
        from.current = e.clientX;
      }}
      onPointerUp={() => (from.current = null)}
      onPointerCancel={() => (from.current = null)}
      onDoubleClick={() => moveSplit(null)}
      onKeyDown={(e) => {
        const by = e.key === "ArrowLeft" ? -SPLIT_STEP : e.key === "ArrowRight" ? SPLIT_STEP : e.key === "Home" ? -1 : e.key === "End" ? 1 : null;
        if (by === null && e.key !== "Enter") return;
        e.preventDefault();
        e.stopPropagation();
        moveSplit(by);
      }}
    />
  );
}

/** The open tabs' one or two areas. Each tab shown keeps its place in the page while it is shown, whichever area it is
 *  in and whichever has the focus: its editor is never made anew for that, so nothing typed in it is dropped.
 *  `beside`: the right drawer is shown, so an area has less than the window's width. */
function Workspace({ beside }: { beside: boolean }) {
  const tabs = useApp((s) => s.tabs);
  const activeTab = useApp((s) => s.activeTab);
  const layout = useApp((s) => s.layout);
  const tables = useApp((s) => s.tables);
  const activate = useApp((s) => s.activate);
  const narrow = useApp((s) => s.narrow);
  const box = useRef<HTMLDivElement>(null);
  // By the width of the whole workspace, the drawer's part included: it comes and goes with the tab in front, and
  // the areas must not come and go with it.
  useEffect(() => {
    const whole = box.current?.closest("main");
    if (!whole) return;
    const seen = new ResizeObserver(() => useApp.getState().setRoom(whole.getBoundingClientRect().width));
    seen.observe(whole);
    return () => seen.disconnect();
  }, []);
  const alone = aloneTabs(tabs, tables, narrow);
  const shown = shownIn(tabs, activeTab, layout, alone);
  const two = shown[1] !== null;
  // In the order of their keys, not of their areas: a tab that changes area is not moved in the page, only placed.
  const parts = shown.flatMap((key, area) => {
    const tab = tabs.find((t) => t.key === key);
    return tab ? [{ tab, area }] : [];
  });
  parts.sort((a, b) => (a.tab.key < b.tab.key ? -1 : 1));
  const columns = two ? `minmax(0, ${layout.split}fr) 5px minmax(0, ${1 - layout.split}fr)` : "minmax(0, 1fr)";
  return (
    <div ref={box} className="grid h-full min-h-0" style={{ gridTemplateColumns: columns, gridTemplateRows: "minmax(0, 1fr)" }}>
      {parts.map(({ tab, area }) => {
        const front = tab.key === activeTab;
        const take = () => void (useApp.getState().activeTab !== tab.key && activate(tab.key));
        return (
          <section
            key={tab.key}
            aria-label={two ? `${tab.title}${front ? ", in front" : ""}` : undefined}
            data-area={area}
            data-front={two && front ? "" : undefined}
            // No background of its own: the game view's picture shows through its parent's only (index.css, `game-view`).
            className={cx("studio-area relative min-h-0 min-w-0", two && "studio-area-of-two", (two || beside) && "studio-area-shared")}
            style={{ gridColumn: two && area === 1 ? 3 : 1, gridRow: 1 }}
            // A press or a focus inside an area makes its tab the one keys and commands go to.
            onPointerDownCapture={take}
            onFocusCapture={take}
          >
            <PaneTab.Provider value={tab.key}>
              <ErrorBoundary key={tab.key}>
                <TabView tab={tab} />
              </ErrorBoundary>
            </PaneTab.Provider>
          </section>
        );
      })}
      {two && <Divider box={box} />}
    </div>
  );
}

/** Ctrl+Alt+B shows or hides the right drawer for what is in front. Not with AltGr, which is Ctrl+Alt on Windows and
 *  types a character with B on some keyboards. */
function useDrawerKey(subject: Subject) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!isDrawerKey(e) || e.defaultPrevented || e.getModifierState("AltGraph")) return;
      if (subject === "none" || document.querySelector('[role="dialog"], [aria-modal]')) return;
      e.preventDefault();
      const s = useApp.getState();
      s.setDrawer({ open: !isOpen(s.drawer, subject) });
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [subject]);
}

/** The keys of the two areas: Ctrl+\ puts the tab in front beside (or back), Ctrl+1 and Ctrl+2 give an area the focus. */
function useAreaKeys() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey || e.shiftKey || e.metaKey || e.isComposing) return;
      const area = e.code === "Digit1" ? 0 : e.code === "Digit2" ? 1 : null;
      if (area === null && e.code !== "Backslash") return;
      const s = useApp.getState();
      // A dialog or a value being edited keeps its keys.
      if (document.querySelector('[role="dialog"], [aria-modal]') || valueBeingEdited(s.pending)) return;
      if (area === null) {
        e.preventDefault();
        const why = s.moveTab(s.activeTab, areaOf(s.layout, s.activeTab) === 0 ? 1 : 0);
        if (why) s.toast("warn", why);
        return;
      }
      const to = shownIn(s.tabs, s.activeTab, s.layout, aloneTabs(s.tabs, s.tables, s.narrow))[area];
      if (to === null) return;
      e.preventDefault();
      s.activate(to);
      // The focus leaves the other area's part: a key pressed next must not be typed there.
      const at = document.activeElement;
      if (at instanceof HTMLElement && at.closest("section[data-area]") && !at.closest(`section[data-area="${area}"]`)) at.blur();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}

export function App() {
  const reviewing = useReviewAsk((s) => s.tableId !== null);
  const setProject = useApp((s) => s.setProject);
  const pushLogs = useApp((s) => s.pushLogs);
  const setLogs = useApp((s) => s.setLogs);
  const jobProgress = useApp((s) => s.jobProgress);
  const jobFinished = useApp((s) => s.jobFinished);
  const front = useApp((s) => s.tabs.find((t) => t.key === s.activeTab));
  // An old client's tab shows the inspector beside its Client root only, not its Server or Databases page.
  const onClientRoot = useShownRoots((r) => front?.archiveId === undefined || (r[front.archiveId] ?? "client") === "client");
  // Its effect workspace has an inspector of its own, of the effect chosen, and takes the room.
  const onEffects = useShownBeside((b) => front?.archiveId !== undefined && b[front.archiveId] === "effects");
  const showInspector = front?.kind === "archive" && onClientRoot && !onEffects;
  // The right drawer is about the tab in front. With two tabs side by side the room is theirs, unless the window
  // holds all three (drawer/rules.ts `fitsDrawer`).
  const two = useApp((s) => shownIn(s.tabs, s.activeTab, s.layout, aloneTabs(s.tabs, s.tables, s.narrow))[1] !== null);
  const roomy = useApp((s) => s.roomy);
  // A map has the whole window and panels of its own (the map editor is as it was): no drawer beside it.
  const mapInFront = useApp((s) => !!front && isMapTab(front, s.tables));
  const subject = mapInFront ? "none" : subjectOf(front, showInspector);
  const wanted = useApp((s) => isOpen(s.drawer, subject));
  const drawer = wanted && (!two || roomy);
  const details = { subject, shown: drawer, noRoom: wanted && !drawer };
  useDrawerKey(subject);
  useAreaKeys();

  useEffect(() => {
    void api
      .projectCurrent()
      .then((p) => p && setProject(p))
      .catch(() => undefined);
    void api.logsRecent().then(setLogs);
    // Copies opened outside the studio that changed and were not put back are asked about at start.
    void import("./features/legacy/openOutside").then((m) => m.watchOutside(), () => undefined);
    void api.prefsGet().then(
      (p) => (noteLiveGuard(p.liveGamePc), useApp.setState(autoSaveFromPrefs(p))),
      (e) => {
        noteLiveGuard(null);
        useApp.setState(autoSaveFromPrefs({ error: errorMessage(e) }));
        useApp.getState().toast("error", `Preferences could not be read: ${errorMessage(e)}. Auto-save stays off`);
      },
    );
    const subs = [
      events.onLogs(pushLogs),
      events.onJobProgress(jobProgress),
      events.onJobFinished(jobFinished),
    ];
    // Closing the window with unsaved work asks first.
    const win = getCurrentWindow();
    const closing = closeWaits();
    let unsaved = false, quitting = false;
    const close = win.onCloseRequested((e) => {
      const anyway = unsaved; // a yes to "Quit anyway?": the questions after it are still asked
      unsaved = false;
      if (valueBeingEdited(useApp.getState().pending)) {
        e.preventDefault();
        useApp.getState().toast("warn", "A value is being edited: Enter keeps it, Escape drops it; then close again");
        return;
      }
      // A field that saves when it is left: Alt+F4 does not leave it.
      (document.activeElement as HTMLElement | null)?.blur();
      const { tables, pending, askConfirm, toasts, toast } = useApp.getState();
      // A change still being applied (a cell editor's blur commit) is in before deciding; then the window asks again.
      const writes = runningWrites();
      const changing = [...stillWorking(Object.values(tables)), ...writes];
      if (changing.length && !anyway) {
        e.preventDefault();
        if (writes.length) toast("info", "Files are still being written: the studio closes when that is done");
        const quit = () => {
          unsaved = true;
          void win.close();
        };
        closing(changing, () => void win.close(), () =>
          askConfirm({ title: "Not everything is saved yet", text: "What you changed last is still being saved, and is not saved yet. Quit anyway?", yes: "Quit anyway", onYes: quit }),
        );
        return;
      }
      const lost = losses(
        Object.values(tables).filter((t) => t.state.dirty).length,
        Object.keys(pending).length + typedToasts(toasts),
      );
      if (!lost) return;
      e.preventDefault();
      askConfirm({ title: "Quit and discard your work?", text: lost, yes: "Discard and quit", onYes: () => ((quitting = true), void win.destroy()) });
    });
    // A reload of the page (F5, Ctrl+R) with unsaved work asks too: it would drop the client halves and the edits kept.
    const reload = (e: BeforeUnloadEvent) => {
      const { tables, pending, toasts } = useApp.getState();
      if (quitting || !(runningWrites().length || losses(Object.values(tables).filter((t) => t.state.dirty).length, Object.keys(pending).length + typedToasts(toasts)))) return;
      e.preventDefault();
      e.returnValue = ""; // the older way some webviews still ask for
    };
    window.addEventListener("beforeunload", reload);
    return () => {
      for (const s of subs) void s.then((un) => un());
      cancelLogFlush();
      void close.then((un) => un());
      window.removeEventListener("beforeunload", reload);
    };
  }, [setProject, pushLogs, setLogs, jobProgress, jobFinished]);

  return (
    <div className="flex h-full">
      <Sidebar />
      <div className="flex min-w-0 flex-1 flex-col">
        <TopRow details={details} />
        <main className="studio-workspace mr-2 mb-2 flex min-h-0 flex-1 flex-col overflow-hidden rounded-md border border-line bg-bg-0">
          <div className="flex min-h-0 flex-1">
            <div className="min-w-0 flex-1 bg-bg-0">
              <Workspace beside={drawer} />
            </div>
            {drawer && (
              <Suspense fallback={<aside aria-busy="true" className="w-[clamp(340px,24vw,370px)] shrink-0 border-l border-line bg-bg-1" />}>
                <Drawer subject={subject} />
              </Suspense>
            )}
          </div>
          <Messages />
          <StatusLine />
        </main>
      </div>
      <Announcer />
      <FileDrop />
      <Suspense fallback={null}>
        <Launched />
      </Suspense>
      <Suspense fallback={null}>
        <DragOut />
      </Suspense>
      <FindLayer />
      <Suspense fallback={null}>
        {reviewing && <ReviewLayer />}
      </Suspense>
      <ConfirmDialog />
    </div>
  );
}
