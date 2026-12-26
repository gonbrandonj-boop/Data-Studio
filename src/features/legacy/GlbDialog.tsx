// "Export as a model file…" and "Replace from a model file…" of an old client's row, mesh or clip: a .glb, or a
// .gltf, an .fbx or an .obj, each written from and read as the .glb the studio makes of it. What is left out
// is said before anything is written; a replacement is one change of the client's change list, which one Undo takes back.

import { useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../../lib/api";
import { keepChanges } from "../../lib/legacy/editApi";
import { glbApi, type GlbExport, type GlbOf, type GlbReplaced, type ModelForm } from "../../lib/legacy/glbApi";
import { MODEL_ENDINGS } from "../../lib/legacy/meshDocApi";
import { useApp } from "../../stores/app";
import { Button, cx } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { seenOf } from "./OwnFormat";

/** The model files a replacement is made from (legacy/model_source.rs). */

/** The files a model is exported as (legacy/glb_forms.rs), and what each is for. */
const FORMS: { form: ModelForm; label: string; hint: string }[] = [
  { form: "glb", label: "GLB", hint: "One file with everything in it. Blender opens it, and it is the surest way back into the client." },
  { form: "gltf", label: "glTF", hint: "The same model as text (.gltf), with its numbers (.bin) and its pictures as files beside it." },
  { form: "fbx", label: "FBX", hint: "Text FBX 7.4 with its pictures beside it, for 3ds Max, Maya and MotionBuilder. Blender opens only binary FBX: give it the GLB." },
  { form: "obj", label: "OBJ", hint: "Meshes and pictures only, with its .mtl: no bones and no movement." },
];

type Props = { archiveId: number; of: GlbOf; replace: boolean; onClose: () => void };

function Lines({ title, lines }: { title: string; lines: string[] }) {
  if (!lines.length) return null;
  return (
    <>
      <p className="font-semibold text-text-0">{title}</p>
      <ul className="list-disc pl-4" data-selectable>
        {lines.map((line, i) => (
          <li key={i}>{line}</li>
        ))}
      </ul>
    </>
  );
}

export default function GlbDialog({ archiveId, of, replace, onClose }: Props) {
  const [out, setOut] = useState<GlbExport | null>(null);
  const [form, setForm] = useState<ModelForm>("glb");
  const [made, setMade] = useState<{ source: string; dry: GlbReplaced } | null>(null);
  const [three, setThree] = useState(false);
  const [busy, setBusy] = useState(true);
  const [writing, setWriting] = useState(false);
  const started = useRef(false);
  const toast = useApp((s) => s.toast);

  /** Runs `step`, its failure said; `end`: the dialog closes on one. */
  const attempt = async (step: () => Promise<void>, end: boolean) => {
    setBusy(true);
    try {
      await step();
    } catch (e) {
      toast("error", errorMessage(e), "message");
      if (end) onClose();
    } finally {
      setBusy(false);
    }
  };
  const index = () => {
    const seen = seenOf(archiveId);
    if (seen === null) throw new Error("The client is not open any more");
    return seen;
  };
  /** Runs `step`, which writes: the dialog stays until it is known what it did. */
  const write = (step: () => Promise<void>) =>
    attempt(async () => {
      setWriting(true);
      try {
        await step();
      } finally {
        setWriting(false);
      }
    }, false);
  const save = async (name: string) => {
    const target = await api.saveFile(`Export as a new .${form}`, name, [form], `${FORMS.find((f) => f.form === form)?.label ?? ""} model`);
    if (!target) return;
    const done = await glbApi.export(of, index(), target, form);
    toast("ok", done.files.length > 1 ? `Exported as ${target}, with ${done.files.length - 1} ${done.files.length === 2 ? "file" : "files"} beside it` : `Exported as ${target}`);
    onClose();
  };
  const call = (source: string, wide: boolean, base: string | null) => glbApi.replace(of, index(), source, wide, base);
  const choose = async () => {
    const source = await api.pickFile("Replace from a model file", MODEL_ENDINGS, "GLB, glTF, FBX or OBJ model");
    if (!source) return made ? undefined : onClose();
    const dry = await call(source, false, null);
    setThree(false);
    setMade({ source, dry });
  };
  const start = async () => (replace ? choose() : setOut(await glbApi.export(of, index(), null, form)));
  /** What the model would lose as another kind of file; the choice moves only when that is known. */
  const pick = (next: ModelForm) =>
    void attempt(async () => {
      setOut(await glbApi.export(of, index(), null, next));
      setForm(next);
    }, false);
  useEffect(() => {
    // React runs an effect twice in development: one file dialog is enough.
    if (started.current) return;
    started.current = true;
    void attempt(start, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once, for what it was opened on
  }, []);

  const widen = (wide: boolean) =>
    void attempt(async () => {
      if (!made) return;
      setMade({ ...made, dry: await call(made.source, wide, null) });
      setThree(wide);
    }, false);
  const apply = () =>
    void write(async () => {
      if (!made) return;
      const done = await call(made.source, three, made.dry.base);
      if (done.client) keepChanges(done.client);
      toast("ok", `Replaced in the client's change list: ${done.files.length} ${done.files.length === 1 ? "file" : "files"}. One Undo there takes all of it back.`);
      onClose();
    });

  const close = () => writing || onClose();
  const cancel = (
    <Button tone="ghost" disabled={writing} onClick={close}>
      Cancel
    </Button>
  );
  if (out)
    return (
      <Modal
        title={out.lost.length ? `${form === "fbx" || form === "obj" ? "An" : "A"} .${form} cannot hold everything` : "Export as a model file"}
        onClose={close}
        footer={
          <>
            {cancel}
            <Button tone="primary" disabled={busy} onClick={() => void write(() => save(out.name))}>
              {out.lost.length ? "Export without these values…" : "Export…"}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-2 text-sm text-text-1">
          <div role="radiogroup" aria-label="Kind of file" className="flex gap-1">
            {FORMS.map((f) => (
              <button key={f.form} type="button" role="radio" aria-checked={form === f.form} disabled={busy} title={f.hint} onClick={() => form === f.form || pick(f.form)} className={cx("h-7 rounded-sm border px-3 text-sm font-medium", form === f.form ? "border-gold bg-bg-3 text-text-0" : "border-line bg-bg-2 text-text-1 hover:bg-bg-3")}>
                {f.label}
              </button>
            ))}
          </div>
          <p>{FORMS.find((f) => f.form === form)?.hint}</p>
          {out.files.length > 1 && <Lines title="Files written, in one folder" lines={out.files} />}
          <Lines title="Not kept" lines={out.lost} />
          <Lines title="Good to know" lines={out.notes} />
        </div>
      </Modal>
    );
  if (made) {
    const { dry } = made;
    return (
      <Modal
        title="Replace from a model file"
        onClose={close}
        footer={
          <>
            {cancel}
            <Button disabled={busy} title="Pick a model file again, and check it against the client's files as they are now" onClick={() => void attempt(choose, false)}>
              Choose the file again…
            </Button>
            <Button tone="primary" disabled={busy || !dry.files.length} onClick={apply}>
              {dry.lost.length ? "Change without these values" : "Replace"}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-2 text-sm text-text-1">
          {!dry.files.length && <p>The file gives the client's files as they are: there is nothing to change.</p>}
          <Lines title="Files that change" lines={dry.files} />
          <Lines title="Not kept" lines={dry.lost} />
          <Lines title="Filled in" lines={dry.filled} />
          <Lines title="Good to know" lines={dry.notes} />
          {(dry.narrow || three) && (
            <label className="flex items-start gap-2">
              <input type="checkbox" className="mt-1" checked={three} disabled={busy} onChange={(e) => widen(e.target.checked)} />
              <span>Keep three weights in each vertex (444). No mesh of this client is stored so: its game may not read it.</span>
            </label>
          )}
        </div>
      </Modal>
    );
  }
  return (
    <Modal title={replace ? "Replace from a model file" : "Export as a model file"} onClose={onClose}>
      <p className="text-sm text-text-2">Reading the files…</p>
    </Modal>
  );
}

/** The two buttons of a mesh's or a clip's own page. */
export function GlbButtons({ archiveId, entry }: { archiveId: number; entry: number }) {
  const [open, setOpen] = useState<"export" | "replace" | null>(null);
  return (
    <>
      <Button onClick={() => setOpen("export")} title="A new .glb, .gltf, .fbx or .obj file with this model; the client stays as it is">
        Export as a model file…
      </Button>
      <Button onClick={() => setOpen("replace")} title="This file, and its picture when a row draws it, made from a .glb, a .gltf, an .fbx or an .obj: checked first, then one change in the client's change list">
        Replace from a model file…
      </Button>
      {open && <GlbDialog archiveId={archiveId} of={{ archiveId, entry }} replace={open === "replace"} onClose={() => setOpen(null)} />}
    </>
  );
}
