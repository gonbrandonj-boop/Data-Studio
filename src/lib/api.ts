// Typed wrappers over the Rust commands. The frontend never parses, decrypts or writes binary data itself.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { MapOp } from "./legacy/mapEditApi";
import type { ClientChanges } from "./legacy/editApi";
import type { ClientFacts } from "./legacy/openApi";
import type { Seen } from "../features/table/seen";

export type SupportLevel = "recognized" | "read_only" | "editable";
export type FormatCategory =
  | "archive" | "table" | "text" | "model" | "animation" | "effect"
  | "world" | "texture" | "audio" | "config" | "other";

interface CommandError {
  code: string;
  message: string;
  /** Of a question about the opened folder: sent back with a yes, which counts only while the files are still the ones asked about. */
  token?: string;
}

export function isCommandError(e: unknown): e is CommandError {
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}

export function errorMessage(e: unknown): string {
  return isCommandError(e) ? e.message : e instanceof Error ? e.message : String(e);
}

interface ProjectManifest {
  formatVersion: number;
  name: string;
  clientRoot: string;
  archives: string[];
  textCodePage: string | null;
  createdMs: number;
  modifiedMs: number;
}

export interface ProjectView {
  dir: string;
  manifest: ProjectManifest;
  /** The episode set for it (4, 5, 6 or 8), or null when none is. */
  episode?: number | null;
}

export interface RecentProject {
  name: string;
  dir: string;
  openedMs: number;
}

export interface ArchiveView {
  id: number;
  path: string;
  entryCount: number;
  totalSize: number;
  extensions: [string, number][];
  /** Entries per registry format id (by name, or by magic for unnamed entries), most frequent first. */
  formats: [string, number][];
  /** Its tree's header. */
  client?: ClientFacts | null;
}

interface EntryQuery {
  text: string;
  offset: number;
  limit: number;
  /** `match`: the best matches of `text` first, a whole name before one that only holds it. */
  sort?: "name" | "size" | "type" | "match" | null;
}

export interface EntryRow {
  index: number;
  name: string;
  folder: string;
  extension: string;
  size: number;
  formatId: string;
  category: FormatCategory;
}

interface EntryPage {
  total: number;
  offset: number;
  rows: EntryRow[];
}

/** A file a save took out of an extracted folder, kept in its project. */
export interface KeptFile { kind: "replaced" | "deleted"; time: string; name: string; size: number }

/** A file a write was cut off at. */
export interface CutOff {
  name: string;
  atMs: number;
  /** It was missing from the folder. If not, the folder only lacks the new version. */
  missing: boolean;
  /** It is not missing now. If it is, nothing was changed, and its old version is the file `left` in the folder. */
  back: boolean;
  left: string;
  /** Its new version is in "Kept files…" now; false: that one may be incomplete. */
  whole: boolean | null;
}

interface FormatInfo {
  id: string;
  label: string;
  category: FormatCategory;
  support: SupportLevel;
  magic_ok: boolean | null;
  detail: string | null;
}

export interface EntryDetail {
  index: number;
  name: string;
  folder: string;
  size: number;
  /** Once it was read. */
  sha256: string | null;
  storage: string;
  format: FormatInfo;
  verified: boolean;
  verifyError: string | null;
}

export interface LogRecord {
  /** Counts up in logging order: lines are keyed by it, and a batch's records already given by `logs_recent` dropped. */
  seq: number;
  timestampMs: number;
  level: "error" | "warn" | "info" | "debug" | "trace";
  target: string;
  message: string;
}

export interface JobProgress {
  jobId: number;
  label: string;
  done: number;
  total: number;
}

export interface JobFinished {
  jobId: number;
  label: string;
  ok: boolean;
  cancelled: boolean;
  message: string;
  /** What an extraction did (absent for other jobs, and for an extraction that stopped). */
  extracted?: ExtractCounts;
}

interface ExtractCounts {
  /** Files written. */
  written: number;
  /** Entries left out because their file was already there. */
  skipped: number;
  /** Bytes written. */
  bytes: number;
}

// ---- tables ------------------------------------------------------------------------------------------------------

/** A path step: a field name, or an index into a list (or a struct's fixed array). */
export type Step = string | number;

export type CellKind =
  | "integer" | "float" | "bool" | "utf8" | "codePage" | "numbers" | "list" | "record" | "struct" | "fixed";

export type Identity =
  | { by: "uniqueKey"; field: string }
  | { by: "firstMatchId"; field: string }
  | { by: "lastMatchId"; field: string }
  | { by: "position" }
  | { by: "idIsPosition"; field: string }
  | { by: "firstMatchText"; field: string }
  | { by: "together"; fields: string[] }
  | { by: "locked" }
  | { by: "free" }
  | { by: "shownOnly"; why: string };

type LabelState = "resolved" | "unresolved" | "sentinel" | "placeholder" | "serverDiffers";

export interface CellView {
  text: string;
  kind: CellKind;
  absent: boolean;
  editable: boolean;
  /** The name an id cell points at (display only: `text` is what sort, filter and edit use). */
  label?: string;
  labelState?: LabelState;
  /** Tooltip text for the label. */
  labelDetail?: string;
  /** Put on by the studio's forms (record/names.ts): the label is the classes of six flags, so the grid may draw them. */
  classes?: boolean;
  /** An old client's value beside the old server's database, once read: the same there, or not. Absent: not compared. */
  agrees?: boolean;
  /** The database's value, when it has another one. */
  server?: string;
}

export interface ColumnView {
  key: string;
  step: Step | null;
  ty: string;
  kind: CellKind;
  editable: boolean;
  note: string;
  fixedLen: number | null;
  /** What this integer column's id names, when the id-reference picker can find it by name and write it back. */
  refers?: LabelTarget;
  /** The byte-list column that holds this value: an item's stats are bytes of its `fixed_record`. */
  partOf?: string;
  /** Put on by the studio's forms (record/names.ts), not the backend: the column's readable name, and the width its
   *  numbers need with their names. */
  title?: string;
  named?: number;
  /** Where the column stands among those that matter for the kind of item shown; none when it does not matter, and on
   *  every column when all kinds are shown (record/kindColumns.ts). */
  place?: number;
  /** The numbers a title like "HP, SP, MP" names, each with its place as a filter writes it; or the short names of
   *  a title like "Lapis grade / Enchant cost grade", with the column's key. */
  inside?: [string, string][];
}

/** An icon: the atlas under `interface\icon`, the file loaded when that one is missing, the atlas grid and the cell. */
export interface IconCell { file: string; fallback: string | null; columns: number; rows: number; column: number; row: number }

/** One value the icon picker offers: its cell, and (up to three) other rows that show the same cell. */
interface IconChoice { value: number; cell: IconCell; users: string[]; moreUsers: number }
/** What a row that is not a weapon or shield draws (looks.rs `ItemLook`). */
export type ItemLook =
  | { kind: "armour"; part: number; model: number }
  | { kind: "costume" | "cloak" | "pet" | "mount" | "wingRow" | "npc"; model: number }
  | { kind: "transform"; parts: number[] }
  | { kind: "monster"; model: number; pet: boolean }
  | { kind: "wing"; monster: number; episode8: boolean }
  | { kind: "hair"; model: number }
  | { kind: "record" | "held"; archiveId: number; entry: number; model: number };

/** A mesh, texture or action a character table's row can name, or a monster of a server map; `key` is null for a file the table does not list yet. */
export interface FileHit { key: number | null; name: string }
/** The character a look is drawn on: race 0 Human, 1 Elf, 2 Vail, 3 Deatheater; sex 0 man, 1 woman. */
export interface LookBody { race: number; job: number; sex: number }
/** What the icon picker offers for a row: `page` is the skill or item mall page shown, of `pages` (null for items). */
export interface IconChoices { field: string; current: number; page: number | null; pages: number; choices: IconChoice[] }

export interface RowView {
  index: number;
  step: Step;
  label: string;
  cells: CellView[];
  /** The row's own name (an item's name, an NPC's name...). */
  name?: string;
  /** True when `name` is a "??" placeholder. */
  namePlaceholder?: boolean;
  /** The row's icon (items, skills, skill levels and item mall products). */
  icon?: IconCell;
  /** A model row's files: the game's old ones, or a .glb. */
  form?: "Original" | "GLB";
}

/** A typed value of a row: its path from the row (a field, or one number of a list in it) and its text. */
export interface FieldEdit { path: Step[]; text: string }
/** A row "Create new" may copy (session/create.rs `Sample`): its place, key or id, and name. */
export interface NewRowSample { row: number; key: number; name: string | null; /** An item's use (`special`); absent for other rows. */ special?: number }
/** What "Create new Item / Skill / Monster" may make: its key or id, its place, how many are free, the rows of its kind
 *  to copy, and the item types in the list with their counts. */
/** The number a new row gets, and the ones that may be chosen instead (session/numbers.rs): its column, the lowest and
 *  highest, the values it shares with the row it goes after ("set 4"), and the rows whose numbers are taken. */
