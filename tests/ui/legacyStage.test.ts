// An old client's item and monster pages: the stage and the icons of a table opened from an old
// client read that client, with no project; every other table keeps F6's route. The stage reaches React, three.js and
// Tauri, so its source is read, not run; the page itself is checked in the app.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { crateSource } from "./crateSource.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const snake = (k: string) => k.replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`);

test("the stage's commands send the keys the Rust side takes, and are registered", () => {
  // The icon call is in IconSprite, which loads at startup; the stage's calls load with the stage.
  const api = read("src/lib/legacy/stageApi.ts") + read("src/features/table/IconSprite.tsx");
  const rust = read("src-tauri/src/commands/legacy_stage.rs");
  const sent: [string, string[]][] = [
    ["legacy_table_model", ["tableId", "list", "row", "draft", "body", "skin", "held"]],
    ["legacy_model_open_parts", ["archiveId", "parts"]],
    ["legacy_icon_atlas", ["archiveId", "file", "fallback"]],
  ];
  for (const [command, keys] of sent) {
    const call = new RegExp(`\\("${command}", \\{ ([^}]*) \\}`).exec(api)?.[1] ?? "";
    assert.deepEqual(call.split(", ").map((k) => k.split(":")[0]), keys, `${command} sends ${keys}`);
    const params = new RegExp(`pub async fn ${command}\\(([^)]*)\\)`).exec(rust)?.[1] ?? "";
    for (const key of keys) assert.ok(new RegExp(`\\b${snake(key)}: `).test(params), `${command} takes ${key}`);
    assert.match(read("src-tauri/src/lib.rs"), new RegExp(`commands::legacy_stage::${command},`));
  }
  // What the page reads of a target and a part, as serde writes them.
  const fields = (name: string, text: string) =>
    (new RegExp(`pub struct ${name} \\{([^}]*)\\}`).exec(text)?.[1] ?? "").match(/pub (\w+):/g)?.map((f) => f.slice(4, -1)) ?? [];
  assert.deepEqual(fields("ClientTarget", rust), ["archive_id", "entry", "title", "alpha", "kind", "parts", "notes", "clips", "worn", "look", "bodies", "refused", "held_by", "can_hold"]);
  assert.deepEqual(fields("Part", crateSource("art", "src/legacy/looks.rs")), ["mesh", "reader", "texture", "alpha", "hold"]);
  // The page's own names for them (serde's camelCase), and a part's bone as the page hands it back.
  const page = read("src/lib/legacy/stageApi.ts");
  assert.match(page, /export interface ClientPart \{ mesh: string; reader: MeshReader; texture: string \| null; alpha: number; hold\?: \{ bone: number; turned: boolean \} \}/);
  assert.match(page, /refused: string \| null;\s+heldBy: LookBody \| null;\s+canHold: boolean;/);
});

test("only an old client's item, monster, NPC, costume or transformation table draws a model", () => {
  const stage = read("src/features/record/RecordStage.tsx");
  assert.match(stage, /\/\^\(ITEM\|MONS\|NPCQ\|MON_\|ITM_\|MLT_\|DLCL\|TRMD\|TRWP\|WSKN\)\$\/\.test\(t\.schemaId\) && s\.archives\[t\.archiveId\]\?\.client/);
  assert.match(stage, /stageApi\.target\(tableId, list, index, edits, body \?\? undefined, skin, equipped \|\| undefined\)/);
  assert.match(stage, /await stageApi\.open\(target\)/);
});

test("an editor of a table from an old client reads its icon atlases from that client", () => {
  const sprite = read("src/features/table/IconSprite.tsx");
  assert.match(sprite, /client !== null \? invoke<ArrayBuffer>\("legacy_icon_atlas", \{ archiveId: client, file, fallback \}\) : /);
  assert.doesNotMatch(sprite, /stageApi/, "the stage's calls stay out of the startup chunk");
  assert.match(read("src/features/TableEditor.tsx"), /useIconAtlases\(tableId\)/);
});

test("an old client's NPC shows and picks faces of that client", () => {
  const faces = read("src/features/record/faces.ts");
  const rust = read("src-tauri/src/legacy/faces.rs");
  for (const [command, keys] of [["legacy_npc_faces", ["archiveId"]], ["legacy_npc_face", ["archiveId", "model"]]] as const) {
    const call = new RegExp(`\\("${command}", \\{ ([^}]*) \\}`).exec(faces)?.[1] ?? "";
    assert.deepEqual(call.split(", ").map((k) => k.split(":")[0]), keys, `${command} sends ${keys}`);
    const params = new RegExp(`pub async fn ${command}\\(([^)]*)\\)`).exec(rust)?.[1] ?? "";
    for (const key of keys) assert.ok(new RegExp(`\\b${snake(key)}: `).test(params), `${command} takes ${key}`);
  }
  // A table opened from a file has no client, so no faces.
  assert.match(read("src/features/record/RecordEditor.tsx"), /<NpcPortrait\s+client=\{info\.archiveId !== 0 \? info\.archiveId : null\}/);
  assert.match(read("src/features/record/NpcPortrait.tsx"), /if \(client === null\) return null;/);
  // A picture is asked for when its tile comes into view.
  assert.match(read("src/features/record/FacePicker.tsx"), /isIntersecting\)[^\n]*ask\.current\(/);
});

