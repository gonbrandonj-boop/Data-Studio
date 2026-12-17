// "Categories and type names…" (the item table's More): the user's own categories of items and own names of the item
// types. Kept by the studio beside the project (own_names.rs): no table, game file or server file changes with them.
import { useEffect, useRef, useState } from "react";
import { ChevronDown, ChevronUp, GripVertical } from "lucide-react";
import { api, errorMessage, type TableInfo } from "../../lib/api";
import { useApp } from "../../stores/app";
import { Button, cx, IconButton, TextInput } from "../../components/ui/primitives";
import { FooterNote, Modal } from "../../components/Modal";
import { CHOSEN } from "../legacy/OperationUI";
import { typeWords } from "../record/item.ts";
import { ViewTabs } from "../world/ui";
import { useAnnounce } from "./Announcer";
import { isDrag } from "./layout";
import { CategoryFields } from "./CategoryFields";
import { CategoryName, keep, NewCategory, useSaved } from "./OwnParts";
import { exportOwn, importOwn, lookAtOwn, useOwnNames, type ImportChange, type Look } from "./ownTypes";
import type { OwnNames } from "./ownShown.ts";
import { dropBefore, stepBefore, TYPES } from "./ownWords.ts";
import { usePointerDrag } from "./pointerDrag.ts";