export interface NextNumber {
  field: string;
  /** "" when there is none to give (`why`): one is chosen. */
  id: string;
  /** Of a code: how long it may be. */
  least: number;
  most: number;
  /** A text (a product's code). */
  code: boolean;
  /** The row's place in the list: nothing else can be chosen. */
  place: boolean;
  within: string;
  /** The row it shares `within` with; null when that group is full and this is the next one. */
  follows: number | null;
  why: string | null;
  taken: TakenNumber[];
}
export interface TakenNumber { row: number; key: string | number; name: string | null }
/** What the "Create new" form asks for: an item's type (a key of it), the key when it was chosen, the row copied, the name. */
/** A row kept for new ones, without its key or id (session/template.rs): the table it is of, an item's type (else 0), its values. */
export interface RowTemplate { of: string; kind: number; bytes: string }
export interface NewRowForm { like?: number; key?: number; copy?: number; template?: RowTemplate; name: string; /** Values typed for the new row, written in the same undo step. */ edits?: FieldEdit[] }
/** Something a new row would have that is worth a look (commands/new_row_check.rs): of the table's `rule`s, a `link`
 *  that finds no row, a `file` the client does not have. `field`: its column's key. */
export interface NewRowFound { kind: "rule" | "link" | "file"; severity: "error" | "warning"; field: string | null; text: string }
/** A new row before it is made: its key or id and place, the rows named as it is, what was found of it (`more`: past
 *  those told), what was looked at and what could not be. */
export interface NewRowCheck { id: number; at: number; sameName: NewRowSample[]; namedSo: number; found: NewRowFound[]; more: number; looked: string[]; notLooked: string[] }
/** A value of a copy that is not the copied row's (session/clone_preview.rs): `inside` names the row of a list inside
 *  the row it is in (a skill's level), null for the row's own. */
export interface ValueChange { column: string; inside: string | null; before: string; after: string }
/** A copy before it is made: its key or id and place, every value that differs, how many are taken as they are, and
 *  the other rows named as it is (the first few, and how many). */
export interface ClonePreview { id: number; at: number; changes: ValueChange[]; copied: number; sameName: NewRowSample[]; namedSo: number; /** For a copy written over a row: how many of that row's values go. */ replaced: number | null; /** What a look of its own would add (`Previewed`), when one is asked for. */ skin?: SkinPlan | null; /** What an icon of its own would do, when one is asked for. */ icon?: IconPlan | null }
/** The copy asked for: of row `copy`, with `edits` typed for it; `over`: written over that row (which must still have
 *  that key) instead of made as a new one. */
export interface CloneForm { like?: number; key?: number; copy: number; name: string; edits: FieldEdit[]; over?: { row: number; key: number } }
/** The parts of a copy made in another open table (commands/clone.rs `Linked`): `revision` is that table's as its
 *  places were read. A part is a `RowsEdit` (session/rows_edit.rs). */
export interface CloneLinked { tableId: number; revision: number; parts: unknown[] }
export interface Cloned { state: TableState; value: number; linked: { tableId: number; state: TableState }[]; /** The client's change list with the copy's new files, for a copy with a look of its own. */ changes?: ClientChanges | null }
/** A look of its own for an item's copy (legacy/clone_skin.rs `Skin`): the open tables of the lists its model goes
 *  into (a weapon's one, an armour's one per body, a costume's none), the client's index as the page saw it, the new files' names or
 *  the ending of their names (null: the original's files are shared) and the model the preview showed. */
export interface CloneSkin { tables: number[]; seen: string; texture: string | null; mesh: string | null; expect?: number }
/** What such a look adds, in words (`SkinPlan`): the lists that get model `entry`, and how many new files the
 *  client's change list gets. */
export interface SkinPlan { lists: string[]; entry: number; files: number; lines: string[]; costume?: CostumeWords | null }
/** A costume's look (`CostumeWords`): the costume table its record is in, how many lists get a row for the copy (none
 *  is opened as a table: they are changed in the client's change list), and how many numbers an item's Model can
 *  still name for a costume (in a plan: after the copy). */
export interface CostumeWords { table: string; lists: number; left: number }
/** What the clone form is offered for a row (`SkinOffer`): the lists its model is in, each with its entry in the
 *  client; how the new files are named (`name`: each by the name typed, `ending`: each by its own name with the
 *  ending typed); the original's first files and how many there are; a name or an ending not taken yet; and what
 *  the copy will not get, in words. */
export interface SkinOffer { archiveId: number; lists: { entry: number; list: string }[]; record: number; naming: "name" | "ending"; mesh: string; texture: string | null; meshes: number; textures: number; meshNew: string; textureNew: string | null; notes: string[]; costume?: CostumeWords | null }
/** An icon of its own for an item's copy (legacy/clone_icon.rs `OwnIcon`): the client's index as the page saw it, and
 *  what the preview showed: the icon value, and whether that icon held no picture. */
export interface CloneIcon { seen: string; expect?: number; blank?: boolean }
/** What the clone form is offered as an icon of its own (`IconOffer`): the original's icon value and cell, the free
 *  icon the copy would get with its cell and sheet, whether that icon holds no picture now, and how many are free. */
export interface IconOffer { archiveId: number; current: number; from: IconCell; value: number; cell: IconCell; sheet: string; blank: boolean; free: number }
/** What an icon of its own does, in words (`IconPlan`): `value` is what the copy's Icon becomes, `blank` whether
 *  that icon holds no picture now. */
export interface IconPlan { value: number; blank: boolean; sheet: string; lines: string[] }
/** `newer`: Episode 6 or later, so pets, wings and costumes may be made (Episode 4's and 5's 81-byte items: false). */
/** An item type with how many items it has, and the uses (`special`, none aside) its items have, each with a count. */
export interface NewRowKind { kind: number; count: number; specials?: [number, number][] }
export interface NewRowPlan { id: number; at: number; free: number; samples: NewRowSample[]; kinds: NewRowKind[]; newer: boolean; of: string }

export interface GridView {
  path: Step[];
  kind: "tables" | "structs" | "scalars" | "strings" | "record" | "struct" | "array";
  typeName: string;
  columns: ColumnView[];
  count: number;
  matched: number;
  /** The filter's plain words, lower-cased and unquoted. */
  search: string[];
  /** Where the filter is not understood, as places in the filter sent (`session/expr.rs`); the rows are those it
   *  finds as read. */
  filterProblems?: { from: number; to: number; message: string }[];
  rows: RowView[];
  /** The table's change count and its rows' when the view was read (session.rs `GridView`): sent back with an edit of a
   *  row by its place (`features/table/seen.ts`). */
  tableRevision: number;
  shape: number;
  growable: boolean;
  identity: Identity | null;
  /** Whether a new row gets a number, code or place to show (session/numbers.rs). */
  numbered?: boolean;
  /** The fields that identify a row (a list's key; a skill level's id and level): a record paste never writes them and an erase keeps them. */
  protectedFields: string[];
  /** The rows are an Episode 8 client's monsters with every column of their own file (sdata/ep8_columns.rs). */
  ownColumns?: boolean;
  /** Columns that hold one number between them (an NPC's Key, Type and Type ID): protected, but a change of one changes the others, so they may be typed in a form and batch edited. */
  oneNumber?: string[];
  /** The field that holds the rows' icon (`icon` for items and skill levels), for the icon picker. */
  iconField?: string;
  /** The names beside its ids are not read yet, or not since their table changed (an old client's only; `readNames`). */
  namesLate?: boolean;
  /** Why names could not be read, in a sentence (`tellNames` says it once). */
  namesFailed?: string;
  /** The names its filter's words found the rows by: sent back with each act on the rows by their places, refused (code
   *  `names_changed`) once they are others. None without such a word: conditions and sorts read the ids. */
  names?: string;
}

/** One saved table view; `layout` is the table editor's own shape, opaque to the backend. */
export interface SavedView { id: string; name: string; layout: Record<string, unknown> }
/** A table's saved views; `readOnly` is why they cannot be saved (no project, a newer or unreadable file), else null. */
export interface ViewsOf { active: string | null; views: SavedView[]; readOnly: string | null }

/** An action that changed several tables or files, undone and redone as a whole (session/group.rs `StepGroup`).
 *  `id` may be larger than a number holds exactly (an action over several tables is numbered from the clock): it is
 *  never compared or sent back; a table's `id` of 2^64-1 is a table whose kept edits are not brought back yet. */
export interface UndoGroup { id: number; name: string; tables: { id: number; title: string }[]; archives: number[] }

/** A table's undo and redo steps in words (session/step_words.rs `StepsHeld`). `undo`: the newest first; `redo`:
 *  the next first; no more of each than were asked for, the counts say how many there are. `most`: the most undo
 *  steps a table keeps, past which the oldest is let go. `savedAt`: how many steps were done at the last save;
 *  null when no step leads back to what was saved. */
export interface TableSteps { undo: string[]; redo: string[]; undoCount: number; redoCount: number; most: number; savedAt: number | null }

