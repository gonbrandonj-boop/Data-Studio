import { Suspense, lazy, useEffect } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import { cancelLogFlush, losses, runningWrites, stillWorking } from "./stores/app";
import { api, errorMessage, events } from "./lib/api";
import { useApp } from "./stores/app";
import { Announcer } from "./features/table/Announcer";
import { closeWaits } from "./features/table/pending";
import { autoSaveFromPrefs, typedToasts, valueBeingEdited } from "./features/table/autoSave";
import { Messages } from "./components/Messages";
import { Sidebar, StatusLine, TopRow } from "./components/Shell";
import { Dashboard } from "./features/Dashboard";
import { Inspector } from "./features/Inspector";
import { ConfirmDialog } from "./components/Modal";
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

function Workspace() {
  const tabs = useApp((s) => s.tabs);
  const activeTab = useApp((s) => s.activeTab);
  const tab = tabs.find((t) => t.key === activeTab);
  if (!tab) return null;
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

export function App() {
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
  const activeKey = useApp((s) => s.activeTab);

  useEffect(() => {
    void api
      .projectCurrent()
      .then((p) => p && setProject(p))
      .catch(() => undefined);
    void api.logsRecent().then(setLogs);
    // Copies opened outside the studio that changed and were not put back are asked about at start.
    void import("./features/legacy/openOutside").then((m) => m.watchOutside(), () => undefined);
    void api.prefsGet().then(
      (p) => useApp.setState(autoSaveFromPrefs(p)),
      (e) => {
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
        <TopRow />
        <main className="studio-workspace mr-2 mb-2 flex min-h-0 flex-1 flex-col overflow-hidden rounded-md border border-line bg-bg-0">
          <div className="flex min-h-0 flex-1">
            <div className="min-w-0 flex-1 bg-bg-0">
              <ErrorBoundary key={activeKey}>
                <Workspace />
              </ErrorBoundary>
            </div>
            {showInspector && <Inspector />}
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
      <ConfirmDialog />
    </div>
  );
}
