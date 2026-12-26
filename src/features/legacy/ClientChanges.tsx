// An old client's edits: Import files…, Import folder…, New folder…, Rename…,
// Replace… and Delete over the tree, each kept at once in the client's change list; the list under the tree, each
// change with its Undo; and Save, which alone writes into the client. What a save that ended before it finished left
// beside the client is named there. The Client root's menu and a drop on the view ask for the same (`useEditAsk`).
import { Suspense, useEffect, useState, type ReactNode } from "react";
import { FilePlus, FolderInput, FolderPlus, Pencil, Replace, Save, Trash2, Undo2 } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { droppedTables } from "../../lib/droppedTables";
import { editApi, keepChanges, useChanges, useEditAsk, type ChangeRow, type ClientChanges } from "../../lib/legacy/editApi";
import type { FolderNode } from "../../lib/legacy/openApi";
import { formatBytes, formatCount } from "../../lib/format";
import { useApp } from "../../stores/app";
import { Banner } from "../../components/ui/Banner";
import { Button, IconButton, TextInput, WithReason, cx } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { askRuns, oneTarget, pairedUndoAsk, RENAME_NOTE, saveText, saveWhy } from "./changes";
import { chosenOf, localStamp, scopeText } from "./extract";
import type { Importing } from "./ImportDialog";
import { ImportDialog } from "./route";
import { pathText, type Item, type Selection } from "./tree";

/** `sha`: the client's index now; `seen`: the index the tree's folders and the open folder's files were read from while
 *  it is that one, else null ([`treeEdits`]): no action runs on the numbers of another index; `offWhy` says why, while it is null. */
type Props = { archiveId: number; sha: string; seen: string | null; offWhy: string | null; folder: number; nodes: FolderNode[] | null; items: Item[]; sel: Selection };
type Naming = { title: string; name: string; note: string | null; yes: string; run: (name: string) => Promise<ClientChanges> };

/** A name asked for: Rename… and New folder…. */
function NameDialog({ naming, onClose }: { naming: Naming; onClose: () => void }) {
  const [name, setName] = useState(naming.name);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const run = async () => {
    if (busy || !name.trim()) return;
    setBusy(true);
    try {
      keepChanges(await naming.run(name));
      onClose();
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal
      title={naming.title}
      width={460}
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" onClick={onClose}>Cancel</Button>
          <Button tone="primary" disabled={busy || !name.trim()} onClick={() => void run()}>
            {naming.yes}
          </Button>
        </>
      }
    >
      <form className="flex flex-col gap-2 text-xs" onSubmit={(e) => (e.preventDefault(), void run())}>
        <label className="text-sm font-medium text-text-0" htmlFor="client-entry-name">Name</label>
        <TextInput id="client-entry-name" autoFocus aria-label="Name" value={name} onChange={(e) => setName(e.target.value)} className="font-mono" />
        {naming.note && <p className="text-warn">{naming.note}</p>}
        <p className="text-text-2">Kept in the change list until it is saved; Undo takes it back until then.</p>
        {problem && <Banner tone="err" title="Nothing was changed">{problem}</Banner>}
      </form>
    </Modal>
  );
}

