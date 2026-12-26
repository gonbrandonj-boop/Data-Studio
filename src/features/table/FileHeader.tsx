// The editor's first row: the table's name, its rows and what is selected, then history, new rows, the server, the save
// state and Save. Every button keeps its place whatever is selected, edited or saved, so no press lands on another one.

import { lazy, Suspense, useState } from "react";
import { ChevronDown, Lock, MoreHorizontal, Redo2, Save, Undo2 } from "lucide-react";
import { isEp8Monsters } from "../../lib/legacyTables";
import { isCharacterFile, isServerMap } from "../../lib/tableNames";
import type { Step } from "../../lib/api";
import type { MonsterWindow } from "./MoreMenu";
import type { Run } from "./useChange";
import { Badge, Button, cx, IconButton } from "../../components/ui/primitives";
import { tableTitle, useApp } from "../../stores/app";
import { clientKey } from "../../lib/drafts";
import { valueBeingEdited, type SaveShown } from "./autoSave";
import { modalUp, TIGHT, WORD } from "./common";
import { compareWithFile } from "./compared";
import { shortFormat } from "./copyFormats";
import { AboutList } from "./LocationBar";
import { NewRow, RowActions, RowCount, type ToolbarProps } from "./Toolbar";
import { stepWords } from "./undoGroup";
import { UNSURE } from "./pageAdvice";
import { askReview } from "../review/ask";

const MoreMenu = lazy(() => import("./MoreMenu"));
const SaveCopyDialog = lazy(() => import("./SaveCopyDialog"));
const Backups = lazy(() => import("./Backups"));
const CodePages = lazy(() => import("./CodePages"));
const Grades = lazy(() => import("./Grades"));
const OwnCategories = lazy(() => import("./OwnCategories"));
// The table's Format menu, from its button or, on a narrow window, from More.
const FormatMenu = lazy(() => import("./FormatMenu"));
const MonsterWindows = lazy(() => import("../legacy/MonsterWindows"));

/** A client's cloak lists (.PC, .CTL, .DAT). */
const CLOAK_FILES = ["CPRO", "CTEX", "EMBL"];
const TONE = { ok: "ok", gold: "gold", info: "info", error: "err", muted: "neutral" } as const;
/** Undo and Redo while they have nothing to do: drawn as an icon button that is off, and still holding the keyboard. */
const HELD = "aria-disabled:cursor-not-allowed aria-disabled:text-text-3 aria-disabled:hover:bg-transparent aria-disabled:[&>svg]:opacity-45";

