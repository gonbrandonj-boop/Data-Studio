//! The character tables: which mesh, texture and clips a model number stands for. Body parts (`MLT_`,
//! `Character\<race>\<body>_<part>`), weapons and shields (`ITM_`, `Item\NN`), a body's actions (`ALT_`) and the model
//! catalogs of monsters, NPCs, mounts and wings (`MON_`). Their rules, the names their rows go by, and what a row draws.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use super::icons::item_category;
use super::item_types::base_item_type;
use super::labels::{Formula, Label, LabelSource, Target};
use super::looks::{Body, ItemLook, PARTS, entity_glb, item_look, kept_slot};
use super::models::{bytes, int, name_bytes, normalize_item_type, tables};
use super::path::Step;
use super::rules::FieldKind::{CodePageText, Fixed, FloatBits, Variable};
use super::rules::{FieldRule, Identity, RootRules, RowRule, f, name_at, r};
use super::session::Issue;
use super::text::{CodePage, show_codepage};
use super::{TableDocument, labels};
use crate::error::Result;
use crate::fb::{Schema, Table};

// ---- the rules ----------------------------------------------------------------------------------------------------

const fn rows(
    field: &'static str,
    referenced_by: &'static str,
    label: Option<labels::LabelRule>,
) -> RowRule {
    RowRule {
        field,
        identity: Identity::Position,
        referenced_by,
        inner: None,
        label,
        names: None,
    }
}

const FILE_NAME: FieldRule = f(
    "Name",
    "bytes",
    CodePageText,
    "a file name without a folder, at most 256 bytes",
);
const MESHES: RowRule = rows(
    "meshes",
    "the mesh column of the entries",
    name_at(&["bytes"]),
);
const TEXTURES: RowRule = rows(
    "textures",
    "the texture column of the entries",
    name_at(&["bytes"]),
);
const MAPPING_REFS: &[labels::RefRule] = &[
    r(
        "MappingEntry",
        &["mesh"],
        Target::MeshFile,
        Formula::FileIndex,
    ),
    r(
        "MappingEntry",
        &["texture"],
        Target::TextureFile,
        Formula::FileIndex,
    ),
];
const LISTS: [FieldRule; 3] = [
    f("Mapping", "entries", Variable, ""),
    f("Mapping", "meshes", Variable, ""),
    f("Mapping", "textures", Variable, ""),
];
const MESH: FieldRule = f(
    "MappingEntry",
    "mesh",
    Variable,
    "a row of the meshes; -1 draws nothing",
);
const TEXTURE: FieldRule = f(
    "MappingEntry",
    "texture",
    Variable,
    "a row of the textures; -1 draws white",
);

