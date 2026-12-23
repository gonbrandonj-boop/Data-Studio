// The record editor's stage: what the game draws for the row with the draft's values in it.

import { Suspense, lazy, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, errorMessage, type FieldEdit, type LookBody, type MeshBuffers, type ModelInfo, type Step } from "../../lib/api";
import { useApp } from "../../stores/app";
import { ErrorBoundary } from "../../components/ErrorBoundary";
import { ModelViewport, type ViewOptions } from "../../components/ModelViewport";
import { BodyBar, isWorn, useTextures, viewMeshes } from "../modelParts";
import { pickBody, stageApi, type ClientTarget } from "../../lib/legacy/stageApi";
import type { SkinLook } from "./useModelPick";

// The clip bar of a row's model, loaded with the first row that has clips.
const RowModel = lazy(() => import("../legacy/RowModel"));

const OPTIONS: ViewOptions = { wireframe: false, grid: false, textured: true, doubleSided: false };
const BOTH_SIDES: ViewOptions = { ...OPTIONS, doubleSided: true };

/** Closes a model document: each one here is this stage's own. */
const drop = (id: number) => void api.modelClose(id).catch(() => undefined);

/** Rows gone past with a held arrow key open nothing: a look comes at once, and another this soon after waits. */
const REST = 80;
const NO_MODEL = "Only the items, monsters, NPCs, costumes, weapon skins and transformations of an open client have a model here.";
/** A blade's broad side, a body from the front, a cape's wearer from behind; each a little turned. */
const WEAPON = Math.PI / 2 - 0.35, BODY = -0.5, CAPE = Math.PI + BODY;

/** `edits`: the draft, once typing pauses. `own`: the row is the model itself (a character table's), so every change of it
 *  is drawn again, on the body the file belongs to. `revision`: asks again when it moves. `glow`: the color of an item's
 *  name, which lights the stage. `beside`: shown on the stage, right of the model. `skinModel`: a weapon skin's model
 *  drawn instead of its DBWeaponSkinData row's (the model picker's look), and the faction it is drawn for. */
