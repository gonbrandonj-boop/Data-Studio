//! A client's files by what a map or a creature names them as: its maps, dungeon files, models, textures, effects and
//! sounds, each kind in the folder the game reads it from. One index is made from the client's entry names; it holds
//! which folders the client really has (how it spells them, and whether they stand under a root `data`), finds a file
//! by its kind and its name there in any case, and lists the file names that stand in more than one folder.
//!
//! A name is looked for in its own kind's folder only: a texture of the same name in another folder is never the
//! terrain texture a map names. Nothing here reads a file's bytes or writes.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use super::ClientArchive;
use crate::file_name::{basename, decode_ansi, fold};

/// The root folder some clients keep every file under (Episode 8's index names `data\World\1.wld`).
const ROOT: &[u8] = b"DATA\\";

/// A kind of file with a folder of its own below the client's data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    /// The maps' own files, `World\<n>.wld` and what stands beside them: the folder's own files, none of a folder
    /// below it.
    World,
    /// Dungeon layouts and pieces (the seventh placement list's folder).
    Dungeon,
    /// The fields' folders, `World\Field\<n>`.
    Field,
    Building,
    Shape,
    Tree,
    Grass,
    /// Animated models, `.VANI` (the fifth and sixth placement lists' folder).
    MovingModel,
    /// The motions of moving buildings, `.MANI`.
    MovingBuilding,
    /// `Entity\Object` models (ladders).
    Object,
    /// The textures a scene model names.
    EntityTexture,
    /// Water layouts and their frames.
    Water,
    /// The detail textures a field's terrain layers name.
    TerrainDetail,
    /// Effect files, their meshes (`Effect\3DE`) and textures (`Effect\DDS`).
    Effect,
    Character,
    Monster,
    Npc,
    /// Sky domes and cloud sheets.
    Sky,
    /// Sounds, but those of [`Category::Music`] and [`Category::SoundBack`].
    Sound,
    /// Music. The clients at hand keep the files of their maps' music names (`bgm_*.wav`) in `Sound\Music`; the
    /// game's own sound loader is not known.
    Music,
    /// The clients' `Sound\Back` folder: the clients at hand keep the files of their maps' sound names in it. The
    /// game's own sound loader is not known.
    SoundBack,
}

impl Category {
    /// Every category, in the order a summary lists them.
    pub const ALL: [Category; 21] = [
        Category::World,
        Category::Dungeon,
        Category::Field,
        Category::Building,
        Category::Shape,
        Category::Tree,
        Category::Grass,
        Category::MovingModel,
        Category::MovingBuilding,
        Category::Object,
        Category::EntityTexture,
        Category::Water,
        Category::TerrainDetail,
        Category::Effect,
        Category::Character,
        Category::Monster,
        Category::Npc,
        Category::Sky,
        Category::Sound,
        Category::Music,
        Category::SoundBack,
    ];

    /// The folder below the client's data the category's files are read from, as the studio's readers spell it. A
    /// client may spell it in another case, or under a root `data`: [`AssetIndex::spellings`] says how.
    pub const fn folder(self) -> &'static str {
        match self {
            Category::World => "World",
            Category::Dungeon => "World\\Dungeon",
            Category::Field => "World\\Field",
            Category::Building => "Entity\\Building",
            Category::Shape => "Entity\\Shape",
            Category::Tree => "Entity\\Tree",
            Category::Grass => "Entity\\Grass",
            Category::MovingModel => "Entity\\VAni",
            Category::MovingBuilding => "Entity\\MAni",
            Category::Object => "Entity\\Object",
            Category::EntityTexture => "Entity\\Texture",
            Category::Water => "Entity\\Water",
            Category::TerrainDetail => "Terrain\\Detail",
            Category::Effect => "Effect",
            Category::Character => "Character",
            Category::Monster => "Monster",
            Category::Npc => "Npc",
            Category::Sky => "Sky",
            Category::Sound => "Sound",
            Category::Music => "Sound\\Music",
            Category::SoundBack => "Sound\\Back",
        }
    }

    /// Whether the files of the folders below the category's own are the category's too. Only [`Category::World`]
    /// takes none of them: what stands below `World` is a dungeon's, a field's or no map's own file.
    pub const fn nested(self) -> bool {
        !matches!(self, Category::World)
    }

    fn at(self) -> usize {
        self as usize
    }

    /// The category of the file `below` (its path below the client's data, folded): the one with the longest folder
    /// the file stands in, so `SOUND\BACK\A.WAV` is music and `WORLD\DUNGEON\A.DG` a dungeon file.
    fn of(below: &[u8]) -> Option<Category> {
        Category::ALL
            .into_iter()
            .filter(|c| c.holds(below))
            .max_by_key(|c| c.folder().len())
    }

    /// Whether the file `below` (folded) stands in the category's folder, or in one below it for a nested category.
    fn holds(self, below: &[u8]) -> bool {
        let folder = fold(self.folder().as_bytes());
        let Some(rest) = below.strip_prefix(folder.as_slice()) else {
            return false;
        };
        match rest.strip_prefix(b"\\") {
            Some(name) => !name.is_empty() && (self.nested() || !name.contains(&b'\\')),
            None => false,
        }
    }
}

