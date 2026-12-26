// The model as the view shows it now, saved as a square PNG that is see-through around it (view_png.rs). Its size
// and how closely it is cut are chosen here, with the picture shown as it will be written; nothing is written until
// a file was named, and closing this or the file question writes nothing. No client is changed by it: an icon in a
// client's sheet is made by the row's own button (IconFromModel.tsx).
import { useEffect, useMemo, useRef, useState } from "react";
import { ImageDown } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { PNG_CROPS, PNG_SIDES, alphaOf, pngName, savedWords, type PngCrop } from "../../lib/legacy/iconPicture";
import { useApp } from "../../stores/app";
import { Modal } from "../../components/Modal";
import { Button, IconButton, cx } from "../../components/ui/primitives";

/** The side the picture is drawn at in the dialog, whatever its own. */
const SHOWN = 192;
/** Squares behind the picture, so what is clear is seen as clear. */
const CHECKS = "repeating-conic-gradient(var(--color-bg-3) 0% 25%, var(--color-bg-1) 0% 50%) 0 0 / 16px 16px";

function Shown({ picture, side }: { picture: Uint8ClampedArray; side: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const image = new ImageData(side, side);
    image.data.set(picture);
    canvas.current?.getContext("2d")?.putImageData(image, 0, 0);
  }, [picture, side]);
  return (
    <canvas ref={canvas} width={side} height={side} role="img" aria-label={`The picture as it will be saved, ${side} by ${side} pixels`} className="shrink-0 rounded-sm border border-line" style={{ width: SHOWN, height: SHOWN, background: CHECKS, imageRendering: side < SHOWN ? "pixelated" : "auto" }} />
  );
}

/** `title`: the file the view shows, for the name offered. `take`: the view's picture at a side and a margin. */
export function ViewPng({ title, take }: { title: string; take: (side: number, margin: number) => Uint8ClampedArray | null }) {
  const toast = useApp((s) => s.toast);
  const [open, setOpen] = useState(false);
  const [side, setSide] = useState<number>(128);
  const [crop, setCrop] = useState<PngCrop>("icon");
  const [busy, setBusy] = useState(false);
  const margin = PNG_CROPS.find((c) => c.name === crop)?.margin ?? 0;
  // Taken when the question opens and again for another size or cut: the view itself stays as it is.
  const picture = useMemo(() => (open ? take(side, margin) : null), [open, side, margin, take]);
  const alpha = useMemo(() => (picture ? alphaOf(picture) : null), [picture]);

  const begin = () => {
    if (!take(side, margin)) return toast("warn", "Nothing of the model is drawn in the view: there is no picture to save.");
    setOpen(true);
  };
  const save = async () => {
    if (!picture || busy) return;
    setBusy(true);
    try {
      const file = await api.saveFile("Save the model's picture", pngName(title, side), ["png"], "PNG picture");
      // No file named: nothing is written and the question stays as it is.
      if (!file) return;
      const { editApi } = await import("../../lib/legacy/editApi");
      toast("ok", savedWords(file, await editApi.viewPng(side, picture, file)));
      setOpen(false);
    } catch (e) {
      toast("error", errorMessage(e), "message");
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <IconButton icon={ImageDown} label="Save this view as a PNG picture" onClick={begin} />
      {open && (
        <Modal
          title="Save this view as a PNG picture"
          onClose={() => !busy && setOpen(false)}
          footer={
            <>
              <Button onClick={() => setOpen(false)} disabled={busy}>Cancel</Button>
              <Button tone="primary" onClick={() => void save()} disabled={busy || !picture}>Save as…</Button>
            </>
          }
        >
          <div className="flex items-start gap-4">
            {picture ? <Shown picture={picture} side={side} /> : <div role="alert" className="flex shrink-0 items-center justify-center rounded-sm border border-line p-3 text-xs text-warn" style={{ width: SHOWN, height: SHOWN }}>Nothing of the model is drawn in the view now.</div>}
            <div className="min-w-0 flex-1 text-xs text-text-1">
              <fieldset>
                <legend className="mb-1 font-semibold text-text-0">Size</legend>
                <div className="flex flex-wrap gap-1.5">
                  {PNG_SIDES.map((s) => (
                    <button key={s} type="button" aria-pressed={side === s} onClick={() => setSide(s)} className={cx("h-7 rounded-sm border px-2 font-mono tabular", side === s ? "border-gold bg-bg-3 text-text-0" : "border-line text-text-1 hover:bg-bg-2")}>{s}</button>
                  ))}
                </div>
              </fieldset>
              <fieldset className="mt-3">
                <legend className="mb-1 font-semibold text-text-0">Cut</legend>
                {PNG_CROPS.map((c) => (
                  <label key={c.name} className="flex items-center gap-1.5 py-0.5">
                    <input type="radio" name="png-cut" checked={crop === c.name} onChange={() => setCrop(c.name)} />
                    {c.label}
                  </label>
                ))}
              </fieldset>
              <p role="status" className="mt-3 text-text-2 tabular">
                {alpha ? `${side} by ${side} pixels. ${alpha.clear.toLocaleString("en-US")} are clear, ${alpha.partly.toLocaleString("en-US")} at the model's rim are partly see-through, ${alpha.solid.toLocaleString("en-US")} are solid.` : "No picture."}
              </p>
              <p className="mt-2 text-text-2">The model is drawn as the view is turned now, without the grid, and is clear around it. Turn the view and open this again for another picture.</p>
              <p className="mt-2 text-text-2">This writes a new file where you say. No client is changed.</p>
            </div>
          </div>
        </Modal>
      )}
    </>
  );
}
