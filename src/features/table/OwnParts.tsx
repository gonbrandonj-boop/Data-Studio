// What the windows of the user's own categories and type names share (OwnCategories.tsx, AddToCategory.tsx).
import { useEffect, useRef, useState } from "react";
import { errorMessage } from "../../lib/api";
import { useApp } from "../../stores/app";
import { Button, TextInput } from "../../components/ui/primitives";
import { IconSprite } from "./IconSprite";
import { saveOwn, type OwnChange } from "./ownTypes";
import type { Category } from "./ownShown.ts";
import { newCategoryId } from "./ownWords.ts";

/** Saves a change; an error is told and is false. */
export const keep = (archiveId: number, change: OwnChange): Promise<boolean> =>
  saveOwn(archiveId, change).then(
    () => true,
    (e: unknown) => (useApp.getState().toast("error", `Not saved: ${errorMessage(e)}`, true), false),
  );

/** A saved text as an input has it: what is typed is saved when the input is left, with Enter, and when it goes. */
export function useSaved(saved: string, save: (text: string) => Promise<boolean>) {
  const [typed, setTyped] = useState<string | null>(null);
  const sent = useRef<string | null>(null);
  const go = () => {
    const text = typed?.trim();
    if (text === undefined || text === sent.current) return;
    if (text === saved) return setTyped(null);
    sent.current = text;
    void save(text).then((ok) => {
      if (ok) setTyped((now) => (now === typed ? null : now));
      sent.current = null;
    });
  };
  const last = useRef(go);
  last.current = go;
  useEffect(() => () => last.current(), []);
  return {
    value: typed ?? saved,
    onChange: (e: React.ChangeEvent<HTMLInputElement>) => setTyped(e.target.value),
    onBlur: go,
    onKeyDown: (e: React.KeyboardEvent) => void (e.key === "Enter" && go()),
  };
}

export function CategoryName({ of }: { of: Category }) {
  return (
    <span className="flex min-w-0 flex-1 items-center gap-1.5">
      {of.icon && <IconSprite cell={of.icon} size={20} label="" quiet />}
      {of.color && <span aria-hidden="true" className="h-2.5 w-2.5 shrink-0 rounded-full border border-line" style={{ background: of.color }} />}
      <span className="truncate" title={of.name}>{of.name}</span>
    </span>
  );
}

/** Makes a category, holding `items`. */
export function NewCategory({ archiveId, items, onMade }: { archiveId: number; items?: number[]; onMade: (id: string, name: string) => void }) {
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const make = async (e: React.FormEvent) => {
    e.preventDefault();
    const id = newCategoryId();
    setBusy(true);
    if (await keep(archiveId, { act: "add", id, name: name.trim(), items })) (setName(""), onMade(id, name.trim()));
    setBusy(false);
  };
  return (
    <form onSubmit={(e) => void make(e)} className="flex gap-2">
      <TextInput aria-label="Name of a new category" placeholder="New category" maxLength={60} value={name} onChange={(e) => setName(e.target.value)} className="min-w-0 flex-1" />
      <Button type="submit" disabled={busy || !name.trim()}>Create</Button>
    </form>
  );
}