/// A file name that stands in more than one folder of the client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Duplicate {
    /// The name as its first file spells it.
    pub name: Vec<u8>,
    /// Each file with that name (any case): its entry and its full name, in the client's order.
    pub files: Vec<(usize, Vec<u8>)>,
}

/// What the index holds of one category.
#[derive(Debug, Clone, Default)]
struct Held {
    /// The category's files, in the client's order.
    entries: Vec<usize>,
    /// Each spelling of the category's folder the client has (with a root `data` when its files stand under one), and
    /// the files spelled so.
    spellings: BTreeMap<Vec<u8>, usize>,
}

/// One client's files by category. Made once from the client's entry names; a client whose files change is indexed
/// again.
#[derive(Debug, Clone, Default)]
pub struct AssetIndex {
    /// By a file's path below the client's data, folded: its entry.
    paths: HashMap<Vec<u8>, usize>,
    /// What each category holds, in [`Category::ALL`]'s order.
    held: Vec<Held>,
    /// By a file's last name, folded: every file named so, in the client's order.
    names: HashMap<Vec<u8>, Vec<usize>>,
    duplicates: Vec<Duplicate>,
    files: usize,
}

/// `name` as its root (`data\` as the client spells it, or nothing) and its path below it.
fn split_root(name: &[u8]) -> (&[u8], &[u8]) {
    let under = name.len() > ROOT.len() && name[..ROOT.len()].eq_ignore_ascii_case(ROOT);
    name.split_at(if under { ROOT.len() } else { 0 })
}

/// The folder part of `name`, folded: empty for a name with no folder.
fn folder_key(name: &[u8]) -> Vec<u8> {
    fold(&name[..name.len() - basename(name).len()])
}