export function FileHeader(
  p: ToolbarProps & {
    path: Step[];
    navigate: (path: Step[]) => void;
    status: SaveShown;
    autoSave: boolean;
    /** Why the switch is disabled (a file, or a newer or unreadable preferences file), or null. */
    autoSaveLocked: string | null;
    setAutoSave: (on: boolean) => void;
    onValidate: () => void;
    /** Opens the list of changes since the last save. */
    showChanges: () => void;
    onStage: () => Promise<unknown>;
    /** "Save in another format" (a server map's "Save a copy") is open. */
    copying: boolean;
    setCopying: (on: boolean) => void;
    /** The drop grades are open: from More, or from beside the kind tabs. */
    grades: boolean;
    setGrades: (on: boolean) => void;
    run: Run;
  },
) {
  const { info, busy, status, autoSave, autoSaveLocked, onStage, copying, setCopying } = p;
  // A server map's tab: its client half's edits are saved with it.
  const half = useApp((s) => !!s.pending[clientKey(info.tableId)]);
  // What else row 1 holds, for the words of its buttons (RowActions).
  const room = info.file ? "file" : "";
  // As on its tab: a second file of one name has its folder behind it.
  const title = useApp((s) => s.tabs.find((t) => t.tableId === info.tableId)?.title) ?? tableTitle(info);
  const pack = useApp((s) => s.archives[info.archiveId]?.path);
  const [more, setMore] = useState(false);
  const [backups, setBackups] = useState(false);
  const [ownNames, setOwnNames] = useState(false);
  const [codePages, setCodePages] = useState(false);
  // The button the Format menu hangs from.
  const [formatAt, setFormatAt] = useState<string | null>(null);
  const [monsters, setMonsters] = useState<MonsterWindow | null>(null);
  const formats = info.formats && info.editable;
  const dialog = (show: (on: boolean) => void, then: string) => () => {
    const { pending, toast } = useApp.getState();
    // A refused value is back in its cell by now: the Escape that closes a dialog over it would drop it.
    if (valueBeingEdited(pending)) return void toast("warn", `A value is being edited: Enter keeps it, Escape drops it; then ${then}`);
    if (!modalUp()) show(true);
  };
  const saveCopy = dialog(setCopying, "save the copy");
  const beside = /texts from (.+)$/.exec(info.format)?.[1];
  const also = beside ? ` and ${beside}` : "";
  const where = [info.title, info.file ?? pack].filter(Boolean).join("\n");
  const staged = info.fromStaged && (
    <Badge tone="info" title="This is the copy in the client's change list, not yet written into the client's own files. Save on the client's page writes it there">
      {/* The whole words where the head has room for them (it is a container: TableEditor.tsx). */}
      <span className="@max-[1199px]:hidden">In the change list</span>
      <span className="@min-[1200px]:hidden">Change list</span>
    </Badge>
  );
  const autoSaveWords = info.file
    ? "A table opened from a file of its own is saved when you press Save"
    : !autoSave
      ? "Auto-save is off: your edits are saved when you press Save (More → Auto-save)"
      : status.tone === "error"
        ? "The last save did not work. The next one comes 2 seconds after your next edit, when you close this table or switch tabs, or when you press Save"
        : "This table is saved 2 seconds after your last edit, and when you close it or switch tabs (More → Auto-save)";
  return (
    <div data-tight={room} className="flex h-12 shrink-0 items-center gap-2 border-b border-line bg-bg-0 px-3 @max-[1199px]:gap-1.5">
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          <span className="truncate text-md leading-5 font-semibold tracking-tight text-text-0" title={where} data-selectable>
            {title}
          </span>
          <AboutList info={info} head={p.head} path={p.path} navigate={p.navigate} />
          {info.file && (
            <button
              type="button"
              aria-haspopup="dialog"
              title={`${isServerMap(info.schemaId) ? "Save a copy…" : "Save in another format…"}\nFile on your disk: ${info.file}`}
              className="flex h-6 shrink-0 cursor-pointer items-center hover:[&>span]:border-gold/40 hover:[&>span]:text-gold"
              onClick={saveCopy}
            >
              <Badge>
                {shortFormat(info)} <ChevronDown size={10} className="ml-1 @max-[1199px]:hidden" />
              </Badge>
            </button>
          )}
          {!info.editable && (
            <Badge tone="warn" title={info.readOnlyReason ?? ""}>
              <Lock size={10} className="mr-1" /> Read-only
            </Badge>
          )}
          {!info.editable && staged}
        </div>
        <div className="h-4">{p.isList && <RowCount {...p} />}</div>
      </div>
      {info.editable && (
        <div role="group" aria-label="Selected rows" className={cx("flex shrink-0 gap-1 rounded-sm bg-bg-1 ring-1 ring-line", !(p.isList && p.selectedCount > 0) && "invisible")}>
          <RowActions {...p} />
        </div>
      )}
      <div role="group" aria-label="History" className="flex shrink-0 gap-0.5">
        {/* Off, they stay in the page as they are (`aria-disabled`): a button switched off by `disabled` while its own
            step runs, or after the last step, drops the keyboard onto nothing. */}
        <IconButton icon={Undo2} label={info.state.undoWhy ?? stepWords("Undo", info.state.undoGroup)} aria-disabled={!info.state.canUndo || busy || undefined} className={HELD} onClick={() => void (info.state.canUndo && !busy && p.undo())} />
        <IconButton icon={Redo2} label={stepWords("Redo", info.state.redoGroup)} aria-disabled={!info.state.canRedo || busy || undefined} className={HELD} onClick={() => void (info.state.canRedo && !busy && p.redo())} />
      </div>
      {info.editable && <NewRow {...p} />}
      {info.editable && (
        <>
          {/* One line for the state: saved or not, then only what differs from the usual (auto-save on, a copy that is
              in the change list). "Auto-save off" is the usual and is said by the state's own tooltip, not on the page. */}
          <div className="flex shrink-0 items-center gap-1.5 text-2xs whitespace-nowrap" title={autoSaveLocked ?? autoSaveWords}>
            {info.state.dirty ? (
              <button type="button" className="flex cursor-pointer items-center hover:[&>span]:border-gold/40" onClick={p.showChanges} title={`${status.title}\nShow what changed since the last save`}>
                <Badge tone={TONE[status.tone]}>{status.text}</Badge>
              </button>
            ) : (
              <Badge tone={TONE[status.tone]} title={`${status.title}\n${autoSaveLocked ?? autoSaveWords}`}>
                {status.text}
              </Badge>
            )}
            {autoSave && !info.file && <span className={status.tone !== "error" ? "text-ok" : "text-text-2"}>Auto-save on</span>}
            {staged}
          </div>
          {!info.file && !isServerMap(info.schemaId) && (
            <Button
              className="@max-[1559px]:hidden"
              disabled={busy || !info.state.dirty}
              onClick={() => askReview(info.tableId)}
              title={info.state.dirty ? "Each change beside the client's file, the server and its database: choose which to save, and where" : "No edits to review"}
            >
              Review changes…
            </Button>
          )}
          <Button
            data-find
            tone="tinted"
            icon={Save}
            className="@max-[1199px]:[&>svg]:hidden"
            disabled={busy || !(info.state.dirty || half)}
            onClick={() => void onStage()}
            title={half ? "Save the server map, and keep the client's map edits of this tab in the client's change list (Ctrl+S)" : !info.state.dirty ? "No edits to save" : info.file ? `Save over ${info.file}${also} (Ctrl+S)` : "Keep it in the client's change list; Save on the client writes it into data.sah and data.saf (Ctrl+S)"}
          >
            {info.file ? "Save file" : "Save to change list"}
          </Button>
        </>
      )}
      {info.pageUnsure && (
        <Button tone="ghost" className="text-warn" title={UNSURE} onClick={dialog(setCodePages, "open the code pages")}>
          Check code page
        </Button>
      )}
      {formats && (
        <Button
          tone="ghost"
          className="@max-[1199px]:hidden"
          data-format-button
          aria-expanded={formatAt !== null}
          aria-haspopup="dialog"
          onClick={() => setFormatAt((at) => (at || modalUp() ? null : "[data-format-button]"))}
        >
          Format
        </Button>
      )}
      <Button
        tone="ghost"
        icon={MoreHorizontal}
        className={TIGHT}
        data-more-button
        aria-expanded={more}
        aria-haspopup="dialog"
        title="Auto-save, checks, copies, import and export, row density, code page, shortcuts and the file's details"
        // The focus is here while a dialog More opened is up: its keys must not open More under it.
        onClick={() => setMore((open) => !open && !modalUp())}
      >
        <span className={WORD}>More</span>
      </Button>
      {more && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading More" />}>
          <MoreMenu
            {...p}
            saveCopy={info.file || !(isCharacterFile(info.schemaId) || CLOAK_FILES.includes(info.schemaId)) ? saveCopy : null}
            compare={dialog(() => void compareWithFile(info), "compare the table")}
            grades={info.schemaId === "ITEM" && info.editable ? dialog(p.setGrades, "open the grades") : null}
            ownNames={info.schemaId === "ITEM" ? dialog(setOwnNames, "open the categories") : null}
            backups={info.file && info.editable ? dialog(setBackups, "open the backups") : null}
            codePages={dialog(setCodePages, "open the code pages")}
            format={formats ? setFormatAt : null}
            monsters={info.schemaId === "MONX" || (!info.file && info.schemaId === "MONS") || isEp8Monsters(info) ? (w) => dialog(() => setMonsters(w), "open the window")() : null}
            onClose={() => setMore(false)}
          />
        </Suspense>
      )}
      {formatAt && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Format" />}>
          <FormatMenu info={info} button={formatAt} run={p.run} onClose={() => setFormatAt(null)} />
        </Suspense>
      )}
      {monsters && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading" />}>
          <MonsterWindows info={info} window={monsters} onClose={() => setMonsters(null)} />
        </Suspense>
      )}
      {backups && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Backups" />}>
          <Backups info={info} onClose={() => setBackups(false)} />
        </Suspense>
      )}
      {codePages && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Code pages of open tables" />}>
          <CodePages onClose={() => setCodePages(false)} />
        </Suspense>
      )}
      {p.grades && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Drop grades" />}>
          <Grades info={info} run={p.run} undo={p.undo} busy={busy} onClose={() => p.setGrades(false)} />
        </Suspense>
      )}
      {ownNames && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Categories and type names" />}>
          <OwnCategories info={info} onClose={() => setOwnNames(false)} />
        </Suspense>
      )}
      {copying && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Save in another format" />}>
          <SaveCopyDialog info={info} onClose={() => setCopying(false)} />
        </Suspense>
      )}
    </div>
  );
}
