//! Check client. It flags the damaged and odd files of an open client, each with why, in
//! the game client's words where it has a reader. Read only: it reads data.sah
//! as the open read it and each file's bytes from data.saf (the client as it is: a change not saved yet is not in it),
//! and writes nothing. Each file goes to the reader that opens it in the studio ([`exact::of_saf_bytes`], the world and
//! cursor readers, the game's own sound reader [`wave::inspect`]); a file no reader here judges is listed as not
//! checked, never as fine. Tool leftovers are listed with them: no reader reads them, and Rebuild and Build keep
//! them as plain files, byte for byte.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

// The check job's `catch_unwind` ends a panicking check with words only while panics unwind;
// built with `panic = "abort"` the job would stay "running" for ever, so that build is refused here.
#[cfg(panic = "abort")]
compile_error!(
    "legacy::check catches a panicking check with catch_unwind, which needs panic = \"unwind\""
);

use serde::Serialize;
use studio_formats::archive::assets::{AssetIndex, Category};
use studio_formats::file_name::{decode_ansi, fold, name_problem};
use studio_formats::legacy;
use studio_formats::sah::{Folder, Sah, SahFile, name_hash, name_text};
use studio_formats::sound::legacy_wave::{self, FORMAT_IMA_ADPCM};
use studio_formats::sound::wave::{self, MAX_WAVE_BYTES};
use tauri::{AppHandle, Emitter, Manager};

use super::changes;
use super::exact::{self, NOT_RECOGNISED, WHOLE};
use crate::error::{CommandError, CommandResult};
use crate::jobs::{JobFinished, JobProgress};
use crate::state::{AppState, OpenArchive};

/// What Check client runs as ([`super::hold::running`]): no save of the client runs while it reads it.
const CHECKED: &str = "checked";
/// The event that carries a finished check, just before its job's end.
const EVENT: &str = "legacy-client-check";
/// All of a TGA's or BMP's header the readers here look at (a TGA's is 18 bytes, a BMP's 30).
const PICTURE_HEADER: usize = 128;
/// The pictures read whole and judged by the studio's full rules ([`crate::fits::misfit`]). A TGA's or
/// BMP's rules there also hang on the pack that holds it (`fits::takes`), so those are judged by their header.
const WHOLE_PICTURES: [&str; 3] = ["dds", "jpg", "png"];

/// What a flag says of a file; a file's flags each name one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Flag {
    PastTheSaf,
    NamesAlike,
    PathsAlike,
    Skipped,
    ZeroedDds,
    NotDds,
    CubeMap,
    ImaAdpcm,
    Truncated,
    AniV8,
    EmptyMlx,
    QuestTexts,
    World,
    Terrain,
    NoReader,
}

impl Flag {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::PastTheSaf => "Past the end of data.saf",
            Self::NamesAlike => "Names the game reads as one",
            Self::PathsAlike => "Files Episode 8's game cannot tell apart",
            Self::Skipped => {
                "Names the game client skips (a '?' and other characters no name may hold)"
            }
            Self::ZeroedDds => "DDS files whose first byte is zeroed",
            Self::NotDds => "Named .dds, holding another picture",
            Self::CubeMap => "Cube maps",
            Self::ImaAdpcm => "IMA ADPCM sounds",
            Self::Truncated => "Sounds the game client reads as cut short",
            Self::AniV8 => "ANI_V8 clips",
            Self::EmptyMlx => "Empty .MLX files",
            Self::QuestTexts => "Quest texts that do not fit their quests",
            Self::World => "Maps, zones and skies the game cannot load or hold",
            Self::Terrain => "Maps whose terrain names a texture the client does not have",
            Self::NoReader => "Bytes no reader takes",
        }
    }
}

/// One file of a group.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub entry: usize,
    /// As the client's tree shows it (`Data\Character\wing\dds\a.dds`).
    pub path: String,
    /// Why, for this file; `None` when the group's words say it.
    pub why: Option<String>,
}

/// Files flagged for one reason, or not checked for one reason.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub title: String,
    /// Why, for every file of the group; `None` when each file says its own.
    pub why: Option<String>,
    pub files: Vec<Found>,
}

