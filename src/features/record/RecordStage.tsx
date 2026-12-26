// The record editor's stage: what the game draws for the row with the draft's values in it.

import { Suspense, lazy, useEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKey, type ReactNode } from "react";
import { api, errorMessage, type FieldEdit, type LookBody, type MeshBuffers, type ModelInfo, type Step } from "../../lib/api";
import { useApp } from "../../stores/app";
import { ErrorBoundary } from "../../components/ErrorBoundary";
import { ModelViewport, type ViewOptions, type ViewportHandle, type ViewSide } from "../../components/ModelViewport";
import type { PressAt } from "../../components/stagePick.ts";
import { BodyBar, bodyName, isWorn, useTextures, viewMeshes } from "../modelParts";
import { pickBody, stageApi, type ClientTarget } from "../../lib/legacy/stageApi";
import type { SkinLook } from "./useModelPick";
import { StageTools } from "./StageTools";
import { ExplodedView } from "./ExplodedView";
import { explodeOff } from "./explodeRules.ts";
import { viewsKey } from "./stageViews.ts";
import { useStageViews } from "./useStageViews";
import { AS_LIT, type Studio } from "../../components/stageStudio.ts";
import { CaptureRoom } from "./CaptureRoom";
import { AS_DRAWN, optionsOf, type StageDisplay } from "./stageDisplay.ts";

// The clip bar of a row's model, loaded with the first row that has clips.
const RowModel = lazy(() => import("../legacy/RowModel"));

const OPTIONS: ViewOptions = { wireframe: false, grid: false, textured: true, doubleSided: false };
const BOTH_SIDES: ViewOptions = { ...OPTIONS, doubleSided: true };
const NO_PARTS: ReadonlySet<number> = new Set();

/** Closes a model document: each one here is this stage's own. */
const drop = (id: number) => void api.modelClose(id).catch(() => undefined);

/** Rows gone past with a held arrow key open nothing: a look comes at once, and another this soon after waits. */
const REST = 80;
/** How much of a leant picture's place stays free around the model, on each side. */
const LEAN_MARGIN = 0.06;
const NO_MODEL = "Only the items, monsters, NPCs, costumes, weapon skins and transformations of an open client have a model here.";
/** A blade's broad side, a body from the front, a cape's wearer from behind; each a little turned. */
const WEAPON = Math.PI / 2 - 0.35, BODY = -0.5, CAPE = Math.PI + BODY;
/** How the record view's stage is lit, from row to row and view to view until the studio is closed. */
let keptStudio: Studio = AS_LIT;
/** Why the row's icon cannot be made from the stage now: it draws something that is not the row's own model. */
const NOT_ITS_OWN = "The stage shows a model that is being tried, not the row's own: its icon is made from the row's own model";
const ON_A_CHARACTER = "The stage shows the item on a character: its icon is made from the item alone (Return to weapon)";
/** A held item's first clip, the one its character stands ready in, still. */
const READY = { clip: 0, plays: false };
/** Whether the record view's stage shows what a hand holds on a character, from row to row until the studio is closed. */
let keptEquipped = false;

/** `edits`: the draft, once typing pauses. `own`: the row is the model itself (a character table's), so every change of it
 *  is drawn again, on the body the file belongs to. `revision`: asks again when it moves. `glow`: the color of an item's
 *  name, which lights the stage. `beside`: shown on the stage, right of the model. `skinModel`: a weapon skin's model
 *  drawn instead of its DBWeaponSkinData row's (the model picker's look), and the faction it is drawn for. `tools`: the
 *  record view's stage has its tools over it (StageTools), `open` is the way to the model's editor, and `icon` says the
 *  table's rows have an icon in a sheet (the tools then offer to make it from the view). `bare`: one
 *  stage of several side by side (the Lineup), whose page has the tools for all of them: drawn as `display` says, turned
 *  to `face.to` and fitted again whenever `face.n` or `fit` moves, with the model's file named, and without the hint
 *  and the clip bar (the row's own page plays its clips). */
