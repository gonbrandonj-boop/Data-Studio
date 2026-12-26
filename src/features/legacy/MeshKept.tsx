// What a model document keeps outside the client: the steps a studio that stopped left of this file, brought back
// or discarded, and the document as a source project (a .shmodel file: the file the steps began on and every step),
// saved and opened. Nothing here touches the client or its change list.

import { api, errorMessage } from "../../lib/api";
import { meshDocApi, type KeptSteps, type MeshDocView } from "../../lib/legacy/meshDocApi";
import { discardWords, keptLine } from "../../lib/legacy/keptWords";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";

const PROJECT_ENDING = "shmodel";

/** `act`: makes a change of the document the user clicked for and says whether it was made. */
export function MeshKept({ view, busy, act }: { view: MeshDocView; busy: boolean; act: (what: () => Promise<MeshDocView | null>) => Promise<boolean> }) {
  const toast = useApp((s) => s.toast);
  const own = view.steps.length > 0;
  const discard = (k: KeptSteps) =>
    useApp.getState().askConfirm({
      title: "Discard the kept steps?",
      text: discardWords(k),
      yes: "Discard",
      onYes: () => void act(() => meshDocApi.discardKept(view.docId, k.file)),
    });
  const saveProject = async () => {
    const name = (view.title.split(/[\\/]/).pop() ?? view.title).replace(/\.[^.]*$/, "");
    try {
      const target = await api.saveFile("Save the model's steps as a project", `${name}.${PROJECT_ENDING}`, [PROJECT_ENDING], "Model project");
      if (!target) return;
      const notes = await meshDocApi.saveProject(view.docId, target);
      toast("ok", `Saved as ${target}. ${notes.join(" ")}`);
    } catch (e) {
      toast("error", errorMessage(e), "message");
    }
  };
  const loadProject = async () => {
    let source: string | null;
    try {
      source = await api.pickFile("Open a model project", [PROJECT_ENDING], "Model project");
    } catch (e) {
      return toast("error", errorMessage(e), "message");
    }
    if (source) void act(() => meshDocApi.loadProject(view.docId, source));
  };
  return (
    <div role="group" aria-label="Kept steps and projects" className="flex flex-col gap-1.5">
      {view.kept.map((k) => (
        <div key={k.file} role="status" className="flex flex-col gap-1 rounded-sm border border-line-strong bg-bg-2 px-2 py-1.5">
          <span className="text-text-1">{keptLine(k)}</span>
          <div className="flex items-center justify-end gap-2">
            <Button type="button" tone="ghost" disabled={busy} onClick={() => discard(k)}>Discard</Button>
            <Button type="button" disabled={busy || !k.fits || own} onClick={() => void act(() => meshDocApi.bringBack(view.docId, k.file))} title={!k.fits ? (k.why ?? "These steps began on another file") : own ? "This document has steps of its own: add them to the change list or start over first" : "Makes these steps the document's own again, each one run anew on the file"}>
              Bring back
            </Button>
          </div>
        </div>
      ))}
      <div className="flex flex-wrap items-center justify-end gap-2">
        <Button type="button" tone="ghost" disabled={busy || own} onClick={() => void loadProject()} title={own ? "This document has steps of its own: add them to the change list or start over first" : "The steps of a .shmodel project, run anew on this file; it must be the file they began on"}>
          Open a project…
        </Button>
        <Button type="button" tone="ghost" disabled={busy || !view.steps.length} onClick={() => void saveProject()} title="A .shmodel file: the file these steps began on and every step, undone ones too. It opens again on this file with its history">
          Save as a project…
        </Button>
      </div>
      {view.unkept && <span role="status" className="text-warn">{view.unkept}</span>}
    </div>
  );
}
