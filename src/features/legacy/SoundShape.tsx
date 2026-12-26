// The sound editor's Trim and level: the part of a sound kept and how loud it is, as a recipe the backend applies to
// the sound (or to the file it is replaced from). Nothing is written until Save; the sound in the client is not changed.

import { useEffect, useId, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Scissors, Undo2 } from "lucide-react";
import { api, errorMessage, type SoundInfo } from "../../lib/api";
import { useApp } from "../../stores/app";
import { Button, TextInput } from "../../components/ui/primitives";
import { builtLine, facts, sameShape, secondsText, shapeOf, USUAL_PEAK_DB, type Levels, type SoundLevels } from "./shapeRules";

const SEAM_HINT = "When the game plays a sound over and over, a large jump from its last sample back to its first is heard as a click.";

/** The two times of the part kept, as typed. The sound editor holds them, so the part dragged on the timeline is these. */
export interface Range {
  from: string;
  to: string;
}

export function SoundShape({ info, after, range, setRange, onBase }: { info: SoundInfo; after: (next: SoundInfo) => void; range: Range; setRange: (next: Range) => void; onBase: (base: Levels | null) => void }) {
  const { soundId, revision } = info;
  const [levels, setLevels] = useState<SoundLevels | null>(null);
  const [typed, setTyped] = useState({ level: false, peak: USUAL_PEAK_DB });
  const [busy, setBusy] = useState(false);
  const [refusal, setRefusal] = useState<string | null>(null);
  const id = useId();

  // What the sound holds now, and the recipe it was built with back in the boxes.
  useEffect(() => {
    let stale = false;
    invoke<SoundLevels>("legacy_sound_levels", { soundId })
      .then((l) => {
        if (stale) return;
        setLevels(l);
        onBase(l.base);
        const s = l.shape;
        setRange({ from: s?.fromMs ? secondsText(s.fromMs) : "", to: s && s.toMs !== null ? secondsText(s.toMs) : "" });
        setTyped((t) => ({ level: !!s && s.peakDb !== null, peak: s && s.peakDb !== null ? String(s.peakDb) : t.peak }));
      })
      .catch(() => {
        if (stale) return;
        setLevels(null);
        onBase(null);
      });
    return () => {
      stale = true;
    };
    // The sound editor's own setters: the same two for as long as the editor is open.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [soundId, revision]);

  // A time changed, typed here or dragged on the timeline, answers the refusal of the build before it.
  useEffect(() => setRefusal(null), [range.from, range.to]);

  if (!levels) return null;
  const asked = shapeOf({ ...range, level: typed.level, peak: typed.peak }, levels.base.milliseconds);
  const why = typeof asked === "string" ? asked : null;
  const shape = typeof asked === "string" ? null : asked;
  const changed = !why && !sameShape(shape, levels.shape);

  const run = async (next: typeof shape) => {
    setBusy(true);
    setRefusal(null);
    onBase(null); // while it builds the times are not to be changed: the boxes are off, and so is the timeline
    try {
      const built = await invoke<{ notes: string[] }>("legacy_sound_shape", { soundId, shape: next });
      after(await api.soundInfo(soundId));
      if (next) useApp.getState().toast("info", `${built.notes.join(" ")} Listen to it, then save it.`, built.notes.length > 1 ? "message" : undefined);
    } catch (e) {
      setRefusal(errorMessage(e));
    } finally {
      setBusy(false);
      onBase(levels.base); // the sound the times are counted in is the same one, built or refused
    }
  };
  const set = (patch: Partial<typeof typed>) => {
    setRefusal(null);
    setTyped({ ...typed, ...patch });
  };
  const time = (patch: Partial<Range>) => {
    setRefusal(null);
    setRange({ ...range, ...patch });
  };

  return (
    <section className="shrink-0 rounded-md border border-line p-4" aria-labelledby={`${id}-title`}>
      <h3 id={`${id}-title`} className="text-sm font-semibold text-text-0">Trim and level</h3>
      <p className="mt-1 text-xs leading-relaxed text-text-2">
        Keeps a part of {info.replacement?.file ? "the sound you replaced it with" : "this sound"} and sets how loud it is. The sound in the client is not changed: the result waits as a replacement until you save it, and Discard drops it.
      </p>
      <dl className="mt-3 grid grid-cols-[130px_1fr] gap-x-2 gap-y-1 text-xs">
        {facts(levels.base).map(([k, v]) => (
          <div key={k} className="contents">
            <dt className="text-text-2" title={k === "End back to start" ? SEAM_HINT : undefined}>{k}</dt>
            <dd className="text-text-0" data-selectable>{v}</dd>
          </div>
        ))}
        {levels.shape && levels.built && (
          <div className="contents">
            <dt className="text-gold">After</dt>
            <dd className="text-text-0" data-selectable>{builtLine(levels.built)}</dd>
          </div>
        )}
      </dl>
      <div className="mt-4 flex flex-wrap items-end gap-x-4 gap-y-3">
        <label className="flex flex-col gap-1 text-xs text-text-1">
          Keep from (seconds)
          <TextInput className="w-28 font-mono" inputMode="decimal" placeholder="0" value={range.from} disabled={busy} onChange={(e) => time({ from: e.target.value })} />
        </label>
        <label className="flex flex-col gap-1 text-xs text-text-1">
          to (seconds)
          <TextInput className="w-28 font-mono" inputMode="decimal" placeholder={secondsText(levels.base.milliseconds)} value={range.to} disabled={busy} onChange={(e) => time({ to: e.target.value })} />
        </label>
        <label className="flex h-7 items-center gap-2 text-xs text-text-1">
          <input type="checkbox" className="accent-gold" checked={typed.level} disabled={busy} onChange={(e) => set({ level: e.target.checked })} />
          Bring the loudest sample to
        </label>
        <label className="flex items-center gap-2 text-xs text-text-1">
          <TextInput className="w-20 font-mono" inputMode="decimal" aria-label="Level of the loudest sample, in dB below full scale" value={typed.peak} disabled={busy || !typed.level} onChange={(e) => set({ peak: e.target.value })} />
          dB
        </label>
        <Button tone="primary" icon={Scissors} disabled={busy || !shape || !changed} onClick={() => void run(shape)} title="Build the replacement from these. Times are counted in the sound before any trim.">
          {levels.shape ? "Build again" : "Build"}
        </Button>
        {levels.shape && (
          <Button tone="ghost" icon={Undo2} disabled={busy} onClick={() => void run(null)} title="Take the trim and level away again">
            Take away
          </Button>
        )}
      </div>
      <p className="mt-2 min-h-4 text-xs text-err" role="status" aria-live="polite">{refusal ?? why}</p>
    </section>
  );
}
