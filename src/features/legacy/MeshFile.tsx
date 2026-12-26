// An old client's mesh into a new file, never into the client: a character mesh in the other layout
// (333 or 444), any mesh scaled by three factors, or an item mesh (.3DO) moved, turned and its UVs changed; and what
// names the mesh ("Used by"). An item or character mesh read as what it is has a document besides (MeshEdit).

import { useState, type FormEvent, type RefObject } from "react";
import { api, errorMessage } from "../../lib/api";
import { pendingOf } from "../../lib/legacy/meshDocHeld";
import { mlxApi, type MeshChange } from "../../lib/legacy/mlxApi";
import type { MeshReader } from "../../lib/legacy/modelsApi";
import { useSaver } from "../../lib/savers";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { FormatButton } from "./FileFormat";
import { GlbButtons } from "./GlbDialog";
import { MeshEdit } from "./MeshEdit";
import { NO_RESHAPE, factorsOf, otherLayout, reshapeOf, usersText, type ReshapeTexts } from "./mlxRules";

/** The readers whose meshes are scaled (convert.rs `scale`). */
const SCALED: MeshReader[] = ["character", "cloth", "item"];
// The page's inspector (LegacyModel.tsx): a section to each thing the file can be made into, a line to each value.
const SECTION = "border-b border-line px-3 py-2.5";
const HEAD = "mb-2 text-xs font-semibold text-text-0";
const ROW = "mb-1 grid grid-cols-[64px_repeat(3,minmax(0,1fr))] items-center gap-1.5";
const BOX = "flex h-7 min-w-0 items-center rounded-sm border border-line-strong bg-bg-2 pl-1 focus-within:border-gold";
const FIELD = "h-full w-full min-w-0 bg-transparent px-1 text-right font-mono text-xs text-text-0 outline-none";
const FOOT = "mt-2 flex items-center justify-end gap-2";