/// A client checked.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientCheck {
    /// The client's folder name.
    pub client: String,
    /// The files data.sah lists.
    pub files: usize,
    /// Files a reader took with nothing flagged.
    pub fine: usize,
    /// Damaged or odd files, by reason, in [`Flag`]'s order.
    pub flagged: Vec<Group>,
    /// Files no reader here judged, by reason.
    pub not_checked: Vec<Group>,
    /// The file names that stand in more than one folder: counted apart, as none of those files is damaged and each
    /// of them can be fine.
    pub same_names: SameNames,
}

/// The file names of a client that stand in more than one of its folders.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SameNames {
    /// How many file names stand in more than one folder.
    pub names: usize,
    /// How many of them have a file in a folder a map's files are read from ([`MAP_FOLDERS`]).
    pub by_maps: usize,
    /// The files of those, name by name (a terrain texture's first), each with where its namesakes stand.
    pub listed: Group,
}

/// The folders a map's own names are read from: a file of the right name in the wrong one of them is not found.
const MAP_FOLDERS: [Category; 16] = [
    Category::TerrainDetail,
    Category::Dungeon,
    Category::Building,
    Category::Shape,
    Category::Tree,
    Category::Grass,
    Category::MovingModel,
    Category::MovingBuilding,
    Category::Object,
    Category::EntityTexture,
    Category::Water,
    Category::Effect,
    Category::Sky,
    Category::Sound,
    Category::Music,
    Category::SoundBack,
];

/// The most files [`same_names`] lists; the names are all counted.
const SAME_LISTED: usize = 2000;
/// The most namesakes said of one listed file; the rest are counted.
const ALSO_AT: usize = 5;

/// The file names of `assets` that stand in more than one folder; `paths`: each entry as the client's tree shows it.
fn same_names(assets: &AssetIndex, paths: &[String]) -> SameNames {
    let of = |categories: &[Category]| -> HashSet<usize> {
        (categories.iter())
            .flat_map(|c| assets.entries(*c).iter().copied())
            .collect()
    };
    let (by_maps, terrain) = (of(&MAP_FOLDERS), of(&[Category::TerrainDetail]));
    let mut named: Vec<_> = (assets.duplicates().iter())
        .filter(|d| d.files.iter().any(|(e, _)| by_maps.contains(e)))
        .collect();
    // A stable sort: the names of terrain textures first, each part in the client's order.
    named.sort_by_cached_key(|d| !d.files.iter().any(|(e, _)| terrain.contains(e)));
    let path = |entry: usize| paths.get(entry).cloned().unwrap_or_default();
    // Held to a size: a client can have one name in every folder it has.
    let files: Vec<Found> = (named.iter())
        .flat_map(|d| {
            d.files.iter().map(|&(entry, _)| {
                let others = d.files.iter().filter(move |(other, _)| *other != entry);
                let said: Vec<String> = others.take(ALSO_AT).map(|(o, _)| path(*o)).collect();
                // Every file of a name is one entry: the others are all but this one.
                let more = match (d.files.len() - 1).saturating_sub(said.len()) {
                    0 => String::new(),
                    more => format!(" and {more} more"),
                };
                Found {
                    entry,
                    path: path(entry),
                    why: Some(format!("Also at {}{more}", said.join(", "))),
                }
            })
        })
        .take(SAME_LISTED)
        .collect();
    let names = assets.duplicates().len();
    let all: usize = named.iter().map(|d| d.files.len()).sum();
    let cut = match all > files.len() {
        true => format!(" Their first {} files of {all} are listed.", files.len()),
        false => String::new(),
    };
    let why = format!(
        "{names} file names stand in more than one folder of this client. Listed are the {} with a file in a folder a \
         map's files are read from (terrain textures first).{cut} None of them is damage: the game reads a file by its \
         path, from the folder of its kind, so a file of the right name in another folder is not found in its place.",
        named.len()
    );
    SameNames {
        names,
        by_maps: named.len(),
        listed: Group {
            title: "File names that stand in more than one folder".to_owned(),
            why: Some(why),
            files,
        },
    }
}

