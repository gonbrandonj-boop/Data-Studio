// The Details panel's two sections under what is chosen on a map's 3D page (inspect.ts decides what they say).
// Materials: the texture files the chosen client place's model, effect sequence or NPC draws with, and whether the
// client has each, read with the commands the map's own picture reads them with (legacy_model_open,
// legacy_effect_open, legacy_map_creatures with legacy_model_open_parts). References: the rows of this map and the
// maps of the client that name the same file (legacy_art_use, the library's count), or what a server row refers to in
// the view the page holds. Only reads: the client's files are the authority, and nothing is written anywhere.

import { useEffect, useMemo, useState } from "react";
import { api, errorMessage, type ServerMapView } from "../../lib/api";
import { libraryApi, type ArtUse } from "../../lib/legacy/libraryApi";
import { mapsApi } from "../../lib/legacy/mapsApi";
import { modelsApi } from "../../lib/legacy/modelsApi";
import { stageApi, type ClientPart } from "../../lib/legacy/stageApi";
import { Button, cx } from "../../components/ui/primitives";
import type { MapSel, WorldDoc } from "../world/mapModel";
import { fileOf, materialPlan, materialsOf, placeRefs, rowRefs, sequenceSlots, type Line, type Material, type MaterialPlan } from "./inspect";
import type { Kind } from "./shapes";
import { clientPick, samePick, type Picked } from "./tools/picked";

const SECTION = "mt-3 border-t border-line pt-2", HEAD = "mb-1 text-2xs font-medium tracking-wide text-text-2 uppercase", NOTE = "text-2xs text-text-2";
const COUNTING = "counting the client's maps…";

/** The texture files `plan` draws with, read from the client as the map's picture reads them. Only the list is kept:
 *  the document opened for it is closed at once. */
async function texturesOf(archiveId: number, plan: Exclude<MaterialPlan, { read: null }>): Promise<Material[]> {
  const closed = <T extends { modelId: number }>(info: T) => (void api.modelClose(info.modelId).catch(() => undefined), info);
  if (plan.read === "npc") {
    const looks = await mapsApi.creatures(archiveId, [], [(plan.type << 16) | plan.id]), look = looks.npcs[0];
    if (!look) throw new Error(looks.problems[0] ?? "the client's tables give no look for this NPC");
    return materialsOf(closed(await stageApi.open({ archiveId, parts: look.parts as ClientPart[] })).textures);
  }
  const [entry] = await mapsApi.files(archiveId, [plan.path]);
  if (entry === null || entry === undefined) throw new Error(`${plan.path} is not in this client`);
  if (plan.read === "model") return materialsOf(closed((await modelsApi.open(archiveId, entry)).info).textures);
  const info = closed(await modelsApi.effect(archiveId, entry)), slots = sequenceSlots(info.effect, plan.sequence);
  if (!slots) throw new Error(`${plan.path} has no sequence ${plan.sequence}`);
  return materialsOf(info.textures, slots);
}

/** The textures of `plan`, null while they are read. shortcut: read when the row's file changes, not when the client's
 *  files do (a texture staged meanwhile shows once the place is chosen again); read on the client's change list if that bites. */
