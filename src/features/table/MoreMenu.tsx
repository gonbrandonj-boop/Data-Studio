// The header's More: what is used now and then, and the file's details.

import { flushSync } from "react-dom";
import { ArrowLeftRight, Columns2, Copy, Database, Download, FileCode, History, Keyboard, Languages, ListChecks, ShoppingBag, Tags, Undo2, Upload, type LucideIcon } from "lucide-react";
import { Switch, WithReason } from "../../components/ui/primitives";
import { useApp } from "../../stores/app";
import { isEp8Monsters } from "../../lib/legacyTables";
import { isServerMap } from "../../lib/tableNames";
import { Popover } from "./Popover";
import { CodePageSelect, DensitySelect, type ToolbarProps } from "./Toolbar";
import { askReview } from "../review/ask";
import { fromWords } from "./pageAdvice";
import { inFront } from "../../components/paneFocus";

interface MoreProps extends Pick<ToolbarProps, "info" | "isList" | "busy" | "density" | "setDensity" | "setCodePage" | "openExport" | "openImport" | "showShortcuts"> {
  autoSave: boolean;
  /** Why the switch is disabled (a file, or a newer or unreadable preferences file), or null. */
  autoSaveLocked: string | null;
  setAutoSave: (on: boolean) => void;
  onValidate: () => void;
  /** The list of changes since the last save (ChangedFields.tsx). */
  showChanges: () => void;
  /** Null: this table has no copies to save. */
  saveCopy: (() => void) | null;
  /** Compares the table with another file of it. */
  compare: () => void;
  /** The drop grades as bags of items. Null: not an item table that can be edited. */
  grades: (() => void) | null;
  /** The user's own categories and type names. Null: not an item table. */
  ownNames: (() => void) | null;
  /** Null: this table's file has no backups to put back. */
  backups: (() => void) | null;
  /** The page each open table's texts fit, and several tables' page at once. */
  codePages: () => void;
  /** Opens the Format menu under the button given; null when the table has no other episode's format. */
  format: ((button: string) => void) | null;
  /** An old server's monsters (the script, beside the client's list or the database), a client's list (made from the database), or Episode 8's (the script). Null: another table. */
  monsters: ((window: MonsterWindow) => void) | null;
  onClose: () => void;
}
export type MonsterWindow = "script" | "compare" | "make";

const BUTTON = "[data-more-button]";
const ITEM = "flex w-full items-center gap-2 rounded-sm px-2 py-1.5 text-left text-sm text-text-1 hover:bg-bg-3 hover:text-text-0 disabled:text-text-3 disabled:hover:bg-transparent";