/// The not-checked reasons that are the same for every file of their group.
const LEFTOVERS: (&str, &str) = (
    "Tool leftovers",
    "Left by the tools that made the client: no reader reads them, and Rebuild and Build keep them as plain \
     files, byte for byte",
);
const ANI: (&str, &str) = (
    ".ANI clips",
    "The studio has no reader of .ANI clips yet: only the ANI_V8 signature is looked for",
);
const MLX: (&str, &str) = (
    ".MLX files",
    "No game reader reads .MLX: game.exe has no .MLX reader (client docs/EP64_FORMAT_COMPATIBILITY.md:210-213); only an \
     empty one is flagged",
);
const TOO_LARGE: (&str, &str) = (
    "Larger than 16 MiB",
    "The readers here take a file whole up to 16 MiB",
);
const UNREAD: &str = "Could not be read from data.saf";

/// The tool leftovers, by name and by extension.
const LEFTOVER_NAMES: [&str; 4] = ["thumbs.db", "eft.exe", "holes.bin", "vssver.scc"];
const LEFTOVER_EXTENSIONS: [&str; 7] = ["psd", "eps", "zip", "bat", "tol", "grp", "dg_pv"];

fn is_leftover(name: &str, extension: &str) -> bool {
    LEFTOVER_NAMES.contains(&name) || LEFTOVER_EXTENSIONS.contains(&extension)
}

/// A not-checked group: its words for every file (`None`: each says its own), and its files, each with its own words.
type Unchecked = (Option<String>, Vec<(usize, Option<String>)>);

/// What a check found so far.
#[derive(Default)]
struct Findings {
    flags: Vec<(Flag, usize, String)>,
    /// By the group's title: its words for every file (`None`: each says its own), and its files.
    unchecked: BTreeMap<String, Unchecked>,
    fine: usize,
}

impl Findings {
    fn flag(&mut self, flag: Flag, entry: usize, why: String) {
        self.flags.push((flag, entry, why));
    }

    fn unchecked(&mut self, (title, why): (&str, &str), entry: usize) {
        let group = self.unchecked.entry(title.to_owned());
        group
            .or_insert_with(|| (Some(why.to_owned()), Vec::new()))
            .1
            .push((entry, None));
    }

    fn unread(&mut self, entry: usize, why: String) {
        let group = self.unchecked.entry(UNREAD.to_owned()).or_default();
        group.1.push((entry, Some(why)));
    }

    fn into_check(
        mut self,
        client: String,
        paths: &[String],
        same_names: SameNames,
    ) -> ClientCheck {
        let found = |entry: usize, why: Option<String>| Found {
            entry,
            path: paths.get(entry).cloned().unwrap_or_default(),
            why,
        };
        self.flags.sort_by_key(|(flag, entry, _)| (*flag, *entry));
        let mut flagged: Vec<Group> = Vec::new();
        for (flag, entry, why) in self.flags {
            match flagged.last_mut().filter(|g| g.title == flag.title()) {
                Some(group) => group.files.push(found(entry, Some(why))),
                None => flagged.push(Group {
                    title: flag.title().to_owned(),
                    why: None,
                    files: vec![found(entry, Some(why))],
                }),
            }
        }
        let not_checked = (self.unchecked.into_iter())
            .map(|(title, (why, files))| Group {
                title,
                why,
                files: files.into_iter().map(|(e, w)| found(e, w)).collect(),
            })
            .collect();
        ClientCheck {
            client,
            files: paths.len(),
            fine: self.fine,
            flagged,
            not_checked,
            same_names,
        }
    }
}

/// Checks every file of the open client `id` ([`check_some`]).
pub(crate) fn check(
    state: &AppState,
    id: u64,
    cancel: &AtomicBool,
    tell: &mut dyn FnMut(usize, usize),
) -> CommandResult<Option<ClientCheck>> {
    check_some(state, id, &|_| true, cancel, tell)
}