/** `doc`: the tab, its view and how that is drawn anew, for an item or character mesh's document (MeshEdit); without it a new file is all it makes. */
export function MeshFile({ archiveId, entry, reader, byPath, layout, path, doc, root }: { archiveId: number; entry: number; reader: MeshReader; byPath: MeshReader | null; layout: string; path: string; doc?: { holder: string; modelId: number; shown: () => void; texture?: number | null }; root?: RefObject<HTMLElement | null> }) {
  const [factors, setFactors] = useState(["1", "1", "1"]);
  const [lines, setLines] = useState<string[] | null>(null);
  const [edit, setEdit] = useState<ReshapeTexts>(NO_RESHAPE);
  const reshape = reshapeOf(edit);
  const toast = useApp((s) => s.toast);
  // Read as something else than the item or character mesh it is, its document's panel is not shown: Save all hears
  // why the steps it may hold are not added from here.
  const documented = byPath === "item" || byPath === "character";
  const away = !!doc && documented && reader !== byPath;
  useSaver(away ? doc.holder : null, async (say) => !pendingOf(doc?.holder ?? "") || (say("warn", `${path} is read as another kind of mesh here: read it as ${byPath === "character" ? "a character" : "an item"} mesh again to add its steps to the change list.`), false));
  const name = path.split(/[\\/]/).pop() ?? path;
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
  /** One line of the edit: its name, then a box for each of `axes`; `empty` is what an empty box means. */
  const boxes = (label: string, key: "turned" | "moved" | "uvScaled" | "uvMoved", axes: string[], empty: string) => (
    <div role="group" aria-label={label} className={ROW}>
      <span className="text-text-1">{label}</span>
      {axes.map((axis, i) => (
        <label key={axis} className={BOX}>
          <span aria-hidden className="w-3 shrink-0 text-center font-mono text-2xs text-text-3">{axis}</span>
          <input aria-label={`${label} ${axis}`} placeholder={empty} title={`${label} ${axis}: empty is ${empty}`} className={FIELD} inputMode="decimal" value={edit[key][i]} onChange={(e) => setEdit({ ...edit, [key]: edit[key].map((v, j) => (j === i ? e.target.value : v)) })} />
        </label>
      ))}
    </div>
  );

  return (
    // The document's panel (MeshEdit) is laid out by itself for a row's model too: here it gets a section's margins.
    <div className="text-xs text-text-2 [&>[data-mesh-edit]]:mt-0 [&>[data-mesh-edit]]:border-b [&>[data-mesh-edit]]:border-line [&>[data-mesh-edit]]:px-3 [&>[data-mesh-edit]]:py-2.5">
      <section aria-label="This file" className={SECTION}>
        <h3 className={HEAD}>This file</h3>
        <div className="flex flex-wrap items-center gap-1.5">
          <Button data-find onClick={() => void usedBy()}>Used by</Button>
          {/* The form is the one of the file as its path reads it, whatever it is shown as. */}
          {reader === byPath && <FormatButton archiveId={archiveId} entry={entry} name={path} />}
          {reader === byPath && (reader === "character" || reader === "item") && <GlbButtons archiveId={archiveId} entry={entry} />}
          {other && (
            <Button onClick={() => void saveAs({ to: other.to }, `_${other.to}`)} title={`A new file in layout ${other.to}; this one stays as it is`}>
              Save as {other.to}…
            </Button>
          )}
        </div>
        {lines && (
          <ul role="status" className="mt-2 max-h-40 overflow-auto rounded-sm border border-line bg-bg-1 px-2 py-1.5 font-mono text-2xs break-words" data-selectable>
            {lines.map((l, i) => (
              <li key={i}>{l}</li>
            ))}
          </ul>
        )}
      </section>
      {SCALED.includes(reader) && (
        <form aria-label="Scale" className={SECTION} onSubmit={onScale}>
          <h3 className={HEAD}>Scale</h3>
          <div role="group" aria-label="Scale" className={ROW}>
            <span className="text-text-1">Factor</span>
            {["X", "Y", "Z"].map((axis, i) => (
              <label key={axis} className={BOX}>
                <span aria-hidden className="w-3 shrink-0 text-center font-mono text-2xs text-text-3">{axis}</span>
                <input aria-label={`Scale ${axis}`} className={FIELD} inputMode="decimal" value={factors[i]} onChange={(e) => setFactors(factors.map((f, j) => (j === i ? e.target.value : f)))} />
              </label>
            ))}
          </div>
          <div className={FOOT}>
            <Button type="submit" disabled={!scale} title="A new file scaled; this one stays as it is">
              Save scaled as…
            </Button>
          </div>
        </form>
      )}
      {/* An item mesh alone: its file is a name, vertices, triangles and vertex frames, all of which the edit keeps
          together (reshape.rs). The axes are the file's own. A .3DO read as one has a document: steps shown on the
          model, undone, added to the change list. One read as an item mesh by hand makes a new file only. */}
      {documented && reader === byPath && doc ? (
        <MeshEdit archiveId={archiveId} file={{ entry }} holder={doc.holder} modelId={doc.modelId} shown={doc.shown} root={root} heading texture={doc.texture} />
      ) : reader === "item" && (
        <form aria-label="Move, turn and UVs" className={SECTION} onSubmit={onReshape}>
          <h3 className={HEAD}>Move, turn and UVs</h3>
          {boxes("Turn°", "turned", ["X", "Y", "Z"], "0")}
          {boxes("Move", "moved", ["X", "Y", "Z"], "0")}
          {boxes("UV scale", "uvScaled", ["U", "V"], "1")}
          {boxes("UV move", "uvMoved", ["U", "V"], "0")}
          <div className={ROW}>
            <span className="text-text-1">Flip</span>
            <div className="col-span-3 flex items-center gap-4 text-text-1">
              <label className="flex items-center gap-1.5"><input type="checkbox" checked={edit.flipU} onChange={(e) => setEdit({ ...edit, flipU: e.target.checked })} />Flip U</label>
              <label className="flex items-center gap-1.5"><input type="checkbox" checked={edit.flipV} onChange={(e) => setEdit({ ...edit, flipV: e.target.checked })} />Flip V</label>
            </div>
          </div>
          <div className={FOOT}>
            {"why" in reshape && reshape.why && <span className="mr-auto text-2xs text-text-3">{reshape.why}</span>}
            <Button type="submit" disabled={"why" in reshape} title={"why" in reshape ? reshape.why : "A new file with the edit made, its vertex frames with it; this one stays as it is. Turns go about the file's X, then Y, then Z; the move comes after"}>
              Save edited as…
            </Button>
          </div>
        </form>
      )}
    </div>
  );
}