export default function RecordStage(p: { tableId: number; list: Step[]; index: number; edits: FieldEdit[]; own: boolean; revision?: number; glow?: string; beside?: ReactNode; skinModel?: SkinLook | null }) {
  const { tableId, list, index, edits, own, revision, glow, beside, skinModel = null } = p;
  const [target, setTarget] = useState<ClientTarget | null>(null);
  const [noModel, setNoModel] = useState<string | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const problem = noModel ?? failed;
  const [body, setBody] = useState<LookBody | null>(null);
  const [shown, setShown] = useState<{ info: ModelInfo; buffers: MeshBuffers[]; target: ClientTarget } | null>(null);
  const doc = useRef<number | null>(null);
  /** When the stage last asked for its model. */
  const asked = useRef(0);
  // An item, monster, NPC or costume table, or a .MON, .ITM or .MLT, draws from the client it is of.
  const client = useApp((s) => { const t = s.tables[tableId]; return Boolean(t && /^(ITEM|MONS|NPCQ|MON_|ITM_|MLT_|DLCL|TRMD|TRWP|WSKN)$/.test(t.schemaId) && s.archives[t.archiveId]?.client); });

  useEffect(() => setBody(null), [index]); // another row opens on its own character
  const pick = (b: LookBody) => (setBody(b), client && pickBody(tableId, list, index, b)); // F6 opens it there too
  useEffect(() => {
    if (!client) return void (setTarget(null), setNoModel(NO_MODEL));
    let live = true;
    const skin = skinModel && { model: skinModel.model, fury: skinModel.fury };
    const timer = setTimeout(() => {
      asked.current = performance.now();
      stageApi.target(tableId, list, index, edits, body ?? undefined, skin).then(
        (t) => live && (setNoModel(null), setTarget((old) => (!own && JSON.stringify(old) === JSON.stringify(t) ? old : t))),
        (e: unknown) => live && (setNoModel(errorMessage(e)), setTarget(null)),
      );
    }, Math.max(0, REST - (performance.now() - asked.current)));
    return () => (live = false, clearTimeout(timer));
  }, [tableId, list, index, edits, own, revision, client, body, skinModel?.model, skinModel?.fury]); // eslint-disable-line react-hooks/exhaustive-deps

  const look = target?.look ?? null;
  const worn = body ?? look?.[1] ?? null;
  useEffect(() => {
    if (!target) return;
    let live = true;
    setFailed(null);
    void (async () => {
      let opened: number | null = null;
      try {
        const info = await stageApi.open(target);
        opened = info.modelId;
        const buffers = live ? await api.modelFrame(info.modelId, null) : [];
        if (!live) return drop(opened);
        if (doc.current !== null) drop(doc.current);
        doc.current = opened;
        setShown({ info, buffers, target });
      } catch (e) {
        if (opened !== null) drop(opened);
        if (live) setFailed(errorMessage(e));
      }
    })();
    return () => void (live = false);
  }, [target]);
  useEffect(
    () => () => {
      if (doc.current !== null) drop(doc.current);
      doc.current = null;
    },
    [],
  );

  const info = shown?.info ?? null;
  const { textures } = useTextures(info);
  const meshes = useMemo(() => (shown && !problem ? viewMeshes(shown.info, shown.buffers, textures) : []), [shown, textures, problem]);

  const clips = shown?.target.clips ?? [];
  const notes = shown?.target.notes ?? [];
  const kind = shown?.target.kind ?? "held"; // a weapon or shield has no look
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {look && worn && !own && isWorn(look[0]) && <BodyBar body={worn} raceOnly={look[0].kind === "mount"} onChange={pick} />}
      {skinModel?.both && <SideBar fury={skinModel.fury === true} onChange={skinModel.side} />}
      {shown && !problem && clips.length > 0 && (
        <Suspense fallback={null}>
          <RowModel key={shown.info.modelId} modelId={shown.info.modelId} clips={clips} pose={(clip, at) => stageApi.pose(shown.info.modelId, shown.target, clips[clip]!, at)} onFrame={(id, buffers) => setShown((s) => (s && s.info.modelId === id ? { ...s, buffers } : s))} />
        </Suspense>
      )}
      <div className="flex min-h-0 flex-1" style={{ background: glow ? `radial-gradient(ellipse 75% 70% at 32% 45%, color-mix(in oklab, ${glow} var(--glow-in), var(--glow-0)), color-mix(in oklab, ${glow} var(--glow-out), var(--glow-1)))` : "radial-gradient(ellipse 75% 75% at 50% 42%, var(--color-stage-0), var(--color-stage-1))" }}>
        <div className="@container relative min-w-0 flex-1">
          {/* A PC that cannot draw it (no WebGL) still has the form. */}
          <ErrorBoundary retry={index}>
            <div className="absolute inset-0">
              <ModelViewport stage held={kind === "held"} turned={kind === "held" ? WEAPON : kind === "cloak" ? CAPE : BODY} meshes={meshes} options={info?.cullBackFaces === true ? OPTIONS : BOTH_SIDES} alphaMode={shown?.target.alpha ?? undefined} fitKey={`${info?.modelId}:${meshes.length}`} />
            </div>
            {(problem || !shown) && (
              <div className="pointer-events-none absolute inset-0 flex items-center justify-center p-6 text-center text-xs text-text-1">
                <p role={problem ? "status" : undefined} className="rounded-md bg-bg-0/90 px-3 py-2">{problem ?? "Loading the model…"}</p>
              </div>
            )}
            {!problem && notes.length > 0 && <p role="note" className="absolute inset-x-3 top-2 rounded-md bg-bg-0/90 px-3 py-2 text-xs text-warn">{notes.join(" ")}</p>}
            {meshes.length > 0 && <span className="pointer-events-none absolute bottom-2 left-2 @max-[320px]:hidden rounded-md bg-bg-0/90 px-2 py-1 text-2xs text-text-2">Drag to turn, wheel to zoom, double-click to reset</span>}
          </ErrorBoundary>
        </div>
        {/* Chromium makes a scrolling box a Tab stop, which the window's Tab order does not know. */}
        {beside && <div tabIndex={-1} className="flex w-[244px] shrink-0 flex-col overflow-y-auto py-3 pr-4"><div className="my-auto">{beside}</div></div>}
      </div>
    </div>
  );
}

/** A weapon skin both factions use: which faction's model the stage draws. */
function SideBar({ fury, onChange }: { fury: boolean; onChange: (fury: boolean) => void }) {
  const side = (on: boolean, name: string) => (
    <button
      type="button" aria-pressed={fury === on} onClick={() => onChange(on)}
      className={`h-7 rounded-sm border px-2 text-xs ${fury === on ? "border-gold/70 bg-gold/15 text-text-0" : "border-line-strong bg-bg-2 text-text-1 hover:text-text-0"}`}
    >
      {name}
    </button>
  );
  return (
    <div role="group" aria-label="Drawn as seen by" className="flex items-center gap-2 border-b border-line bg-bg-1 px-4 py-1.5 text-xs text-text-2">
      <span className="whitespace-nowrap">Drawn as seen by</span>
      {side(false, "Alliance of Light")}
      {side(true, "Union of Fury")}
    </div>
  );
}