function useMaterials(archiveId: number, plan: MaterialPlan) {
  // Compared as text: a place dragged names the same file in every frame, and is read once.
  const key = `${archiveId}:${JSON.stringify(plan)}`;
  const [got, setGot] = useState<({ rows: Material[] } | { problem: string }) & { key: string } | null>(null);
  useEffect(() => {
    if (plan.read === null) return;
    let live = true; // the latest answer wins
    texturesOf(archiveId, plan).then((rows) => live && setGot({ key, rows }), (e: unknown) => live && setGot({ key, problem: errorMessage(e) }));
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  return got?.key === key ? got : null;
}

function Lines({ lines }: { lines: Line[] }) {
  return (
    <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 text-2xs">
      {lines.map((l) => (
        <div key={l.label} className="contents">
          <dt className="text-text-2">{l.label}</dt>
          <dd className="min-w-0 truncate text-right font-mono text-text-0" data-selectable title={l.title ?? l.value}>{l.value}</dd>
        </div>
      ))}
    </dl>
  );
}

export interface PlaceInspectProps {
  archiveId: number;
  /** The client's file with the tab's edits drawn over it. */
  doc: WorldDoc;
  sel: MapSel;
  /** What the page's tools hold as chosen, and its "Choose all like this", which starts from the first of them; none
   *  where the page cannot choose now. */
  picks: readonly Picked[];
  onAll?: () => void;
}

/** Materials and References of the client place chosen (in its card). */
export function PlaceInspect({ archiveId, doc, sel, picks, onAll }: PlaceInspectProps) {
  const plan = materialPlan(doc, sel), got = useMaterials(archiveId, plan);
  // The client's maps are counted (every .wld read once, and kept) only for a file the library counts.
  const counted = !!fileOf(doc, sel)?.use;
  const [use, setUse] = useState<{ of: number; use: ArtUse | string } | null>(null);
  useEffect(() => {
    if (!counted) return;
    let live = true;
    libraryApi.use(archiveId).then((u) => live && setUse({ of: archiveId, use: u }), (e: unknown) => live && setUse({ of: archiveId, use: `not counted: ${errorMessage(e)}` }));
    return () => void (live = false);
  }, [archiveId, counted]);
  const known = use?.of === archiveId ? use.use : COUNTING;
  const refs = useMemo(() => placeRefs(doc, sel, known), [doc, sel, known]);
  // Offered only while the page's action would start from this place: not with a server row or many things chosen.
  const only = picks.length === 1 && samePick(picks[0]!, clientPick(sel));
  return (
    <>
      <section aria-label="Materials" className={SECTION}>
        <h4 className={HEAD}>Materials</h4>
        {plan.read === null ? (
          <p className={NOTE}>{plan.why}</p>
        ) : !got ? (
          <p className={NOTE} role="status">Reading the client…</p>
        ) : "problem" in got ? (
          <p className="text-2xs wrap-anywhere text-warn" role="note">Not read: {got.problem}</p>
        ) : got.rows.length === 0 ? (
          <p className={NOTE}>{plan.read === "effect" ? "The emitters of this sequence name no texture." : plan.read === "npc" ? "Its look in the client's tables names no texture." : "Its file names no texture."}</p>
        ) : (
          <ul aria-label="The texture files it draws with">
            {got.rows.map((m) => (
              <li key={m.path ?? m.name} className="flex min-w-0 items-baseline justify-between gap-3 text-2xs" title={[m.path ?? m.name, m.why].filter(Boolean).join("\n")}>
                <span className="min-w-0 truncate font-mono text-text-0" data-selectable>{m.name}</span>
                <span className={cx("shrink-0", m.found ? "text-text-2" : "text-warn")}>{m.found ? "in the client" : m.path === null ? "not looked up" : "not in the client"}</span>
              </li>
            ))}
          </ul>
        )}
      </section>
      <section aria-label="References" className={SECTION}>
        <h4 className={HEAD}>References</h4>
        {refs.lines.length > 0 ? <Lines lines={refs.lines} /> : <p className={NOTE}>This row names no file of the client.</p>}
        {refs.all && only && onAll && (
          <Button className="mt-1.5" onClick={onAll} title="Chooses every place of this file that is shown on the map, as the Edit menu's Choose all like this does. A kind hidden in Layers is not chosen: show it first.">
            Choose all that are shown
          </Button>
        )}
      </section>
    </>
  );
}

/** References of the server row chosen (in the panel of its values). */
export function RowRefs({ view, list, row }: { view: ServerMapView; list: Kind; row: number }) {
  const lines = useMemo(() => rowRefs(view, list, row), [view, list, row]);
  return (
    <section aria-label="References" className="flex flex-col gap-1 border-t border-line px-5 pt-3 pb-5">
      <h3 className={HEAD}>References</h3>
      {lines.length > 0 ? <Lines lines={lines} /> : <p className={NOTE}>This row refers to no other row or file that the page holds.</p>}
    </section>
  );
}