/// The rules of the character tables.
pub const CHAR_ROOTS: &[RootRules] = &[
    RootRules {
        schema_id: "MLT_",
        rows: &[
            rows(
                "entries",
                "the model number of armour, a costume's part, a face or a hair",
                None,
            ),
            MESHES,
            TEXTURES,
        ],
        refs: MAPPING_REFS,
        fields: &[
            LISTS[0],
            LISTS[1],
            LISTS[2],
            MESH,
            TEXTURE,
            f(
                "MappingEntry",
                "alpha",
                Variable,
                "0 to 2: how the texture's alpha is drawn",
            ),
            f(
                "MappingEntry",
                "effect",
                Variable,
                "weapons only: a body part does not read it",
            ),
            FILE_NAME,
        ],
        recipes: &[],
        notes: &["A row's number is the model number: rows are added at the end."],
        semantic: Some(issues),
    },
    RootRules {
        schema_id: "ITM_",
        rows: &[
            rows("entries", "the model number of weapons and shields", None),
            MESHES,
            TEXTURES,
        ],
        refs: MAPPING_REFS,
        fields: &[
            LISTS[0],
            LISTS[1],
            LISTS[2],
            MESH,
            TEXTURE,
            f("MappingEntry", "trail_color", Variable, "0xRRGGBB"),
            FILE_NAME,
        ],
        recipes: &[],
        notes: &["A row's number is the model number: rows are added at the end."],
        semantic: Some(issues),
    },
    RootRules {
        schema_id: "ALT_",
        rows: &[rows(
            "actions",
            "action numbers in the game's code; row 0 is the idle",
            name_at(&["clip"]),
        )],
        refs: &[r(
            "ActionEntry",
            &["end_mode", "next"],
            Target::Action,
            Formula::NextAction,
        )],
        fields: &[
            f("ActionTable", "actions", Variable, "at most 4096"),
            f(
                "ActionEntry",
                "clip",
                CodePageText,
                "a .ani or .glb file; empty for an action the body does not have",
            ),
            f(
                "ActionEntry",
                "end_mode",
                Variable,
                "at the clip's end: 0 holds, 1 starts again, 2 goes to next",
            ),
            f(
                "ActionEntry",
                "trail_start",
                Variable,
                "the weapon trail shows between these frames",
            ),
            f(
                "ActionEntry",
                "trail_end",
                Variable,
                "the weapon trail shows between these frames",
            ),
        ],
        recipes: &[],
        notes: &["A row's number is the action number: rows are added at the end."],
        semantic: Some(issues),
    },
    RootRules {
        schema_id: "MON_",
        rows: &[rows(
            "records",
            "the model number of monsters, NPCs, mounts or wings",
            name_at(&["parts", "0", "mesh"]),
        )],
        refs: &[],
        fields: &[
            f("ModelCatalog", "records", Variable, ""),
            f(
                "ModelRecord",
                "raw_render_byte",
                Variable,
                "255 or 0 draws solid, less is see-through; a wing needs 255",
            ),
            f(
                "ModelRecord",
                "raw_parameter",
                FloatBits(10_000),
                "the height of the name over the model, 0 to 10000",
            ),
            f(
                "ModelRecord",
                "animations",
                Fixed(9),
                "walk, run, attacks 2 to 4, death, idle, hit, idle fidget; LOAD or empty is none",
            ),
            f(
                "ModelRecord",
                "sounds",
                Fixed(8),
                "four sounds, then four effect files",
            ),
            f("ModelRecord", "parts", Variable, "1 to 10"),
            f(
                "ModelRecord",
                "events",
                Variable,
                "effects that stay on a bone",
            ),
            f(
                "ModelRecord",
                "extended_reference",
                CodePageText,
                "a fifth effect file",
            ),
            f(
                "ModelPart",
                "mesh",
                CodePageText,
                "a file of the folder's 3DC (or GLB)",
            ),
            f(
                "ModelPart",
                "texture",
                CodePageText,
                "a file of the folder's DDS",
            ),
            FILE_NAME,
        ],
        recipes: &[],
        notes: &["A row's number is the model number: rows are added at the end."],
        semantic: Some(issues),
    },
];

// ---- what the game refuses ----------------------------------------------------------------------------------------

/// `Reader::Name`: the original files' own rule for a file name.
pub fn bad_name(name: &[u8]) -> Option<&'static str> {
    if name.len() > 256 {
        Some("is longer than 256 bytes")
    } else if name.iter().any(|&b| b < 32 || b == 127) {
        Some("has a control character")
    } else if name.iter().any(|b| b"\\/:".contains(b)) || matches!(name, b"." | b"..") {
        Some("must be a file name without a folder")
    } else {
        None
    }
}

struct Check<'a> {
    schema: &'a Schema,
    out: Vec<Issue>,
}