/** The edit buttons over the tree, the change list under it, and their dialogs, for the client open as `archiveId`. */
export function useClientEdits({ archiveId, sha, seen, offWhy, folder, nodes, items, sel }: Props): { bar: ReactNode; panel: ReactNode; dialogs: ReactNode } {
  const view = useChanges((s) => s[archiveId]);
  const asked = useEditAsk((s) => s.asked);
  // A save numbers the client's files anew: no file of it may be open in a tab then.
  // A table is counted once, as its table: its tab names the same file.
  const openFiles = useApp((s) => s.tabs.filter((t) => t.kind !== "archive" && t.tableId === undefined && t.archiveId === archiveId && !/^legacy:\d+:(text|hex):[rs]:/.test(t.key)).length + Object.values(s.tables).filter((t) => t.archiveId === archiveId).length);
  const [importing, setImporting] = useState<Importing | null>(null);
  const [naming, setNaming] = useState<Naming | null>(null);
  const [saving, setSaving] = useState(false);
  const extracted = useApp((s) => s.archives[archiveId]?.client?.folder === true);
  const { toast, askConfirm } = useApp.getState();
  const where = nodes ? pathText(nodes, folder) : "Data";

  useEffect(() => {
    let live = true;
    editApi.changes(archiveId).then(
      (v) => live && useChanges.setState({ [archiveId]: v }),
      (e: unknown) => live && useApp.getState().toast("error", `The client's change list could not be read: ${errorMessage(e)}`, "message"),
    );
    return () => void (live = false);
  }, [archiveId, sha]);

  // Every action below runs only with `seen` set (the bar is off otherwise); `onIndex` is that hash.
  const onIndex = seen ?? "";
  const call = async (failed: string, run: () => Promise<ClientChanges>) => {
    try {
      keepChanges(await run());
    } catch (e) {
      toast("error", `${failed}: ${errorMessage(e)}`, "message");
    }
  };
  const importFiles = async () => {
    const picked = await api.pickFiles(`Import files into ${where}`);
    if (picked.length) setImporting({ paths: picked, tables: [] });
  };
  const importFolder = async () => {
    const picked = await api.pickFolder(`Import a folder into ${where}`);
    if (picked) setImporting({ paths: [picked], tables: [] });
  };
  const newFolder = () =>
    setNaming({ title: `New folder in ${where}`, name: "", note: null, yes: "Make", run: (name) => editApi.createFolder(archiveId, onIndex, folder, name) });
  const target = nodes ? oneTarget(nodes, items, sel) : null;
  const rename = () =>
    target &&
    setNaming({
      title: `Rename ${target.name}`,
      name: target.name,
      note: "file" in target ? RENAME_NOTE : null,
      yes: "Rename",
      run: (name) => editApi.rename(archiveId, onIndex, "file" in target ? { file: target.file } : { folder: target.folder }, name),
    });
  const replace = async () => {
    if (!target || !("file" in target)) return;
    const picked = await api.pickFile(`Replace ${target.name} with…`);
    if (picked) await call(`${target.name} was not replaced`, () => editApi.replace(archiveId, onIndex, target.file, picked));
  };
  const chosen = chosenOf(items, sel);
  const picked = chosen.files.length + chosen.folders.length;
  const remove = () =>
    askConfirm({
      title: `Delete ${scopeText(chosen)} from the ${extracted ? "folder" : "client"}?`,
      text: extracted
        ? "They go from the folder when the change list is saved, each kept first in the studio's own folder for it; until then Undo takes the delete back."
        : "They go from data.sah when the change list is saved; until then Undo takes the delete back. Their bytes stay in data.saf.",
      yes: "Delete",
      onYes: () => void call("Nothing was deleted", () => editApi.delete(archiveId, onIndex, chosen.files, chosen.folders)),
    });
  const runSave = async (at: string) => {
    setSaving(true);
    try {
      const out = await editApi.save(archiveId, onIndex, at);
      if (out.archive) useApp.setState((s) => ({ archives: { ...s.archives, [archiveId]: out.archive! } }));
      if (out.changes) useChanges.setState({ [archiveId]: out.changes });
      toast(out.saved ? "info" : "error", out.message, "message");
    } catch (e) {
      toast("error", `Nothing was saved: ${errorMessage(e)}`, "message");
    } finally {
      setSaving(false);
    }
  };
  // A change whose group took the place of earlier changes takes them back too, and says so first.
  const undo = (r: ChangeRow) => {
    const run = (paired?: "both" | "client") => void call("It was not undone", () => editApi.undo(archiveId, r.id, paired));
    // A paired save's change asks whether the server's file goes back too.
    const paired = pairedUndoAsk(r, run);
    if (paired) return askConfirm(paired);
    if (!r.also) return run();
    askConfirm({ title: "Undo this change and what it holds?", text: `Undo takes back every file saved with this change as one change, and ${r.also}.`, yes: "Undo them all", onYes: run });
  };
  const stale = seen === null ? (offWhy ?? "The client's folders are being read: wait until they show") : null;
  const why = saving ? "The changes are being saved" : (stale ?? saveWhy(view, openFiles, extracted));
  const save = () => {
    if (why) return void toast("warn", why);
    const at = localStamp(new Date());
    askConfirm({ title: `Save the changes into the ${extracted ? "folder" : "client"}?`, text: saveText(view!, at, extracted), yes: "Save", onYes: () => void runSave(at) });
  };

  useEffect(() => {
    // An ask waits until it can run (Save until the list is read; every ask until the tree is).
    if (!asked || asked.id !== archiveId || !askRuns(asked.action, view, seen)) return;
    useEditAsk.setState({ asked: null });
    if (asked.action === "importFiles") void importFiles();
    else if (asked.action === "importFolder") void importFolder();
    else if (asked.action === "save") save();
    else if (asked.paths?.length) setImporting({ paths: asked.paths, tables: droppedTables(asked.paths).tables });
    // Each ask runs once, with the view as it is when it can run.
  }, [asked, archiveId, view, seen]);

  const off = saving || !nodes || seen === null;
  // A button that is off for the tree says why.
  const lab = (label: string) => (stale ? `${label}: ${stale}` : label);
  const bar = (
    <>
      <IconButton icon={FilePlus} label={lab(`Import files… into ${where}`)} data-find disabled={off} onClick={() => void importFiles()} />
      <IconButton icon={FolderInput} label={lab(`Import folder… into ${where}`)} data-find disabled={off} onClick={() => void importFolder()} />
      <IconButton icon={FolderPlus} label={lab(`New folder… in ${where}`)} data-find disabled={off} onClick={newFolder} />
      <span aria-hidden className="mx-1 h-4 w-px shrink-0 bg-line" />
      <IconButton icon={Pencil} label={lab(target ? `Rename ${target.name}…` : "Rename… (select one file or folder)")} disabled={off || !target} onClick={rename} />
      <IconButton icon={Replace} label={lab(target && "file" in target ? `Replace ${target.name}…` : "Replace… (select one file)")} disabled={off || !target || !("file" in target)} onClick={() => void replace()} />
      <IconButton icon={Trash2} className="enabled:hover:text-err" label={lab(picked ? `Delete ${scopeText(chosen)}` : "Delete (select files or folders)")} disabled={off || !picked} onClick={remove} />
    </>
  );

  const shown = view && (view.rows.length > 0 || view.refused || view.leftovers.length > 0);
  const panel = shown ? (
    <section aria-label="Changes not saved yet" className="max-h-[35%] shrink-0 overflow-y-auto border-t border-line bg-bg-1">
      <div className="studio-toolstrip sticky top-0 z-10 flex items-center gap-2 border-b border-line px-3 py-1.5">
        <span className="flex shrink-0 items-center gap-2 text-xs font-medium text-text-0">
          <span className="rounded-xs bg-[var(--tint)] px-1.5 py-0.5 font-mono text-gold">{formatCount(view.rows.length)}</span>
          Unsaved change{view.rows.length === 1 ? "" : "s"}
        </span>
        <span className="truncate text-2xs text-text-2" title="New files kept in the studio’s folder for this client">{formatBytes(view.bytes)} staged</span>
        <div className="flex-1" />
        <WithReason reason={why}>
          <Button tone="primary" icon={Save} aria-haspopup="dialog" disabled={!!why} onClick={save}>
            Save…
          </Button>
        </WithReason>
      </div>
      <div className="flex flex-col gap-2 px-3 pb-2 empty:hidden">
        {view.refused && <Banner tone="warn" title="Every change is kept">{view.refused}</Banner>}
        {view.leftovers.map((l) => (
          <Banner key={l} tone="info" title="Left by a save that ended before it finished">
            {l}
          </Banner>
        ))}
      </div>
      <ul className="divide-y divide-line">
        {view.rows.map((r) => (
          <li key={r.id} className="flex items-center gap-2 px-3 py-1 text-xs focus-within:bg-bg-2 hover:bg-bg-2">
            <span className={cx("min-w-0 flex-1 truncate font-mono", r.lost ? "text-err" : "text-text-1")} title={r.lost ? `${r.text}\n${r.lost}` : r.text} data-selectable>
              {r.text}
            </span>
            {r.lost && <span className="min-w-0 shrink-[99999] truncate text-2xs text-err">{r.lost}</span>}
            <Button tone="ghost" icon={Undo2} disabled={saving} title="Take this change out of the list, with every change saved as one with it" onClick={() => undo(r)}>
              Undo
            </Button>
          </li>
        ))}
      </ul>
    </section>
  ) : null;

  const dialogs = (
    <>
      {importing && seen !== null && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Import" />}>
          <ImportDialog archiveId={archiveId} seen={seen} folder={folder} importing={importing} onClose={() => setImporting(null)} />
        </Suspense>
      )}
      {naming && <NameDialog naming={naming} onClose={() => setNaming(null)} />}
    </>
  );
  return { bar, panel, dialogs };
}
