import { Suspense, lazy, useEffect, useRef, type RefObject } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import { cancelLogFlush, losses, runningWrites, stillWorking } from "./stores/app";
import { askToQuit, cancelQuit, mayHoldSteps, watchSteps } from "./features/legacy/closeAssets";
import { onlySteps } from "./lib/legacy/meshDocHeld";
import { beingMade } from "./lib/held";
import { api, errorMessage, events } from "./lib/api";
import { aloneTabs, isMapTab, useApp, type Tab } from "./stores/app";
import { noteLiveGuard } from "./lib/liveGuard";
import { MAX_SPLIT, MIN_SPLIT, SPLIT_STEP, areaOf, areasOn, placed, shownAll, type Area } from "./components/panes";
import { PaneTab } from "./components/paneFocus";
import { cx } from "./components/ui/primitives";
import { Announcer } from "./features/table/Announcer";
import { closeWaits } from "./features/table/pending";
import { autoSaveFromPrefs, typedToasts, valueBeingEdited } from "./features/table/autoSave";
import { Messages } from "./components/Messages";
import { Sidebar, StatusLine } from "./components/Shell";
import { TitleLine } from "./components/TitleLine";
import { useSurface } from "./components/surface";
import { Dashboard } from "./features/Dashboard";
import { takesWidth } from "./features/drawer/place";
import { isDrawerKey, isOpen, subjectOf, type Subject } from "./features/drawer/rules";
import { ConfirmDialog } from "./components/Modal";
import { TabWalk, useTabKeys } from "./components/TabWalk";
import { useReviewAsk } from "./features/review/ask";
import { useFileAsk, useUsesAsk } from "./features/uses/ask";
import { useRepairAsk } from "./features/repair/ask";
import { useReviewAllAsk } from "./features/reviewAll/ask";
import { useHistoryAsk } from "./features/history/ask";
import { useCheckpointsAsk } from "./features/checkpoints/ask";
import { useLineup } from "./features/lineup/ask";
import { useReviewFrame } from "./features/review/frame";
import { useReviewOnScreen } from "./features/review/onScreen";
import { startServerKeep } from "./features/review/serverKeep";
import { TableEditor } from "./features/TableEditor";
import { AssetTab, Loading } from "./features/AssetTab";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { FileDrop } from "./components/FileDrop";
import { FindLayer } from "./components/FindLayer";
import { isServerMap } from "./lib/tableNames";
import { LegacyFile, LegacyHome, SceneTab } from "./features/legacy/route";
import { useShownBeside, useShownRoots } from "./features/legacy/shownRoots";

// The screens load on first use, so they do not weigh on startup.
const MapTab = lazy(() => import("./features/servermap/MapTab"));
const ChangelogPage = lazy(() => import("./features/about/ChangelogPage"));
const DesignSample = lazy(() => import("./features/design/DesignSample"));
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
const UsesLayer = lazy(() => import("./features/uses/UsesLayer"));
const FileUsesLayer = lazy(() => import("./features/uses/FileUsesLayer"));
const RepairLayer = lazy(() => import("./features/repair/RepairLayer"));
const ReviewAllLayer = lazy(() => import("./features/reviewAll/ReviewAllLayer"));
const HistoryLayer = lazy(() => import("./features/history/HistoryLayer"));
const CheckpointsLayer = lazy(() => import("./features/checkpoints/CheckpointsLayer"));
const LineupLayer = lazy(() => import("./features/lineup/LineupLayer"));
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
    case "design":
      return (
        <Suspense fallback={<Loading />}>
          <DesignSample />
        </Suspense>
      );
    case "scene":
      return tab.scene ? (
        <Suspense fallback={<Loading />}>
          <SceneTab key={tab.key} tabKey={tab.key} docId={tab.scene.docId} />
        </Suspense>
      ) : null;
  }
}

/** A line between areas: dragged, or moved with the arrow keys; a double click or Enter puts it in the middle.
 *  `down`: the line between the upper and the lower areas, which crosses the columns `column`. */
