// The window's title line, as Direction D v31 draws it: one line of 48 px with the mark, the menus, the client in
// front, the open tabs, and at its right Back and Forward, Find, Quick edit, Workspace, Details, Review all, Save all
// and the window's own three buttons. Its empty room drags the window; a double click there maximizes it. Where a
// save of the document in front writes is said at the right end of the bottom bar (frame/WriteTarget.tsx).
import { lazy, Suspense, useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ArrowLeft, ArrowRight, Copy, ListChecks, Minimize2, Minus, Square, X } from "lucide-react";
import { unsavedTabs, untabbed } from "../features/saveAll/documents";
import { waitingCount } from "../features/saveAll/waiting";
import { useChanges } from "../lib/legacy/changeLists";
import { useBack } from "../lib/back";
import { useApp } from "../stores/app";
import { Mark as StudioMark } from "./Brand";
import { FindButton } from "./FindLayer";
import { runCommand } from "./frame/run";
import { ClientChip, DocumentsMenu, OpenMenu, WorkspaceMenu } from "./frame/TitleMenu";
import { MenuBar } from "./MenuBar";
import { QuickEdit } from "./QuickEdit";
import { DetailsButton, TopRow, dragWindow, type Details } from "./Shell";
import { askShell } from "./shellAsk";
import { isSurfaceKey, toggleSurface, useSurface } from "./surface";
import { IconButton } from "./ui/primitives";

const SaveAll = lazy(() => import("./SaveAll"));

/** Back to where you were, and forward again (Alt+Left, Alt+Right), as a browser has them. */
function Travel() {
  const back = useBack((b) => b.past.length > 0);
  const forward = useBack((b) => b.ahead.length > 0);
  return (
    <div className="title-travel">
      <span title={back ? undefined : "There is nowhere to go back to yet"}>
        <button type="button" aria-label="Go back to where you were (Alt+Left)" title="Go back to where you were (Alt+Left)" disabled={!back} onClick={() => void runCommand("go.back")} className="title-button w-7 justify-center">
          <ArrowLeft size={16} strokeWidth={1.7} />
        </button>
      </span>
      <span title={forward ? undefined : "There is nowhere to go forward to"}>
        <button type="button" aria-label="Go forward again (Alt+Right)" title="Go forward again (Alt+Right)" disabled={!forward} onClick={() => void runCommand("go.forward")} className="title-button w-7 justify-center">
          <ArrowRight size={16} strokeWidth={1.7} />
        </button>
      </span>
    </div>
  );
}

/** Review all: every change that is not saved, in every table and client, before and after (features/reviewAll).
 *  The window's one lit button, as Direction D v31 has it: what is unsaved is looked at, ticked and saved from there.
 *  Save all, beside it, saves the lot without the look and keeps its shortcut. */
function ReviewAllButton() {
  const count = useApp((s) => unsavedTabs(s).length + untabbed(s).length);
  // What is saved and waits in a client's change list is reviewed there too: the button stays lit for it.
  const tabs = useApp((s) => s.tabs);
  const waiting = waitingCount({ tabs }, useChanges());
  const said = count ? `Review all: ${count} document${count === 1 ? "" : "s"} with unsaved work` : waiting ? `Review all: ${waiting} change${waiting === 1 ? "" : "s"} waiting in a change list` : "Review all";
  return (
    <span title={count || waiting ? undefined : "Nothing is unsaved, and no change list holds anything"} className="shrink-0">
      <button type="button" aria-label={said} title="Review all changes, in every table and client, before they are saved" disabled={!count && !waiting} onClick={() => void runCommand("review.all")} className="studio-main title-save">
        <ListChecks size={16} strokeWidth={1.65} />
        <span className="title-word">Review all</span>
        {count > 0 && <b>{count}</b>}
      </button>
    </span>
  );
}

export function TitleLine({ details }: { details: Details }) {
  const [maximized, setMaximized] = useState(false);
  const win = getCurrentWindow();
  useEffect(() => {
    void win.isMaximized().then(setMaximized);
    const un = win.onResized(() => void win.isMaximized().then(setMaximized));
    return () => void un.then((f) => f());
  }, [win]);
  const max = useSurface((s) => s.max);
  // F11: the editing surface at its largest, and back. Not while a window is open over the page.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!isSurfaceKey(e) || document.querySelector('[role="dialog"], [aria-modal]')) return;
      e.preventDefault();
      toggleSurface();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  const control = "title-window hover:bg-bg-3 hover:text-text-0";
  return (
    <header className="studio-title flex shrink-0 items-center" onMouseDown={dragWindow}>
      <button type="button" aria-label="About Data Studio" title="About Data Studio" aria-haspopup="dialog" onClick={() => askShell("about")} className="title-mark">
        <StudioMark size={34} />
      </button>
      <MenuBar />
      <ClientChip />
      <TopRow />
      <OpenMenu />
      <DocumentsMenu />
      <div className="h-full min-w-4 flex-1" data-drag />
      <Travel />
      <FindButton />
      <QuickEdit />
      <span aria-hidden className="title-rule" />
      <WorkspaceMenu />
      {max ? <IconButton icon={Minimize2} label="Bring the sidebar and the panels back (F11)" active onClick={toggleSurface} /> : <DetailsButton {...details} />}
      <Suspense fallback={<span className="w-7 shrink-0" />}>
        <SaveAll />
      </Suspense>
      <ReviewAllButton />
      <div data-window className="ml-1.5 flex h-full shrink-0 items-stretch">
        <button type="button" aria-label="Minimize" className={control} onClick={() => void win.minimize()}>
          <Minus size={14} />
        </button>
        <button type="button" aria-label={maximized ? "Restore" : "Maximize"} className={control} onClick={() => void win.toggleMaximize()}>
          {maximized ? <Copy size={12} /> : <Square size={12} />}
        </button>
        <button type="button" aria-label="Close" className="title-window hover:bg-err hover:text-bg-0" onClick={() => void win.close()}>
          <X size={15} />
        </button>
      </div>
    </header>
  );
}
