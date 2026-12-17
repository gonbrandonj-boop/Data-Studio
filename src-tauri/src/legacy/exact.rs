//! The exact format of an old client's file: what the Inspector's Format names first, for an
//! entry of data.saf or a file beside data.sah. Each kind is named by the reader that opens it: a table by
//! [`route::open_table`] (whose form also says whether it is edited in the client, [`route::read_only`]), a mesh by
//! [`legacy::read`], a picture by the header fields the game reads ([`crate::fits`]), a sound by its format chunk, a
//! text by the codec its editor reads it with, an effect by [`legacy::effect::read`]. Only what a kind needs is read: a
//! picture's or a sound's header, any other file whole up to [`WHOLE`]. An entry is named as the editors open it: the
//! copy staged in the change list when there is one, with data.saf's form beside it.

use std::io::Read;
use std::path::Path;

use serde::Serialize;
use studio_formats::config::legacy_text::{decode_legacy_text, encoding_words, is_text_name};
use studio_formats::legacy::{self, Reader};
use studio_formats::registry::SupportLevel;
use studio_formats::sah::{Protection, Sah};
use studio_formats::sdata::ep8_file::Ep8Format;
use studio_formats::sdata::named;
use studio_formats::tables::legacy_layout;
use studio_formats::tables::raw_file;
use studio_formats::tables::text::CodePage;

use super::route::{self, Form};
use super::text::{TextAt, page_of, root_path};
use crate::commands::tables::code_page;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};

/// The most read to name a file whose reader takes it whole: the text editor's and the hex view's limit too.
pub(crate) const WHOLE: u64 = 16 * 1024 * 1024;
/// The name of a file its kind's reader refuses.
pub(crate) const NOT_RECOGNISED: &str = "Not recognised";
/// What a picture's or a sound's header is looked for in.
const HEADER: usize = 64 * 1024;

/// A file's exact format, in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exact {
    pub name: String,
    /// How far this exact form is supported, where the kind's general line does not say it: `None` keeps the general
    /// one.
    pub support: Option<SupportLevel>,
    /// Why it is read only or not recognised.
    pub why: Option<String>,
    /// data.saf's form, when `name` is of the copy staged in the change list (what the next save writes).
    pub saf: Option<String>,
}

impl Exact {
    fn named(name: String) -> Self {
        Self {
            name,
            support: None,
            why: None,
            saf: None,
        }
    }

    fn not_recognised(why: String) -> Self {
        Self {
            name: NOT_RECOGNISED.to_owned(),
            support: Some(SupportLevel::Recognized),
            why: Some(why),
            saf: None,
        }
    }
}

/// The kinds named here, by a file's name.
#[derive(Clone, Copy)]
enum Kind {
    Table,
    List([u8; 4]),
    Mesh(Reader),
    Effect(legacy::effect::Kind),
    Picture,
    Sound,
    Text,
}

impl Kind {
    fn of(path: &str) -> Option<Self> {
        let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
        let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
        if let Some(schema_id) = raw_file::schema_of_path(path) {
            return Some(Self::List(schema_id));
        }
        if let Some(reader) = legacy::reader_of(path) {
            return Some(Self::Mesh(reader));
        }
        if let Some(effect) = legacy::effect::kind_of(path) {
            return Some(Self::Effect(effect));
        }
        Some(match extension.to_ascii_lowercase().as_str() {
            "sdata" => Self::Table,
            "dds" | "tga" | "bmp" | "jpg" | "jpeg" | "png" => Self::Picture,
            "wav" => Self::Sound,
            _ if is_text_name(name) => Self::Text,
            _ => return None,
        })
    }

    /// Whether only the file's header is read.
    fn header_only(self) -> bool {
        matches!(self, Self::Picture | Self::Sound)
    }
}

/// The exact format of the file `at` of the open client `id`; `None` for a kind no reader here names. Refused for an
/// archive that is no old client, and for a name that is no plain file beside its data.sah.
pub(crate) fn exact(state: &AppState, id: u64, at: &TextAt) -> CommandResult<Option<Exact>> {
    let archive = state.archive(id)?;
    let episode8 = archive.pack.client().index().version == 1;
    match at {
        TextAt::Entry(i) => entry(state, &archive, id, *i, episode8),
        TextAt::Root(name) => root(state, &archive, name, episode8),
        // A server file's exact format is named by no reader here yet.
        TextAt::Server(_) => Ok(None),
    }
}