export interface TableState {
  dirty: boolean;
  canUndo: boolean;
  canRedo: boolean;
  /** Why Undo is off for a reason of its own (a map of the world's last step is a take-in); absent or null otherwise. */
  undoWhy?: string | null;
  /** The larger action the next Undo, or Redo, is a part of; absent or null otherwise. */
  undoGroup?: UndoGroup | null;
  redoGroup?: UndoGroup | null;
  /** What the next Undo takes back and the next Redo makes again, in the step's own words; absent when there is none. */
  undoName?: string;
  redoName?: string;
  /** The NPCs that the last edit gave another Key, from and to; absent when none. */
  npcMoved?: [number, number][];
  /** Why the table's edits are not being kept for crash recovery; absent while they are. No edit is refused for it. */
  stepsTrouble?: string;
  /** What the step just taken says of files of its action that it left alone; absent when it moved them all. */
  filesNote?: string;
  /** Undo steps since the last save. */
  unsaved: number;
  /** Counts the table's edits: of two states the higher one is newer (`newestState`). */
  revision: number;
  /** The revision of the last change that may have moved rows (`Session::shape`). */
  shape: number;
}

/** `liveGamePc`: this PC runs the live game, so saves into an old server's folder are refused here. */
/** `historyMb`: the history memory (what maps' saves may hold so Undo can step back over them), in megabytes;
 *  absent until the user sets it (the studio's own then, `legacy_map_history_held` says which). */
export interface Prefs { formatVersion: number; tableAutoSave: boolean; liveGamePc: boolean; historyMb?: number; sahKeys?: SahKeyEntry[]; spkKey?: string | null; sahRecipes?: SahRecipeEntry[]; }

/** A place in an encrypted data.sah: `at` bytes from its start, or (`fromEnd`) before its end. */
export interface SahPos { at: number; fromEnd?: boolean }
type SahIv = { kind: "at"; pos: SahPos } | { kind: "fromKey" } | { kind: "zero" };
interface SahSpan { pos: SahPos; len: number }
export type SahKdf =
  | { kind: "raw" }
  | { kind: "sha256"; len: number }
  | { kind: "hkdf"; salt: SahSpan | null; info: string; len: number }
  | { kind: "pbkdf2"; salt: SahSpan | null; iterations: number; len: number };
export type SahMode = "gcm" | "ecb" | "cbc" | "ctr" | "cfb" | "ofb";
export type SahStep = "xorBe" | "xorLe" | "addBe" | "stored";
/** How a server lays out its encrypted data.sah (`sah::encryption::Recipe`), as its owner states it. */
export interface SahLayout {
  mode: SahMode;
  kdf: SahKdf;
  header: number;
  trailer: number;
  iv: SahIv;
  tag: SahPos | null;
  aadHeader: boolean;
  padded: boolean;
  chunk: { size: number; nonce: SahStep } | null;
  size: { pos: SahPos; width: number } | null;
}
/** A data.sah key file, and its server's layout when the owner stated it (otherwise the studio finds it). */
export interface SahKeyEntry { path: string; layout?: SahLayout | null }
/** A recipe file (`sah::encryption::doc::RecipeDoc`): AES and other layers, versioned JSON with no keys
 * in it, only the names of the roles key files fill. Kept as the studio reads it; the dialog shows its name and words. */
export interface SahRecipeDoc {
  format: string;
  version: number;
  name?: string;
  about?: string;
  /** A role's form: the backend's `KeyForm` (`{ kind: "text" }`, ...); older files' plain strings still read. */
  roles?: { name: string; about?: string; form?: string | { kind: string; encoding?: unknown } }[];
  params?: { name: string; about?: string; value: string }[];
  target?: "sah" | "saf" | "entry";
  verify?: "parse" | "tag" | "none";
  fingerprint?: unknown;
  layers: unknown[];
}
/** A recipe in the library: whether it is tried, where it came from and when, and the key file bound to each role. */
export interface SahRecipeEntry { doc: SahRecipeDoc; enabled: boolean; source: string; added: string; roles: Record<string, string>; unread?: unknown; unreadId?: string; problem?: string; scripts?: boolean; keyWrites?: boolean; facts?: SahRecipeFacts }
/** What the engine says of a readable recipe (sent with the preferences, never stored): whether it combines a key
 * with the data directly and the warning then (empty otherwise), the roles each script layer sees, and its notes. */
export interface SahRecipeFacts { exposesKeys: boolean; keyWritesWarning: string; scriptRoles: [string, string[]][]; notes: string[] }
/** A recipe's text checked by the engine: the recipe, or why it is not one, and its notes. */
export interface SahRecipeChecked { doc: SahRecipeDoc | null; problem: string | null; notes: string[] }
/** One RFC 6902 operation of a hint's patch of the recipe. */
export interface SahPatchOp { op: "add" | "remove" | "replace"; path: string; value?: unknown }
/** One layer of an open: what it was given and made, its entropy, and the first 16 bytes it made in hex (never a key). */
export interface SahLayerStep { kindWords: string; inLen: number; outLen: number; entropy: number; head: string | null }
export interface SahHint { kind: string; message: string; suggestedPatch: SahPatchOp[] | null }
export interface SahNearMiss {
  opened: boolean;
  failing: { layer: number; kindWords: string; reason: string } | null;
  lastStructured: { layer: number; why: string } | null;
  hints: SahHint[];
}
export interface SahInspection { layers: SahLayerStep[]; nearMiss: SahNearMiss }
/** A key profile file (`sah::encryption::profile::KeyProfile`): key files by role and path, recipe files by path. */
export interface SahKeyProfile {
  format: string;
  version: number;
  name: string;
  keys: { role: string; path: string }[];
  recipes: { path: string }[];
  ownerFingerprint?: unknown;
  notes?: string;
}
/** A client opened with one recipe, its roles' key files by path, for the owner's fingerprint. */
export interface SahOwnerOpen { sah: string; doc: SahRecipeDoc; roles: Record<string, string>; scripts?: boolean; keyWrites?: boolean }

/** The game view: the view tool's build and adapter (null while it does not run; `build` null: no tool answers). */
export interface GameViewInfo { build: string | null; luid: string | null; adapter: string | null; warp: boolean | null;
  /** The tool draws the page's edits; why a start shows the map as saved, without them. */ drawsEdits: boolean; editsRefused: string | null;
  /** The tool draws monsters and NPCs (its hello says `actors`). */ drawsActors: boolean }
/** The 3D box in device pixels. */
export interface GameViewRect { x: number; y: number; width: number; height: number }
/** The picture's settings; `minute` 0..1439, null for the map's own time. */
export interface GameViewLook { lighting: "original" | "modern" | "ultra"; minute: number | null; season: "none" | "before" | "active" | "after"; snow: boolean; as_players: boolean }
/** A client placement the tool names under the mouse; or a monster or NPC: `list` 255, `row` 0, its `key` and
 *  the number of the `actors` list it was drawn from. */
/** `corners`: its model's box as placed, for the outline (bit 0 of the index: high x, 1: high y, 2: high z); an older tool sends none. */
export interface GameViewHit { list: number; kind: string; row: number; key?: number; actors?: number; model: string; center: [number, number, number]; radius: number; corners?: [number, number, number][] }
/** `game_view_pick` with `notes`: the hit, and why no monster or NPC could be picked there (looking straight down). */
export interface GameViewPicked { hit: GameViewHit | null; note?: string }
/** A world file of an open archive, as the old-client map page names it to the game view. */
export interface GameViewFile { archiveId: number; entry: number }
/** `game_view_file`'s answer: the file's map, and what the page says beside the game's picture: `note`
 *  beside a tool that draws the client as saved, `drawn` beside one that draws the page's edits. */
export interface GameViewFileView { map: number; note: string | null; drawn: string | null }
/** What a server's NPC table holds for an NPC row's hide rule (`server_maps/hidden.rs`): its byte 0, its byte +0x124
 *  (null for a record no longer than that) and the next record's byte 0 in its type's list (null for the last). */
export type NpcRecord = [first: number, at124: number | null, next: number | null];
/** `game_view_actor_source`'s answer, the old-client page's monsters and NPCs: areas and NPCs shaped as the Server
 *  maps view gives an old game's (no look), `from` "saved file" (the linked old server's), "open, with your unsaved edits"
 *  (that file open in the Server maps editor) or "client copy", `note` the words beside the picture. The
 *  walls come apart, in binary (`game_view_actor_walls`); `names` the client's monster names by mob id (its own reader). */