function Categories({ info, own }: { info: TableInfo; own: OwnNames }) {
  const [id, setId] = useState<string | null>(null);
  const of = own.categories.find((c) => c.id === id) ?? own.categories[0];
  const ids = own.categories.map((c) => c.id);
  const locked = own.readOnly !== null;
  const announce = useAnnounce();
  const follow = usePointerDrag();
  const [drag, setDrag] = useState<{ id: string; over: string } | null>(null);
  const move = async (c: string, before: string | null | undefined) => {
    if (before === undefined || locked) return;
    if (await keep(info.archiveId, { act: "move", id: c, before })) announce(`${own.categories.find((x) => x.id === c)?.name} moved`);
  };
  const press = (e: React.PointerEvent, c: string) => {
    let over = c;
    follow(e, {
      far: (_, dy) => isDrag(dy),
      move: (m) => {
        over = document.elementFromPoint(m.clientX, m.clientY)?.closest<HTMLElement>("[data-category]")?.dataset.category ?? c;
        setDrag({ id: c, over });
      },
      end: () => setDrag(null),
      drop: () => void move(c, dropBefore(ids, c, over)),
    });
  };
  return (
    <div className="flex gap-4">
      <div className="flex w-64 shrink-0 flex-col gap-2 border-r border-line pr-4">
        {own.categories.length === 0 && <p className="text-xs text-text-2">No categories yet. One can hold whole types and single items, and an item can be in several.</p>}
        <ul aria-label="Your categories, in their order" className="flex max-h-[52vh] flex-col overflow-auto">
          {own.categories.map((c, i) => (
            <li
              key={c.id} data-category={c.id}
              className={cx("flex items-center gap-1 rounded-xs px-1.5 text-sm", c.id === of?.id ? CHOSEN : "text-text-1 hover:bg-bg-3", drag?.id === c.id && "opacity-50", drag && drag.id !== c.id && drag.over === c.id && "bg-gold/30")}
            >
              <span aria-hidden="true" title="Drag to move" onPointerDown={(e) => press(e, c.id)} className="cursor-grab text-text-3"><GripVertical size={13} /></span>
              <button
                type="button" aria-pressed={c.id === of?.id} title={`${c.name}\nAlt+Up and Alt+Down move it`} onClick={() => setId(c.id)}
                onKeyDown={(e) => {
                  if (!e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
                  e.preventDefault();
                  void move(c.id, stepBefore(ids, c.id, e.key === "ArrowUp" ? -1 : 1));
                }}
                className="flex min-w-0 flex-1 py-1.5 text-left"
              >
                <CategoryName of={c} />
              </button>
              <IconButton icon={ChevronUp} label={`Move ${c.name} up`} disabled={locked || i === 0} onClick={() => void move(c.id, stepBefore(ids, c.id, -1))} />
              <IconButton icon={ChevronDown} label={`Move ${c.name} down`} disabled={locked || i === ids.length - 1} onClick={() => void move(c.id, stepBefore(ids, c.id, 1))} />
            </li>
          ))}
        </ul>
        {!locked && <NewCategory archiveId={info.archiveId} onMade={setId} />}
      </div>
      {/* What cannot be saved cannot be changed. */}
      {of && <fieldset disabled={locked} className="min-w-0 flex-1"><CategoryFields key={of.id} info={info} own={own} of={of} onGone={() => setId(null)} /></fieldset>}
    </div>
  );
}

function TypeRow({ archiveId, type, builtin, own }: { archiveId: number; type: number; builtin: string; own: { name: string; note: string } | undefined }) {
  const name = useSaved(own?.name ?? "", (text) => keep(archiveId, { act: "type", of: type, name: text }));
  const note = useSaved(own?.note ?? "", (text) => keep(archiveId, { act: "type", of: type, note: text }));
  return (
    <tr className="border-b border-line">
      <td className="px-2 py-1 font-mono tabular text-text-1">{type}</td>
      <td className="px-2 py-1 text-text-1">{builtin}</td>
      <td className="px-1 py-1"><TextInput {...name} aria-label={`Your name for type ${type}`} maxLength={60} className="w-full" /></td>
      <td className="px-1 py-1"><TextInput {...note} aria-label={`Note on type ${type}`} maxLength={200} className="w-full" /></td>
      <td className="px-1 py-1">{own?.name && <Button tone="ghost" title={`Call it ${builtin} again`} onClick={() => void keep(archiveId, { act: "type", of: type, name: "" })}>Built-in name</Button>}</td>
    </tr>
  );
}

function TypeNames({ info, own }: { info: TableInfo; own: OwnNames }) {
  const [query, setQuery] = useState("");
  const q = query.trim().toLowerCase();
  const shown = TYPES.filter((t) => [String(t), typeWords(t), own.types[t]?.name ?? "", own.types[t]?.note ?? ""].some((text) => text.toLowerCase().includes(q)));
  return (
    <div className="flex flex-col gap-2">
      <TextInput value={query} onChange={(e) => setQuery(e.target.value)} aria-label="Search the types" placeholder="Search by number or name" className="w-64" />
      <fieldset disabled={own.readOnly !== null} className="h-[52vh] overflow-auto rounded-sm border border-line">
        <table className="w-full table-fixed text-left text-xs">
          <thead className="sticky top-0 z-[1] bg-bg-1 text-text-2">
            <tr>
              <th className="w-14 px-2 py-1.5 font-medium">Type</th>
              <th className="w-48 px-2 font-medium">Built-in name</th>
              <th className="px-2 font-medium">Your name</th>
              <th className="px-2 font-medium">Note</th>
              <th className="w-32"><span className="sr-only">Back to the built-in name</span></th>
            </tr>
          </thead>
          <tbody>{shown.map((t) => <TypeRow key={t} archiveId={info.archiveId} type={t} builtin={typeWords(t)} own={own.types[t]} />)}</tbody>
        </table>
      </fieldset>
      <p aria-live="polite" className="text-2xs text-text-2">{shown.length === 0 ? "No type is found." : "A type you give no name keeps its built-in one. The number stays beside the name."}</p>
    </div>
  );
}

function Incoming({ changes }: { changes: ImportChange[] }) {
  return (
    <>
      <p className="text-sm text-text-1">{changes.length === 0 ? "This file changes nothing: you have all of it." : "The import changes this. Names and categories that are not in the file stay."}</p>
      <ul className="flex max-h-[55vh] flex-col overflow-auto text-sm" data-selectable>
        {changes.map((c, i) => (
          <li key={i} className="flex gap-3 border-b border-line py-1.5">
            <span className="w-56 shrink-0 text-text-0">{c.what}</span>
            <span className="min-w-0 wrap-anywhere text-text-1">{c.how}</span>
          </li>
        ))}
      </ul>
    </>
  );
}

const FILES = "Categories and type names";

export default function OwnCategories({ info, onClose }: { info: TableInfo; onClose: () => void }) {
  const own = useOwnNames(info.archiveId);
  const [tab, setTab] = useState<"categories" | "types">("categories");
  const [incoming, setIncoming] = useState<(Look & { file: string }) | null>(null);
  const [busy, setBusy] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    box.current?.focus();
    return () => opener?.focus();
  }, []);
  const { toast } = useApp.getState();
  const doing = (act: () => Promise<void>) => () => {
    setBusy(true);
    void act().catch((e: unknown) => toast("error", errorMessage(e), true)).finally(() => setBusy(false));
  };
  const exporting = doing(async () => {
    const file = await api.saveFile("Export categories and type names", "own-names.json", ["json"], FILES);
    if (!file) return;
    await exportOwn(info.archiveId, file);
    toast("ok", `Exported to ${file}`);
  });
  const looking = doing(async () => {
    const file = await api.pickFile("Import categories and type names", ["json"], FILES);
    if (file) setIncoming({ file, ...(await lookAtOwn(info.archiveId, file)) });
  });
  const importing = doing(async () => {
    if (!incoming) return;
    await importOwn(info.archiveId, incoming.file, incoming.stamp);
    setIncoming(null);
    toast("ok", "Names and categories imported");
  });
  // Escape in the question over this window answers that one only.
  const close = () => void (useApp.getState().confirm || (incoming ? setIncoming(null) : onClose()));
  const footer = incoming ? (
    <>
      <FooterNote tone="text-text-2">{incoming.file}</FooterNote>
      <Button tone="ghost" onClick={close}>Cancel</Button>
      <Button tone="primary" disabled={busy || incoming.changes.length === 0} onClick={importing}>Import</Button>
    </>
  ) : (
    <>
      <FooterNote tone="text-text-2">Only the studio keeps these, with the project. No table, game file or server file changes.</FooterNote>
      <Button disabled={busy || own.readOnly !== null} onClick={looking}>Import…</Button>
      <Button disabled={busy || (own.categories.length === 0 && Object.keys(own.types).length === 0)} onClick={exporting}>Export…</Button>
      <Button tone="primary" onClick={close}>Close</Button>
    </>
  );
  return (
    <Modal title={incoming ? "Import categories and type names" : "Categories and type names"} onClose={close} width={960} footer={footer}>
      <div ref={box} tabIndex={-1} className="flex min-h-[320px] flex-col gap-3 outline-none">
        {own.readOnly && <p role="alert" className="text-sm text-warn">{own.readOnly}</p>}
        {incoming ? <Incoming changes={incoming.changes} /> : (
          <>
            <ViewTabs value={tab} onChange={setTab} label="What to change" options={[{ value: "categories", label: "Categories" }, { value: "types", label: "Type names" }]} />
            {tab === "categories" ? <Categories info={info} own={own} /> : <TypeNames info={info} own={own} />}
          </>
        )}
      </div>
    </Modal>
  );
}