function Divider({ box, down = false, column = "2" }: { box: RefObject<HTMLDivElement | null>; down?: boolean; column?: string }) {
  const split = useApp((s) => (down ? (s.layout.down ?? 0.5) : s.layout.split));
  const moveSplit = useApp((s) => s.moveSplit);
  const from = useRef<number | null>(null);
  const [less, more] = down ? ["ArrowUp", "ArrowDown"] : ["ArrowLeft", "ArrowRight"];
  return (
    <div
      role="separator"
      aria-orientation={down ? "horizontal" : "vertical"}
      aria-label={down ? "The line between the upper and the lower areas: the arrow keys move it, Enter puts it in the middle" : "The line between the two areas: the arrow keys move it, Enter puts it in the middle"}
      aria-valuenow={Math.round(split * 100)}
      aria-valuemin={Math.round(MIN_SPLIT * 100)}
      aria-valuemax={Math.round(MAX_SPLIT * 100)}
      tabIndex={0}
      className={cx("studio-divider", down && "studio-divider-down")}
      style={down ? { gridRow: 2, gridColumn: column } : { gridColumn: 2, gridRow: "1 / -1" }}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault(); // no text is selected by the drag, and a cell being edited keeps its focus
        e.currentTarget.setPointerCapture(e.pointerId);
        from.current = down ? e.clientY : e.clientX;
      }}
      onPointerMove={(e) => {
        const size = box.current?.getBoundingClientRect()[down ? "height" : "width"] ?? 0;
        const at = down ? e.clientY : e.clientX;
        if (from.current === null || size <= 0) return;
        moveSplit((at - from.current) / size, down);
        from.current = at;
      }}
      onPointerUp={() => (from.current = null)}
      onPointerCancel={() => (from.current = null)}
      onDoubleClick={() => moveSplit(null, down)}
      onKeyDown={(e) => {
        // ArrowLeft and ArrowRight move the line between columns; ArrowUp and ArrowDown the one between rows.
        const by = e.key === less ? -SPLIT_STEP : e.key === more ? SPLIT_STEP : e.key === "Home" ? -1 : e.key === "End" ? 1 : null;
        if (by === null && e.key !== "Enter") return;
        e.preventDefault();
        e.stopPropagation();
        moveSplit(by, down);
      }}
    />
  );
}

/** The open tabs' one to four areas. Each tab shown keeps its place in the page while it is shown, whichever area it is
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
  const shown = shownAll(tabs, activeTab, layout, alone);
  const two = areasOn(shown) > 1;
  // One to four areas, each in its place in a grid of two columns and two rows (panes.ts `placed`).
  const grid = placed(shown, !!layout.stack);
  // In the order of their keys, not of their areas: a tab that changes area is not moved in the page, only placed.
  const parts = grid.parts.flatMap((at) => {
    const tab = tabs.find((t) => t.key === at.key);
    return tab ? [{ tab, ...at }] : [];
  });
  parts.sort((a, b) => (a.tab.key < b.tab.key ? -1 : 1));
  const tracks = (share: number) => `minmax(0, ${share}fr) 5px minmax(0, ${1 - share}fr)`;
  const columns = grid.across ? tracks(layout.split) : "minmax(0, 1fr)";
  const rows = grid.down ? tracks(layout.down ?? 0.5) : "minmax(0, 1fr)";
  return (
    <div ref={box} className="grid h-full min-h-0" style={{ gridTemplateColumns: columns, gridTemplateRows: rows }}>
      {parts.map(({ tab, area, column, row }) => {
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
            style={{ gridColumn: column, gridRow: row }}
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
      {grid.across && <Divider box={box} />}
      {grid.down && <Divider box={box} down column={grid.downColumn} />}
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

/** The keys of the areas: Ctrl+\ puts the tab in front beside (or back), Ctrl+1 to Ctrl+4 give an area the focus, in
 *  the order they stand on screen. */