/// Checks the open client `id`: its names all, and the bytes of each file `wanted` takes by its path (all of them but
/// in a test that asks only some kinds). `tell` hears the files done of all; `None` when `cancel` stopped it.
pub(super) fn check_some(
    state: &AppState,
    id: u64,
    wanted: &dyn Fn(&str) -> bool,
    cancel: &AtomicBool,
    tell: &mut dyn FnMut(usize, usize),
) -> CommandResult<Option<ClientCheck>> {
    let _claim = super::hold::running(state, id, CHECKED).map_err(|other| {
        CommandError::new(
            "conflict",
            format!("This client is being {other} right now. Nothing was checked: check it when that is done."),
        )
    })?;
    let archive = state.archive(id)?;
    let client = archive.pack.client();
    let index = client.index();
    let files = index.files();
    let paths: Vec<String> = files
        .iter()
        .map(|(name, _)| changes::shown(index, name))
        .collect();
    let mut found = Findings::default();
    // An extracted folder's offsets stand for its paths; no file of it lies past a data.saf.
    let saf_len = if client.is_folder() {
        u64::MAX
    } else {
        client.saf_len()
    };
    names(index, saf_len, &mut found.flags);
    paths_alike(index, &paths, &mut found);
    // Cancel is heard before the quests' texts are read, not only in the file loop.
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    quest_texts(state, id, &archive, &mut found);
    // A file flagged by its name or its quests is never counted fine.
    let named: HashSet<usize> = found.flags.iter().map(|(_, i, _)| *i).collect();
    let episode8 = index.version == 1;
    let ids: HashSet<u64> = archive.pack.entries().iter().map(|e| e.id).collect();
    // The client as it is, as every file here is read: its change list is not asked.
    let assets = crate::commands::legacy_assets::assets_of(state, id)?;
    for (i, (name, file)) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        if wanted(&paths[i]) {
            let flagged = named.contains(&i);
            content(
                state,
                &archive,
                i,
                (name, file),
                (episode8, &ids, &assets),
                flagged,
                &mut found,
            );
        }
        tell(i + 1, files.len());
    }
    let name = super::places::client_name(archive.pack.path());
    let same_names = same_names(&assets, &paths);
    Ok(Some(found.into_check(name, &paths, same_names)))
}

/// The files Episode 8's game cannot find, as a file of another folder has their number ([`Sah::twins`]).
fn paths_alike(index: &Sah, paths: &[String], found: &mut Findings) {
    for (lost, read) in index.twins() {
        let why = format!(
            "Episode 8's game finds a file by a number made from its path, and {} has the same number: the game reads \
             that file in place of this one. Rename one of the two, and everything that names it",
            paths[read]
        );
        found.flag(Flag::PathsAlike, lost, why);
    }
}

/// The files of `index` the game does not read by their names, and those past the end of a data.saf of `saf_len` bytes,
/// each with why. Walked as the game walks data.sah (`ReadDirectory`): every file's extent is checked against data.saf; a file or folder whose name the client's asset paths
/// cannot take is skipped; a folder listed again replaces the earlier listing; a file is keyed by its folded folder and
/// its name's 32-bit hash, and the later of two with one key is the one read. Files are
/// numbered as [`Sah::files`] lists them.
pub(crate) fn names(index: &Sah, saf_len: u64, flags: &mut Vec<(Flag, usize, String)>) {
    let files = index.files();
    for (i, (_, file)) in files.iter().enumerate() {
        if file
            .offset
            .checked_add(u64::from(file.size))
            .is_none_or(|end| end > saf_len)
        {
            flags.push((
                Flag::PastTheSaf,
                i,
                format!(
                    "Its {} bytes at offset {} run past the end of data.saf, which holds {saf_len}: the game refuses \
                     the whole client, 'SAH extent outside SAF data'",
                    file.size, file.offset
                ),
            ));
        }
    }
    let mut walk = Walk {
        files: &files,
        keys: HashMap::new(),
        folders: HashSet::new(),
        next: 0,
        flags,
    };
    walk.folder(&index.root, b"", 0, None);
}

/// The game's reading of the tree ([`names`]).
struct Walk<'a, 'f> {
    files: &'a [(Vec<u8>, &'a SahFile)],
    /// The file each key (folded folder, name hash) gives, as the game's map holds them.
    keys: HashMap<(Vec<u8>, u32), usize>,
    /// The folded folders listed so far.
    folders: HashSet<Vec<u8>>,
    /// The next file's number.
    next: usize,
    flags: &'f mut Vec<(Flag, usize, String)>,
}