/// Entry `i` as the editors open it (`route::bytes_now`, `text::entry_bytes`, the model viewer's `read_bytes`): its
/// copy staged in the change list, named with data.saf's form beside it, else data.saf's.
fn entry(
    state: &AppState,
    archive: &OpenArchive,
    id: u64,
    i: usize,
    episode8: bool,
) -> CommandResult<Option<Exact>> {
    let path = archive.pack.display_name(i);
    let Some(kind) = Kind::of(&path) else {
        return Ok(None);
    };
    let size = (archive.pack.entries().get(i))
        .ok_or_else(|| CommandError::new("not_found", format!("no entry {i}")))?
        .size;
    let saf = match kind.header_only() || size <= WHOLE {
        true => {
            let bytes = match kind.header_only() {
                true => archive.pack.read_entry_prefix(i, HEADER)?,
                false => archive.pack.read_entry(i)?,
            };
            named(state, archive, i, &path, kind, &bytes, episode8)?
        }
        false => too_large(),
    };
    let Some(source) = state.staged_replacement(id, i) else {
        return Ok(Some(saf));
    };
    let staged = match read_file(&source, kind)? {
        Some(bytes) => named(state, archive, i, &path, kind, &bytes, episode8)?,
        None => too_large(),
    };
    Ok(Some(Exact {
        name: format!("Staged replacement: {}", staged.name),
        saf: Some(saf.name),
        ..staged
    }))
}

/// Entry `i` of the client `archive` named from `bytes`, the copy in data.saf whatever the change list stages (Check client): a picture's or a sound's header, or the whole file. `None` for a kind no reader here names.
pub(crate) fn of_saf_bytes(
    state: &AppState,
    archive: &OpenArchive,
    i: usize,
    bytes: &[u8],
) -> CommandResult<Option<Exact>> {
    let path = archive.pack.display_name(i);
    let episode8 = archive.pack.client().index().version == 1;
    (Kind::of(&path).map(|kind| named(state, archive, i, &path, kind, bytes, episode8))).transpose()
}

/// The bytes `bytes` of entry `i` (named `path`), named by `kind`'s reader.
fn named(
    state: &AppState,
    archive: &OpenArchive,
    i: usize,
    path: &str,
    kind: Kind,
    bytes: &[u8],
    episode8: bool,
) -> CommandResult<Exact> {
    match kind {
        Kind::Table => table(state, archive, i, bytes, episode8),
        _ => Ok(of_bytes(
            kind,
            path,
            bytes,
            episode8,
            page_of(state, archive),
        )),
    }
}

/// The file `name` beside data.sah; data.sah from the open index, data.saf by name alone.
fn root(
    state: &AppState,
    archive: &OpenArchive,
    name: &str,
    episode8: bool,
) -> CommandResult<Option<Exact>> {
    let file = root_path(archive, name)?;
    match name.to_ascii_lowercase().as_str() {
        "data.sah" => {
            return Ok(Some(Exact::named(index_words(
                archive.pack.client().index(),
            ))));
        }
        "data.saf" => {
            let words = "Archive data: the files data.sah lists";
            return Ok(Some(Exact::named(words.to_owned())));
        }
        _ => {}
    }
    let kind = match Kind::of(name) {
        None | Some(Kind::Table) => return Ok(None),
        Some(kind) => kind,
    };
    let page = page_of(state, archive);
    Ok(Some(match read_file(&file, kind)? {
        Some(bytes) => of_bytes(kind, name, &bytes, episode8, page),
        None => too_large(),
    }))
}

fn too_large() -> Exact {
    Exact::named("Too large to name here (more than 16 MiB)".to_owned())
}

/// What `kind` needs of `from`: its header, or the whole of it up to [`WHOLE`] (`None` past it).
fn capped(from: impl Read, kind: Kind) -> std::io::Result<Option<Vec<u8>>> {
    let limit = match kind.header_only() {
        true => HEADER as u64,
        false => WHOLE + 1,
    };
    let mut bytes = Vec::new();
    from.take(limit).read_to_end(&mut bytes)?;
    Ok((kind.header_only() || bytes.len() as u64 <= WHOLE).then_some(bytes))
}