impl Check<'_> {
    fn error(&mut self, list: &str, row: usize, message: String) {
        self.out.push(Issue {
            severity: "error",
            message,
            path: vec![Step::Field(list.to_owned()), Step::Index(row)],
        });
    }

    fn name(&mut self, list: &str, row: usize, t: &Table, field: &str) -> Result<()> {
        let name = bytes(self.schema, t, field)?;
        if let Some(why) = bad_name(name) {
            let shown = String::from_utf8_lossy(name).into_owned();
            self.error(list, row, format!("{list} {row}: \"{shown}\" {why}"));
        }
        Ok(())
    }

    fn mapping(&mut self, root: &Table, body: bool) -> Result<()> {
        let schema = self.schema;
        let mut lens = [0; 2];
        for (list, len) in ["meshes", "textures"].into_iter().zip(&mut lens) {
            let names = tables(schema, root, list)?;
            *len = names.len();
            for (i, name) in names.iter().enumerate() {
                self.name(list, i, name, "bytes")?;
            }
        }
        for (i, entry) in tables(schema, root, "entries")?.iter().enumerate() {
            for (field, len) in ["mesh", "texture"].into_iter().zip(lens) {
                let at = int(schema, entry, field)?;
                // The original files' rule.
                if at < -1 || usize::try_from(at).is_ok_and(|at| at >= len) {
                    let message = format!(
                        "entries {i}: {field} {at} is not in the file ({len} names, -1 for none)"
                    );
                    self.error("entries", i, message);
                }
            }
            let alpha = int(schema, entry, "alpha")?;
            if body && alpha > 2 {
                self.error(
                    "entries",
                    i,
                    format!("entries {i}: alpha {alpha} is not 0 to 2"),
                );
            }
        }
        Ok(())
    }

    fn actions(&mut self, root: &Table) -> Result<()> {
        let schema = self.schema;
        let actions = tables(schema, root, "actions")?;
        if actions.len() > 4096 {
            let message = format!("{} actions; the game takes at most 4096", actions.len());
            self.error("actions", 4096, message);
        }
        for (i, action) in actions.iter().enumerate() {
            self.name("actions", i, action, "clip")?;
            let clip = bytes(schema, action, "clip")?;
            if clip.is_empty() {
                continue;
            }
            let (mode, next) = (
                int(schema, action, "end_mode")?,
                int(schema, action, "next")?,
            );
            let lower = clip.to_ascii_lowercase();
            if !lower.ends_with(b".ani") && !lower.ends_with(b".glb") {
                self.error(
                    "actions",
                    i,
                    format!("actions {i}: the clip is no .ani or .glb file"),
                );
            } else if mode > 2 {
                self.error(
                    "actions",
                    i,
                    format!("actions {i}: end mode {mode} is not 0 to 2"),
                );
            } else if mode == 2 && usize::try_from(next).map_or(true, |n| n >= actions.len()) {
                self.error(
                    "actions",
                    i,
                    format!("actions {i}: there is no action {next} to go to"),
                );
            }
        }
        Ok(())
    }

    /// `path`: the catalog's, whose folder says which clips its loader keeps.
    fn catalog(&mut self, root: &Table, path: &str) -> Result<()> {
        let schema = self.schema;
        let folder = path.rsplit_once('\\').map_or("", |(folder, _)| folder);
        for (i, record) in tables(schema, root, "records")?.iter().enumerate() {
            for list in ["animations", "sounds"] {
                for name in tables(schema, record, list)? {
                    self.name("records", i, name, "bytes")?;
                }
            }
            self.name("records", i, record, "extended_reference")?;
            let parts = tables(schema, record, "parts")?;
            let (mut clips, mut meshes) = (Vec::new(), Vec::new());
            for part in parts {
                self.name("records", i, part, "mesh")?;
                self.name("records", i, part, "texture")?;
                meshes.push(name_bytes(schema, part, "mesh")?);
            }
            for (slot, clip) in tables(schema, record, "animations")?.iter().enumerate() {
                if kept_slot(false, folder, slot) {
                    clips.push(name_bytes(schema, clip, "bytes")?);
                }
            }
            // The file loads, and the game draws nothing for the row: no reason to block a save.
            if let Err(why) = entity_glb(&clips, &meshes) {
                self.out.push(Issue {
                    severity: "warning",
                    message: format!("records {i}: the model {why}, so the game draws nothing"),
                    path: vec![Step::Field("records".to_owned()), Step::Index(i)],
                });
            }
            let height = f32::from_bits(int(schema, record, "raw_parameter")? as u32);
            if !(0.0..=10000.0).contains(&height) {
                self.out.push(Issue {
                    severity: "warning",
                    message: format!(
                        "records {i}: the game refuses a name height of {height}; it is 0 to 10000"
                    ),
                    path: vec![Step::Field("records".to_owned()), Step::Index(i)],
                });
            }
            if parts.len() > 10 {
                let message = format!("records {i}: {} parts; at most 10", parts.len());
                self.error("records", i, message);
            }
        }
        Ok(())
    }
}