/// Why the game client cannot take `component` of the path `path` (`Usable`): its words (`RawNameProblem`).
fn unusable(component: &[u8], path: &[u8]) -> Option<String> {
    if component.is_empty() {
        return Some("an empty name".to_owned());
    }
    if component.contains(&b'\\') {
        return Some("a name holding a backslash".to_owned());
    }
    let problem = name_problem(path)?;
    let question = component.contains(&b'?');
    Some(match question {
        true => format!("'?', which no name may hold ({problem})"),
        false => format!("a name no asset path may hold ({problem})"),
    })
}

/// Why what [`unusable`] names is flagged; the original game.exe itself checked no names.
const SKIPS: &str =
    "a name no game file should hold, though the original game.exe checked no names";

impl Walk<'_, '_> {
    /// The folder `folder` below the folder path `parent` (its own path's start, `\` at the end), at `depth`;
    /// `skipped`: why the game skips its files, from a folder above whose name it does not take.
    fn folder(
        &mut self,
        folder: &Folder,
        parent: &[u8],
        depth: usize,
        mut skipped: Option<String>,
    ) {
        let name = name_text(&folder.name);
        let path = [parent, name].concat();
        if depth > 0 && skipped.is_none() {
            skipped = unusable(name, &path).map(|problem| {
                format!(
                    "Its folder {} holds {problem}: the game client skips that folder and every file below it, 'SAH \
                     directory skipped'; the original game.exe checked no names (:142)",
                    decode_ansi(&path)
                )
            });
        }
        let prefix = match (depth, name.is_empty()) {
            (0, true) => Vec::new(),
            _ => [&path[..], b"\\"].concat(),
        };
        let folded = fold(&prefix);
        if skipped.is_none() && !self.folders.insert(folded.clone()) {
            let dropped: Vec<(Vec<u8>, u32)> = (self.keys.keys())
                .filter(|(folder, _)| folder.starts_with(&folded))
                .cloned()
                .collect();
            for key in dropped {
                if let Some(earlier) = self.keys.remove(&key) {
                    let why = format!(
                        "data.sah lists its folder {} again further on, and a folder listed again replaces the \
                         earlier listing: the game reads none of the earlier one's files",
                        decode_ansi(&path)
                    );
                    self.flags.push((Flag::NamesAlike, earlier, why));
                }
            }
        }
        for file in &folder.files {
            let i = self.next;
            self.next += 1;
            let filename = name_text(&file.name);
            let full = [&prefix[..], filename].concat();
            let why = skipped.clone().or_else(|| {
                unusable(filename, &full)
                    .map(|problem| format!("Its name holds {problem}: {SKIPS}"))
            });
            if let Some(why) = why {
                self.flags.push((Flag::Skipped, i, why));
                continue;
            }
            if let Some(earlier) = self.keys.insert((folded.clone(), name_hash(filename)), i) {
                let why = self.earlier(earlier, filename);
                self.flags.push((Flag::NamesAlike, earlier, why));
            }
        }
        for child in &folder.folders {
            self.folder(child, &prefix, depth + 1, skipped.clone());
        }
    }

    /// Why the file `earlier` is not read: a later file of its folder, named `later`, takes its key.
    fn earlier(&self, earlier: usize, later: &[u8]) -> String {
        let name = self
            .files
            .get(earlier)
            .map(|(n, _)| studio_formats::file_name::basename(n));
        match name.is_some_and(|n| fold(n) == fold(later)) {
            true => super::tree::SHADOWED.to_string(),
            false => format!(
                "Its name and {}, further on in its folder, hash alike: the game reads {} for both names, 'SAH native \
                 hash overwrite'",
                decode_ansi(later),
                decode_ansi(later)
            ),
        }
    }
}

