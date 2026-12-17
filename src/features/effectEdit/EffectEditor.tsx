// The values of an effect, edited, with the player beside them showing each change at once. Nothing is written before
// Save, which puts the effect into the client's change list. Loaded on first use.

import { Suspense, lazy, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { CircleAlert, Redo2, Save, Undo2 } from "lucide-react";
import { Button, EmptyState, IconButton, cx } from "../../components/ui/primitives";
import { errorMessage, type ModelInfo } from "../../lib/api";
import { ASKS, useSaver } from "../../lib/savers";
import { useKept } from "../../lib/useKept";
import { useApp } from "../../stores/app";
import type { Files } from "../effectStage.ts";
import { CHOSEN } from "../legacy/OperationUI";
import { saveOwn, type Saved } from "../legacy/OwnFormat";
import { ChangeAll } from "./ChangeAll";
import { alsoIn, begin, changed, editsOf, isDirty, redone, sequencesOf, stillOn, summaryOf, textOf, undone, type Draft, type Values } from "./edits.ts";
import { EmitterForm } from "./EmitterForm";
import { typedIn } from "./fields.ts";
import { NumberBox } from "./Inputs";
import { SaveEffect } from "./SaveEffect";

const EffectPlay = lazy(() => import("../EffectPlay"));

const UNSAVED = "effect edits not saved";

/** A texture by its file name, as the game would find it (`effect_texture`): its size and whether it has alpha, then the
 *  pixels. */
async function pictureOf(archiveId: number, name: string) {
  const bytes = await invoke<ArrayBuffer>("effect_texture", { archiveId, name });
  const [width, height] = new Uint32Array(bytes, 0, 2);
  return { width: width!, height: height!, rgba: new Uint8ClampedArray(bytes, 12) };
}

/** `info`: the document of an effect that is an entry of its archive. `onDone`: back to the view without edits. */
export default function EffectEditor({ info, tabKey, onDone }: { info: ModelInfo; tabKey: string; onDone: () => void }) {
  const { archiveId } = info;
  const entry = info.entry!;
  // The edits stay with the tab (stores/app.ts): it is unmounted while another is in front.
  const left = useApp((s) => s.drafts[tabKey]) as Draft | undefined;
  const [read, setRead] = useState<Draft | null>(null);
  const [saves, setSaves] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const draft = left ?? read;
  useEffect(() => {
    if (useApp.getState().drafts[tabKey]) return;
    let live = true;
    invoke<Values>("effect_values", { archiveId, entry }).then(
      (v) => live && setRead(begin(v)),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId, entry, tabKey, saves]);
  if (error)
    return (
      <EmptyState icon={CircleAlert} title="This effect cannot be edited" action={<Button onClick={onDone}>Back to the view</Button>}>
        {error}
      </EmptyState>
    );
  if (!draft) return <div className="p-6 text-sm text-text-2">Reading…</div>;
  return <Editor info={info} entry={entry} tabKey={tabKey} draft={draft} onDone={onDone} onSaved={() => (setRead(null), setSaves(saves + 1))} />;
}

function Editor({ info, entry, tabKey, draft, onDone, onSaved }: { info: ModelInfo; entry: number; tabKey: string; draft: Draft; onDone: () => void; onSaved: () => void }) {
  const { archiveId } = info;
  const { now } = draft;
  const [chosen, setSequence] = useKept(`${tabKey}:sequence`, now.sequences.length ? 0 : -1);
  const sequence = now.sequences[chosen] ? chosen : -1;
  const firstOf = (i: number) => now.sequences[i]?.entries.find((e) => now.records[e.effectId])?.effectId ?? 0;
  const [asked, setEmitter] = useKept(`${tabKey}:emitter`, firstOf(0));
  const emitter = now.records[asked] ? asked : 0;
  const [saving, setSaving] = useState(false);
  const toast = useApp((s) => s.toast);
  const dirty = useMemo(() => isDirty(draft), [draft]);
  const keep = (d: Draft) => useApp.getState().setDraft(tabKey, d, isDirty(d) ? UNSAVED : null);
  const drop = () => useApp.getState().setDraft(tabKey, null, null);
  const change = (v: Values, mark?: string) => keep(changed(draft, v, mark, Date.now()));

  // The textures the edits add, by name: undo and redo can move them to another number. What the player needs is read here
  // also when the tab is shown again.
  const [read, setPictures] = useState<ReadonlyMap<string, Awaited<ReturnType<typeof pictureOf>>>>(new Map());
  const added = now.textures.slice(draft.file.textures.length).join("\n");
  const look = async (name: string) => {
    const picture = await pictureOf(archiveId, name);
    setPictures((all) => new Map(all).set(name, picture));
  };
  useEffect(() => {
    for (const name of added ? added.split("\n") : []) if (!read.has(name)) look(name).catch((e: unknown) => toast("error", errorMessage(e)));
  }, [added]); // eslint-disable-line react-hooks/exhaustive-deps
  const pictures = useMemo<Files["textures"]>(() => {
    const first = draft.file.textures.length;
    return new Map((added ? added.split("\n") : []).flatMap((name, i) => (read.has(name) ? [[first + i, read.get(name)!] as const] : [])));
  }, [added, read, draft.file]);
  const shownDraft = useRef<Draft | null>(null);
  useEffect(() => {
    shownDraft.current = draft;
    return () => void (shownDraft.current = null);
  }, [draft]);
  const addTexture = async (name: string) => {
    const listed = (v: Values) => v.textures.some((t) => t.toLowerCase() === name.toLowerCase());
    if (listed(now)) return (toast("info", `${name} is in the list already.`), true);
    try {
      await look(name);
    } catch (e) {
      toast("error", errorMessage(e));
      return false;
    }
    // While the texture was read the values may have moved on, or the editing ended: one without a change is no draft of
    // the tab, only what is shown.
    const d = stillOn((useApp.getState().drafts[tabKey] as Draft | undefined) ?? shownDraft.current, draft);
    if (!d) return false;
    if (listed(d.now)) return true;
    keep(changed(d, { ...d.now, textures: [...d.now.textures, name] }));
    return true;
  };

  useSaver(tabKey, async (say) => !dirty || (say("warn", ASKS), false));
  const save = async (): Promise<string | null> => {
    const edits = editsOf(draft.file, now);
    try {
      const send = (seen: string | null) => invoke<Saved>("effect_save", { archiveId, entry, seen: seen ?? "", base: draft.file.base, edits });
      await saveOwn(archiveId, send, async () => (drop(), onSaved()));
      return null;
    } catch (e) {
      return errorMessage(e);
    }
  };
  const keys = (e: KeyboardEvent) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey || saving) return;
    const k = e.key.toLowerCase();
    if (k !== "s" && typedIn(e.target as HTMLInputElement)) return;
    if (k === "z" && !e.shiftKey) keep(undone(draft));
    else if (k === "y" || k === "z") keep(redone(draft));
    else if (k !== "s" || e.shiftKey) return;
    else if (dirty) setSaving(true);
    e.preventDefault();
  };
  const leave = () => {
    const gone = () => (drop(), onDone());
    if (!dirty) return gone();
    useApp.getState().askConfirm({ title: "Stop editing?", text: `${info.title}: ${UNSAVED}. Going back to the view discards them.`, yes: "Discard the edits", onYes: gone });
  };

  const shown = sequence < 0 ? now.records.map((_, i) => ({ effectId: i, time: 0, at: -1 })) : now.sequences[sequence]!.entries.map((e, at) => ({ ...e, at }));
  const summaries = useMemo(() => now.records.map((r) => summaryOf(r, now)), [now]);
  const sequences = useMemo(() => sequencesOf(now), [now]);
  const setStart = (at: number, time: number) => change({ ...now, sequences: now.sequences.map((s, i) => (i === sequence ? { ...s, entries: s.entries.map((e, k) => (k === at ? { ...e, time } : e)) } : s)) }, `start.${sequence}.${at}`);
  const choose = (i: number) => {
    setSequence(i);
    if (i >= 0 && !now.sequences[i]!.entries.some((e) => e.effectId === emitter)) setEmitter(firstOf(i));
  };
  const others = alsoIn(now, [emitter], sequence);
  const record = now.records[emitter];
  return (
    <div className="flex h-full min-h-0 flex-col" onKeyDown={keys}>
      <div className="media-tools">
        <IconButton icon={Undo2} label="Undo (Ctrl+Z)" disabled={!draft.past.length} onClick={() => keep(undone(draft))} />
        <IconButton icon={Redo2} label="Redo (Ctrl+Y)" disabled={!draft.future.length} onClick={() => keep(redone(draft))} />
        <span role="status" className="text-xs text-text-2">
          {dirty ? "Edited, not saved" : "Nothing changed"}
        </span>
        <div className="flex-1" />
        <Button tone="ghost" onClick={leave}>
          Stop editing
        </Button>
        <Button tone="primary" icon={Save} disabled={!dirty} onClick={() => setSaving(true)} title="Shows what uses this effect first (Ctrl+S)">
          Save…
        </Button>
      </div>
      <div className="flex min-h-0 flex-1">
        <div className="min-w-0 flex-1 overflow-auto p-4">
          <Suspense fallback={null}>
            <EffectPlay info={info} edited={{ records: summaries, sequences, pictures, chosen: sequence, onChoose: choose }} />
          </Suspense>
          <h3 className="mb-2 text-sm font-semibold text-text-0">{sequence < 0 ? "All emitters" : "Emitters of this sequence"}</h3>
          <ul className="mb-5 flex flex-col divide-y divide-line overflow-hidden rounded-sm border border-line bg-bg-1">
            {shown.map(({ effectId, time, at }, i) => {
              const r = now.records[effectId];
              return (
                <li key={i} className={cx("flex items-center gap-2 pr-2", effectId === emitter ? CHOSEN : "hover:bg-bg-3")}>
                  {r ? (
                    <button type="button" aria-pressed={effectId === emitter} onClick={() => setEmitter(effectId)} className={cx("h-8 min-w-0 flex-1 truncate px-3 text-left text-xs", effectId === emitter ? "font-medium text-text-0" : "text-text-1")}>
                      <span className="mr-2 font-mono text-text-3">{effectId}</span>
                      {textOf(r.name) || "without a name"}
                    </button>
                  ) : (
                    <span className="flex-1 px-2 text-xs text-warn">Emitter {effectId} is not in the file</span>
                  )}
                  {at >= 0 && (
                    <>
                      <span className="text-2xs text-text-3">starts at</span>
                      <NumberBox label={`Start of emitter ${effectId} in seconds`} value={time} className="w-20" onValue={(n) => setStart(at, n)} />
                      <span className="text-2xs text-text-3">s</span>
                    </>
                  )}
                </li>
              );
            })}
          </ul>
          <ChangeAll values={now} emitter={emitter} sequence={sequence} onChange={change} />
        </div>
        <aside aria-label="Values of the emitter" className="flex w-[520px] shrink-0 flex-col gap-3 overflow-y-auto border-l border-line bg-[var(--well)] p-4">
          {record ? (
            <>
              <div>
                <h3 className="text-[15px] font-semibold tracking-tight text-text-0">
                  Emitter {emitter}: {textOf(record.name) || "without a name"}
                </h3>
                {others.length > 0 && <p className="text-2xs text-warn">Also in sequence {others.join(", ")}: it changes there too.</p>}
              </div>
              <EmitterForm key={emitter} values={now} file={draft.file} index={emitter} onChange={change} onTexture={addTexture} />
            </>
          ) : (
            <p className="text-sm text-text-2">This effect has no emitter.</p>
          )}
        </aside>
      </div>
      {saving && <SaveEffect archiveId={archiveId} entry={entry} title={info.title} onSave={save} onClose={() => setSaving(false)} />}
    </div>
  );
}
