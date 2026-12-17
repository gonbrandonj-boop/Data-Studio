// An old client's mesh into a new file, never into the client: a character mesh in the other layout
// (333 or 444), or any mesh scaled by three factors; and what names the mesh ("Used by").

import { useState, type FormEvent } from "react";
import { api, errorMessage } from "../../lib/api";
import { mlxApi } from "../../lib/legacy/mlxApi";
import type { MeshReader } from "../../lib/legacy/modelsApi";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { FormatButton } from "./FileFormat";
import { GlbButtons } from "./GlbDialog";
import { factorsOf, otherLayout, usersText } from "./mlxRules";

/** The readers whose meshes are scaled (convert.rs `scale`). */
const SCALED: MeshReader[] = ["character", "cloth", "item"];
const FIELD = "h-7 w-16 rounded-sm border border-line-strong bg-bg-2 px-1 text-sm text-text-0";

export function MeshFile({ archiveId, entry, reader, byPath, layout, path }: { archiveId: number; entry: number; reader: MeshReader; byPath: MeshReader | null; layout: string; path: string }) {
  const [factors, setFactors] = useState(["1", "1", "1"]);
  const [lines, setLines] = useState<string[] | null>(null);
  const toast = useApp((s) => s.toast);
  const name = path.split("\\").pop() ?? path;
  const other = otherLayout(reader, layout);
  const scale = factorsOf(factors);

  const saveAs = async (change: { to: 333 | 444 } | { factors: [number, number, number] }, suffix: string) => {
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