export interface GameViewActorSource {
  size: number; from: string; note: string; names: Record<string, string>;
  areas: { box: MapBox; monsters: [count: number, id: number][] }[];
  npcs: { x: number | null; y: number | null; z: number | null; angle: number | null; kind: number; id: number; record?: NpcRecord }[];
  /** Why the NPCs a server hides are shown, when no server's NPC table is read. */
  hiddenShown?: string;
}
/** The tab's edit list of a world file, as Save would stage it: the reading its edits began on and the edits. */
export interface GameViewEdits { base: string | null; ops: MapOp[] }
/** `game_view_edits`: the page's edits to the tool of its own start `start`, a new world revision of its map. */
export type GameViewReload = { start: number; revision: number; map: number; x: number; z: number; file: GameViewFile; edits: GameViewEdits };
/** What the view tool measured of itself as it drew (`game-view-state`'s `counters`): of its last frame, but `gpu_us`
 *  (the last frame the graphics card gave a time for) and `pick_us` (the last pick). Whole numbers; a time in
 *  microseconds ends in `_us`, a size in bytes in `_bytes`. A value the tool did not measure is absent, never 0. */
export interface GameViewCounters {
  /** The page's start the picture is of (the revision its `starting` named). */
  start: number;
  /** The tool's count of the frame these are of. */
  seq: number;
  /** Microseconds the tool's process spent drawing the frame (what is in view chosen, the Direct3D calls, the copy). */
  frame_us: number;
  /** Microseconds the graphics card spent on a frame, by its own clock, read a frame or more later; absent until one
   *  is read, and on a card without such a clock. */
  gpu_us?: number;
  /** Draw calls in the frame. */
  draw_calls: number;
  /** Placements sent to the graphics card in the frame, and those the map and its monsters and NPCs have. */
  instances_drawn: number;
  instances: number;
  /** Triangles sent to the graphics card in the frame. */
  triangles_drawn: number;
  /** Textures on the graphics card, and their bytes with every mip level. */
  textures: number;
  texture_bytes: number;
  /** Bytes of the vertex, index and placement buffers on the graphics card. */
  mesh_bytes: number;
  /** Microseconds the last pick took; absent before the first. */
  pick_us?: number;
}
/** `game-view-state`: ready = a frame of the newest revision is shown; updating = an open went to the running tool. An
 *  event with `counters` (about twice a second while the tool draws) says `ready` and names no revision: it is no news
 *  of a start or a reload. */
export interface GameViewState { state: "starting" | "ready" | "updating" | "stopped"; reason?: string; revision?: number; counters?: GameViewCounters }

export interface ListInfo {
  field: string;
  identity: Identity;
  referencedBy: string;
}

/** page_of.rs `PageFrom`: chosen for the table or its client, the project's, told by texts, or nothing told it. */
export type PageFrom = "table" | "client" | "project" | "texts" | "clientTexts" | "default";

export interface TableInfo {
  tableId: number;
  archiveId: number;
  entry: number;
  title: string;
  schemaId: string;
  layout: string;
  root: string;
  editable: boolean;
  readOnlyReason: string | null;
  mainPath: Step[];
  lists: ListInfo[];
  notes: string[];
  /** Told once, when it opens. */
  warning?: string | null;
  codePage: string;
  codePages: [string, string][];
  /** Where the page came from (page_of.rs `PageFrom`). */
  pageFrom: PageFrom;
  /** Nobody chose the page and the texts did not settle one that shows them: they may be shown wrong. */
  pageUnsure: boolean;
  fromStaged: boolean;
  /** The file on disk it was opened from, and is saved to (`archiveId` is then 0). */
  file: string | null;
  /** The file format and what the table was made from. */
  format: string;
  /** The table has other episodes' formats (its Format menu). */
  formats?: boolean;
  /** An item table's item types, each once. */
  itemTypes?: number[];
  state: TableState;
}

export interface Issue {
  severity: "error" | "warning";
  message: string;
  path: Step[];
}

/** One change since the last save (session/changes.rs). `path` and `kind` name it for `tableRevert`. */
export interface TableChange {
  kind: "cell" | "added" | "removed";
  path: Step[];
  /** The innermost list it is in and the row there (a removed row: the place it goes back to). */
  list: Step[];
  row: number | null;
  /** What people find the row by, and what that was when saved, if it was another one. */
  id: string | null;
  idWas: string | null;
  /** The value of the key the list's filter finds the row by. */
  key: string | null;
  name: string | null;
  typeName: string;
  field: string;
  partOf: string | null;
  itemType: number | null;
  was: string;
  now: string;
}
/** A row as it was when its table was last saved (session/changes.rs `SavedRow`): its number then, the list's page
 *  that holds it alone, and the row's lists that were asked for, by name. */
export interface SavedRow { row: number; head: GridView; views: [string, GridView][] }
export interface TableChanges {
  /** The table's revision they were read on. */
  revision: number;
  total: number;
  /** The saved copy is gone, so the table is unsaved whatever is listed. */
  gone: boolean;
  changes: TableChange[];
}

export interface EditResult {
  state: TableState;
  value: number;
  /** What is to be said about the numbers of the new rows: a code it could not give, pasted numbers that are taken. */
  note?: string;
}

export interface SortKey {
  key: string;
  descending: boolean;
}

interface Block {
  top: number;
  left: number;
  rows: number;
  cols: number;
}

/** `rows` positions from `top` in the filtered, sorted view. */
interface Span {
  top: number;
  rows: number;
}

/** Where pasted records go: over the rows at `spans` of the view, or as new rows from document index `at` (null: the end). */
export type RecordTarget = { kind: "over"; spans: Span[] } | { kind: "new"; at: number | null };

/** A list file's format: TSV keeps the studio's backslash escapes, CSV uses standard quoting. */
export type TableFormat = "tsv" | "csv";

/** A column of an import file: its name (`column N` without a header), the list column it goes to (`#` or a key), and
 *  why it is not imported, when it is not. */
interface ImportColumn {
  source: string;
  target: string | null;
  note: string | null;
}

/** A line that cannot be imported: its 1-based file line and the whole message (line included). */
interface ImportProblem {
  line: number;
  message: string;
}

/** What an import leaves as it is, for one `reason`: how many, and the first 200 of them. */
interface ImportSkipped {
  reason: string;
  count: number;
  items: string[];
}

/** What importing a file would do (nothing changes until it is applied). `skipped` (a language file's) refuses nothing. `key`: what rows are matched by. `token`:
 *  pass it to `tableImport`, which refuses when the file, the table or the import choices (list, format, header, mapping, code page) changed since this plan. */
export interface ImportPlan {
  header: boolean;
  columns: ImportColumn[];
  key: string | null;
  rows: number;
  changes: number;
  /** Rows the file has and the table lacks, which the import adds when asked to. */
  added: number;
  problems: ImportProblem[];
  moreProblems: number;
  skipped: ImportSkipped[];
  sample: string[][];
  token: string;
  /** The code page a language file's texts were read in; null for a file of rows. */
  codePage: string | null;
  /** Nothing settled that page: the sample shows how its texts read in it. */
  pageUnsure: boolean;
}

interface ClearResult {
  state: TableState;
  cleared: number;
  skipped: number;
}

/** Changes of the list read at revision `seen` that a save takes; the others stay unsaved. */
export interface Only { seen: number; keep: [TableChange["kind"], Step[]][] }
export interface StageResult {
  state: TableState;
  size: number;
  warnings: Issue[];
  /** The files of a client staged together as one change, by name (an Episode 8 table and its text files). */
  files?: string[];
  /** The other tables of the same action that this save saved too. */
  tables?: number[];
}

// ---- asset editors -----------------------------------------------------------------------------------------------

/** The editor an archive entry opens in. */
export type AssetType = "texture" | "sound" | "model" | "effect" | "world";

export interface TexView {
  format: string;
  width: number;
  height: number;
  /** [width, height] of every level held, largest first. */
  levels: [number, number][];
  fileLevels: number;
}

interface BuildReport {
  source: string;
  format: string;
  width: number;
  height: number;
  levels: number;
  fileLevels: number;
  /** Level-0 PSNR in dB; null when the blocks were kept or the result is lossless. */
  psnr: number | null;
  reason: string;
  /** Size of the file it makes. */
  size: number;
}

export interface TextureInfo {
  textureId: number;
  archiveId: number;
  entry: number;
  title: string;
  container: string;
  readOnlyReason: string | null;
  current: TexView;
  currentBytes: number;
  /** `file` is empty when it is this texture in another format. */
  replacement: { view: TexView; report: BuildReport; file: string } | null;
  fromStaged: boolean;
  /** Bumped by the backend on every change to the document. */
  revision: number;
  warnings: string[];
  /** The hotspot a waiting cursor replacement was built with; null keeps the cursor's own. */
  hotspot?: [number, number] | null;
  /** How many icons across the game cuts this texture into, when it is one of a client's icon sheets; else null. */
  atlasColumns?: number | null;
}

/** Two corners of an area; null: not a finite number. */
export type MapBox = Record<"x0" | "z0" | "x1" | "z1" | "y0" | "y1", number | null>;
/** Where something stands. */
export interface MapMark { text: string; x: number | null; y: number | null; z: number | null }
/** An NPC at its first point. `angle`: as the file has it, in radians; `path`: the points a guard walks to and back;
 *  `kind` and `id` as stored; `record`: what the server's NPC table holds for the hide rule. */
