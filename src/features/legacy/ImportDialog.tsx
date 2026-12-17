// Import files or a folder into an old client: where they go, the files of the same name
// they replace (each one, or the same for all), the folders whose contents merge; a drop on the client's view asks this
// one question, and table files dropped can still open as tables. Nothing is copied before Import; then each file is
// copied into the studio's own folder for the client and kept in its change list until a save. Key material is
// refused before anything is copied. Loads in its own chunk.
import { useEffect, useState } from "react";
import { FileUp, Table2 } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { editApi, keepChanges, type ImportPlan } from "../../lib/legacy/editApi";
import { useApp } from "../../stores/app";
import { Banner } from "../../components/ui/Banner";
import { Button } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { OperationNote } from "./OperationUI";
import { importText, keptOf, leftOutNote } from "./changes";

export interface Importing {
  paths: string[];
  /** Table files among a drop: they can open as tables instead, as before. */
  tables: string[];
}

export default function ImportDialog({ archiveId, seen, folder, importing, onClose }: { archiveId: number; seen: string; folder: number; importing: Importing; onClose: () => void }) {
  const [plan, setPlan] = useState<ImportPlan | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [replace, setReplace] = useState<Record<string, boolean>>({});
  const [busy, setBusy] = useState(false);
  const { paths, tables } = importing;

  useEffect(() => {
    let live = true;
    editApi.importPlan(archiveId, seen, folder, paths).then(
      (p) => live && setPlan(p),
      (e: unknown) => live && setProblem(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId, seen, folder, paths]);

  const same = plan?.files.filter((f) => f.replaces) ?? [];
  const sameForAll = (on: boolean) => setReplace(Object.fromEntries(same.map((f) => [f.from, on])));
  const run = async () => {
    if (!plan || busy) return;
    setBusy(true);
    setProblem(null);
    try {
      keepChanges(await editApi.import(archiveId, seen, folder, paths, keptOf(plan, replace), plan.token));
      useApp.getState().toast("info", `${importText(plan, replace)} Kept in the change list until it is saved.`);
      onClose();
    } catch (e) {
      setProblem(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const openTables = () => {
    onClose();
    void useApp.getState().openDropped(tables);
  };
  const nothing = plan !== null && plan.files.length + plan.empty.length === 0;
  const leftOut = plan && leftOutNote(plan);

  return (
    <Modal
      title={plan ? `Import into ${plan.folder}` : "Import"}
      width={620}
      onClose={onClose}
      footer={
        <>
          <Button tone="ghost" onClick={onClose}>Cancel</Button>
          {tables.length > 0 && (
            <Button icon={Table2} title="Open the dropped table files as tables, as before, without importing anything" onClick={openTables}>
              Open as tables
            </Button>
          )}
          <Button tone="primary" icon={FileUp} disabled={!plan || nothing || busy} onClick={() => void run()}>
            Import
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-3 text-xs">
        {problem && <Banner tone="err" title="Nothing was imported">{problem}</Banner>}
        {!plan && !problem && <p className="text-text-2">Reading what would be imported…</p>}
        {plan && (
          <>
            <OperationNote icon={FileUp} title="Review the import">
              <p className="break-words text-text-0" aria-live="polite">{nothing ? "No file was chosen." : importText(plan, replace)}</p>
              <p className="mt-1">Studio keeps a copy of each imported file in its change list. Save writes the files to the client. You can undo any change before saving.</p>
            </OperationNote>
            {same.length > 0 && (
              <div className="flex flex-col gap-1.5">
                <div className="flex items-center gap-2">
                  <span className="font-medium text-text-0">Matching files · {same.length}</span>
                  <div className="flex-1" />
                  <Button tone="ghost" onClick={() => sameForAll(true)}>Replace all</Button>
                  <Button tone="ghost" onClick={() => sameForAll(false)}>Keep all</Button>
                </div>
                <ul className="max-h-[33vh] overflow-y-auto rounded-sm border border-line bg-bg-1">
                  {same.map((f) => (
                    <li key={f.from} className="border-b border-line last:border-b-0">
                      <label className="flex cursor-pointer items-center gap-3 px-3 py-2 hover:bg-bg-3 focus-within:bg-bg-3" title={`From ${f.from}`}>
                        <input type="checkbox" checked={replace[f.from] !== false} onChange={(e) => setReplace((r) => ({ ...r, [f.from]: e.target.checked }))} />
                        <span className="min-w-0 flex-1 truncate font-mono text-text-1">{f.path}</span>
                        <span className="shrink-0 text-2xs font-medium text-text-2">{replace[f.from] === false ? "Keep original" : <span className="text-gold">Replace</span>}</span>
                      </label>
                    </li>
                  ))}
                </ul>
              </div>
            )}
            {plan.empty.length > 0 && <p className="text-text-2">Made empty: {plan.empty.join(", ")}</p>}
            {plan.alike.length > 0 && <Banner tone="warn" title="The game cannot tell these files apart">{plan.alike.join(" ")}</Banner>}
            {leftOut && <Banner tone="warn">{leftOut}</Banner>}
          </>
        )}
      </div>
    </Modal>
  );
}