/// Episode 8's quest text files that do not fit their quests, counted as the client's tables page counts them
/// ([`super::tables::list_read`]) but from data.saf as it is, flagged. A list that cannot be made is said as
/// not checked.
fn quest_texts(state: &AppState, id: u64, archive: &OpenArchive, found: &mut Findings) {
    let saf = |at: usize| -> CommandResult<Vec<u8>> { Ok(archive.pack.read_entry(at)?) };
    let list = match super::tables::list_read(state, id, &saf) {
        Ok(list) => list,
        Err(e) => {
            let words = format!(
                "The client's tables could not be listed, so no quest text was counted: {}",
                e.message
            );
            found
                .unchecked
                .insert("Quest texts".to_owned(), (Some(words), Vec::new()));
            return;
        }
    };
    for table in &list.tables {
        let older = table.path.to_ascii_lowercase().contains("\\binarysdata\\");
        for text in table.texts.iter().filter(|t| t.misfit.is_some()) {
            let misfit = text.misfit.as_deref().unwrap_or_default();
            let which = match older {
                true => {
                    "this pair in BinarySData is an older copy: the client opens the pair in data\\NPC"
                }
                false => "this is the pair the client opens",
            };
            let why = format!(
                "{misfit}. The game client fails start-up when any section count differs; {which}"
            );
            found.flag(Flag::QuestTexts, text.entry, why);
        }
    }
}

/// Entry `i` (its name and record `file`) asked of the reader that opens it; `flagged`: it is flagged already, so a
/// reader's refusal says nothing more.
fn content(
    state: &AppState,
    archive: &OpenArchive,
    i: usize,
    (name, file): (&[u8], &SahFile),
    (episode8, ids, assets): (bool, &HashSet<u64>, &AssetIndex),
    flagged: bool,
    found: &mut Findings,
) {
    let base = decode_ansi(studio_formats::file_name::basename(name)).to_ascii_lowercase();
    let extension = base.rsplit_once('.').map_or("", |(_, e)| e).to_owned();
    let size = u64::from(file.size);
    match extension.as_str() {
        _ if is_leftover(&base, &extension) => return found.unchecked(LEFTOVERS, i),
        "mlx" if size == 0 => {
            let why = "It is 0 bytes: it holds no MLX set (no game reader reads .MLX, client docs/\
                       EP64_FORMAT_COMPATIBILITY.md:210-213)";
            return found.flag(Flag::EmptyMlx, i, why.to_owned());
        }
        "mlx" => return found.unchecked(MLX, i),
        "ani" => {
            match archive.pack.read_entry_prefix(i, 6) {
                Ok(head) if head == b"ANI_V8" => found.flag(Flag::AniV8, i, ANI_V8.to_owned()),
                Ok(_) => found.unchecked(ANI, i),
                Err(e) => found.unread(i, e.to_string()),
            }
            // Ask legacy::ani's reader here, as for the kinds below, and drop the ANI group.
            return;
        }
        "wav" if size > MAX_WAVE_BYTES as u64 => {
            let why = format!(
                "It is {size} bytes: the game client's sound reader takes at most 64 MiB, 'Original audio asset is not \
                 a bounded RIFF file'"
            );
            return found.flag(Flag::NoReader, i, why);
        }
        _ => {}
    }
    let header = matches!(extension.as_str(), "tga" | "bmp" | "jpeg");
    if !header && extension != "wav" && size > WHOLE {
        return found.unchecked(TOO_LARGE, i);
    }
    let bytes = match header {
        true => archive.pack.read_entry_prefix(i, PICTURE_HEADER),
        false => archive.pack.read_entry(i),
    };
    let bytes = match bytes {
        Ok(bytes) => bytes,
        Err(e) => return found.unread(i, e.to_string()),
    };
    let mut flagged = flagged;
    let own = match extension.as_str() {
        "dds" => dds(&bytes),
        "wav" => sound(&bytes),
        "wld" | "zon" | "env" => {
            // A map's terrain is said beside what else the game cannot load of it.
            if let Some((flag, why)) =
                super::check_world::terrain(archive, &bytes, episode8, assets)
            {
                found.flag(flag, i, why);
                flagged = true;
            }
            let path = archive.pack.display_name(i);
            super::check_world::problem(archive, &path, &bytes, (episode8, ids))
        }
        _ => None,
    };
    if let Some((flag, why)) = own {
        found.flag(flag, i, why);
        if flag != Flag::NotDds {
            return;
        }
        flagged = true;
    }
    match judged(state, archive, i, &bytes, episode8) {
        Ok(Judged::Fine) if !flagged => found.fine += 1,
        Ok(Judged::Fine) => {}
        Ok(Judged::Refused(_)) if flagged => {}
        Ok(Judged::Refused(why)) => found.flag(Flag::NoReader, i, why),
        Ok(Judged::NoReader) => {
            let (title, why) = match extension.as_str() {
                "" => (
                    "Files with no extension".to_owned(),
                    "No reader of a file with no extension is asked here".to_owned(),
                ),
                _ => (
                    format!(".{} files", extension.to_ascii_uppercase()),
                    format!("No reader of .{extension} files is asked here"),
                ),
            };
            found.unchecked((&title, &why), i);
        }
        Err(e) => found.unread(i, e.message),
    }
}

