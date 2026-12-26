// An effect file inspected: its preview (EffectPlay) with each emitter switched on or off or played alone, the emitter
// chosen with every value it holds in words, the file's textures as pictures with the emitters that use each, and what
// of the preview the game's code proves and what is the studio's own. Reads only: its values are changed in its editor.

import { lazy, Suspense, useEffect, useMemo, useRef, useState } from "react";
import { ExternalLink } from "lucide-react";
import { api, type ModelInfo } from "../../lib/api";
import { useApp } from "../../stores/app";
import { Button, cx, IconButton } from "../../components/ui/primitives";
import { PREVIEW_FACTS, emitterGroups, leftOut, playWords, sizeLines, swatch, switched, textureUse, type EmitterView, type Fact, type Group } from "./inspect";

const EffectPlay = lazy(() => import("../EffectPlay"));

const HEAD = "mb-2 text-base font-semibold tracking-tight", CELL = "py-1.5 pr-3";
/** A texture's picture in its list, and looked at closely, in screen pixels at most. */
const THUMB = 56, CLOSE = 256;

type Picture = { width: number; height: number; alpha: boolean; rgba: Uint8ClampedArray };

/** One texture of the file drawn as it is, on a checked ground that shows through where it is clear. */
function TextureView({ picture, size }: { picture: Picture; size: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = canvas.current, context = c?.getContext("2d");
    if (!c || !context) return;
    c.width = picture.width;
    c.height = picture.height;
    context.putImageData(new ImageData(new Uint8ClampedArray(picture.rgba), picture.width, picture.height), 0, 0);
  }, [picture]);
  const scale = Math.min(size / picture.width, size / picture.height);
  return (
    <canvas
      ref={canvas} role="img" aria-label={`The texture, ${picture.width} by ${picture.height}`}
      style={{ width: Math.max(1, Math.round(picture.width * scale)), height: Math.max(1, Math.round(picture.height * scale)), imageRendering: scale > 2 ? "pixelated" : "auto", background: "repeating-conic-gradient(#3a3a42 0% 25%, #24242a 0% 50%) 50% / 12px 12px" }}
    />
  );
}

/** The file's textures, each read once from the open document; a missing one says so. */
function useTextures(info: ModelInfo) {
  const [got, setGot] = useState<{ of: number; pictures: Map<number, Picture | string> }>({ of: info.modelId, pictures: new Map() });
  useEffect(() => {
    let live = true;
    const pictures = new Map<number, Picture | string>();
    void (async () => {
      for (const [slot, t] of info.textures.entries()) {
        if (!live) return;
        try {
          pictures.set(slot, t.resolved ? await api.modelTexture(info.modelId, slot) : (t.problem ?? "not in the client: the game draws its pictures in plain white"));
        } catch (e) {
          pictures.set(slot, e instanceof Error ? e.message : String(e));
        }
        if (live) setGot({ of: info.modelId, pictures: new Map(pictures) });
      }
    })();
    return () => void (live = false);
  }, [info]);
  return got.of === info.modelId ? got.pictures : new Map<number, Picture | string>();
}

function Textures({ info, emitters, chosen, onEmitter }: { info: ModelInfo; emitters: EmitterView[]; chosen: number | null; onEmitter: (index: number) => void }) {
  const pictures = useTextures(info), use = useMemo(() => textureUse(emitters, info.textures.length), [emitters, info.textures.length]);
  const openAsset = useApp((s) => s.openAsset);
  const [close, setClose] = useState<number | null>(null);
  const mine = chosen === null ? null : new Set(emitters[chosen]?.textureFrames ?? []);
  return (
    <section aria-label="Textures of the effect" className="mt-5">
      <h3 className={HEAD}>Textures</h3>
      <p className="mb-2 text-2xs text-text-2">Every texture the file names, read from the client's Effect\DDS folder as the game reads it. Click one to look at it closely.</p>
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(15rem,1fr))] gap-2">
        {info.textures.map((t, slot) => {
          const p = pictures.get(slot), users = use[slot] ?? [];
          return (
            <li key={slot} data-texture={slot} className={cx("flex gap-2 rounded-sm border p-1.5", mine?.has(slot) ? "border-gold/70 bg-gold/5" : "border-line")}>
              <button type="button" aria-label={`Look at texture ${slot} closely`} aria-pressed={close === slot} disabled={typeof p !== "object"} onClick={() => setClose(close === slot ? null : slot)} className="flex h-14 w-14 shrink-0 items-center justify-center overflow-hidden rounded-sm border border-line bg-bg-2">
                {typeof p === "object" ? <TextureView picture={p} size={THUMB} /> : <span className="text-2xs text-text-3">{p === undefined ? "…" : "none"}</span>}
              </button>
              <div className="min-w-0 flex-1 text-2xs">
                <div className="flex items-center gap-1">
                  <span className="truncate font-mono text-xs text-text-0" title={t.path ?? t.name}>{slot}: {t.name || "(empty)"}</span>
                  {t.resolved && <IconButton icon={ExternalLink} label={`Open ${t.name}`} onClick={() => t.resolved && openAsset("texture", t.resolved.archiveId, t.resolved.entry, t.entryName ?? t.name, undefined, true)} />}
                </div>
                {typeof p === "object" ? <p className="text-text-2">{p.width} × {p.height} pixels, {p.alpha ? "with clear parts" : "solid"}</p> : <p className={p === undefined ? "text-text-3" : "text-warn"}>{p ?? "reading…"}</p>}
                <p className="text-text-2">
                  {users.length === 0 ? "No emitter uses it" : "Used by "}
                  {users.map((e, i) => (
                    <button key={e} type="button" className="font-mono text-text-0 underline decoration-line-strong hover:text-gold" onClick={() => onEmitter(e)} title={`Choose emitter ${e}`}>
                      {e}{i < users.length - 1 ? ", " : ""}
                    </button>
                  ))}
                </p>
              </div>
            </li>
          );
        })}
      </ul>
      {info.textures.length === 0 && <p className="text-xs text-text-2">The file names no texture: its pictures are plain white.</p>}
      {close !== null && typeof pictures.get(close) === "object" && (
        <div className="mt-2 inline-block rounded-sm border border-line p-2" role="group" aria-label={`Texture ${close}, closely`}>
          <TextureView picture={pictures.get(close) as Picture} size={CLOSE} />
        </div>
      )}
    </section>
  );
}

