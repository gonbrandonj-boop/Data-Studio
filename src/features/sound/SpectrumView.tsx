// A sound's spectrum under its waveform (Direction D v31's sound editor): time left to right as the waveform has it,
// pitch upwards by octaves, the level as colour. Drawn from the samples the waveform was drawn from, so it is of the
// sound as stored, whatever plays; it is named "Source" and says which channel. The pointer reads a time, a pitch and
// a level. It reads only: nothing here changes the sound.

import { useEffect, useMemo, useRef, useState } from "react";
import { dbText, FLOOR_DB, heightOf, hertzAt, hertzText, levelAt, pitchMarks, shadeOf, spectrumOf, TOP_DB } from "./spectrum.ts";

/** Rows of the picture before it is stretched to the box. */
const ROWS = 160;

export function SpectrumView({ samples, rate, channels, total, time, label, span = null }: { samples: Float32Array; rate: number; channels: number; total: number; time: number; label: string; /** The part chosen on the timeline above, as shares of the width. */ span?: { left: number; width: number } | null }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [read, setRead] = useState<string | null>(null);
  const spectrum = useMemo(() => spectrumOf(samples, rate), [samples, rate]);

  useEffect(() => {
    const c = canvas.current;
    if (!c) return;
    c.width = spectrum.columns;
    c.height = ROWS;
    const ctx = c.getContext("2d");
    if (!ctx) return;
    const image = ctx.createImageData(spectrum.columns, ROWS);
    for (let y = 0; y < ROWS; y++) {
      for (let x = 0; x < spectrum.columns; x++) {
        const [r, g, b, a] = shadeOf(levelAt(spectrum, x, y / ROWS, (y + 1) / ROWS));
        const at = (y * spectrum.columns + x) * 4;
        image.data[at] = r; image.data[at + 1] = g; image.data[at + 2] = b; image.data[at + 3] = a;
      }
    }
    ctx.putImageData(image, 0, 0);
  }, [spectrum]);

  const top = rate / 2;
  const says = `Spectrum of the ${label} sound${channels > 1 ? `, channel 1 of ${channels}` : ""}: up to ${hertzText(top)} over ${total.toFixed(2)} seconds`;
  return (
    <div>
      <div
        className="sound-spectrum"
        onPointerMove={(e) => {
          const box = e.currentTarget.getBoundingClientRect();
          const x = Math.max(0, Math.min(1, (e.clientX - box.left) / box.width)), y = Math.max(0, Math.min(1, (e.clientY - box.top) / box.height));
          const column = Math.min(spectrum.columns - 1, Math.floor(x * spectrum.columns));
          const level = levelAt(spectrum, column, Math.max(0, y - 0.5 / ROWS), Math.min(1, y + 0.5 / ROWS));
          setRead(`${(x * total).toFixed(3)} s · ${hertzText(hertzAt(y, rate))} · ${level <= FLOOR_DB ? `under ${dbText(FLOOR_DB)}` : dbText(level)}`);
        }}
        onPointerLeave={() => setRead(null)}
      >
        <canvas ref={canvas} role="img" aria-label={says} />
        <span className="sound-chip left-2 top-2">Source{channels > 1 ? " · channel 1" : ""}</span>
        {pitchMarks(rate).map((h) => {
          const at = heightOf(h, rate);
          return at === null ? null : <span key={h} aria-hidden="true" className="sound-pitch" style={{ top: `${at * 100}%` }}>{hertzText(h)}</span>;
        })}
        {span && <span aria-hidden="true" className="sound-part" style={{ left: `${span.left * 100}%`, width: `${span.width * 100}%` }} />}
        {total > 0 && time > 0 && <span aria-hidden="true" className="sound-head" style={{ left: `${Math.min(100, (time / total) * 100)}%` }} />}
      </div>
      <div className="mt-1.5 flex items-center gap-3 text-2xs text-text-2">
        <span role="status" className="min-w-0 flex-1 truncate font-mono tabular" data-selectable>{read ?? "Point at the spectrum to read a time, a pitch and a level"}</span>
        <span className="font-mono tabular">{dbText(FLOOR_DB)}</span>
        <span aria-hidden="true" className="sound-ramp" />
        <span className="font-mono tabular">{dbText(TOP_DB)}</span>
      </div>
    </div>
  );
}