const ANI_V8: &str = "It starts 'ANI_V8', a signature game.exe does not know: it rewinds and reads zero bones (client \
     docs/EP64_FORMAT_COMPATIBILITY.md:189-191); the client's clip reader knows only 'ANI_V2'";

/// What a reader made of a file.
enum Judged {
    Fine,
    Refused(String),
    NoReader,
}

/// Entry `i`'s bytes `bytes` (a TGA's or BMP's header, or the whole file) asked of the reader that opens its kind: a
/// world file's, a cursor's, the studio's picture rules ([`WHOLE_PICTURES`]), or the one
/// [`exact::of_saf_bytes`] names it by (tables, lists, meshes, effects, pictures, sounds, texts).
fn judged(
    state: &AppState,
    archive: &OpenArchive,
    i: usize,
    bytes: &[u8],
    episode8: bool,
) -> CommandResult<Judged> {
    let path = archive.pack.display_name(i);
    if legacy::world::kind_of(&path).is_some() {
        return Ok(match legacy::world::read(&path, bytes, episode8) {
            Ok(_) => Judged::Fine,
            Err(e) => Judged::Refused(format!("The game does not read it as a world file: {e}")),
        });
    }
    if path.to_ascii_lowercase().ends_with(".cur") {
        return Ok(match legacy::cursor::read(bytes) {
            Ok(_) => Judged::Fine,
            Err(e) => Judged::Refused(format!(
                "The studio's cursor reader does not take it (no game reader reads .cur): {e}"
            )),
        });
    }
    let extension = path
        .rsplit_once('.')
        .map_or("", |(_, e)| e)
        .to_ascii_lowercase();
    if WHOLE_PICTURES.contains(&extension.as_str()) {
        return Ok(match crate::fits::misfit(Some(&path), bytes) {
            None => Judged::Fine,
            Some(why) => Judged::Refused(why),
        });
    }
    Ok(match exact::of_saf_bytes(state, archive, i, bytes)? {
        None => Judged::NoReader,
        Some(named) if named.name == NOT_RECOGNISED => {
            Judged::Refused(named.why.unwrap_or_else(|| named.name.clone()))
        }
        Some(_) => Judged::Fine,
    })
}