function useAreaKeys() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey || e.shiftKey || e.metaKey || e.isComposing) return;
      const digit = ["Digit1", "Digit2", "Digit3", "Digit4"].indexOf(e.code);
      const area = digit < 0 ? null : (digit as Area);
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
      const to = shownAll(s.tabs, s.activeTab, s.layout, aloneTabs(s.tabs, s.tables, s.narrow))[area];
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
  const usesAsked = useUsesAsk((s) => s.asked !== null);
  const fileAsked = useFileAsk((s) => s.asked !== null);
  const repairAsked = useRepairAsk((s) => s.asked !== null);
  const reviewAllAsked = useReviewAllAsk((s) => s.open);
  const historyAsked = useHistoryAsk((s) => s.tableId !== null);
  const checkpointsAsked = useCheckpointsAsk((s) => s.open);
  const lineupAsked = useLineup((s) => s.open !== null);
  // Values typed for a server's database are kept on the disk from the first one on (features/review/serverKeep.ts).
  useEffect(() => startServerKeep(), []);
  // Review changes beside the table takes the drawer's place while it is open; as a window it takes none.
  const reviewAsPane = useReviewFrame((s) => s.as === "pane");
  // Only beside the tab it belongs to: behind another tab it waits and takes no room (review/frame.ts).
  const reviewHere = useReviewOnScreen();
  const reviewBeside = reviewing && reviewAsPane && reviewHere;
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
  const two = useApp((s) => areasOn(shownAll(s.tabs, s.activeTab, s.layout, aloneTabs(s.tabs, s.tables, s.narrow))) > 1);
  const roomy = useApp((s) => s.roomy);
  // A map has the whole window and panels of its own (the map editor is as it was): no drawer beside it.
  const mapInFront = useApp((s) => !!front && isMapTab(front, s.tables));
  const subject = mapInFront ? "none" : subjectOf(front, showInspector);
  const switchedOn = useApp((s) => isOpen(s.drawer, subject));
  // Review changes beside the table stands where the drawer stands: the drawer comes back when it closes.
  const wanted = switchedOn && !reviewBeside;
  // Where it stands (drawer/place.ts): only at a side and unfolded does it take width from the areas.
  const place = useApp((s) => s.placing.place);
  const wide = useApp((s) => takesWidth(s.placing));
  const drawer = wanted && (!wide || !two || roomy);
  // At its largest the surface takes the drawer's room too (components/surface.ts).
  const max = useSurface((s) => s.max);
  const beside = drawer && !max && wide;
  const details = { subject, shown: drawer, noRoom: switchedOn && !drawer };
  useDrawerKey(subject);
  useAreaKeys();
  useTabKeys();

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
      const { tables, askConfirm, toast } = useApp.getState();
      // A change still being applied (a cell editor's blur commit) is in before deciding; then the window asks again.
      const writes = runningWrites();
      // So is a step of a scene (a name given by the blur above): what it leaves unsaved is asked about once it is made.
      const changing = [...stillWorking(Object.values(tables)), ...writes, ...beingMade()];
      if (changing.length && !anyway) {
        e.preventDefault();
        if (writes.length) toast("info", "Files are still being written: the studio closes when that is done");
        const quit = () => {
          unsaved = true;
          void win.close();
        };
        closing(changing, () => void win.close(), () =>
          askConfirm({ title: "Not everything is saved yet", text: "What you changed last is still being saved, and is not saved yet. Quit anyway?", yes: "Quit anyway", onYes: quit, onNo: cancelQuit }),
        );
        return;
      }
      const lossesNow = () => {
        const { tables, pending, toasts } = useApp.getState();
        const dirty = Object.values(tables).filter((t) => t.state.dirty).length;
        const lost = losses(dirty, Object.keys(pending).length + typedToasts(toasts));
        // The same without the tabs that hold only steps: those can stay on disk.
        const beside = losses(dirty, Object.entries(pending).filter(([key, said]) => !onlySteps(key, said)).length + typedToasts(toasts));
        return { lost, beside };
      };
      // Steps of models, pictures and clips that are in no change list: the backend says which (closeAssets.ts).
      // Closed without the question, they stay on disk and are offered as steps the studio was closed with.
      if (!lossesNow().lost && !mayHoldSteps()) return;
      e.preventDefault();
      // The studio can take seconds to say which, and the page is usable meanwhile: what would be lost is read
      // again once it has answered, and a value or a change begun in that time sends the window through here again.
      const busyNow = () => {
        const { tables, pending } = useApp.getState();
        return valueBeingEdited(pending) || stillWorking(Object.values(tables)).length + runningWrites().length + beingMade().length > 0;
      };
      void askToQuit(() => (!anyway && busyNow() ? null : lossesNow()), () => ((quitting = true), void win.destroy()), () => void win.close());
    });
    const steps = watchSteps();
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
      for (const s of steps) void s.then((un) => un());
      window.removeEventListener("beforeunload", reload);
    };
  }, [setProject, pushLogs, setLogs, jobProgress, jobFinished]);

  return (
    <div className="flex h-full flex-col">
      <TitleLine details={details} />
      <div className="flex min-h-0 flex-1">
        {/* At its largest the surface hides these; they stay mounted, so their windows, keys and lists are as they were. */}
        <div className={max ? "hidden" : "contents"}>
          <Sidebar />
        </div>
        {/* The tabs are in the title line (Direction D v31): the work starts right under it. */}
        {/* Clipped, not hidden: a hidden box can still be scrolled by a field asked into view (scrollIntoView with
            "center" moved the whole workspace up under the title bar); a clipped one cannot be scrolled at all. */}
        <main className="studio-workspace flex min-h-0 min-w-0 flex-1 flex-col overflow-clip bg-bg-0">
          {/* Details docked under the areas makes this a column; floating, it lies over them (drawer/place.ts). */}
          <div className={cx("relative flex min-h-0 flex-1", drawer && place === "below" && "flex-col", max && "[&>aside]:hidden")}>
            {/* At the left it is drawn before the areas, so Tab reaches it in the order it is seen. */}
            {drawer && place === "left" && (
              <Suspense fallback={null}>
                <Drawer subject={subject} />
              </Suspense>
            )}
            <div className="min-h-0 min-w-0 flex-1 bg-bg-0">
              <Workspace beside={beside || reviewBeside} />
            </div>
            {reviewing && (
              <Suspense fallback={null}>
                <ReviewLayer />
              </Suspense>
            )}
            {drawer && place !== "left" && (
              <Suspense fallback={place === "right" && wide ? <aside aria-busy="true" className="w-[clamp(340px,24vw,370px)] shrink-0 border-l border-line bg-bg-1" /> : null}>
                <Drawer subject={subject} />
              </Suspense>
            )}
          </div>
          <Messages />
        </main>
      </div>
      {/* The bottom bar runs under the rail too, the window's whole width. Hidden in place, as the sidebar is. */}
      <div className={max ? "hidden" : "contents"}>
        <StatusLine />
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
      {usesAsked && (
        <Suspense fallback={null}>
          <UsesLayer />
        </Suspense>
      )}
      {fileAsked && (
        <Suspense fallback={null}>
          <FileUsesLayer />
        </Suspense>
      )}
      {repairAsked && (
        <Suspense fallback={null}>
          <RepairLayer />
        </Suspense>
      )}
      {reviewAllAsked && (
        <Suspense fallback={null}>
          <ReviewAllLayer />
        </Suspense>
      )}
      {checkpointsAsked && (
        <Suspense fallback={null}>
          <CheckpointsLayer />
        </Suspense>
      )}
      {lineupAsked && (
        <Suspense fallback={null}>
          <LineupLayer />
        </Suspense>
      )}
      {historyAsked && (
        <Suspense fallback={null}>
          <HistoryLayer />
        </Suspense>
      )}
      <TabWalk />
      <ConfirmDialog />
    </div>
  );
}
