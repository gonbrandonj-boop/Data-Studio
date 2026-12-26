import { useEffect, useState } from "react";
import { api, errorMessage, type RowTemplate, type Step } from "../../lib/api";
import { Button, TextInput } from "../../components/ui/primitives";
import { changeTemplates, chosenAt, readTemplates, renamedTemplate, STORED, templatesFor, withoutTemplate, withTemplate, type NamedTemplate } from "./templates.ts";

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
  const [renaming, setRenaming] = useState<string | null>(null); // the chosen one's new name, while it is typed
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
  const [picked, setPicked] = useState<string | null>(null); // the name picked in the list: two names may hold one row
  const shown = templatesFor(all, of, kinds);
  // By its name and what the row holds: every change of the kept templates reads them anew, so the chosen one is
  // another object, and a twin of it under another name is not the one chosen.
  const at = chosenAt(shown, chosen, picked);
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
  // The row it holds stays the same, so it stays the chosen one.
  const rename = () => {
    const t = shown[at];
    if (t && renaming !== null) void attempt(() => changeTemplates((now) => renamedTemplate(now, t, renaming))).then((ok) => ok && (setPicked(renaming.trim()), setRenaming(null)));
  };
  const restore = () => {
    if (gone) void attempt(() => changeTemplates((now) => withTemplate(now, gone, true))).then((ok) => ok && setGone(null));
  };
  return (
    <div role="group" aria-label="Templates" className="flex flex-col gap-1">
      <div className="flex gap-1">
        <select aria-label="Start from a template" className={`${className} min-w-0 flex-1`} value={at} onChange={(e) => (setRenaming(null), setPicked(shown[Number(e.target.value)]?.name ?? null), onChoose(shown[Number(e.target.value)]?.row ?? null))}>
          <option value={-1}>{shown.length ? "No template" : "No templates here yet"}</option>
          {shown.map((t, i) => <option key={t.name} value={i}>{t.name}</option>)}
        </select>
        {at >= 0 && renaming === null && <Button tone="ghost" type="button" onClick={() => setRenaming(shown[at]?.name ?? "")}>Rename</Button>}
        {at >= 0 && <Button tone="ghost" type="button" onClick={remove}>Delete template</Button>}
      </div>
      {at >= 0 && renaming !== null && (
        <div className="flex gap-1">
          <TextInput autoFocus aria-label="New name of the template" value={renaming} onChange={(e) => setRenaming(e.target.value)} onKeyDown={(e) => (e.key === "Enter" ? (e.preventDefault(), rename()) : e.key === "Escape" && (e.preventDefault(), e.stopPropagation(), setRenaming(null)))} />
          <Button tone="ghost" type="button" disabled={!renaming.trim()} onClick={rename}>Rename</Button>
          <Button tone="ghost" type="button" onClick={() => setRenaming(null)}>Cancel</Button>
        </div>
      )}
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