/// A `.dds` by its first bytes, as the game client's texture reader takes it (`DecodeSceneTexture`): a zeroed first byte, a BMP or TGA it reads by its bytes, a
/// picture it reads as DDS and refuses, a cube map. `None` for a plain DDS, and for bytes [`judged`] says enough of.
pub(super) fn dds(head: &[u8]) -> Option<(Flag, String)> {
    if head.starts_with(b"DDS ") {
        let word = |at: usize| {
            (head.get(at..at + 4)).map_or(0, |w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
        };
        let (depth, caps2) = (word(24), word(112));
        let refused = "the game client takes no cube or volume DDS, 'Login DDS cube/volume layout unsupported' \
";
        // The game's own test: a volume flag alone (0x200000) with one slice is a plain picture.
        return match (
            caps2 & 0x200 != 0,
            depth > 1 || (caps2 != 0 && caps2 != 0x20_0000),
        ) {
            (true, _) => Some((Flag::CubeMap, format!("A cube map: {refused}"))),
            (false, true) => Some((
                Flag::NoReader,
                format!(
                    "A volume of {depth} slices or another layout (caps2 {caps2:#x}): {refused}"
                ),
            )),
            (false, false) => None,
        };
    }
    if head.starts_with(b"\0DS ") {
        let why = "Its first byte is 00 where a DDS starts 'DDS ' (44 44 53 20): it is not a DDS picture, nor a BMP \
                   or TGA";
        return Some((Flag::ZeroedDds, why.to_owned()));
    }
    match crate::fits::picture(head) {
        Some(kind @ ("bmp" | "tga")) => Some((
            Flag::NotDds,
            format!(
                "It holds a {}: the game client takes the picture from its bytes, not its name, and reads it as one \
",
                kind.to_ascii_uppercase()
            ),
        )),
        Some(kind) => Some((
            Flag::NoReader,
            format!(
                "It holds a {}: a .dds is read as a DDS picture unless it holds a BMP or TGA, so this one is not read",
                kind.to_ascii_uppercase()
            ),
        )),
        None => None,
    }
}

/// A `.wav` (whole) as the game client's sound reader takes it ([`wave::inspect`], its port of `DecodePcmWave`): IMA ADPCM, a chunk that runs past the file's end, any other
/// refusal in its words. `None` when it plays.
pub(super) fn sound(bytes: &[u8]) -> Option<(Flag, String)> {
    let refused = wave::inspect(bytes).err()?.to_string();
    let tag = legacy_wave::read(bytes).ok().map(|w| w.format_tag);
    Some(if tag == Some(FORMAT_IMA_ADPCM) {
        let why = "IMA ADPCM (format tag 17): the game client plays only PCM and MS-ADPCM, 'Duplicate or unsupported \
                   original PCM format'; the studio decodes it to listen to only";
        (Flag::ImaAdpcm, why.to_owned())
    } else if refused.contains("Truncated") {
        let why = format!(
            "The game client's sound reader refuses it, '{refused}': walking its chunks, it finds one whose size runs \
             past the end of the file"
        );
        (Flag::Truncated, why)
    } else {
        (
            Flag::NoReader,
            format!("The game client's sound reader refuses it: {refused}"),
        )
    })
}

/// A finished check, as the [`EVENT`] carries it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Checked {
    job_id: u64,
    check: ClientCheck,
}

/// The job's last words for `check`.
pub(super) fn summary(check: &ClientCheck) -> String {
    let count = |groups: &[Group]| groups.iter().map(|g| g.files.len()).sum::<usize>();
    format!(
        "Checked {}: {} files, {} fine, {} flagged, {} not checked. Nothing was written.",
        check.client,
        check.files,
        check.fine,
        count(&check.flagged),
        count(&check.not_checked)
    )
}

/// Starts Check client on the open client `id` as a job: progress counts its files; the check arrives as
/// `legacy-client-check` with the job's id, just before the job's end.
#[tauri::command]
pub async fn legacy_check_client(app: AppHandle, id: u64) -> CommandResult<u64> {
    let label = crate::state::on_state(&app, move |state| {
        let archive = state.archive(id)?;
        Ok(format!(
            "Check client {}",
            super::places::client_name(archive.pack.path())
        ))
    })
    .await?;
    let (job_id, cancel) = app.state::<AppState>().register_job();
    tauri::async_runtime::spawn_blocking(move || {
        let mut last = 0;
        let mut tell = |done: usize, total: usize| {
            if done == total || done - last >= (total / 100).max(1) {
                last = done;
                let progress = JobProgress {
                    job_id,
                    label: label.clone(),
                    done,
                    total,
                };
                let _ = app.emit("job-progress", progress);
            }
        };
        // A panic inside the check ends the job with words, not "running" for ever.
        let run = std::panic::AssertUnwindSafe(|| {
            check(&app.state::<AppState>(), id, &cancel, &mut tell)
        });
        let ended = std::panic::catch_unwind(run).unwrap_or_else(|_| {
            Err(CommandError::new(
                "internal",
                "The check stopped on an error of the studio's. Nothing was written.",
            ))
        });
        let (ok, cancelled, message) = match ended {
            Ok(Some(check)) => {
                let message = summary(&check);
                let _ = app.emit(EVENT, Checked { job_id, check });
                (true, false, message)
            }
            Ok(None) => (true, true, "Cancelled: nothing was written.".to_owned()),
            Err(e) => (false, false, e.message),
        };
        tracing::info!("{label}: {message}");
        let finished = JobFinished {
            job_id,
            label,
            ok,
            cancelled,
            message,
            extracted: None,
            exit_code: None,
            log_path: None,
        };
        let _ = app.emit("job-finished", finished);
        app.state::<AppState>().finish_job(job_id);
    });
    Ok(job_id)
}