/// What the game refuses in a character table, or refused in the original file it was made from.
fn issues(doc: &TableDocument, path: Option<&str>) -> Vec<Issue> {
    let mut check = Check {
        schema: &doc.schema,
        out: Vec::new(),
    };
    let done = match &doc.schema_id {
        b"MLT_" => check.mapping(&doc.root, true),
        b"ITM_" => check.mapping(&doc.root, false),
        b"ALT_" => check.actions(&doc.root),
        _ => check.catalog(&doc.root, path.unwrap_or_default()),
    };
    if let Err(e) = done {
        check.out.push(Issue {
            severity: "error",
            message: format!("the table could not be checked: {e}"),
            path: Vec::new(),
        });
    }
    check.out
}

// ---- which file it is ---------------------------------------------------------------------------------------------

/// What a character table's pack path says its rows are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharFile {
    /// A part of the bodies that use the file; `part` is its place in [`PARTS`], or [`HAIR`].
    Part {
        body: Body,
        part: usize,
    },
    /// `Item\NN`: the weapons or shields of category NN.
    Item(u8),
    /// A model catalog.
    Monsters,
    Npcs,
    Wings,
    /// The mounts of riders of this race.
    Mounts(u8),
    /// A strip or Episode 8 wing catalog, or a file the game does not name.
    Other,
}

/// The hair's table, which no item uses.
pub const HAIR: usize = PARTS.len();

/// A pack path without its extension, in one case: the same file under another extension has the same stem.
pub fn stem(path: &str) -> String {
    let path = path.replace('/', "\\").to_ascii_lowercase();
    match path.rsplit_once('.') {
        Some((stem, ext)) if !ext.contains('\\') => stem.to_owned(),
        _ => path,
    }
}

/// Every body the game has, in the order the picker shows them.
fn bodies() -> impl Iterator<Item = Body> {
    (0..4)
        .flat_map(|race| (0..2).flat_map(move |sex| (0..6).map(move |job| Body { race, job, sex })))
}

impl CharFile {
    pub fn of(path: &str) -> Self {
        let path = stem(path);
        match path.as_str() {
            r"monster\monster" => return Self::Monsters,
            r"npc\npc" => return Self::Npcs,
            r"character\wing\wing" => return Self::Wings,
            _ => {}
        }
        if let Some(category) = path.strip_prefix(r"item\").and_then(|n| n.parse().ok()) {
            return Self::Item(category);
        }
        let mounts = (0..4).find(|&race| {
            let body = Body {
                race,
                job: 0,
                sex: 0,
            };
            body.vehicle_catalog().is_ok_and(|c| stem(c) == path)
        });
        if let Some(race) = mounts {
            return Self::Mounts(race);
        }
        let parts = || PARTS.iter().chain(&["hair"]).enumerate();
        bodies()
            .find_map(|body| {
                let (folder, name) = body.profile().ok()?;
                let start = format!(r"character\{folder}\{name}_").to_ascii_lowercase();
                let rest = path.strip_prefix(&start)?;
                let (part, _) = parts().find(|(_, part)| **part == rest)?;
                Some(Self::Part { body, part })
            })
            .unwrap_or(Self::Other)
    }
}

/// What row `row` of a character table draws, and on which body: `None` for a list without models and for `Item\NN`,
/// whose rows name their files themselves ([`super::models::item_model_assets`]). `own`: the file's archive and entry.
pub fn char_row_look(
    schema_id: &str,
    path: &str,
    own: (u64, usize),
    list: &[Step],
    row: usize,
) -> Option<(ItemLook, Body)> {
    let [Step::Field(field)] = list else {
        return None;
    };
    match (schema_id, field.as_str(), CharFile::of(path)) {
        ("MON_", "records", _) => Some((
            ItemLook::Record {
                archive_id: own.0,
                entry: own.1,
                model: row,
            },
            Body::default(),
        )),
        ("MLT_", "entries", CharFile::Part { body, part }) => Some((
            if part == HAIR {
                ItemLook::Hair { model: row }
            } else {
                ItemLook::Armour { part, model: row }
            },
            body,
        )),
        _ => None,
    }
}