export default function MoreMenu(p: MoreProps) {
  const { info } = p;
  const pack = useApp((s) => s.archives[info.archiveId]?.path);
  const map = isServerMap(info.schemaId);
  // Closed first, its button focused: a dialog the action opens is not inside More, and gives the focus back there.
  const run = (action: () => void) => {
    flushSync(p.onClose);
    inFront(BUTTON)?.focus();
    action();
  };
  const item = (icon: LucideIcon, text: string, action: () => void, title?: string, disabled = false) => {
    const Icon = icon;
    return (
      <button type="button" className={ITEM} title={title} disabled={disabled} onClick={() => run(action)}>
        <Icon size={14} strokeWidth={1.75} /> {text}
      </button>
    );
  };
  const details: [string, string | null | undefined][] = [
    ["Holds", info.file ? "A file on your disk" : null],
    ["Rules", info.editable ? (map ? "Editable: every edit is checked" : "Editable: the client's rules for this table are checked on every edit") : `Read-only: ${info.readOnlyReason ?? ""}`],
    ["Format", info.format],
    ["Inside", map ? null : `${info.schemaId} · ${info.root} · layout ${info.layout}`],
    ["File", info.file],
    ["Client", info.file ? null : pack],
    ["Entry", info.title],
    ["Code page", `${info.codePages.find(([label]) => label === info.codePage)?.[1] ?? info.codePage}: ${fromWords(info.pageFrom)}${info.pageUnsure ? ". Its texts may be shown wrong" : ""}`],
    ["Changed", info.fromStaged ? "Opened from, or saved to, the client's change list" : null],
  ];
  return (
    <Popover button={BUTTON} label="More" className="w-[360px] p-1" onClose={p.onClose}>
      {info.editable && (
        <>
          <WithReason reason={p.autoSaveLocked}>
            <Switch
              on={p.autoSave}
              onChange={p.setAutoSave}
              disabled={p.autoSaveLocked !== null}
              title={p.autoSaveLocked ?? "Save this table 2 seconds after your last edit, and when you close it or switch tabs (Settings → Table editor)"}
            >
              Auto-save
            </Switch>
          </WithReason>
        </>
      )}
      {(info.editable || map) && item(ListChecks, "Validate", p.onValidate, map ? "Check the map against the server's rules" : "Check the table against the client's rules")}
      {info.editable && item(Undo2, "Changes since the last save", p.showChanges, "Each change, with Go to and Revert")}
      {info.editable && !info.file && !map && item(ListChecks, "Review changes…", () => askReview(info.tableId), "Each change beside the client's file, the server and its database: choose which to save, and where", !info.state.dirty)}
      {item(Columns2, "Compare with a file…", p.compare, "What differs from another file of this table, and take its values one by one")}
      {p.monsters && info.schemaId === "MONX" && item(Columns2, "Compare with the client or the database…", () => p.monsters?.("compare"), "What differs from the client's Monster.SData or the old server's database, and take the ticked values over")}
      {p.monsters && (info.schemaId === "MONX" || isEp8Monsters(info)) && item(FileCode, "Save the server's script (monster.sql)…", () => p.monsters?.("script"), "The SQL that brings these monsters into the old server's database; the studio runs nothing")}
      {p.monsters && info.schemaId === "MONS" && info.archiveId !== 0 && item(Database, "Make monsterEx.SData from the server's database…", () => p.monsters?.("make"), "The old server's monsters and drops as a file beside this list; the database is only read")}
      {p.grades && item(ShoppingBag, "Drop grades…", p.grades, "The items of each grade that monsters drop: put items in, take them out, start a new grade")}
      {p.ownNames && item(Tags, "Categories and type names…", p.ownNames, "Your own names for item types, and your own categories of items: only the studio has them")}
      {p.format && item(ArrowLeftRight, "Format…", () => p.format?.(BUTTON), "Change this table into another episode's format; nothing is written until you save")}
      {p.saveCopy && item(Copy, map ? "Save a copy…" : "Save in another format…", p.saveCopy, "Save this table as new files, in this format or another")}
      {p.backups && item(History, "Backups…", p.backups, "What the file held before each save, to put back")}
      {p.isList && info.editable && item(Upload, "Import…", p.openImport, undefined, p.busy)}
      {p.isList && item(Download, "Export…", p.openExport)}
      {item(Languages, "Code pages of open tables…", p.codePages, "Which code page the texts of each open table fit, and change several tables at once")}
      {item(Keyboard, "Keyboard shortcuts (F1)", p.showShortcuts)}
      <div className="my-1 grid grid-cols-[90px_1fr] items-center gap-x-2 gap-y-1.5 border-y border-line px-2 py-2 text-text-2">
        Row density
        <DensitySelect density={p.density} setDensity={p.setDensity} />
        Code page
        <CodePageSelect info={info} setCodePage={(label) => run(() => void p.setCodePage(label))} />
      </div>
      <dl aria-label="File details" className="grid grid-cols-[60px_minmax(0,1fr)] gap-x-2 gap-y-1 px-2 py-1 text-2xs" data-selectable>
        {details.map(
          ([term, text]) =>
            text && (
              <div key={term} className="contents">
                <dt className="text-text-3">{term}</dt>
                <dd className="wrap-anywhere text-text-1">{text}</dd>
              </div>
            ),
        )}
      </dl>
    </Popover>
  );
}