export interface MapNpc extends MapMark { angle: number | null; guard: boolean; path: [number | null, number | null, number | null][]; kind: number; id: number; record?: NpcRecord }
/** An open server map for its 3D page: the rows of every list in the file's order, each with one line of text. */
export interface ServerMapView {
  /** Its side, in steps. */
  size: number;
  /** The map it is, by its file's name; null when that has none. */
  number: number | null;
  /** The lists whose rows can be moved, added and removed. */
  editable: string[];
  /** `count`: its monsters; `monsters`: how many of each, and their mob id as stored. */
  areas: { text: string; box: MapBox; count: number; monsters: [count: number, id: number][] }[];
  npcs: MapNpc[];
  portals: MapMark[];
  respawns: { text: string; boxes: MapBox[] }[];
  ladders: MapMark[];
  named: { text: string; box: MapBox }[];
  issues: Issue[];
  /** Why the NPCs a server hides are shown, when no server's NPC table is read. */
  hiddenShown?: string;
  /** As its grid says them (`GridView.namesLate`, `namesFailed`). */
  namesLate?: boolean;
  namesFailed?: string;
}

interface FileSaved {
  state: TableState;
  size: number;
  warnings: Issue[];
  /** The warnings a server map had when it was opened; they are not in `warnings`. */
  already: number;
  /** The copies of the files as they were opened. */
  backups: string[];
  /** A file in an old server's Data folder linked to a client, however it was opened. */
  oldServer?: boolean;
}


/** An old table in another episode's format (`table_format.rs`). */
/** `base`: the files of a folder the user chooses that it is written over (Episode 8's BinarySData), else none. */
/** `replaces`: what "Into this client" replaces when not the table's own file, the client's files of several. */
/** `sealed`: a new file of it is an .SData that can be encrypted or not, and whether it is by default; null: no such choice. */
export type FormatTarget = { id: string; label: string; file: string; note: string | null; base: string[]; replaces: string | null; sealed: boolean | null };
type FormatTo = { kind: "newFile"; dir: string | null; base: string | null } | { kind: "client" } | { kind: "clientOver"; base: string };
export type WrittenFile = { path: string; sha256: string };
/** `added`: a change was added to the client's change list; when not, `staged.warnings` say why. */
type FormatResult = { lost: string[]; filled: string[]; fields: import("../features/table/faredWords").FieldFared[]; same: boolean; written: WrittenFile[]; staged: StageResult | null; added: boolean; taken: boolean; ownKept: boolean };

interface WaveInfo {
  formatTag: number;
  channels: number;
  sampleRate: number;
  bitsPerSample: number;
  blockAlign: number;
  samplesPerBlock: number;
  coefficients: [number, number][];
  dataOffset: number;
  dataLen: number;
  frameCount: number;
  durationSeconds: number;
  chunks: { id: string; offset: number; size: number }[];
}

export type SoundPayload = WaveInfo;

export interface SoundView {
  /** "WAV" or "refused". */
  container: string;
  sound: SoundPayload | null;
  summary: string | null;
  playable: string | null;
  error: string | null;
}

interface SoundImportReport {
  source: string;
  sound: SoundPayload;
  notes: string[];
}

export interface SoundInfo {
  soundId: number;
  archiveId: number;
  entry: number;
  title: string;
  current: SoundView;
  currentBytes: number;
  /** It is ADPCM, which can be turned into PCM. */
  adpcm: boolean;
  readOnlyReason: string | null;
  /** `file` is empty when it is this sound as PCM. */
  replacement: { view: SoundView; report: SoundImportReport; file: string; size: number } | null;
  fromStaged: boolean;
  revision: number;
}

interface Located {
  archiveId: number;
  entry: number;
}

export interface RefView {
  name: string;
  path: string | null;
  problem: string | null;
  resolved: Located | null;
  entryName: string | null;
}

interface MeshSummary {
  name: string;
  vertices: number;
  triangles: number;
  texture: number | null;
  /** The alpha byte of a look's part; null: the viewer's own. */
  alpha: number | null;
  skinned: boolean;
  colors: boolean;
  /** Drawn without light (a cloak's cloth). */
  unlit: boolean;
  /** A dungeon's lightmap for this mesh: its number in the file's name. */
  lightmap: number | null;
}

/** The effect summary as the Rust module serialises it (kind: "effect" | "threeDe" | "seff"); shown generically. */
type EffectSummary = { kind: string } & Record<string, unknown>;

export interface ModelInfo {
  modelId: number;
  archiveId: number;
  entry: number;
  title: string;
  schemaId: string;
  /** The layout the file was read in, in words ("" on a stage). */
  layout: string;
  view: "model" | "animation" | "effect";
  kind: string;
  meshes: MeshSummary[];
  textures: RefView[];
  meshRefs: RefView[];
  bounds: [[number, number, number], [number, number, number]] | null;
  cullBackFaces: boolean | null;
  morph: { frameCount: number; frameMilliseconds: number; frame: number } | null;
  animation: {
    fps: number;
    durationSeconds: number;
    firstFrame: number;
    lastFrame: number;
    keyOffset: number;
    bones: number;
    rotationKeys: number;
    translationKeys: number;
  } | null;
  effect: EffectSummary | null;
  effectFrames: number[] | null;
  joints: number;
  notes: string[];
}

/** Mesh buffers decoded from `model_mesh`'s binary layout. */
export interface MeshBuffers {
  positions: Float32Array;
  normals: Float32Array | null;
  uvs: Float32Array | null;
  colors: Uint32Array | null;
  /** A dungeon's mesh only. */
  lightmapUvs: Float32Array | null;
  indices: Uint32Array;
}

function parseMesh(buf: ArrayBuffer): MeshBuffers {
  const head = new Uint32Array(buf, 0, 3);
  const v = head[0]!;
  const n = head[1]!;
  const flags = head[2]!;
  let at = 12;
  const f32 = (count: number) => {
    const out = new Float32Array(buf.slice(at, at + count * 4));
    at += count * 4;
    return out;
  };
  const u32 = (count: number) => {
    const out = new Uint32Array(buf.slice(at, at + count * 4));
    at += count * 4;
    return out;
  };
  const positions = f32(v * 3);
  const normals = flags & 1 ? f32(v * 3) : null;
  const uvs = flags & 2 ? f32(v * 2) : null;
  const colors = flags & 4 ? u32(v) : null;
  const lightmapUvs = flags & 8 ? f32(v * 2) : null;
  const indices = u32(n);
  return { positions, normals, uvs, colors, lightmapUvs, indices };
}

// ---- worlds ------------------------------------------------------------------------------------------------------

export type MapKind = "world" | "tacticsZones" | "maniMotion" | "waterLayout" | "environmentPhases";
/** The scene the client loads a map in: the world, or the character selection and login halls. */
export type MapScene = "worldView" | "characterSelection";

export interface PlacementListInfo {
  index: number;
  kind: "building" | "shape" | "tree" | "grass" | "vaniType3" | "vaniType0" | "dungeon";
  folder: string;
  collides: boolean;
  animated: boolean;
}

export interface MapTerrainInfo {
  extent: number;
  /** Samples per side (extent / 2 + 1). */
  side: number;
  /** World units between samples (2). */
  cell: number;
  minY: number;
  maxY: number;
  /** 1024-unit patches per side. */
  patches: number;
}

export interface MapView {
  kind: MapKind;
  scene: MapScene;
  /**
   * The decoded value as JSON. Names are text in the client's code page, or `#` + hex bytes when they do not round-trip.
   * A float JSON cannot hold (NaN, an infinity) arrives as "f32 " and its bits in 8 hex digits (`f32` in
   * servermap/place.ts reads it). A field's heights and materials are left out (`mapsApi.terrain`).
   */
  value: unknown | null;
  terrain: MapTerrainInfo | null;
  placementLists: PlacementListInfo[];
  /** The area to show: a field's 0..extent square, a dungeon's placement extent (x/z), null when nothing is placed. */
  bounds: { minX: number; minZ: number; maxX: number; maxZ: number } | null;
}

/** A quest by its number (its place plus one); `row` null: the table has no such quest. */
export interface QuestRef {
  id: number;
  row: number | null;
  name: string | null;
}
export interface QuestNpc {
  row: number;
  /** `1:538`: its type and its id in the type. */
  number: string;
  name: string | null;
}
/** One end of a quest: the NPC it names there, and everything whose list of quests holds it. */
export interface QuestSide {
  kind: number;
  id: number;
  npc: QuestNpc | null;
  listed: boolean;
  others: QuestNpc[];
  othersFound: number;
  /** Item keys (type * 256 + id). */
  items: number[];
  itemsFound: number;
}
/** What a quest is tied to (src-tauri `table_quest_links`). */
export interface QuestLinks {
  id: number;
  storedId: number;
  quests: number;
  start: QuestSide;
  end: QuestSide;
  requires: { slot: number; quest: QuestRef }[];
  unlocks: { reward: number; quest: QuestRef }[];
  requiredBy: QuestRef[];
  requiredByFound: number;
  unlockedBy: QuestRef[];
  unlockedByFound: number;
}
export type LabelTarget = "item" | "monster" | "npc" | "quest" | "playerSkill" | "npcSkill" | "set" | "costume" | "map" | "message" | "meshFile" | "textureFile" | "action" | "grade";