/// What the game asks of a catalog's record beyond what every catalog needs (`looks::entity_files`): the record is shown
/// all the same, with this said.
pub fn record_note(
    file: CharFile,
    schema: &Schema,
    root: &Table,
    record: usize,
) -> Result<Option<&'static str>> {
    let Some(record) = tables(schema, root, "records")?.get(record) else {
        return Ok(None);
    };
    Ok(match file {
        CharFile::Monsters => {
            let mut moves = 0;
            for clip in tables(schema, record, "animations")?.iter().take(2) {
                moves += usize::from(!matches!(bytes(schema, clip, "bytes")?, b"" | b"LOAD"));
            }
            (moves < 2).then_some(
                "The game draws this for pets only: a monster needs a walk and a run clip.",
            )
        }
        CharFile::Wings if int(schema, record, "raw_render_byte")? != 255 => {
            Some("The game draws no wing with this record: its opacity must be 255.")
        }
        _ => None,
    })
}

// ---- the names of its rows ----------------------------------------------------------------------------------------

/// What decides which model row an item draws, and on whom.
#[derive(Debug, Clone, Copy)]
pub struct ItemUse {
    pub key: u64,
    /// The one it behaves as ([`base_item_type`]).
    item_type: u8,
    model: i64,
    family: u8,
    jobs: [bool; 6],
    special: u8,
}

/// Every item's [`ItemUse`], in row order; empty for a layout without the fields.
pub fn item_uses(doc: &TableDocument) -> Vec<ItemUse> {
    let schema = &doc.schema;
    let byte = |t: &Table, name| -> Result<u8> {
        Ok(u8::try_from(int(schema, t, name)?).unwrap_or(u8::MAX))
    };
    let read = || -> Result<Vec<ItemUse>> {
        tables(schema, &doc.root, "items")?
            .iter()
            .map(|t| {
                let key = int(schema, t, "key")?.unsigned_abs();
                let jobs = bytes(schema, t, "jobs")?;
                let own = u8::try_from(key >> 8).unwrap_or(0);
                let item_type = base_item_type(schema, own);
                let model = match item_category(u32::from(item_type)) {
                    // A mount's is in its fixed record.
                    42 | 125 => {
                        match item_look(schema, own, 0, bytes(schema, t, "fixed_record")?) {
                            Ok(ItemLook::Mount { model }) => i64::try_from(model).unwrap_or(-1),
                            _ => -1,
                        }
                    }
                    _ => int(schema, t, "model")?,
                };
                Ok(ItemUse {
                    key,
                    item_type,
                    model,
                    family: byte(t, "family")?,
                    jobs: std::array::from_fn(|i| jobs.get(i).is_some_and(|j| *j != 0)),
                    special: byte(t, "special")?,
                })
            })
            .collect()
    };
    read().unwrap_or_default()
}

impl ItemUse {
    /// Whether a body with the part lists of `body` may wear it.
    fn worn_by(&self, body: Body) -> bool {
        bodies().any(|b| {
            b.profile() == body.profile() && b.may_wear(self.family, &self.jobs, self.special)
        })
    }

    /// The costume it is.
    pub fn is_costume(&self) -> Option<usize> {
        let costume = matches!(item_category(u32::from(self.item_type)), 150 | 151);
        costume.then(|| usize::try_from(self.model).ok()).flatten()
    }

    /// The costume it is on `body`.
    pub fn costume(&self, body: Body) -> Option<usize> {
        self.is_costume().filter(|_| self.worn_by(body))
    }

    /// Whether the item is drawn from `file`: its type's table, or its slot's on a body that may wear it.
    fn drawn_from(&self, file: CharFile) -> bool {
        match file {
            CharFile::Item(category) => normalize_item_type(self.item_type) == Some(category),
            CharFile::Part { body, part } => {
                let slot = match item_category(u32::from(self.item_type)) {
                    17 | 32 => 0,
                    20 | 35 => 1,
                    18 | 33 => 2,
                    21 | 36 => 3,
                    16 | 31 => 5,
                    _ => return false,
                };
                slot == part && self.worn_by(body)
            }
            CharFile::Mounts(race) => {
                matches!(item_category(u32::from(self.item_type)), 42 | 125)
                    && bodies().any(|b| {
                        b.race == race && b.may_wear(self.family, &self.jobs, self.special)
                    })
            }
            _ => false,
        }
    }
}

