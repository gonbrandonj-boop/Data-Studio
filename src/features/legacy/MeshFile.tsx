// An old client's mesh into a new file, never into the client: a character mesh in the other layout
// (333 or 444), any mesh scaled by three factors, or an item mesh (.3DO) moved, turned and its UVs changed; and what
// names the mesh ("Used by").

import { useState, type FormEvent, type RefObject } from "react";
import { api, errorMessage } from "../../lib/api";
import { mlxApi, type MeshChange } from "../../lib/legacy/mlxApi";
import type { MeshReader } from "../../lib/legacy/modelsApi";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { FormatButton } from "./FileFormat";
import { GlbButtons } from "./GlbDialog";
import { pendingOf } from "../../lib/legacy/meshDocHeld";
import { useSaver } from "../../lib/savers";
import { MeshEdit } from "./MeshEdit";
import { NO_RESHAPE, factorsOf, otherLayout, reshapeOf, usersText, type ReshapeTexts } from "./mlxRules";

/** The readers whose meshes are scaled (convert.rs `scale`). */
const SCALED: MeshReader[] = ["character", "cloth", "item"];
const FIELD = "h-7 w-16 rounded-sm border border-line-strong bg-bg-2 px-1 text-sm text-text-0";

/** `doc`: the tab, its view and how that is drawn anew, for an item mesh's document (MeshEdit); without it a new file is all it makes. */
export function MeshFile({ archiveId, entry, reader, byPath, layout, path, doc, root }: { archiveId: number; entry: number; reader: MeshReader; byPath: MeshReader | null; layout: string; path: string; doc?: { holder: string; modelId: number; shown: () => void }; root?: RefObject<HTMLElement | null> }) {
  const [factors, setFactors] = useState(["1", "1", "1"]);
  const [lines, setLines] = useState<string[] | null>(null);
  const [edit, setEdit] = useState<ReshapeTexts>(NO_RESHAPE);
  const reshape = reshapeOf(edit);
  const toast = useApp((s) => s.toast);
  // Read as something else than the item mesh it is, its document's panel is not shown: Save all hears why the
  // steps it may hold are not added from here.
  const away = !!doc && byPath === "item" && reader !== "item";
  useSaver(away ? doc.holder : null, async (say) => !pendingOf(doc?.holder ?? "") || (say("warn", `${path} is read as another kind of mesh here: read it as an item mesh again to add its steps to the change list.`), false));
  const name = path.split("\\").pop() ?? path;
  const other = otherLayout(reader, layout);
  const scale = factorsOf(factors);

  const saveAs = async (change: MeshChange, suffix: string) => {
    try {
      const target = await api.saveFile("Save the mesh as a new file", name.replace(/(\.[^.]*)?$/, `${suffix}$1`), [name.split(".").pop() ?? ""], "Mesh");
      if (!target) return;
      const made = await mlxApi.meshSaveAs(archiveId, entry, reader, target, change);
      setLines(made.notes);
      toast("ok", `Saved as ${target}`);
    } catch (e) {
      toast("error", errorMessage(e), "message");
    }
  };
  const usedBy = async () => {
    try {
      setLines([`${path} is named by:`, ...usersText(await mlxApi.users(archiveId, path))]);
    } catch (e) {
      setLines([errorMessage(e)]);
    }
  };
  const onScale = (e: FormEvent) => {
    e.preventDefault();
    if (scale) void saveAs({ factors: scale }, "_scaled");
  };

  const onReshape = (e: FormEvent) => {
    e.preventDefault();
    if ("edit" in reshape) void saveAs({ reshape: reshape.edit }, "_edited");
  };
  /** The boxes of one group of the edit: `axes` names each, `empty` is what an empty box means. */
  const boxes = (label: string, key: "turned" | "moved" | "uvScaled" | "uvMoved", axes: string[], empty: string) => (
    <span className="flex items-center gap-1">
      <span>{label}</span>
      {axes.map((axis, i) => (
        <input key={axis} aria-label={`${label} ${axis}`} placeholder={empty} title={`${label} ${axis}: empty is ${empty}`} className={FIELD} inputMode="decimal" value={edit[key][i]} onChange={(e) => setEdit({ ...edit, [key]: edit[key].map((v, j) => (j === i ? e.target.value : v)) })} />
      ))}
    </span>
  );

  return (
    <div className="border-b border-line px-3 py-1.5 text-xs text-text-2">
      <form className="flex flex-wrap items-center gap-2" onSubmit={onScale}>
        <Button data-find onClick={() => void usedBy()}>Used by</Button>
        {/* The form is the one of the file as its path reads it, whatever it is shown as. */}
        {reader === byPath && <FormatButton archiveId={archiveId} entry={entry} name={path} />}
        {reader === byPath && (reader === "character" || reader === "item") && <GlbButtons archiveId={archiveId} entry={entry} />}
        {other && (
          <Button onClick={() => void saveAs({ to: other.to }, `_${other.to}`)} title={`A new file in layout ${other.to}; this one stays as it is`}>
            Save as {other.to}…
          </Button>
        )}
        {SCALED.includes(reader) && (
          <>
            <span className="ml-2">Scale</span>
            {["X", "Y", "Z"].map((axis, i) => (
              <input key={axis} aria-label={`Scale ${axis}`} className={FIELD} inputMode="decimal" value={factors[i]} onChange={(e) => setFactors(factors.map((f, j) => (j === i ? e.target.value : f)))} />
            ))}
            <Button type="submit" disabled={!scale} title="A new file scaled; this one stays as it is">
              Save scaled as…
            </Button>
          </>
        )}
      </form>
      {/* An item mesh alone: its file is a name, vertices, triangles and vertex frames, all of which the edit keeps
          together (reshape.rs). The axes are the file's own. A .3DO read as one has a document: steps shown on the
          model, undone, added to the change list. One read as an item mesh by hand makes a new file only. */}
      {reader === "item" && byPath === "item" && doc ? (
        <MeshEdit archiveId={archiveId} file={{ entry }} holder={doc.holder} modelId={doc.modelId} shown={doc.shown} root={root} />
      ) : reader === "item" && (
        <form aria-label="Move, turn and UVs" className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1.5" onSubmit={onReshape}>
          {boxes("Turn°", "turned", ["X", "Y", "Z"], "0")}
          {boxes("Move", "moved", ["X", "Y", "Z"], "0")}
          {boxes("UV scale", "uvScaled", ["U", "V"], "1")}
          {boxes("UV move", "uvMoved", ["U", "V"], "0")}
          <label className="flex items-center gap-1"><input type="checkbox" checked={edit.flipU} onChange={(e) => setEdit({ ...edit, flipU: e.target.checked })} />Flip U</label>
          <label className="flex items-center gap-1"><input type="checkbox" checked={edit.flipV} onChange={(e) => setEdit({ ...edit, flipV: e.target.checked })} />Flip V</label>
          <Button type="submit" disabled={"why" in reshape} title={"why" in reshape ? reshape.why : "A new file with the edit made, its vertex frames with it; this one stays as it is. Turns go about the file's X, then Y, then Z; the move comes after"}>
            Save edited as…
          </Button>
        </form>
      )}
      {lines && (
        <ul role="status" className="mt-1 max-h-24 overflow-auto">
          {lines.map((l, i) => (
            <li key={i}>{l}</li>
          ))}
        </ul>
      )}
    </div>
  );
}
