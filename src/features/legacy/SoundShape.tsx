// The sound editor's Trim and level: the part of a sound kept and how loud it is, as a recipe the backend applies to
// the sound (or to the file it is replaced from). Nothing is written until Save; the sound in the client is not changed.

import { useEffect, useId, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Scissors, Undo2 } from "lucide-react";
import { api, errorMessage, type SoundInfo } from "../../lib/api";
import { useApp } from "../../stores/app";
import { Button, TextInput } from "../../components/ui/primitives";
import { builtLine, facts, sameShape, secondsText, shapeOf, USUAL_PEAK_DB, type SoundLevels } from "./shapeRules";

const SEAM_HINT = "When the game plays a sound over and over, a large jump from its last sample back to its first is heard as a click.";

export function SoundShape({ info, after }: { info: SoundInfo; after: (next: SoundInfo) => void }) {
  const { soundId, revision } = info;
  const [levels, setLevels] = useState<SoundLevels | null>(null);
  const [typed, setTyped] = useState({ from: "", to: "", level: false, peak: USUAL_PEAK_DB });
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
        const s = l.shape;
        setTyped((t) => ({
          from: s?.fromMs ? secondsText(s.fromMs) : "",
          to: s && s.toMs !== null ? secondsText(s.toMs) : "",
          level: !!s && s.peakDb !== null,
          peak: s && s.peakDb !== null ? String(s.peakDb) : t.peak,
        }));
      })
      .catch(() => !stale && setLevels(null));
    return () => {
      stale = true;
    };
  }, [soundId, revision]);

  if (!levels) return null;
  const asked = shapeOf(typed, levels.base.milliseconds);
  const why = typeof asked === "string" ? asked : null;
  const shape = typeof asked === "string" ? null : asked;
  const changed = !why && !sameShape(shape, levels.shape);

  const run = async (next: typeof shape) => {
    setBusy(true);
    setRefusal(null);
    try {
      const built = await invoke<{ notes: string[] }>("legacy_sound_shape", { soundId, shape: next });
      after(await api.soundInfo(soundId));
      if (next) useApp.getState().toast("info", `${built.notes.join(" ")} Listen to it, then save it.`, built.notes.length > 1 ? "message" : undefined);
    } catch (e) {
      setRefusal(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const set = (patch: Partial<typeof typed>) => {
    setRefusal(null);
    setTyped({ ...typed, ...patch });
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
          <TextInput className="w-28 font-mono" inputMode="decimal" placeholder="0" value={typed.from} disabled={busy} onChange={(e) => set({ from: e.target.value })} />
        </label>
        <label className="flex flex-col gap-1 text-xs text-text-1">
          to (seconds)
          <TextInput className="w-28 font-mono" inputMode="decimal" placeholder={secondsText(levels.base.milliseconds)} value={typed.to} disabled={busy} onChange={(e) => set({ to: e.target.value })} />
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