/// The model rows of `file` the items use: each row's item keys.
pub fn item_rows(file: CharFile, items: &[ItemUse]) -> impl Iterator<Item = (usize, u64)> {
    items
        .iter()
        .filter(move |i| i.drawn_from(file))
        .filter_map(|i| Some((usize::try_from(i.model).ok()?, i.key)))
}

/// The label source of a character table: the file names its own rows hold, and who uses each model.
#[derive(Debug, Default)]
pub struct FileNames {
    meshes: Vec<String>,
    textures: Vec<String>,
    actions: Vec<String>,
    /// The main list's rows, by what uses them.
    used_by: Vec<Vec<String>>,
}

/// A row name lists this many users, then counts the rest.
const USERS: usize = 3;

impl FileNames {
    /// `users`: a model row and the name of one thing that uses it.
    pub fn new(
        doc: &TableDocument,
        page: CodePage,
        users: impl IntoIterator<Item = (usize, String)>,
    ) -> Self {
        let names = |list: &str, field: &str| -> Vec<String> {
            tables(&doc.schema, &doc.root, list)
                .unwrap_or_default()
                .iter()
                .map(|t| show_codepage(bytes(&doc.schema, t, field).unwrap_or_default(), page))
                .collect()
        };
        let mut out = match &doc.schema_id {
            b"MLT_" | b"ITM_" => Self {
                meshes: names("meshes", "bytes"),
                textures: names("textures", "bytes"),
                ..Self::default()
            },
            b"ALT_" => Self {
                actions: names("actions", "clip"),
                ..Self::default()
            },
            _ => Self::default(),
        };
        for (row, name) in users {
            // A model number is at most two bytes in the tables that use it.
            if row > usize::from(u16::MAX) || name.is_empty() {
                continue;
            }
            if out.used_by.len() <= row {
                out.used_by.resize(row + 1, Vec::new());
            }
            if !out.used_by[row].contains(&name) {
                out.used_by[row].push(name);
            }
        }
        out
    }

    fn list(&self, target: Target) -> Option<&[String]> {
        match target {
            Target::MeshFile => Some(&self.meshes),
            Target::TextureFile => Some(&self.textures),
            Target::Action => Some(&self.actions),
            _ => None,
        }
    }

    /// The rows of `target` whose name holds `query` (case aside), the ones that start with it first.
    pub fn find(&self, target: Target, query: &str, limit: usize) -> Vec<(usize, String)> {
        let query = query.trim().to_lowercase();
        let mut found: Vec<(bool, usize, &String)> = self
            .list(target)
            .unwrap_or_default()
            .iter()
            .enumerate()
            .filter_map(|(i, name)| {
                let at = name.to_lowercase().find(&query)?;
                (!name.is_empty()).then_some((at != 0, i, name))
            })
            .collect();
        found.sort();
        found
            .into_iter()
            .take(limit)
            .map(|(_, i, name)| (i, name.clone()))
            .collect()
    }
}

impl LabelSource for FileNames {
    fn label(&self, target: Target, key: u64) -> Option<Label> {
        let name = self.list(target)?.get(usize::try_from(key).ok()?)?;
        Some(Label {
            name: name.clone(),
            server: None,
            note: None,
        })
    }

    fn covers(&self, target: Target) -> bool {
        self.list(target).is_some()
    }

    fn row_name(&self, list: &str, row: usize) -> Option<String> {
        if !matches!(list, "entries" | "records") {
            return None;
        }
        let users = self.used_by.get(row).filter(|u| !u.is_empty())?;
        let shown = users[..users.len().min(USERS)].join(", ");
        Some(match users.len().saturating_sub(USERS) {
            0 => shown,
            more => format!("{shown} +{more} more"),
        })
    }

    fn cache_key(&self) -> Option<u64> {
        let mut hash = DefaultHasher::new();
        (&self.meshes, &self.textures, &self.actions, &self.used_by).hash(&mut hash);
        Some(hash.finish())
    }
}
