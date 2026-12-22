import { useEffect, useState } from "react";
import { api, errorMessage, type RowTemplate, type Step } from "../../lib/api";
import { Button, TextInput } from "../../components/ui/primitives";
import { changeTemplates, readTemplates, STORED, templatesFor, withoutTemplate, withTemplate, type NamedTemplate } from "./templates.ts";

/** "Create new …": the templates that fit this table and item type, and keeping the chosen row as one. */
export function TemplatePick({ tableId, path, of, kinds, row, chosen, onChoose, className }: {
  tableId: number;
  path: Step[];
  of: string;
  /** The item types it may be of; 0 for skills and monsters. */
  kinds: number[];
  /** The row chosen to copy. */
  row: number | null;
  chosen: RowTemplate | null;
  onChoose: (t: RowTemplate | null) => void;
  className: string;
}) {
  const [all, setAll] = useState<NamedTemplate[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [gone, setGone] = useState<NamedTemplate | null>(null); // the last one deleted, for Undo
  const attempt = async (f: () => NamedTemplate[] | Promise<NamedTemplate[]>) => {
    try {
      setAll(await f());
      setError(null);
      return true;
    } catch (e) {
      setError(errorMessage(e));
      return false;
    }
  };
  useEffect(() => void attempt(() => readTemplates(localStorage.getItem(STORED))), []);
  const shown = templatesFor(all, of, kinds);
  // By what the row holds: every change of the kept templates reads them anew, so the chosen one is another object.
  const at = shown.findIndex((t) => chosen !== null && t.row.of === chosen.of && t.row.kind === chosen.kind && t.row.bytes === chosen.bytes);
  const keep = async () => {
    if (row === null) return;
    const kept = await attempt(async () => {
      const t = { name: name.trim(), row: await api.tableTemplate(tableId, path, row) };
      return changeTemplates((now) => withTemplate(now, t));
    });
    if (kept) setName("");
  };
  const remove = () => {
    const t = shown[at];
    if (t) void attempt(() => changeTemplates((now) => withoutTemplate(now, t))).then((ok) => ok && (setGone(t), onChoose(null)));
  };
  const restore = () => {
    if (gone) void attempt(() => changeTemplates((now) => withTemplate(now, gone, true))).then((ok) => ok && setGone(null));
  };
  return (
    <div role="group" aria-label="Templates" className="flex flex-col gap-1">
      <div className="flex gap-1">
        <select aria-label="Start from a template" className={`${className} min-w-0 flex-1`} value={at} onChange={(e) => onChoose(shown[Number(e.target.value)]?.row ?? null)}>
          <option value={-1}>{shown.length ? "No template" : "No templates here yet"}</option>
          {shown.map((t, i) => <option key={t.name} value={i}>{t.name}</option>)}
        </select>
        {at >= 0 && <Button tone="ghost" type="button" onClick={remove}>Delete template</Button>}
      </div>
      {at < 0 && row !== null && (
        <div className="flex gap-1">
          <TextInput aria-label="Name of the new template" placeholder="Keep the row above as…" value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), void keep())} />
          <Button tone="ghost" type="button" disabled={!name.trim()} onClick={() => void keep()}>Keep</Button>
        </div>
      )}
      {gone && (
        <p className="flex items-center gap-2 text-2xs text-text-2" role="status">
          Deleted the template {gone.name}. <Button tone="ghost" type="button" onClick={restore}>Undo</Button>
        </p>
      )}
      {error && <p className="text-2xs text-err" role="alert">{error}</p>}
    </div>
  );
}