export default function RecordStage(p: { tableId: number; list: Step[]; index: number; edits: FieldEdit[]; own: boolean; revision?: number; glow?: string; beside?: ReactNode; skinModel?: SkinLook | null; tools?: { open: () => void; icon?: boolean; name?: string }; bare?: { display: StageDisplay; face?: { to: ViewSide; n: number }; fit?: number; /** Over its place's own picture (Home's first card): no backdrop and no floor of its own, and its file is not named. Read once. */ afloat?: boolean; /** A still picture of the model, leant by so many radians (Home's first card): it does not turn, and nothing offers to. */ lean?: number; /** The model stands until it is turned: it does not turn by itself and no button offers it. */ still?: boolean; /** Where the view's handle is kept, for a page that moves the camera itself. */ eye?: { current: ViewportHandle | null }; /** The stage's backdrop, as CSS, in place of its own. */ backdrop?: string; /** After every picture drawn. */ onDraw?: () => void; /** Another model stands on the stage, fitted. */ onModel?: () => void } }) {
  const { tableId, list, index, edits, own, revision, glow, beside, skinModel = null, tools, bare } = p;
  const ownView = useRef<ViewportHandle | null>(null);
  // A page that moves the camera itself ("Compare models", its two cameras linked) hands over the place the view's
  // handle is kept in; it is one place for as long as the stage stands.
  const view = bare?.eye ?? ownView;
  const [display, setDisplay] = useState<StageDisplay>(AS_DRAWN);
  const [hidden, setHidden] = useState<ReadonlySet<number>>(NO_PARTS);
  const [pointed, setPointed] = useState<number | null>(null);
  const [wide, setWide] = useState(false);
  const [zoom, setZoom] = useState<number | null>(null);
  // What follows the camera over the stage (the axes, the turntable) is told of every picture drawn.
  const [turning, setTurning] = useState(false);
  const told = useRef(new Set<() => void>());
  // A press on the stage's picture goes to the inspection tool that waits for a point (StageProbe.tsx).
  const pressed = useRef<((at: PressAt) => void) | null>(null);
  const nav = useMemo(() => ({ view, drawn: (f: () => void) => (told.current.add(f), () => void told.current.delete(f)) }), []);
  // The stage's tools out of sight (H), for the row shown: another row has them again.
  const [clean, setClean] = useState(false);
  useEffect(() => setClean(false), [index]);
  // The exploded view is of the row shown: another row, or a model of fewer than two parts, has it closed.
  const [exploded, setExploded] = useState(false);
  useEffect(() => setExploded(false), [index]);
  // The icon capture is a room over the window too, of the row shown: another row has it closed.
  const [capturing, setCapturing] = useState(false);
  useEffect(() => setCapturing(false), [index]);
  /** The row the model's last answer was for: until it is this row's, the stage still draws the row before. */
  const [answered, setAnswered] = useState<number | null>(null);
  const keyed = useRef<((e: ReactKey) => void) | null>(null);
  const [studio, setStudioNow] = useState<Studio>(keptStudio);
  const setStudio = (s: Studio) => (keptStudio = s, setStudioNow(s));
  const archiveId = useApp((s) => s.tables[tableId]?.archiveId);
  const [target, setTarget] = useState<ClientTarget | null>(null);
  const [noModel, setNoModel] = useState<string | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const problem = noModel ?? failed;
  const [body, setBody] = useState<LookBody | null>(null);
  // Only the record view's own stage has the bar that asks for it: a stage beside others draws the row as it is.
  const [equipped, setEquippedNow] = useState(() => Boolean(tools) && keptEquipped);
  const setEquipped = (on: boolean) => (keptEquipped = on, setEquippedNow(on));
  const [clipAt, setClipAt] = useState(READY);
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
      stageApi.target(tableId, list, index, edits, body ?? undefined, skin, equipped || undefined).then(
        (t) => live && (setNoModel(null), setTarget((old) => (!own && JSON.stringify(old) === JSON.stringify(t) ? old : t)), setAnswered(index)),
        (e: unknown) => live && (setNoModel(errorMessage(e)), setTarget(null), setAnswered(index)),
      );
    }, Math.max(0, REST - (performance.now() - asked.current)));
    return () => (live = false, clearTimeout(timer));
  }, [tableId, list, index, edits, own, revision, client, body, equipped, skinModel?.model, skinModel?.fury]); // eslint-disable-line react-hooks/exhaustive-deps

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
        // What a hand holds is placed by the character's motion: first shown as it stands ready, never as its file
        // stores it (at the character's feet).
        if (live && target.heldBy && target.clips[0]) await stageApi.pose(info.modelId, target, target.clips[0], 0);
        const buffers = live ? await api.modelFrame(info.modelId, null) : [];
        if (!live) return drop(opened);
        if (doc.current !== null) drop(doc.current);
        doc.current = opened;
        setClipAt(READY);
        setShown({ info, buffers, target });
      } catch (e) {
        if (opened !== null) drop(opened);
        if (!live) return;
        // What was shown before is not this target's: it does not come back when the next one is asked for.
        if (doc.current !== null) drop(doc.current);
        doc.current = null;
        setShown(null);
        setFailed(errorMessage(e));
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
  // A model that is no longer of several parts (a reading that failed, another look) has the exploded view closed
  // for good: it does not come back by itself when the parts do.
  const several = meshes.length > 1;
  useEffect(() => void (several || setExploded(false)), [several]);

  // Another model has its own parts: what was hidden of the one before is not hidden of it.
  const modelId = info?.modelId ?? null;
  useEffect(() => (setHidden(NO_PARTS), setPointed(null)), [modelId]);
  const cull = info?.cullBackFaces === true;
  const options = useMemo(() => (tools ? optionsOf(display, cull) : bare ? optionsOf(bare.display, cull) : cull ? OPTIONS : BOTH_SIDES), [tools !== undefined, display, bare?.display, cull]); // eslint-disable-line react-hooks/exhaustive-deps
  const faceAsked = bare?.face?.n ?? 0, fitAsked = bare?.fit ?? 0;
  // Again when another model is drawn in this stage: a slot's new row stands as the others were turned.
  const drawnKey = `${info?.modelId}:${meshes.length}`;
  useEffect(() => void (faceAsked > 0 && bare?.face && view.current?.face(bare.face.to)), [faceAsked, drawnKey]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => void (fitAsked > 0 && view.current?.fit()), [fitAsked]);
  // Told after the view has fitted the model it was handed (the view's own effect runs first).
  const modelTold = useRef(bare?.onModel);
  modelTold.current = bare?.onModel;
  useEffect(() => void (meshes.length > 0 && modelTold.current?.()), [drawnKey]); // eslint-disable-line react-hooks/exhaustive-deps
  const lean = bare?.lean;
  // Leant, then as large as its place takes it: asked again over a few frames, since a model just handed over is
  // fitted by the view first.
  useEffect(() => {
    if (lean === undefined || meshes.length === 0) return;
    let tries = 0, frame = 0;
    const go = () => {
      const v = view.current;
      if (v && (v.setRoll(lean), v.fill(LEAN_MARGIN))) return;
      if (++tries < 30) frame = requestAnimationFrame(go);
    };
    go();
    return () => cancelAnimationFrame(frame);
  }, [lean, drawnKey]); // eslint-disable-line react-hooks/exhaustive-deps
  const partNames = useMemo(() => meshes.map((m) => m.name), [meshes]);
  const drawn = shown?.target.parts ?? [];
  // On a character the model is still the item's: its file is the one named.
  const file = (drawn.find((d) => d.hold) ?? drawn[0])?.mesh.split(/[\\/]/).pop();
  const fileName = file ? (drawn.length > 1 ? `${file} and ${drawn.length - 1} more` : file) : null;

  const views = useStageViews(view, tools && shown && !problem && meshes.length > 0 && archiveId !== undefined ? viewsKey(archiveId, drawn.map((d) => d.mesh)) : null, zoom);

  const clips = shown?.target.clips ?? [];
  const notes = shown?.target.notes ?? [];
  const kind = shown?.target.kind ?? "held"; // a weapon or shield has no look
  // A weapon or shield of a client may be shown in a character's hand: asked for on the stage, kept from row to row.
  const holder = target?.heldBy ?? null;
  const holders = target?.bodies ?? [];
  const at = holder ? holders.findIndex((b) => b.race === holder.race && b.job === holder.job && b.sex === holder.sex) : -1;
  const other = holders.length > (at < 0 ? 0 : 1) ? holders[(at + 1) % holders.length]! : null;
  const held = shown && !problem && shown.target.heldBy ? shown.target : null;
  // The icon capture is of the row's own model, drawn for this row: not the row before's while this one's is read,
  // not a model on a character, not one that is being tried. Where that stops holding, the room is closed for good.
  const mayCapture = Boolean(tools?.icon && shown && !problem && archiveId !== undefined && meshes.length > 0 && answered === index && shown.target === target && !shown.target.heldBy && edits.length === 0 && !skinModel);
  useEffect(() => void (mayCapture || setCapturing(false)), [mayCapture]);
  const equip = tools && client && target && (holder || target.canHold) ? {
    on: holder !== null, set: setEquipped, body: holder && bodyName(holder, true), next: other && (() => pick(other)),
    attack: held !== null && clipAt.clip > 0, strike: held && held.clips.length > 1 ? (on: boolean) => setClipAt({ clip: on ? 1 : 0, plays: on }) : null,
  } : undefined;
  return (
    <div className={wide && tools ? "fixed inset-[7px] z-20 flex flex-col overflow-hidden rounded-md border border-line-strong bg-bg-1" : tools ? "flex flex-1 flex-col" : "flex min-h-0 flex-1 flex-col"}>
      {look && worn && !own && isWorn(look[0]) && <BodyBar body={worn} raceOnly={look[0].kind === "mount"} onChange={pick} />}
      {holder && equip && <BodyBar says="Held by" body={holder} raceOnly={false} onChange={pick} />}
      {skinModel?.both && <SideBar fury={skinModel.fury === true} onChange={skinModel.side} />}
      {shown && !problem && clips.length > 0 && !bare && (
        <Suspense fallback={null}>
          <RowModel key={shown.info.modelId} modelId={shown.info.modelId} clips={clips} pose={(clip, at) => stageApi.pose(shown.info.modelId, shown.target, clips[clip]!, at)} onFrame={(id, buffers) => setShown((s) => (s && s.info.modelId === id ? { ...s, buffers } : s))}
            picked={shown.target.heldBy ? clipAt : undefined} onPick={(clip) => setClipAt({ clip, plays: false })} />
        </Suspense>
      )}
      {/* Under its bars (a character, a clip) the record view's stage keeps a floor: what is under it gives way first. */}
      <div className={tools && !wide ? "flex min-h-[188px] flex-1" : "flex min-h-0 flex-1"} style={bare?.afloat ? undefined : { background: bare?.backdrop ? bare.backdrop : glow ? `radial-gradient(ellipse 75% 70% at 32% 45%, color-mix(in oklab, ${glow} var(--glow-in), var(--glow-0)), color-mix(in oklab, ${glow} var(--glow-out), var(--glow-1)))` : "radial-gradient(ellipse 75% 75% at 50% 42%, var(--color-stage-0), var(--color-stage-1))" }}>
        {/* With its tools the stage takes the keyboard when it is pressed, and by Tab (the arrows that go round the model have no button), so its single keys are its own. */}
        <div className="@container relative min-w-0 flex-1 focus-visible:outline-1 focus-visible:outline-gold/60" tabIndex={tools ? 0 : undefined} role={tools ? "group" : undefined}
          aria-label={tools ? "The model in 3D. Drag or the arrows go round it, with Shift they slide the picture, the wheel zooms. F fits it, R is the turntable, H hides the tools, I names its parts, Shift+F10 opens what can be done with the place in its middle" : undefined} data-stage-keys={tools ? "" : undefined} onKeyDown={tools ? (e) => keyed.current?.(e) : undefined}
          onPointerDown={tools ? (e) => !(e.target as HTMLElement).closest("button, input, select, textarea, [role=menu], [role=dialog]") && e.currentTarget.focus({ preventScroll: true }) : undefined}>
          {/* A PC that cannot draw it (no WebGL) still has the form. */}
          <ErrorBoundary retry={index}>
            <div className="absolute inset-0">
              <ModelViewport stage afloat={bare?.afloat} still={bare?.still || bare?.lean !== undefined} held={kind === "held"} turned={kind === "held" ? WEAPON : kind === "cloak" ? CAPE : BODY} meshes={meshes} options={options} handle={view} studio={tools ? studio : undefined} onZoom={tools ? setZoom : undefined} onDraw={tools ? () => told.current.forEach((f) => f()) : bare?.onDraw} onTurning={tools ? setTurning : undefined} onPress={tools ? (at) => (pressed.current ? (pressed.current(at), true) : false) : undefined} hidden={hidden} selected={pointed} alphaMode={shown?.target.alpha ?? undefined} fitKey={`${info?.modelId}:${meshes.length}`} />
            </div>
            {(problem || !shown) && (
              <div className="pointer-events-none absolute inset-0 flex items-center justify-center p-6 text-center text-xs text-text-1">
                <p role={problem ? "status" : undefined} className="rounded-md bg-bg-0/90 px-3 py-2">{problem ?? "Loading the model…"}</p>
              </div>
            )}
            {!problem && notes.length > 0 && <p role="note" className={`absolute inset-x-3 rounded-md bg-bg-0/90 px-3 py-2 text-xs text-warn ${tools ? "top-14" : "top-2"}`}>{notes.join(" ")}</p>}
            {tools && (
              <StageTools
                face={(to) => view.current?.face(to)} fit={() => view.current?.fit()} display={display} setDisplay={setDisplay} cull={cull}
                parts={partNames} hidden={hidden} setHidden={setHidden} point={setPointed} wide={wide} setWide={setWide} studio={studio} setStudio={setStudio}
                zoom={shown && !problem && meshes.length > 0 ? zoom : null} zoomTo={(percent) => view.current?.zoomTo(percent)} keyed={keyed}
                capture={tools.icon && shown && !problem && archiveId !== undefined ? {
                  off: shown.target.heldBy ? ON_A_CHARACTER : edits.length > 0 || skinModel ? NOT_ITS_OWN : null,
                  draw: (button) => button(() => setCapturing(mayCapture), !mayCapture),
                } : undefined}
                model={shown && !problem && fileName ? { name: fileName, open: tools.open } : null} views={views} equip={equip} look={nav} turning={turning} pressed={pressed} of={`${index}:${drawn.map((d) => d.mesh).join("|")}`} owner={tableId} clean={clean} setClean={setClean}
                explode={{ off: explodeOff(meshes.length, Boolean(shown) && !problem), run: () => setExploded(true) }}
              />
            )}
            {/* Beside the tools' axes, zoom and model file, the hint needs the room of them all; the pose bar has its place. */}
            {meshes.length > 0 && !bare && !equip && !clean && <span className={`pointer-events-none absolute rounded-md bg-bg-0/90 px-2 py-1 text-2xs text-text-2 ${tools ? "bottom-[19px] left-[296px] @max-[900px]:hidden" : "bottom-2 left-2 @max-[320px]:hidden"}`}>Drag to turn, wheel to zoom, double-click to reset</span>}
            {bare && !bare.afloat && shown && !problem && fileName && <span data-stage-file title={`The model's file: ${fileName}`} className="pointer-events-none absolute bottom-2 left-2.5 max-w-[calc(100%-20px)] truncate font-mono text-2xs text-text-1">{fileName}</span>}
          </ErrorBoundary>
        </div>
        {/* Chromium makes a scrolling box a Tab stop, which the window's Tab order does not know. */}
        {beside && <div tabIndex={-1} className="flex w-[244px] shrink-0 flex-col overflow-y-auto py-3 pr-4"><div className="my-auto">{beside}</div></div>}
        {/* The exploded view is a room over the window, of the model as the stage draws it now. */}
        {exploded && tools && meshes.length > 1 && <ExplodedView meshes={meshes} name={tools.name ?? ""} file={fileName} onClose={() => setExploded(false)} />}
        {/* The icon capture frames the row's own model, as the stage draws it now, for the row's icon. */}
        {capturing && mayCapture && tools && shown && archiveId !== undefined && (
          <CaptureRoom key={`${tableId}|${JSON.stringify(list)}|${index}`} meshes={meshes} name={tools.name ?? ""} file={fileName} archiveId={archiveId}
            row={{ tableId, list, row: index, look: shown.target.look?.[0], parts: shown.target.parts }} onClose={() => setCapturing(false)}
            alpha={shown.target.alpha ?? undefined} turned={kind === "held" ? WEAPON : kind === "cloak" ? CAPE : BODY} hidden={hidden} doubleSided={!cull} />
        )}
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