/// What `kind` needs of the file at `file` ([`capped`]).
fn read_file(file: &Path, kind: Kind) -> CommandResult<Option<Vec<u8>>> {
    let io = |e: std::io::Error| CommandError::new("io", format!("{}: {e}", file.display()));
    capped(std::fs::File::open(file).map_err(io)?, kind).map_err(io)
}

/// data.sah's version, as the open path reads it ([`super::save::episode_of`]).
fn index_words(index: &Sah) -> String {
    let layout = match super::save::episode_of(index) {
        Some(8) => "Episode 8's layout",
        _ => "the layout of Episodes 4 to 6",
    };
    let keyed = index.keyed.map_or(String::new(), |mode| {
        format!(", its names keyed (mode {mode}): read only")
    });
    let keyed = match &index.protection {
        Some(Protection::Scrambled(s)) => format!(
            "{keyed}, its counts scrambled (key {:08x}, rotation {}), written back scrambled",
            s.key, s.rotation
        ),
        Some(Protection::Encrypted(e)) => format!(
            "{keyed}, encrypted ({}; {}): opened with a data.sah key and {}",
            e.words(),
            e.verification().words(),
            saved_back("saved encrypted with it", index.read_only_reason())
        ),
        Some(Protection::Layered(l)) => format!(
            "{keyed}, opened with a recipe ({}): {}",
            l.words(),
            saved_back(
                "saved back through the same recipe",
                index.read_only_reason()
            )
        ),
        None => keyed,
    };
    let reuse = match index.reuses_nonce() {
        true => format!(". {}", super::save::NONCE_REUSE),
        false => String::new(),
    };
    format!("Index version {}: {layout}{keyed}{reuse}", index.version)
}

/// How a protected index is saved: `saved`, or read only and why when it cannot be ([`Sah::read_only_reason`]).
fn saved_back(saved: &str, read_only: Option<String>) -> String {
    match read_only {
        Some(why) => format!("read only, as {why}"),
        None => saved.to_owned(),
    }
}

/// The table entry `entry` (its bytes `bytes`), as the table editor opens it.
fn table(
    state: &AppState,
    archive: &OpenArchive,
    entry: usize,
    bytes: &[u8],
    episode8: bool,
) -> CommandResult<Exact> {
    let path = archive.pack.display_name(entry);
    let (folder, name) = path.rsplit_once('\\').unwrap_or(("", &path));
    let store = legacy_layout::store()?;
    let page = code_page(state);
    // A pair's other file is read from data.saf, as this entry's `bytes` are for the saf's own form.
    let saf = |at: usize| -> CommandResult<Vec<u8>> { Ok(archive.pack.read_entry(at)?) };
    let form = match route::open_table(&archive.pack, entry, bytes, &store, page, &saf) {
        Ok((_, form)) => form,
        // The reason without the file's name it starts with: the Inspector shows that name above it.
        Err(e) => {
            let why = e
                .message
                .strip_prefix(&format!("{name}: "))
                .unwrap_or(&e.message);
            return Ok(Exact::not_recognised(why.to_owned()));
        }
    };
    let words = match form {
        Form::SData(format) => named::table(name, &format, bytes, episode8),
        Form::Ep8(format) => named::ep8(name, &format, false, bytes, &[]),
        // A damaged set is named as its pair is; its read-only reason says why (route::read_only).
        Form::Paired(_) | Form::Damaged => match Ep8Format::of_name(name, page) {
            Some((format, is_text)) => {
                let texts = languages(archive, folder, format, page);
                named::ep8(name, &format, is_text, bytes, &texts)
            }
            None => name.to_owned(),
        },
        Form::Raw => name.to_owned(),
    };
    let why = route::read_only(true, form);
    let support = match why {
        Some(_) => SupportLevel::ReadOnly,
        None => SupportLevel::Editable,
    };
    Ok(Exact {
        name: words,
        support: Some(support),
        why,
        saf: None,
    })
}

