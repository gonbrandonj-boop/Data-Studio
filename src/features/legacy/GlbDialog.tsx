// "Export as GLB…" and "Replace from a model file…" of an old client's row, mesh or clip: a .glb, or a .gltf, an .fbx
// or an .obj, each read as the .glb the studio makes of it. What is left out
// is said before anything is written; a replacement is one change of the client's change list, which one Undo takes back.

import { useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../../lib/api";
import { keepChanges } from "../../lib/legacy/editApi";
import { glbApi, type GlbExport, type GlbOf, type GlbReplaced } from "../../lib/legacy/glbApi";
import { useApp } from "../../stores/app";
import { Button } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";
import { seenOf } from "./OwnFormat";

/** The model files a replacement is made from (legacy/model_source.rs). */
const MODEL_ENDINGS = ["glb", "gltf", "fbx", "obj"];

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
    const target = await api.saveFile("Export as a new .glb", name, ["glb"], "GLB model");
    if (!target) return;
    await glbApi.export(of, index(), target);
    toast("ok", `Exported as ${target}`);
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
  const start = async () => (replace ? choose() : setOut(await glbApi.export(of, index(), null)));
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
        title={out.lost.length ? "A .glb cannot hold everything" : "Export as GLB"}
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
    <Modal title={replace ? "Replace from a model file" : "Export as GLB"} onClose={onClose}>
      <p className="text-sm text-text-2">Reading the files…</p>
    </Modal>
  );
}

/** The two buttons of a mesh's or a clip's own page. */
export function GlbButtons({ archiveId, entry }: { archiveId: number; entry: number }) {
  const [open, setOpen] = useState<"export" | "replace" | null>(null);
  return (
    <>
      <Button onClick={() => setOpen("export")} title="A new .glb file with this model; the client stays as it is">
        Export as GLB…
      </Button>
      <Button onClick={() => setOpen("replace")} title="This file made from a .glb, a .gltf, an .fbx or an .obj, as one change in the client's change list">
        Replace from a model file…
      </Button>
      {open && <GlbDialog archiveId={archiveId} of={{ archiveId, entry }} replace={open === "replace"} onClose={() => setOpen(null)} />}
    </>
  );
}
