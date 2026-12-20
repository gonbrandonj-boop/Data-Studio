// Saving a table: the Save button and Ctrl+S, the header's save status, and auto-save, a preference that is off by
// default: a save after a pause and on a tab change. A closing tab saves in the store's closeTab.
import { useEffect, useRef, useState, type RefObject } from "react";
import type { TableInfo } from "../../lib/api";
import { ASKS, savingAll, useSaver, type Say } from "../../lib/savers";
import { clientKey } from "../../lib/drafts";
import { useApp, written, type SaveOutcome } from "../../stores/app";
import { useAnnounce } from "./Announcer";
import { AUTO_SAVE_DELAY, autoSaveStep, holding, notApplied, saveOnLeave, savesByHand, saveStatus, type SaveShown } from "./autoSave";
import { reopening, runningChange } from "./pending";

export function useSave(a: {
  info: TableInfo;
  /** A cell is being edited (the grid's editor or the record panel's): auto-save waits. */
  editing: boolean;
  inFlight: RefObject<boolean>;
  setBusy: (b: boolean) => void;
  /** Checks the table and shows its problems. */
  showIssues: () => void;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string) => void;
}): { stage: (all?: Say) => Promise<boolean>; copying: boolean; setCopying: (on: boolean) => void; status: SaveShown; autoSave: boolean; autoSaveLocked: string | null; setAutoSave: (on: boolean) => void } {
  const { info, inFlight, setBusy, showIssues, toast } = a;
  const tableId = info.tableId;
  const autoSave = useApp((s) => s.autoSave);
  const autoSaveLocked = useApp((s) => s.autoSaveLocked);
  const setAutoSave = useApp((s) => s.setAutoSave);
  const byHand = savesByHand(info);
  const enabled = autoSave && !byHand;
  const [saving, setSaving] = useState(false);
  const [failed, setFailed] = useState<string | null>(null);
  const [held, setHeld] = useState<string | null>(null);
  const [problems, setProblems] = useState(0);
  const [savedHere, setSavedHere] = useState(false);
  const [copying, setCopying] = useState(false);
  const savingRef = useRef(false);
  const announce = useAnnounce(); // the badge changes silently; auto-save's outcome is announced
  const latest = useRef(a); // the timer reads the editor as it is when it fires
  latest.current = a;

  /** One save through the store, holding the editor's one-change guard. */
  const save = async (auto: boolean): Promise<SaveOutcome> => {
    const hold = (on: boolean) => (setBusy(on), (savingRef.current = on), setSaving(on));
    const o = await holding(hold, () => useApp.getState().saveTable(tableId, auto));
    const errors = o.ok ? 0 : o.problems.filter((i) => i.severity === "error").length;
    if (o.ok) setSavedHere(true);
    setProblems(errors);
    setHeld(!o.ok && o.held ? o.message : null);
    setFailed(o.ok || errors || o.held ? null : o.message);
    return o;
  };

  /** Save and Ctrl+S. `all`: Save all runs it, which asks nothing and is told here how it ended. True: it was saved. */
  const stage = async (all?: Say): Promise<boolean> => {
    const say = all ?? toast;
    // A server map's tab also keeps its client half's edits: they are staged after the map's own save.
    const half = !!useApp.getState().pending[clientKey(tableId)];
    const saveHalf = async () => (await import("../servermap/clientHalf")).saveClientHalf(tableId, say);
    // Read in the store, not in what was drawn last: a value may have been written just now, and the client's half
    // must not go ahead of a server map that is not saved (clientHalf.ts holds it too).
    const dirty = useApp.getState().tables[tableId]?.state.dirty ?? info.state.dirty;
    if (half && !dirty) return saveHalf();
    // An old client's table in another form than the client's own file is saved when the user says so.
    if (!info.file && info.formats) {
      const format = await import("./formatApi");
      if (all && (await format.asks(tableId))) return all("warn", `The client reads another format. ${ASKS}`), false;
      if (!all && !(await format.clientReads(tableId))) return false;
    }
    const o = (await written(() => save(false)))!;
    if (!o.ok) {
      say("error", o.message);
      if (o.problems.length && !all) showIssues();
      return false;
    }
    say(...(await (await import("./savedWords")).savedWords(info, o.result)));
    return half ? saveHalf() : true;
  };
  useSaver(`table:${tableId}`, async (say) => {
    if (!info.editable) return say("error", info.readOnlyReason ?? "It is read-only."), false;
    return stage(say);
  });

  // A value being edited is work that closing the window would lose: it asks, as unsaved edits do.
  useEffect(() => {
    if (!a.editing) return;
    const key = `table:${tableId}`;
    useApp.getState().setPending(key, "a value is being edited");
    return () => useApp.getState().setPending(key, null);
  }, [a.editing, tableId]);
  // A refused value's editor is on screen again once a render shows an editor (also when one already was): its entry
  // holds a close from here on (holdClose).
  useEffect(() => void (a.editing && reopening.delete(tableId)));
  // A refused value whose editor never came back (the table left the screen first) keeps its text in a toast that stays.
  useEffect(
    () => () => {
      const text = reopening.get(tableId);
      if (text === undefined) return;
      reopening.delete(tableId);
      useApp.getState().toast("error", notApplied(text), true);
    },
    [tableId],
  );

  // A new state is a new edit (or a save): the last save's verdict was about an older one.
  useEffect(() => {
    setProblems(0);
    setFailed(null);
    setHeld(null);
  }, [info.state]);

  // Every new state re-arms the pause; the tick saves, waits another pause, or does nothing.
  useEffect(() => {
    if (!enabled) return;
    let timer = 0;
    const tick = () => {
      const now = latest.current;
      const step = autoSaveStep({
        enabled,
        editable: now.info.editable,
        dirty: now.info.state.dirty,
        editing: now.editing,
        busy: !!inFlight.current,
        saving: savingRef.current,
        dialog: document.querySelector('[role="dialog"]') !== null,
      });
      if (step === "wait") timer = window.setTimeout(tick, AUTO_SAVE_DELAY);
      if (step !== "save") return;
      void save(true).then((o) => {
        if (o.ok) return announce("Saved");
        if (o.held) return announce(o.message);
        if (!o.problems.some((i) => i.severity === "error")) return latest.current.toast("error", `Auto-save failed: ${o.message}`);
        latest.current.showIssues();
        announce(o.message);
      });
    };
    timer = window.setTimeout(tick, AUTO_SAVE_DELAY);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [enabled, info.state]);

  // Leaving (a tab change): the store saves once the change still being applied (a tab click's blur commit) is in.
  const mounted = useRef(false);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      if (savingAll()) return; // Save all saves it, or says why not
      void (async () => {
        await runningChange(tableId)?.catch(() => undefined);
        if (mounted.current) return; // React's development double mount, not a leave
        const s = useApp.getState();
        const t = s.tables[tableId];
        if (!saveOnLeave({ enabled: s.autoSave, editable: info.editable, dirty: !!t?.state.dirty, open: !!t, byHand })) return;
        const o = await s.saveTable(tableId, true);
        if (!o.ok) latest.current.toast(o.held ? "warn" : "error", `${info.title} was not saved: ${o.message}`);
      })();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const status = saveStatus({ dirty: info.state.dirty, unsaved: info.state.unsaved, saving, failed, problems, saved: savedHere || info.fromStaged, held });
  const locked = info.file ? "A file on your disk is saved by hand" : autoSaveLocked;
  return { stage, copying, setCopying, status, autoSave: enabled, autoSaveLocked: locked, setAutoSave: (on) => void setAutoSave(on) };
}