impl AssetIndex {
    /// The index of the files `names`: each file's entry and its full name (Windows ANSI, parts split by `\`), in the
    /// client's order. A name given twice is its later file, the one the game reads.
    pub fn of<'a>(names: impl IntoIterator<Item = (usize, &'a [u8])>) -> Self {
        let mut index = Self {
            held: vec![Held::default(); Category::ALL.len()],
            ..Self::default()
        };
        // Whether a path's entry stands outside a root `data`: that one is found first, as every lookup of the studio
        // asks for the plain path before the one under `data`.
        let mut plain: HashMap<Vec<u8>, bool> = HashMap::new();
        let mut by_name: HashMap<Vec<u8>, Vec<(usize, &'a [u8])>> = HashMap::new();
        let mut order: Vec<Vec<u8>> = Vec::new();
        for (entry, name) in names {
            index.files += 1;
            let (root, below) = split_root(name);
            let key = fold(below);
            if let Some(category) = Category::of(&key) {
                let held = &mut index.held[category.at()];
                held.entries.push(entry);
                let spelled = &name[..root.len() + category.folder().len()];
                *held.spellings.entry(spelled.to_vec()).or_default() += 1;
            }
            let is_plain = root.is_empty();
            if is_plain || !plain.get(&key).copied().unwrap_or(false) {
                plain.insert(key.clone(), is_plain);
                index.paths.insert(key, entry);
            }
            let last = fold(basename(name));
            let same = by_name.entry(last.clone()).or_default();
            if same.is_empty() {
                order.push(last);
            }
            same.push((entry, name));
        }
        index.names = (by_name.iter())
            .map(|(last, same)| (last.clone(), same.iter().map(|(e, _)| *e).collect()))
            .collect();
        index.duplicates = order
            .iter()
            .filter_map(|last| duplicate(by_name.get(last)?))
            .collect();
        index
    }

    /// The index of `archive`'s files; a file the game does not read by its name (an earlier copy of a path the
    /// client holds again) is left out.
    pub fn of_archive(archive: &ClientArchive) -> Self {
        Self::of(
            (archive.entries().iter().enumerate())
                .filter(|(_, e)| e.id != 0)
                .map(|(i, e)| (i, e.name.as_slice())),
        )
    }

    /// The files indexed.
    pub fn files(&self) -> usize {
        self.files
    }

    /// The entry of the file `name` of `category`: `name` (any case, `/` read as `\`) below the category's folder,
    /// under a root `data` too. `None` when the client has no such file there, whatever other folder has one of that
    /// name.
    pub fn resolve(&self, category: Category, name: &[u8]) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        let mut key = fold(category.folder().as_bytes());
        key.push(b'\\');
        key.extend(name.iter().map(|&b| match b {
            b'/' => b'\\',
            b => b.to_ascii_uppercase(),
        }));
        self.paths.get(&key).copied()
    }

    /// The files of `category`, in the client's order.
    pub fn entries(&self, category: Category) -> &[usize] {
        &self.held[category.at()].entries
    }

    /// How many files `category` has.
    pub fn count(&self, category: Category) -> usize {
        self.entries(category).len()
    }

    /// Each spelling of `category`'s folder the client has, with the files spelled so, in byte order: none for a
    /// category the client has no file of, more than one when its files spell the folder in more than one way.
    pub fn spellings(&self, category: Category) -> impl Iterator<Item = (&[u8], usize)> {
        (self.held[category.at()].spellings.iter()).map(|(path, files)| (path.as_slice(), *files))
    }

    /// The file names that stand in more than one folder, in the order the client first has them.
    pub fn duplicates(&self) -> &[Duplicate] {
        &self.duplicates
    }

    /// Every file with `name`'s last name (any case), in whatever folder, in the client's order. For a report that
    /// says where a missing file's namesakes stand; never a way to find the file a name stands for.
    pub fn named(&self, name: &[u8]) -> &[usize] {
        (self.names.get(&fold(basename(name)))).map_or(&[], Vec::as_slice)
    }

    /// The index in words and counts, for a report.
    pub fn summary(&self) -> Summary {
        let categories = Category::ALL
            .into_iter()
            .map(|category| CategorySummary {
                category,
                folder: category.folder().to_owned(),
                files: self.count(category),
                spellings: (self.spellings(category))
                    .map(|(path, files)| Spelling {
                        path: decode_ansi(path),
                        files,
                    })
                    .collect(),
            })
            .collect();
        let duplicates = (self.duplicates.iter())
            .map(|d| DuplicateSummary {
                name: decode_ansi(&d.name),
                entries: d.files.iter().map(|(entry, _)| *entry).collect(),
                paths: d.files.iter().map(|(_, path)| decode_ansi(path)).collect(),
            })
            .collect();
        Summary {
            files: self.files,
            categories,
            duplicates,
        }
    }
}

/// The files `same` (one last name, any case) as a [`Duplicate`], when they stand in more than one folder. Two
/// spellings of one folder are one folder: the game reads those two files as one.
fn duplicate(same: &[(usize, &[u8])]) -> Option<Duplicate> {
    let (_, first) = same.first()?;
    let folder = folder_key(first);
    (same.iter())
        .any(|(_, name)| folder_key(name) != folder)
        .then(|| Duplicate {
            name: basename(first).to_vec(),
            files: same.iter().map(|(e, name)| (*e, name.to_vec())).collect(),
        })
}

/// A folder as the client spells it, and the files spelled so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spelling {
    pub path: String,
    pub files: usize,
}

/// One category of a [`Summary`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategorySummary {
    pub category: Category,
    /// The folder the studio's readers name.
    pub folder: String,
    pub files: usize,
    /// The folder as the client has it; empty when the client has no file of the category.
    pub spellings: Vec<Spelling>,
}

/// One file name of a [`Summary`] that stands in more than one folder, with each file's entry and path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateSummary {
    pub name: String,
    pub entries: Vec<usize>,
    pub paths: Vec<String>,
}

/// An [`AssetIndex`] for display (Windows-1252).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// The files indexed, of a category or of none.
    pub files: usize,
    /// Every category, in [`Category::ALL`]'s order.
    pub categories: Vec<CategorySummary>,
    pub duplicates: Vec<DuplicateSummary>,
}

#[cfg(test)]
#[path = "assets_tests.rs"]
mod tests;