/// The languages of `format`'s text files in `folder`, by name, each once.
fn languages(
    archive: &OpenArchive,
    folder: &str,
    format: Ep8Format,
    page: CodePage,
) -> Vec<String> {
    let mut found: Vec<String> = (0..archive.pack.entries().len())
        .filter_map(|i| {
            let other = archive.pack.display_name(i);
            let (dir, name) = other.rsplit_once('\\').unwrap_or(("", &other));
            let (of, text) = Ep8Format::of_name(name, page)?;
            let fits = text && of.data == format.data && dir.eq_ignore_ascii_case(folder);
            fits.then(|| named::language(name, &format)).flatten()
        })
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// A file that is no table, named from its bytes.
fn of_bytes(kind: Kind, path: &str, bytes: &[u8], episode8: bool, page: CodePage) -> Exact {
    match kind {
        // Badged as the table editor opens a character list in a client.
        Kind::List(schema_id) => match raw_file::form_of(schema_id, bytes) {
            Ok(words) => {
                let why = route::read_only(true, Form::Raw);
                Exact {
                    support: Some(match why {
                        Some(_) => SupportLevel::ReadOnly,
                        None => SupportLevel::Editable,
                    }),
                    why,
                    ..Exact::named(words)
                }
            }
            Err(e) => Exact::not_recognised(e.to_string()),
        },
        Kind::Mesh(reader) => match legacy::read(reader, bytes, episode8, 0) {
            Ok(read) => Exact::named(mesh_words(reader, &read.layout)),
            Err(e) => Exact::not_recognised(format!(
                "the game does not read it as a {}: {e}",
                mesh_label(reader)
            )),
        },
        Kind::Effect(effect) => match legacy::effect::read(path, bytes) {
            Ok(read) => Exact::named(format!("{} · {}", effect_label(effect), read.layout)),
            Err(e) => Exact::not_recognised(format!(
                "the game does not read it as a {}: {e}",
                effect_label(effect)
            )),
        },
        Kind::Picture => match crate::fits::picture_words(bytes) {
            Some(words) => Exact::named(words),
            None => {
                Exact::not_recognised("its bytes start as no picture the game reads".to_owned())
            }
        },
        Kind::Sound => match studio_formats::sound::wave::format_words(bytes) {
            Some(words) => Exact::named(words),
            None => Exact::not_recognised("it holds no RIFF wave format chunk".to_owned()),
        },
        Kind::Text | Kind::Table => text(path, bytes, page),
    }
}

fn effect_label(effect: legacy::effect::Kind) -> &'static str {
    match effect {
        legacy::effect::Kind::Eft => ".EFT effect",
        legacy::effect::Kind::ThreeDe => ".3DE effect mesh",
        legacy::effect::Kind::Seff => ".Seff effect",
    }
}

fn mesh_label(reader: Reader) -> &'static str {
    match reader {
        Reader::Character => ".3DC character mesh",
        Reader::Cloth => ".3DC cloak cloth",
        Reader::Item => ".3DO item mesh",
        Reader::Static => ".SMOD static model",
        Reader::Morph => ".VANI vertex-frame model",
        Reader::Dungeon => ".DG dungeon",
    }
}

/// A mesh's label and the layout its reader read, in its words.
fn mesh_words(reader: Reader, layout: &str) -> String {
    match reader {
        Reader::Character | Reader::Cloth => format!("{}, {layout}", mesh_label(reader)),
        Reader::Morph | Reader::Dungeon => format!("{} · {layout}", mesh_label(reader)),
        Reader::Item | Reader::Static => format!("{} ({layout})", mesh_label(reader)),
    }
}

/// A text file named by the encoding its editor reads it in; read only where that encoding cannot store it again.
fn text(path: &str, bytes: &[u8], page: CodePage) -> Exact {
    let xml = path.to_ascii_lowercase().ends_with(".xml");
    let what = if xml { "XML" } else { "Text" };
    let read_only = decode_legacy_text(bytes, page).read_only;
    Exact {
        support: read_only.is_some().then_some(SupportLevel::ReadOnly),
        why: read_only,
        ..Exact::named(format!("{what} in {}", encoding_words(bytes, page)))
    }
}

#[cfg(test)]
mod saved_back_tests {
    /// A protected index that cannot be written back says read only and why, never that it is saved.
    #[test]
    fn a_read_only_index_is_not_promised_a_save() {
        let why = "data.sah's recipe cannot write it back: its script only decodes".to_owned();
        let words = super::saved_back("saved back through the same recipe", Some(why.clone()));
        assert!(words.starts_with("read only") && words.contains(&why));
        assert!(!words.contains("saved back"));
        assert_eq!(
            super::saved_back("saved back through the same recipe", None),
            "saved back through the same recipe"
        );
    }
}