export interface MapTerrain {
  side: number;
  extent: number;
  /** Client y of every sample (0.02 * h - 200), row-major, rows along +z. */
  heights: Float32Array;
  /** Material slot of every sample (255 = none). */
  materials: Uint8Array;
}

export const api = {
  projectOpen: (path: string) => invoke<ProjectView>("project_open", { path }),
  projectCurrent: () => invoke<ProjectView | null>("project_current"),
  /** Moves the work of the old client whose data.sah (or data.saf) is `path` into the empty or new folder `dir`, as an
   *  Original client project, and opens it. */
  projectKeepClient: (path: string, dir: string) => invoke<ProjectView>("project_keep_client", { path, dir }),
  /** The open old client's project's episode: 4, 5, 6 or 8, or null for none. */
  projectSetEpisode: (episode: number | null) => invoke<ProjectView>("project_set_episode", { episode }),
  /** The code pages text may be read in: label and name. */
  projectCodePages: () => invoke<[string, string][]>("project_code_pages"),
  projectClose: () => invoke<void>("project_close"),
  projectRecent: () => invoke<RecentProject[]>("project_recent"),
  archiveClose: (id: number) => invoke<void>("archive_close", { id }),
  archiveEntries: (id: number, query: EntryQuery) => invoke<EntryPage>("archive_entries", { id, query }),
  archiveEntryDetail: (id: number, index: number) => invoke<EntryDetail>("archive_entry_detail", { id, index }),
  archiveEntryBytes: async (id: number, index: number, max: number) =>
    new Uint8Array(await invoke<ArrayBuffer>("archive_entry_bytes", { id, index, max })),
  jobCancel: (jobId: number) => invoke<boolean>("job_cancel", { jobId }),

  tableOpen: (archiveId: number, entry: number) => invoke<TableInfo>("table_open", { archiveId, entry }),
  tableInfo: (tableId: number) => invoke<TableInfo>("table_info", { tableId }),
  tableView: (tableId: number, path: Step[], offset: number, limit: number, filter: string, sort: SortKey[]) =>
    invoke<GridView>("table_view", { tableId, path, offset, limit, filter, sort }),
  tableCopy: (tableId: number, list: Step[], filter: string, sort: SortKey[], block: Block, columns: number[], names?: string) =>
    invoke<string>("table_copy", { tableId, list, filter, sort, block, columns, names }),
  /** `names`: as the page says them (`GridView.names`). */
  /** `seen` (here and below): the read of the table the rows were named on. Rust refuses the act once other rows may be
   *  at those places: rows moved, or a value changed and the list is sorted or filtered (`features/table/seen.ts`). */
  tablePaste: (tableId: number, list: Step[], filter: string, sort: SortKey[], selection: Block, text: string, columns: number[], seen: Seen, names?: string) =>
    invoke<EditResult>("table_paste", { tableId, list, filter, sort, selection, text, columns, seen, names }),
  /** `json`: a JSON list of objects named by the column keys, instead of tab-separated lines under a header. */
  tableCopyRecords: (tableId: number, list: Step[], filter: string, sort: SortKey[], spans: Span[], json: boolean, names?: string) =>
    invoke<string>("table_copy_records", { tableId, list, filter, sort, spans, names, json }),
  tablePasteRecords: (tableId: number, list: Step[], filter: string, sort: SortKey[], text: string, target: RecordTarget, seen: Seen, names?: string) =>
    invoke<EditResult>("table_paste_records", { tableId, list, filter, sort, text, target, seen, names }),
  tableRows: (tableId: number, list: Step[], filter: string, sort: SortKey[], spans: Span[], seen: Seen | undefined, names?: string) =>
    invoke<number[]>("table_rows", { tableId, list, filter, sort, spans, names, seen }),
  tablePositions: (tableId: number, list: Step[], filter: string, sort: SortKey[], rows: number[]) =>
    invoke<(number | null)[]>("table_positions", { tableId, list, filter, sort, rows }),
  tableFind: (tableId: number, list: Step[], filter: string, sort: SortKey[], columns: number[], from: [number, number] | null, back: boolean, names?: string) =>
    invoke<[number, number] | null>("table_find", { tableId, list, filter, sort, columns, from, back, names }),
  tableClear: (tableId: number, list: Step[], filter: string, sort: SortKey[], block: Block, columns: number[], seen: Seen, names?: string) =>
    invoke<ClearResult>("table_clear", { tableId, list, filter, sort, block, columns, seen, names }),
  /** `seen`: what the page saw when the value's editor opened; Rust refuses the write without it, and when the place may
   *  hold another row or the value is another one by now (`features/table/seen.ts`). */
  /** `impact`: the answer to the question about the record the row would no longer be (uses/ofRow.ts). */
  tableSet: (tableId: number, path: Step[], text: string, seen: Seen, impact?: string) => invoke<TableState>("table_set", { tableId, path, text, impact, seen }),
  tableBatch: (tableId: number, list: Step[], rows: number[], column: string, op: string, seen: Seen) =>
    invoke<EditResult>("table_batch", { tableId, list, rows, column, op, seen }),
  /** `edits`: values the new row gets at once, in the same undo step. */
  /** `like`: a new row's kind, as the key of a row of that kind (an NPC's group: `group << 16`; an item's type: `type << 8`).
   *  `key`: the number chosen for it; without one it gets the next free one. */
  tableInsertRow: (tableId: number, list: Step[], index: number | null, duplicate: number | null, edits: FieldEdit[] = [], like?: number, key?: string, seen?: Seen) =>
    invoke<EditResult>("table_insert_row", { tableId, list, index, duplicate, edits, like, key, seen }),
  /** The number a new row after row `after` gets (session/numbers.rs). */
  tableNextNumber: (tableId: number, list: Step[], index: number | null, like?: number) => invoke<NextNumber>("table_next_number", { tableId, list, index, like }),
  tableNewRowPlan: (tableId: number, list: Step[], like?: number) => invoke<NewRowPlan>("table_new_row_plan", { tableId, list, like }),
  /** "Create new Item / Skill / Monster": a copy of row `copy` (or an empty row) keyed `key`, named `name`; one undo step. */
  tableCreateRow: (tableId: number, list: Step[], form: NewRowForm, seen: Seen) =>
    invoke<EditResult>("table_create_row", { tableId, list, like: form.like, key: form.key, copy: form.copy, template: form.template, name: form.name, edits: form.edits, seen }),
  /** What `tableCreateRow` would make and what is found of it (rules, links, the model's files); changes nothing. */
  tableNewRowCheck: (tableId: number, list: Step[], form: NewRowForm, seen: Seen) =>
    invoke<NewRowCheck>("table_new_row_check", { tableId, list, like: form.like, key: form.key, copy: form.copy, template: form.template, name: form.name, edits: form.edits, seen }),
  /** What `tableClone` would make, value for value; changes nothing, and is refused as the copy would be. */
  tableClonePreview: (tableId: number, list: Step[], form: CloneForm, seen: Seen, skin?: CloneSkin | null, icon?: CloneIcon | null) =>
    invoke<ClonePreview>("table_clone_preview", { tableId, list, like: form.like, key: form.key, copy: form.copy, name: form.name, edits: form.edits, over: form.over, seen, skin, icon }),
  /** What the clone form offers as an icon of its own for a row; refused, with the reason, where the row can get none. */
  tableCloneIconOffer: (tableId: number, list: Step[], row: number) => invoke<IconOffer>("table_clone_icon_offer", { tableId, list, row }),
  /** What the clone form offers as a look of its own for a row; refused, with the reason, where the row has none. */
  tableCloneSkinOffer: (tableId: number, list: Step[], row: number) => invoke<SkinOffer>("table_clone_skin_offer", { tableId, list, row }),
  /** A copy of a row with the values typed for it, and its parts in other tables: one action, or nothing. */
  tableClone: (tableId: number, list: Step[], form: CloneForm, seen: Seen, linked: CloneLinked[], skin?: CloneSkin | null, icon?: CloneIcon | null) =>
    invoke<Cloned>("table_clone", { tableId, list, like: form.like, key: form.key, copy: form.copy, name: form.name, edits: form.edits, over: form.over, seen, linked, skin, icon }),
  tableTemplate: (tableId: number, list: Step[], row: number) => invoke<RowTemplate>("table_template", { tableId, list, row }),
  /** What `tableTemplateOver` would change of the row, value for value; changes nothing, and is refused as the write would be. */
  tableTemplateOverPreview: (tableId: number, list: Step[], template: RowTemplate, over: { row: number; key: number }, name: string, seen: Seen) =>
    invoke<ClonePreview>("table_template_over_preview", { tableId, list, template, over, name, seen }),
  /** A kept row written over the item at `over.row` (which must still have that key) and named: one undo step. */
  tableTemplateOver: (tableId: number, list: Step[], template: RowTemplate, over: { row: number; key: number }, name: string, seen: Seen) =>
    invoke<EditResult>("table_template_over", { tableId, list, template, over, name, seen }),
  /** `impact`: the answer to the question about what names the rows' records (uses/ofRow.ts). */
  tableRemoveRows: (tableId: number, list: Step[], rows: number[], seen?: Seen, impact?: string) => invoke<EditResult>("table_remove_rows", { tableId, list, rows, impact, seen }),
  /** `over`: the token of the question the user said yes to (`outsideQuestion`). */
  tableUndo: (tableId: number, over?: string) => invoke<TableState>("table_undo", { tableId, over }),
  tableRedo: (tableId: number, over?: string) => invoke<TableState>("table_redo", { tableId, over }),
  /** The table's undo and redo steps in words, at most `most` of each. */
  tableSteps: (tableId: number, most: number) => invoke<TableSteps>("table_steps", { tableId, most }),
  /** What changed since the last save, a page at a time. */
  tableChanges: (tableId: number, offset: number, limit: number) => invoke<TableChanges>("table_changes", { tableId, offset, limit }),
  /** Row `index` of `list` as it was when the table was last saved, with the row's lists named in `inside` (at most
   *  `most` rows of each); null for a row added since, and where nothing says which row it was. Reads only. */
  tableSavedRow: (tableId: number, list: Step[], index: number, inside: readonly string[], most: number) => invoke<SavedRow | null>("table_saved_row", { tableId, list, index, inside, most }),
  /** Takes back one change of the list read at revision `seen`, or all of them, as one undo step. */
  tableRevert: (tableId: number, seen: number, change: Pick<TableChange, "kind" | "path"> | null) =>
    invoke<TableState>("table_revert", { tableId, seen, change: change && [change.kind, change.path] }),
  tableValidate: (tableId: number) => invoke<Issue[]>("table_validate", { tableId }),
  prefsGet: () => invoke<Prefs>("prefs_get"),
  prefsSetTableAutoSave: (on: boolean) => invoke<Prefs>("prefs_set_table_auto_save", { on }),
  prefsSetLiveGamePc: (on: boolean) => invoke<Prefs>("prefs_set_live_game_pc", { on }),
  /** The history memory, in megabytes (0 keeps no save); refused past the most the studio takes. In force at once. */
  prefsSetHistoryMb: (mb: number) => invoke<Prefs>("prefs_set_history_mb", { mb }),
  prefsSetSahKeys: (keys: SahKeyEntry[]) => invoke<Prefs>("prefs_set_sah_keys", { keys }),
  /** A private server's data.spk key file (tried before the built-in keys), or null to forget it; refused, nothing saved, when it is not one. */
  prefsSetSpkKey: (path: string | null) => invoke<Prefs>("prefs_set_spk_key", { path }),
  prefsSetSahRecipes: (recipes: SahRecipeEntry[]) => invoke<Prefs>("prefs_set_sah_recipes", { recipes }),
  sahRecipeRead: (path: string) => invoke<SahRecipeDoc>("sah_recipe_read", { path }),
  /** Writes the recipe file; gives its export notes (a literal a key or an xor pattern is made from goes out in clear). */
  sahRecipeWrite: (path: string, doc: SahRecipeDoc) => invoke<string[]>("sah_recipe_write", { path, doc }),
  sahRecipeCheck: (text: string) => invoke<SahRecipeChecked>("sah_recipe_check", { text }),
  sahRecipeText: (path: string) => invoke<string>("sah_recipe_text", { path }),
  sahInspect: (file: string, doc: SahRecipeDoc, roles: Record<string, string>, scripts: boolean) =>
    invoke<SahInspection>("sah_inspect", { file, doc, roles, scripts }),
  sahProfileRead: (path: string) => invoke<SahKeyProfile>("sah_profile_read", { path }),
  sahProfileWrite: (path: string, profile: SahKeyProfile) => invoke<void>("sah_profile_write", { path, profile }),
  sahOwnerConfirm: (open: SahOwnerOpen, out: string, profile: string | null, confirmedAt: string) =>
    invoke<string>("sah_owner_confirm", { open, out, profile, confirmedAt }),
  sahOwnerLabel: (open: SahOwnerOpen, fingerprint: string) => invoke<string>("sah_owner_label", { open, fingerprint }),
  sahHelp: (path: string, plain: string | null) => invoke<string[]>("sah_help", { path, plain }),
  tableViews: (key: string) => invoke<ViewsOf>("table_views", { key }),
  tableViewsPut: (key: string, view: SavedView) => invoke<ViewsOf>("table_views_put", { key, view }),
  tableViewsDelete: (key: string, id: string) => invoke<ViewsOf>("table_views_delete", { key, id }),
  tableViewsActivate: (key: string, id: string | null) => invoke<ViewsOf>("table_views_activate", { key, id }),
  tableStage: (tableId: number) => invoke<StageResult>("table_stage", { tableId }),
  tableStageOnly: (tableId: number, only: Only) => invoke<StageResult>("table_stage_only", { tableId, only }),
  serverMapView: (tableId: number) => invoke<ServerMapView>("server_map_view", { tableId }),
  /** A bit for each cell of the map, set where nobody walks. They never change while the map is open. */
  serverMapWalls: (tableId: number) => invoke<ArrayBuffer>("server_map_walls", { tableId }),
  tableOpenFile: (path: string) => invoke<TableInfo>("table_open_file", { path }),
  tableSaveFile: (tableId: number) => invoke<FileSaved>("table_save_file", { tableId }),
  /** A server map, as a new file in the folder `outDir`; the file it wrote. */
  tableSaveCopy: (tableId: number, outDir: string) => invoke<string>("table_save_copy", { tableId, outDir }),
  tableFormatTargets: (tableId: number) => invoke<{ targets: FormatTarget[]; client: string | null }>("table_format_targets", { tableId }),
  /** With `dry` nothing is written or staged: the result lists what the format cannot hold and fills in. */
  /** `sealed`: a new .SData file encrypted or not, as chosen (`FormatTarget.sealed`); null, the target's own. */
  tableChangeFormat: (tableId: number, target: string, to: FormatTo, dry: boolean, sealed: boolean | null = null) =>
    invoke<FormatResult>("table_change_format", { tableId, target, to, dry, sealed }),
  tableFormatUndo: (files: WrittenFile[]) => invoke<string[]>("table_format_undo", { files }),
  tableClose: (tableId: number) => invoke<void>("table_close", { tableId }),
  /** Writes the rows at `spans` of the view (null: all it shows) in the `columns` given (display order; empty: all). */
  tableExport: (tableId: number, list: Step[], filter: string, sort: SortKey[], file: string, columns: number[], spans: Span[] | null, format: TableFormat, names?: string) =>
    invoke<number>("table_export", { tableId, list, filter, sort, file, columns, spans, format, names }),
  /** What importing `file` would change; changes nothing. Nulls: format by extension, header detected, columns by name. */
  tableImportPlan: (tableId: number, list: Step[], file: string, format: TableFormat | null, header: boolean | null, mapping: (string | null)[] | null, add: boolean) =>
    invoke<ImportPlan>("table_import_plan", { tableId, list, file, format, header, mapping, add }),
  /** Applies the plan `token` came from (`ImportPlan.token`), with the same arguments; refused if the file or table changed. */
  tableImport: (tableId: number, list: Step[], file: string, format: TableFormat | null, header: boolean | null, mapping: (string | null)[] | null, add: boolean, token: string) =>
    invoke<EditResult>("table_import", { tableId, list, file, format, header, mapping, add, token }),
  tableSetRef: (tableId: number, row: Step[], column: string, key: number, seen?: Seen) => invoke<TableState>("table_set_ref", { tableId, row, column, key, seen }),
  /** pages.rs `ProjectPage`: `changed` the tables that have it now, `kept` why others keep theirs. */
  tableSetCodePage: (label: string) => invoke<{ codePage: string; changed: number[]; kept: string | null }>("table_set_code_page", { label }),
  /** The icon values row `row` (document index) of `list` can take; a skill group refuses (its levels hold the icon). */
  tableIconChoices: (tableId: number, list: Step[], row: number, page: number | null) =>
    invoke<IconChoices>("table_icon_choices", { tableId, list, row, page }),
  /** Writes the record editor's values to the row at `row`: one undo step, or none of them. `seen` as a bare
   *  revision: refused once anything of the table changed since (Rust `Seen::Revision`). */
  tableSetFields: (tableId: number, row: Step[], edits: FieldEdit[], seen?: Seen | number) => invoke<TableState>("table_set_fields", { tableId, row, edits, seen }),
  /** The row as it would be with `edits` in it, and the edits that would be refused (their place in `edits`, and why). Writes nothing. */
  tableDraft: (tableId: number, row: Step[], edits: FieldEdit[]) => invoke<{ row: RowView; problems: [number, string][] }>("table_draft", { tableId, row, edits }),
  /** What `tableSetRef` would write: the fields and their text. */
  tableRefValues: (tableId: number, row: Step[], column: string, key: number) => invoke<[string, string][]>("table_ref_values", { tableId, row, column, key }),
  /** The records of an open old client that `keys` name or whose name answers `text`, among `kinds`, whether or not
   *  their table is open in a tab (src-tauri legacy/find_records.rs). `read`: names not read yet are read first (a
   *  second or two, once); without it the search is of what is kept and `late` says so. */
  legacyFindRecords: (id: number, kinds: readonly LabelTarget[], keys: readonly [LabelTarget, number][], text: string, read: boolean, exact = false) =>
    invoke<{ hits: { target: LabelTarget; key: number; name: string; by: "key" | "whole" | "start" | "word" | "part" | "near" }[]; more: boolean; late: boolean; failed: string | null; missing: LabelTarget[]; standing: [LabelTarget, "saved" | "listed" | "unsaved"][] }>("legacy_find_records", { id, kinds, keys, text, read, exact }),
  /** What the reference column `column` of the row at `row` names, as the row is now: the kind of record and its key
   *  as the client makes it from the row's values. Null for an empty reference; a column naming no single row is refused. */
  tableRefTarget: (tableId: number, row: Step[], column: string) => invoke<{ target: LabelTarget; key: number } | null>("table_ref_target", { tableId, row, column }),
  /** The first row of the table that `key` of `target` names: its list and its place there. Null: no such row here. */
  tableRowNamed: (tableId: number, target: LabelTarget, key: number) => invoke<{ list: string; row: number } | null>("table_row_named", { tableId, target, key }),
  /** What the quest in row `row` of NpcQuest's quests is tied to, as the table is now: read only. */
  tableQuestLinks: (tableId: number, row: number) => invoke<QuestLinks>("table_quest_links", { tableId, row }),
  /** Reads the names an old client's table showed without (`GridView.namesLate`); `readNames` asks. */
  tableReadNames: (tableId: number) => invoke<void>("table_read_names", { tableId }),
  tableFileNames: (tableId: number, target: LabelTarget, query: string, category?: number) => invoke<FileHit[]>("table_file_names", { tableId, target, query, category }),
  /** Adds a file name to a character table (one undo step); the number is its row. */
  tableAddFileName: (tableId: number, target: LabelTarget, name: string) => invoke<[TableState, number]>("table_add_file_name", { tableId, target, name }),
  textureOpen: (archiveId: number, entry: number) => invoke<TextureInfo>("texture_open", { archiveId, entry }),
  textureInfo: (textureId: number) => invoke<TextureInfo>("texture_info", { textureId }),
  /** A client's texture as a small picture: four little-endian u32s (the level's width and height, the texture's
   *  own), then that level's RGBA. `least`: the longer side wanted, in pixels. Opens and keeps nothing. */
  texturePeek: (archiveId: number, entry: number, least: number) => invoke<ArrayBuffer>("texture_peek", { archiveId, entry, least }),
  textureLevel: async (textureId: number, replacement: boolean, level: number) =>
    new Uint8ClampedArray(await invoke<ArrayBuffer>("texture_level", { textureId, replacement, level })),
  textureClearReplacement: (textureId: number) => invoke<TextureInfo>("texture_clear_replacement", { textureId }),
  /** `part`: only that rectangle of the level (x, y, width, height in its pixels), which must lie inside it.
   *  `shown`: the channels as the page shows them (red, green, blue, alpha); null exports the level's own pixels. */
  textureExport: (textureId: number, replacement: boolean, level: number, file: string, part: [number, number, number, number] | null = null, shown: [boolean, boolean, boolean, boolean] | null = null) =>
    invoke<number>("texture_export", { textureId, replacement, level, part, shown, file }),
  textureClose: (textureId: number) => invoke<void>("texture_close", { textureId }),

  soundOpen: (archiveId: number, entry: number) => invoke<SoundInfo>("sound_open", { archiveId, entry }),
  soundInfo: (soundId: number) => invoke<SoundInfo>("sound_info", { soundId }),
  soundAudio: async (soundId: number, replacement: boolean) =>
    new Uint8Array(await invoke<ArrayBuffer>("sound_audio", { soundId, replacement })),
  soundClearReplacement: (soundId: number) => invoke<SoundInfo>("sound_clear_replacement", { soundId }),
  soundExport: (soundId: number, replacement: boolean, format: "payload" | "wav", file: string) =>
    invoke<number>("sound_export", { soundId, replacement, format, file }),
  soundClose: (soundId: number) => invoke<void>("sound_close", { soundId }),

  /** Every mesh in mesh order, a 3DE's at `clock` (in keyframe units). */
  modelFrame: async (modelId: number, clock: number | null) => {
    const buf = await invoke<ArrayBuffer>("model_frame", { modelId, clock });
    const count = new Uint32Array(buf, 0, 1)[0]!;
    const out: MeshBuffers[] = [];
    let at = 4;
    for (let i = 0; i < count; i++) {
      const len = new DataView(buf, at, 4).getUint32(0, true);
      out.push(parseMesh(buf.slice(at + 4, at + 4 + len)));
      at += 4 + len;
    }
    return out;
  },
  modelTexture: async (modelId: number, slot: number) => {
    const buf = await invoke<ArrayBuffer>("model_texture", { modelId, slot });
    const head = new Uint32Array(buf, 0, 3);
    return { width: head[0]!, height: head[1]!, alpha: head[2] === 1, rgba: new Uint8ClampedArray(buf.slice(12)) };
  },
  modelPose: async (modelId: number, seconds: number) => {
    const buf = await invoke<ArrayBuffer>("model_pose", { modelId, seconds });
    const n = new Uint32Array(buf, 0, 1)[0]!;
    return { parents: new Int32Array(buf.slice(4, 4 + n * 4)), positions: new Float32Array(buf.slice(4 + n * 4, 4 + n * 16)) };
  },
  modelClose: (modelId: number) => invoke<void>("model_close", { modelId }),

  saveFile: (title: string, fileName: string, extensions: string[] = [], filterName?: string) =>
    invoke<string | null>("dialog_save_file", { title, fileName, extensions, filterName: filterName ?? null }),
  pickFolder: (title: string) => invoke<string | null>("dialog_pick_folder", { title }),
  pickFile: (title: string, extensions: string[] = [], filterName?: string) =>
    invoke<string | null>("dialog_pick_file", { title, extensions, filterName: filterName ?? null }),
  pickFiles: (title: string, extensions: string[] = []) => invoke<string[]>("dialog_pick_files", { title, extensions }),
  logsRecent: () => invoke<LogRecord[]>("logs_recent"),

  /** `x`, `z`: the studio camera's look point, where the tool settles the map. */
  /** `file`: the old-client page's world file, whose own client and map are opened. */
  gameViewStart: (map: number, revision: number, x: number, z: number, file?: GameViewFile, edits?: GameViewEdits) => invoke<GameViewInfo>("game_view_start", { map, revision, x, z, file: file ?? null, edits: edits ?? null }),
  /** The map the game view draws for a world file, or a refusal in words (Game greyed with them). */
  gameViewFile: (archiveId: number, entry: number) => invoke<GameViewFileView>("game_view_file", { archiveId, entry }),
  gameViewEdits: (reload: GameViewReload) => invoke<void>("game_view_edits", reload),
  gameViewPlace: (rect: GameViewRect) => invoke<void>("game_view_place", { rect }),
  gameViewCamera: (eye: [number, number, number], target: [number, number, number]) => invoke<void>("game_view_camera", { eye, target }),
  gameViewLook: (look: GameViewLook) => invoke<void>("game_view_look", { look }),
  gameViewPick: (x: number, y: number) => invoke<GameViewHit | null>("game_view_pick", { x, y }),
  gameViewSave: (path: string) => invoke<void>("game_view_save", { path }),
  gameViewStop: () => invoke<void>("game_view_stop"),
  gameViewBackdrop: (on: boolean) => invoke<void>("game_view_backdrop", { on }),
  gameViewInfo: () => invoke<GameViewInfo>("game_view_info"),
};

export const events = {
  /** Log records arrive in batches (at most one every 100 ms; a burst's quiet lines are counted, not all sent). */
  onLogs: (cb: (records: LogRecord[]) => void): Promise<UnlistenFn> =>
    listen<LogRecord[]>("log-events", (e) => cb(e.payload)),
  onJobProgress: (cb: (p: JobProgress) => void): Promise<UnlistenFn> =>
    listen<JobProgress>("job-progress", (e) => cb(e.payload)),
  onJobFinished: (cb: (p: JobFinished) => void): Promise<UnlistenFn> =>
    listen<JobFinished>("job-finished", (e) => cb(e.payload)),
  onGameViewState: (cb: (s: GameViewState) => void): Promise<UnlistenFn> =>
    listen<GameViewState>("game-view-state", (e) => cb(e.payload)),
};
