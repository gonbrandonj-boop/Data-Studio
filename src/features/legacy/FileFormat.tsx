// The Format control of an old client's clip, effect, character mesh or cloak. These files are not
// held open: a format chosen here is one Replace in the client's change list, and the tab shows the new file.
import { useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import FormatControl from "../../components/FormatControl";
import { Button } from "../../components/ui/primitives";
import { errorMessage } from "../../lib/api";
import { keepChanges, type ClientChanges } from "../../lib/legacy/editApi";
import { useApp } from "../../stores/app";
import type { MenuItem } from "../table/formatWords";
import { changedText, FILE_WORDS, hasForms } from "./fileFormatWords";
import { GlbButtons } from "./GlbDialog";
import { seenOf } from "./OwnFormat";

/** What `file_format_switch` gives: a dry run with the file's SHA-256 as `base`, or the change with its list. */
interface Switched {
  lost: string[];
  filled: string[];
  notes: string[];
  base: string;
  client: ClientChanges | null;
}

export function FormatButton({ archiveId, entry, name }: { archiveId: number; entry: number; name: string }) {
  const [open, setOpen] = useState(false);
  const toast = useApp((s) => s.toast);
  if (!hasForms(name)) return null;

  const load = async () => ({ items: (await invoke<{ items: MenuItem[] }>("file_format_menu", { archiveId, entry })).items, note: null });
  const change = async (target: string, accept: Switched | null, label: string): Promise<Switched> => {
    const done = await invoke<Switched>("file_format_switch", { archiveId, seen: seenOf(archiveId) ?? "", entry, target, base: accept?.base ?? null });
    if (accept && done.client) {
      keepChanges(done.client);
      toast("ok", changedText(name.split(/[\\/]/).pop() ?? name, label, done), done.filled.length + done.notes.length ? "message" : undefined);
      // Not waited for: it can read the start of every file of this kind in the client.
      void invoke<string | null>("file_format_lacking", { archiveId, seen: seenOf(archiveId) ?? "", entry, target }).then(
        (warning) => warning && toast("warn", warning, "message"),
        (e: unknown) => toast("error", errorMessage(e)),
      );
    }
    return done;
  };
  return (
    <>
      <Button data-format-button aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)} title="Change this file into another of its formats">
        Format
      </Button>
      {open && <FormatControl button="[data-format-button]" words={FILE_WORDS} load={load} change={change} onClose={() => setOpen(false)} />}
    </>
  );
}

/** `children`, a view with its own header, below a bar with the Format button; alone when the file has no other form. */
export function WithFormat({ children, ...file }: { archiveId: number; entry: number; name: string; children: ReactNode }) {
  if (!hasForms(file.name)) return children;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex gap-2 border-b border-line px-3 py-1.5">
        <FormatButton {...file} />
        {/\.ani$/i.test(file.name) && <GlbButtons archiveId={file.archiveId} entry={file.entry} />}
      </div>
      <div className="min-h-0 flex-1">{children}</div>
    </div>
  );
}