test("F6 on an old client's item or monster row opens what its record page draws, in a model tab", () => {
  const pick = read("src/features/table/usePick.ts");
  assert.match(pick, /const CLIENT_ROWS = \/\^\(ITEM\|MONS\|NPCQ\|MON_\|ITM_\|MLT_\|ALT_\|DLCL\|TRMD\|TRWP\|WSKN\)\$\/;/);
  // A costume table's own row is drawn too: on the stage of its record page, which gets half of the window.
  assert.match(pick, /const MODEL_LISTS[^\n]*DLCL: "records", TRMD: "records", TRWP: "records", WSKN: "records"/);
  assert.match(read("src/features/record/RecordEditor.tsx"), /const STAGED = \["Item", "Monster", "DualLayerClothes", "TransformModel", "TransformWeaponModel", "WeaponSkin"\];/);
  // A transformation's weapon and a weapon skin's own row have a model for each faction: their stage gets the switch
  // a weapon skin item of both factions has.
  assert.match(read("src/features/record/RecordEditor.tsx"), /const SIDED = \["TransformWeaponModel", "WeaponSkin"\];/);
  assert.match(read("src/features/record/RecordEditor.tsx"), /SIDED\.includes\(rec\?\.head\.typeName \?\? ""\) \? \{ model: null, fury: furySide, both: true, side: setFurySide \} : models\.skinModel;/);
  assert.match(read("src/features/record/RecordStage.tsx"), /\{skinModel\?\.both && <SideBar fury=\{skinModel\.fury === true\} onChange=\{skinModel\.side\} \/>\}/);
  // A transformation's row is drawn on a body too, and that body can be picked.
  assert.match(read("src/features/modelParts.tsx"), /\["armour", "costume", "transform", "cloak", "mount"\]\.includes\(look\.kind\)/);
  assert.match(read("src/lib/api.ts"), /\| \{ kind: "transform"; parts: number\[\] \}/);
  assert.match(pick, /CLIENT_ROWS\.test\(info\.schemaId\) && useApp\.getState\(\)\.archives\[info\.archiveId\]\?\.client\)\s+return void import\("\.\.\/\.\.\/lib\/legacy\/stageApi"\)\.then\(\(m\) => m\.openClientModel\(/);
  assert.match(read("src/lib/legacy/stageApi.ts"), /openAsset\("model", t\.archiveId, t\.entry, title, \{ parts: t\.parts, alpha: t\.alpha \?\? undefined, \.\.\.\(t\.look && \{ look: t\.look \}\), client: \{/);
  // The tab keeps the parts and its key tells two rows apart; the viewer opens them from the client.
  const store = read("src/stores/app.ts");
  assert.match(store, /\$\{look \|\| parts \? `:\$\{JSON\.stringify\(look \?\? parts\)\}:\$\{title\}` : ""\}/);
  assert.match(store, /\.\.\.\(parts && \{ parts \}\)/);
  assert.match(read("src/App.tsx"), /parts=\{tab\.asset\.parts\}/);
  assert.match(read("src/features/AssetTab.tsx"), /!parts && \(\(type === "model" && readerOfName\(title\)/);
  assert.match(read("src/features/ModelViewer.tsx"), /\(again \? stageApi\.target\(client\.tableId, client\.list, client\.row, \[\], body\)\.then\(\(t\) => stageApi\.open\(\(row = t\)\)\) : stageApi\.open\(\{ archiveId, parts \}\)\)/);
});

test("an old client's armour, costume, cloak or mount row is drawn on the body picked", () => {
  // The row is asked again on the body picked, and its parts are opened as they come back, never with the old ones.
  const stage = read("src/features/record/RecordStage.tsx");
  assert.match(stage, /\}, \[tableId, list, index, edits, own, revision, client, body, equipped, skinModel\?\.model, skinModel\?\.fury\]\);/);
  assert.match(stage, /<BodyBar body=\{worn\} raceOnly=\{look\[0\]\.kind === "mount"\} onChange=\{pick\} \/>/);
  assert.match(read("src/features/ModelViewer.tsx"), /<BodyBar body=\{body\} raceOnly=\{look\[0\]\.kind === "mount"\} onChange=\{setBody\} \/>/);
  const bar = read("src/features/modelParts.tsx");
  assert.match(bar, /bodies\?: LookBody\[\]; says\?: string \}\)/);
  assert.match(bar, /const offers = \(race: number, job\?: number, sex\?: number\) =>\s+!bodies\?\.length \|\| bodies\.some/);
  assert.match(read("src/lib/legacy/stageApi.ts"), /"legacy_table_model", \{ tableId, list, row, draft, body: body \?\? null, skin: skin \?\? null, held: held \?\? null \}/);
});

test("a body that refuses an old client's item keeps the body bar, with the refusal's words on the stage", () => {
  // The target keeps the item's look and bodies and says why it draws nothing; the bar, drawn from the target, stays.
  const rust = read("src-tauri/src/commands/legacy_stage.rs");
  assert.match(rust, /pub refused: Option<String>,/);
  const api = read("src/lib/legacy/stageApi.ts");
  assert.match(api, /open: \(t: Pick<ClientTarget, "archiveId" \| "parts"> & \{ refused\?: string \| null \}\) =>\s+t\.refused \? Promise\.reject\(new Error\(t\.refused\)\) : invoke<ModelInfo>\("legacy_model_open_parts"/);
  const stage = read("src/features/record/RecordStage.tsx");
  assert.match(stage, /const look = target\?\.look \?\? null;/);
  assert.match(stage, /\{look && worn && !own && isWorn\(look\[0\]\) && <BodyBar body=\{worn\} raceOnly=\{look\[0\]\.kind === "mount"\} onChange=\{pick\} \/>/);
  // The model shown before is not the refused one's: it is let go, so it cannot come back when another is asked for.
  assert.match(stage, /if \(!live\) return;\s+\/\/[^\n]*\n\s+if \(doc\.current !== null\) drop\(doc\.current\);\s+doc\.current = null;\s+setShown\(null\);\s+setFailed\(errorMessage\(e\)\);/);
});

test("F6 on an old client's worn item opens a tab with the body bar, on the body its page picked", () => {
  const api = read("src/lib/legacy/stageApi.ts");
  assert.match(api, /stageApi\.target\(tableId, list, row, \[\], picks\.get\(rowKey\(tableId, list, row\)\)\)/);
  assert.match(api, /export const pickBody = \(tableId: number, list: Step\[\], row: number, body: LookBody\) => void picks\.set\(rowKey\(tableId, list, row\), body\);/);
  assert.match(read("src/features/record/RecordStage.tsx"), /const pick = \(b: LookBody\) => \(setBody\(b\), client && pickBody\(tableId, list, index, b\)\);/);
  const viewer = read("src/features/ModelViewer.tsx");
  assert.match(viewer, /const again = client && body && \(!parts\.length \|\| JSON\.stringify\(body\) !== JSON\.stringify\(look\?\.\[1\]\)\);/);
  assert.match(viewer, /<BodyBar body=\{body\} raceOnly=\{look\[0\]\.kind === "mount"\} onChange=\{setBody\} \/>/);
  assert.match(read("src/stores/app.ts"), /\.\.\.\(client && \{ client \}\)/);
  assert.match(read("src/App.tsx"), /client=\{tab\.asset\.client\}/);
  assert.match(read("src/features/AssetTab.tsx"), /parts=\{parts\} client=\{client\} \/>/);
});

test("a weapon skin both factions use is drawn as the faction looked at, picked or switched to sees it", () => {
  const stage = read("src/features/record/RecordStage.tsx");
  assert.match(stage, /\{skinModel\?\.both && <SideBar fury=\{skinModel\.fury === true\} onChange=\{skinModel\.side\} \/>\}/);
  assert.match(stage, /const skin = skinModel && \{ model: skinModel\.model, fury: skinModel\.fury \};/);
  const hook = read("src/features/record/useModelPick.ts");
  // Looking at or choosing a faction's model draws that faction's; a new row starts on the Alliance's (or the only one's).
  assert.match(hook, /if \(model !== null\) setFury\(column === "weapon1"\);/);
  assert.match(hook, /setSkinPeek\(\{ model, held: true \}\);\s*setFury\(column === "weapon1"\);/);
  assert.match(hook, /setPeek\(null\), setSkinPeek\(null\), setFury\(null\)/);
  const rust = read("src-tauri/src/commands/legacy_stage.rs");
  assert.match(rust, /pub struct SkinLook \{\s*pub model: Option<u32>,\s*pub fury: Option<bool>,/);
});