function Values({ group }: { group: Group }) {
  return (
    <section aria-label={group.title} className="min-w-0 rounded-sm border border-line p-2">
      <h4 className="mb-1 text-2xs font-medium tracking-wide text-text-2 uppercase">{group.title}</h4>
      <dl className="grid grid-cols-[minmax(0,11rem)_minmax(0,1fr)] gap-x-2 gap-y-0.5 text-xs">
        {group.lines.map(([label, value, note], i) => (
          <div key={`${label}${i}`} className="contents" title={note}>
            <dt className="truncate text-text-2">{label}</dt>
            <dd className="min-w-0 font-mono text-text-0">
              {group.title === "Colour" && value.includes(",") && <span aria-hidden className="mr-1.5 inline-block h-2.5 w-2.5 rounded-xs border border-line-strong align-middle" style={{ background: swatch(value.split(", ").map(Number)) }} />}
              {value}
              {note && (group.title === "Particle size" || group.title === "Colour") && i === 0 && <span className="block font-sans text-2xs text-text-2">{note}</span>}
            </dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

function Facts({ title, facts, tone }: { title: string; facts: Fact[]; tone: "ok" | "warn" }) {
  return (
    <section aria-label={title} className="min-w-0 flex-1 rounded-sm border border-line p-2">
      <h4 className={cx("mb-1 text-2xs font-medium tracking-wide uppercase", tone === "ok" ? "text-ok" : "text-warn")}>{title}</h4>
      <ul className="flex flex-col gap-1 text-xs">
        {facts.map((f) => (
          <li key={f.what}>
            <span className="text-text-0">{f.what}</span>
            <span className="block text-2xs text-text-2">{f.by}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** `info`: an .EFT's document. `start`: the sequence the preview opens on. */
export default function EffectInspect({ info, start }: { info: ModelInfo; start?: number }) {
  const effect = info.effect as unknown as { records?: EmitterView[]; signature?: { text?: string } | string };
  const emitters = useMemo(() => effect.records ?? [], [effect]);
  const signature = typeof effect.signature === "string" ? effect.signature : (effect.signature?.text ?? "");
  const [off, setOff] = useState<ReadonlySet<number>>(new Set());
  const [solo, setSolo] = useState<number | null>(null);
  const [chosen, setChosen] = useState<number | null>(emitters.length ? 0 : null);
  const hidden = useMemo(() => leftOut(emitters.length, off, solo), [emitters.length, off, solo]);
  const groups = useMemo(() => (chosen === null || !emitters[chosen] ? [] : emitterGroups(emitters[chosen]!, signature)), [emitters, chosen, signature]);
  const detail = useRef<HTMLDivElement>(null);
  const choose = (index: number) => (setChosen(index), detail.current?.scrollIntoView({ block: "nearest" }));
  return (
    <>
      <Suspense fallback={null}>
        <EffectPlay info={info} hidden={hidden} start={start} />
      </Suspense>
      <div className="mb-2 flex flex-wrap items-center gap-2">
        <h3 className="text-base font-semibold tracking-tight">Emitters</h3>
        <span className="text-2xs text-text-2" role="status">
          {playWords(emitters, hidden)}
        </span>
        <Button tone="ghost" disabled={hidden.size === 0} onClick={() => (setOff(new Set()), setSolo(null))} title="Every emitter plays in the preview again">Show all</Button>
      </div>
      <table className="w-full border-collapse text-xs" aria-label="The emitters of the effect">
        <thead className="text-left text-2xs text-text-3">
          <tr className="border-b border-line">
            {["Plays", "#", "Name", "Draws", "Emission", "Blend", "Lifetime (s)", "Size", "Textures", "Warnings"].map((h) => <th key={h} className={cx(CELL, "font-normal")}>{h}</th>)}
          </tr>
        </thead>
        <tbody>
          {emitters.map((r, i) => {
            const size = sizeLines(r.record), life = r.lifetimeRange;
            return (
              <tr key={i} data-emitter={i} aria-selected={chosen === i} onClick={() => choose(i)} className={cx("cursor-pointer border-b border-line/60 align-top hover:bg-bg-1", chosen === i && "bg-gold/10")}>
                <td className={cx(CELL, "whitespace-nowrap")} onClick={(e) => e.stopPropagation()}>
                  <input type="checkbox" aria-label={`Emitter ${i} plays in the preview`} checked={!hidden.has(i)} onChange={() => (solo !== null ? (setSolo(null), setOff(new Set())) : setOff(switched(off, i)))} />
                  <button type="button" aria-pressed={solo === i} onClick={() => setSolo(solo === i ? null : i)} title="Only this emitter plays in the preview" className={cx("ml-1.5 rounded-xs border px-1 text-2xs", solo === i ? "border-gold/70 bg-gold/15 text-text-0" : "border-line text-text-2 hover:text-text-0")}>
                    Alone
                  </button>
                </td>
                <td className={cx(CELL, "font-mono text-text-3")}>{i}</td>
                <td className={cx(CELL, "font-mono text-text-0")}>{r.name.text ?? ""}</td>
                <td className={cx(CELL, "text-text-1")}>
                  {r.draw}
                  {r.mesh !== null && (
                    <span className={cx("ml-1 font-mono text-2xs", info.meshRefs[r.mesh]?.resolved ? "text-text-2" : "text-warn")} title={info.meshRefs[r.mesh]?.resolved ? "" : "Mesh missing: the client draws flat pictures instead"}>
                      ({info.meshRefs[r.mesh]?.name ?? `mesh ${r.mesh}`})
                    </span>
                  )}
                </td>
                <td className={cx(CELL, "text-text-1")}>{r.emission}</td>
                <td className={cx(CELL, "font-mono text-2xs text-text-1")}>
                  {`${r.blend.sourceName ?? r.blend.source} / ${r.blend.destinationName ?? r.blend.destination}${r.blend.additive ? " (additive)" : ""}${r.blend.drawnAs === null ? " · skipped" : ""}`}
                </td>
                <td className={cx(CELL, "font-mono text-text-1 tabular")}>{`${life[0] ?? "—"}–${life[1] ?? "—"}`}</td>
                <td className={cx(CELL, "font-mono text-text-1")} title={size[0]?.[2]}>{r.record.sizeKeys.length ? `${r.record.sizeKeys.length} key${r.record.sizeKeys.length === 1 ? "" : "s"}` : "0.3 (no keys)"}</td>
                <td className={cx(CELL, "font-mono text-2xs")}>
                  {r.textureFrames.length === 0 ? "—" : r.textureFrames.map((f, k) => (
                    <span key={k} className={cx("mr-1", f === null ? "text-text-3" : info.textures[f]?.resolved ? "text-text-1" : "text-warn")}>{f === null ? "·" : (info.textures[f]?.name ?? f)}</span>
                  ))}
                </td>
                <td className={cx(CELL, "text-2xs text-warn")}>{r.warnings.map((w) => <div key={w.code} title={w.message}>{w.code}</div>)}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <div ref={detail} className="mt-4" role="group" aria-label="The emitter chosen">
        {chosen !== null && emitters[chosen] ? (
          <>
            <h3 className={HEAD}>Emitter {chosen}{emitters[chosen]!.name.text ? `: ${emitters[chosen]!.name.text}` : ""}</h3>
            <div className="grid grid-cols-[repeat(auto-fill,minmax(22rem,1fr))] gap-2">{groups.map((g) => <Values key={g.title} group={g} />)}</div>
          </>
        ) : (
          <p className="text-xs text-text-2">{emitters.length ? "Click an emitter to see every value it holds." : "The file holds no emitter."}</p>
        )}
      </div>
      <Textures info={info} emitters={emitters} chosen={chosen} onEmitter={choose} />
      <section aria-label="How far the preview is the game's" className="mt-5">
        <h3 className={HEAD}>How far the preview is the game's</h3>
        <div className="flex flex-wrap gap-2">
          <Facts title="Proven by the game's code (Episode 6, Game.exe)" facts={PREVIEW_FACTS.verified} tone="ok" />
          <Facts title="The studio's own: approximate" facts={PREVIEW_FACTS.approximate} tone="warn" />
        </div>
      </section>
    </>
  );
}
