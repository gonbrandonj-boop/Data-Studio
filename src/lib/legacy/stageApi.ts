// An old client's item and monster pages: the row's model and icon read from the client the table
// was opened from, with no project. The model opened is a model viewer document like any. The rows of the
// client's own .MON, .ITM, .MLT and .ALT too, the clips that move a row's parts, and a clip by itself.

import { invoke } from "@tauri-apps/api/core";
import type { FieldEdit, ItemLook, LookBody, ModelInfo, Step } from "../api";
import { useApp } from "../../stores/app";
import type { MeshReader } from "./modelsApi";

/** One mesh the row draws: its file in the client, the client's reader for it, its texture (null: drawn white).
 *  `hold`: a weapon or shield in a character's hand, drawn at that bone of the motion (hold.rs). */
export interface ClientPart { mesh: string; reader: MeshReader; texture: string | null; alpha: number; hold?: { bone: number; turned: boolean } }

/** What a client's row draws: its parts, what kind of thing it is (the stage turns a held one one way, a body another),
 *  and notes on how it is drawn. `clips`: the clips in the client that move it, the idle one first (a `clip`: the clip at
 *  `entry`, no parts); `worn`: on a body, a part keeps only the bones it uses. An item's row worn on a body has its `look`
 *  and the `bodies` that may wear it (empty: any); `refused`: why this body draws nothing (no parts), the look and bodies
 *  kept for the body bar. `heldBy`: a weapon or shield drawn in the hand of that character (`kind` is `equipped`): its
 *  `clips` are the motion it stands ready in, first, then those it attacks with, and `bodies` those that may hold it.
 *  `canHold`: the row is a weapon's or a shield's, so it may be asked for in a hand (`target`'s `held`). */
export interface ClientTarget {
  archiveId: number;
  entry: number;
  title: string;
  alpha: number | null;
  look: [ItemLook, LookBody] | null;
  kind: string;
  parts: ClientPart[];
  notes: string[];
  clips: string[];
  worn: boolean;
  bodies: LookBody[];
  refused: string | null;
  heldBy: LookBody | null;
  canHold: boolean;
}

/** How a weapon skin is drawn (legacy_stage.rs `SkinLook`): `model`, the one the picker looks at, else its row's;
 *  `fury`, of a skin both factions use, as the Union of Fury (true) or the Alliance of Light (false) sees it. */
export interface SkinDraw { model: number | null; fury: boolean | null }

/** An old client's row in a model tab: the clips that move it, and, worn, asked for again on another body. */
export interface ClientRow extends Pick<ClientTarget, "bodies" | "clips" | "worn"> { tableId: number; list: Step[]; row: number }

/** The body last picked on an old client's row's page, by row, until the studio closes: F6 opens the row on it. */
const picks = new Map<string, LookBody>();
const rowKey = (tableId: number, list: Step[], row: number) => `${tableId}:${JSON.stringify(list)}:${row}`;
export const pickBody = (tableId: number, list: Step[], row: number, body: LookBody) => void picks.set(rowKey(tableId, list, row), body);

export const stageApi = {
  /** The model the row `row` of the list `list` draws, the record editor's `draft` in it, on `body` when it is worn;
   *  a weapon skin drawn as `skin` says: its model looked at, the faction it is drawn for. `held`: a weapon or shield
   *  in the hand of a character (`body`, else the first that may hold it); a row no hand holds is drawn as it is. */
  target: (tableId: number, list: Step[], row: number, draft: FieldEdit[], body?: LookBody, skin?: SkinDraw | null, held?: boolean) =>
    invoke<ClientTarget>("legacy_table_model", { tableId, list, row, draft, body: body ?? null, skin: skin ?? null, held: held ?? null }),
  /** Refused, in the target's own words, when its body draws nothing. */
  open: (t: Pick<ClientTarget, "archiveId" | "parts"> & { refused?: string | null }) =>
    t.refused ? Promise.reject(new Error(t.refused)) : invoke<ModelInfo>("legacy_model_open_parts", { archiveId: t.archiveId, parts: t.parts }),
  /** Poses the parts `open` gave as `modelId` by the clip `clip` at `seconds`; the clip's length in seconds. */
  pose: (modelId: number, t: Pick<ClientTarget, "archiveId" | "parts" | "worn">, clip: string, seconds: number) =>
    invoke<number>("legacy_model_pose_parts", { modelId, archiveId: t.archiveId, parts: t.parts, clip, seconds, worn: t.worn }),
  /** The client's clip at `entry` (.ANI), read as the client reads it. */
  clip: (archiveId: number, entry: number) => invoke<ModelInfo>("legacy_clip_open", { archiveId, entry }),
};

/** F6 and the menu's Open model on an old client's row: what its record page draws, with its clips, in a model tab named `title`
 *  (an action's clip in a tab of its own); the refusal ("Not drawn: ...") is the caller's toast. A worn item opens on
 *  the body its page picked, with the body bar. */
export const openClientModel = (tableId: number, list: Step[], row: number, title: string) =>
  stageApi.target(tableId, list, row, [], picks.get(rowKey(tableId, list, row))).then((t) =>
    t.kind === "clip" ? useApp.getState().openAsset("model", t.archiveId, t.entry, t.title) : useApp.getState().openAsset("model", t.archiveId, t.entry, title, { parts: t.parts, alpha: t.alpha ?? undefined, ...(t.look && { look: t.look }), client: { tableId, list, row, bodies: t.bodies, clips: t.clips, worn: t.worn } }),
  );
