//! The files a row of an old client's `.MLT`, `.ITM` or `.MON` names, and the rows that
//! name a file. An `.MLT` or `.ITM` row names its mesh and its texture by their places in the file's two name lists,
//! `meshes` and `textures`; the files are beside the list, in `3DC` (an `.ITM`'s in
//! `3DO`) and `DDS`. A `.MON` record holds its
//! parts' names and its clips' itself, the clips in `ANI`, and an `.ALT` action its
//! clip's.

use serde::Serialize;

use crate::error::Result;
use crate::fb::{Schema, Table};
use crate::file_name::decode_ansi;
use crate::sdata::fields::{bytes_of, int_of, tables_of};
use crate::tables::Step;

/// What a list names a file as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Mesh,
    Texture,
    Clip,
}

/// A file a row names: its place, its name, and its file in the client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Named {
    #[serde(skip)]
    pub kind: Kind,
    /// Its place in the list's names (an `.MLT` or `.ITM`), or the part's or the clip's in its record.
    pub at: usize,
    /// What the row uses it as, in words.
    pub what: String,
    pub name: String,
    pub path: String,
}

/// The motions of a `.MON` record's nine clips, as its page names them (`forms.ts` `CLIPS`).
const CLIPS: [&str; 9] = [
    "walk",
    "run",
    "attack 1",
    "attack 2",
    "attack 3",
    "death",
    "idle",
    "hit",
    "idle fidget",
];

/// The client's word for no clip, spelled so.
pub const NO_CLIP: &str = "LOAD";

/// How a list names its files, by its extension.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// `.MLT` and `.ITM`: by places in two name lists.
    Lists,
    /// `.MON`: in each record.
    Records,
    /// `.ALT`: in each action.
    Actions,
}

fn form(path: &str) -> Form {
    match path.rsplit('.').next().unwrap_or("") {
        ext if ext.eq_ignore_ascii_case("mon") => Form::Records,
        ext if ext.eq_ignore_ascii_case("alt") => Form::Actions,
        _ => Form::Lists,
    }
}

/// The name in `field`, up to its NUL, as the client reads it.
fn name(schema: &Schema, table: &Table, field: &str) -> Result<String> {
    let bytes = bytes_of(schema, table, field)?;
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    Ok(decode_ansi(&bytes[..end]))
}

/// Every file row `row` names, as what, at which place and by which name.
fn row_names(
    form: Form,
    schema: &Schema,
    row: &Table,
    lists: &[Vec<String>; 2],
) -> Result<Vec<(Kind, usize, String)>> {
    let mut out = Vec::new();
    match form {
        Form::Lists => {
            let fields = [(Kind::Mesh, "mesh"), (Kind::Texture, "texture")];
            for ((kind, field), names) in fields.into_iter().zip(lists) {
                // A negative or out-of-range place names none.
                let at = int_of(schema, row, field)? as u32 as i32;
                if let Some((at, name)) = (usize::try_from(at).ok())
                    .and_then(|at| names.get(at).map(|name| (at, name.clone())))
                {
                    out.push((kind, at, name));
                }
            }
        }
        Form::Records => {
            for (at, part) in tables_of(schema, row, "parts")?.iter().enumerate() {
                out.push((Kind::Mesh, at, name(schema, part, "mesh")?));
                out.push((Kind::Texture, at, name(schema, part, "texture")?));
            }
            for (at, clip) in tables_of(schema, row, "animations")?.iter().enumerate() {
                let name = name(schema, clip, "bytes")?;
                if name != NO_CLIP {
                    out.push((Kind::Clip, at, name));
                }
            }
        }
        Form::Actions => out.push((Kind::Clip, 0, name(schema, row, "clip")?)),
    }
    out.retain(|(_, _, name)| !name.is_empty());
    Ok(out)
}

/// The rows of a list, and its two name lists when it has them.
fn rows<'a>(
    form: Form,
    schema: &Schema,
    root: &'a Table,
) -> Result<(&'a [Table], [Vec<String>; 2])> {
    let names = |list: &str| -> Result<Vec<String>> {
        (tables_of(schema, root, list)?.iter())
            .map(|t| name(schema, t, "bytes"))
            .collect()
    };
    Ok(match form {
        Form::Lists => (
            tables_of(schema, root, "entries")?,
            [names("meshes")?, names("textures")?],
        ),
        Form::Records => (tables_of(schema, root, "records")?, Default::default()),
        Form::Actions => (tables_of(schema, root, "actions")?, Default::default()),
    })
}

/// The folder a file of the list at `path` is in: `<folder>\3DC` (`3DO` for an `.ITM`), `<folder>\DDS` or `<folder>\ANI`.
fn file_of(path: &str, kind: Kind, name: &str) -> String {
    let folder = path.rsplit_once('\\').map_or("", |(folder, _)| folder);
    let kind = match kind {
        Kind::Texture => "DDS",
        Kind::Clip => "ANI",
        Kind::Mesh if path.to_ascii_lowercase().ends_with(".itm") => "3DO",
        Kind::Mesh => "3DC",
    };
    match folder {
        "" => format!(r"{kind}\{name}"),
        folder => format!(r"{folder}\{kind}\{name}"),
    }
}

/// The files row `row` of the list at `path` (in the client) names, each once (a name in any case is one file).
pub fn of_row(path: &str, schema: &Schema, root: &Table, row: usize) -> Result<Vec<Named>> {
    let form = form(path);
    let (rows, lists) = rows(form, schema, root)?;
    let Some(row) = rows.get(row) else {
        return Ok(Vec::new());
    };
    let mut out: Vec<Named> = Vec::new();
    for (kind, at, name) in row_names(form, schema, row, &lists)? {
        let what = match (kind, form) {
            (Kind::Mesh, Form::Records) => format!("Mesh of part {}", at + 1),
            (Kind::Texture, Form::Records) => format!("Texture of part {}", at + 1),
            (Kind::Clip, Form::Records) => format!("Clip: {}", CLIPS.get(at).unwrap_or(&"other")),
            (Kind::Mesh, _) => "Mesh".to_owned(),
            (Kind::Texture, _) => "Texture".to_owned(),
            (Kind::Clip, _) => "Clip".to_owned(),
        };
        let path = file_of(path, kind, &name);
        if !out
            .iter()
            .any(|known| known.path.eq_ignore_ascii_case(&path))
        {
            out.push(Named {
                kind,
                at,
                what,
                name,
                path,
            });
        }
    }
    Ok(out)
}

/// The rows of the list at `path` that name one of `names` (any case) as a `kind`, each with the place it names it at
/// ([`Named::at`]).
pub fn rows_naming(
    path: &str,
    schema: &Schema,
    root: &Table,
    kind: Kind,
    names: &[impl AsRef<str>],
) -> Result<Vec<(usize, usize)>> {
    let form = form(path);
    let (rows, lists) = rows(form, schema, root)?;
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let named = row_names(form, schema, row, &lists)?;
        let here = (named.iter()).filter(|(k, _, n)| {
            *k == kind
                && names
                    .iter()
                    .any(|name| n.eq_ignore_ascii_case(name.as_ref()))
        });
        out.extend(here.map(|(_, at, _)| (i, *at)));
    }
    Ok(out)
}

/// The colour mask the game looks for beside a body part's texture (a name or a path): `x.dds` has `x_M.dds`, whatever
/// the last four characters are (the `.MLT` reader, ps0032 0x51f6b4). `None` for a shorter name.
pub fn mask_of(texture: &str) -> Option<String> {
    let name = texture.rsplit('\\').next().unwrap_or(texture);
    let (cut, _) = name.char_indices().rev().nth(3)?;
    Some(format!(
        "{}_M.dds",
        &texture[..texture.len() - name.len() + cut]
    ))
}

/// The rows of the `.MLT` at `path` whose texture has one of `masks` (names in any case) as its colour mask, each with
/// the texture's place in the name list. No other list's textures have one.
pub fn rows_masked_by(
    path: &str,
    schema: &Schema,
    root: &Table,
    masks: &[impl AsRef<str>],
) -> Result<Vec<(usize, usize)>> {
    if !path.to_ascii_lowercase().ends_with(".mlt") {
        return Ok(Vec::new());
    }
    let textures: Vec<String> = (tables_of(schema, root, "textures")?.iter())
        .map(|t| name(schema, t, "bytes"))
        .collect::<Result<_>>()?;
    let masked: Vec<&str> = (textures.iter())
        .filter(|t| {
            mask_of(t)
                .is_some_and(|mask| (masks.iter()).any(|m| mask.eq_ignore_ascii_case(m.as_ref())))
        })
        .map(String::as_str)
        .collect();
    rows_naming(path, schema, root, Kind::Texture, &masked)
}

/// The folders of `Character` whose `.ALT`s the game reads (ps0032 0x408be7-0x408cad): any other list there, as Episode 8's
/// `Tyro_action.ALT`, is none of its bodies', and has no `ANI6`.
const RACES: [&str; 4] = ["Human", "Elf", "DeathEater", "Vile"];

/// The same clip in the other folder of a race's clips: `<race>\ANI\x` and `<race>\ANI6\x`. The game takes the clips of
/// an `.ALT` from `ANI6` when its CONFIG.INI says ANIMATIONS=1, else from `ANI`, and never from both (ps0032 0x40891d;
/// the file that is not there is not looked for elsewhere, 0x4090a0). `None` for a file in neither folder
/// of one of the [`RACES`].
pub fn other_ani(path: &str) -> Option<String> {
    let (rest, name) = path.rsplit_once('\\')?;
    let (folder, kind) = rest.rsplit_once('\\')?;
    let race = folder.rsplit('\\').next()?;
    if !RACES.iter().any(|r| r.eq_ignore_ascii_case(race)) {
        return None;
    }
    let other = match kind.to_ascii_lowercase().as_str() {
        "ani" => "ANI6",
        "ani6" => "ANI",
        _ => return None,
    };
    Some(format!(r"{folder}\{other}\{name}"))
}

/// Whether the clip at `path` is in an `ANI6` folder.
pub fn in_ani6(path: &str) -> bool {
    (path.rsplit('\\').nth(1)).is_some_and(|folder| folder.eq_ignore_ascii_case("ANI6"))
}

/// Where the list at `path` holds the name that row `row` names at `at`: the value a rename changes.
pub fn name_path(path: &str, kind: Kind, row: usize, at: usize) -> Vec<Step> {
    let field = |name: &str| Step::Field(name.to_owned());
    match (form(path), kind) {
        (Form::Actions, _) => vec![field("actions"), Step::Index(row), field("clip")],
        (Form::Records, Kind::Clip) => vec![
            field("records"),
            Step::Index(row),
            field("animations"),
            Step::Index(at),
            field("bytes"),
        ],
        (Form::Records, _) => vec![
            field("records"),
            Step::Index(row),
            field("parts"),
            Step::Index(at),
            field(if kind == Kind::Mesh {
                "mesh"
            } else {
                "texture"
            }),
        ],
        (Form::Lists, _) => vec![
            field(if kind == Kind::Mesh {
                "meshes"
            } else {
                "textures"
            }),
            Step::Index(at),
            field("bytes"),
        ],
    }
}

/// Where a file of `path` (`<folder>\3DC\<name>`, `\3DO\`, `\DDS\`, `\ANI\` or `\ANI6\`) is named from: the folder its lists are in,
/// its name, and what it is. `None` for a file in no such folder.
pub fn named_from(path: &str) -> Option<(String, String, Kind)> {
    let (rest, name) = path.rsplit_once('\\')?;
    let (folder, kind) = rest.rsplit_once('\\').unwrap_or(("", rest));
    let kind = match kind.to_ascii_lowercase().as_str() {
        "dds" => Kind::Texture,
        "3dc" | "3do" => Kind::Mesh,
        "ani" | "ani6" => Kind::Clip,
        _ => return None,
    };
    Some((folder.to_owned(), name.to_owned(), kind))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::sdata::fields::put_text;
    use crate::tables::legacy_layout::{self, LAYOUT};
    use crate::tables::{TableDocument, raw_file};

    fn mlt() -> TableDocument {
        let mut out = b"ML2".to_vec();
        for list in [&["a.3DC", "b.3DC", "A.3dc"][..], &["a.dds"][..]] {
            out.extend((list.len() as u32).to_le_bytes());
            list.iter().for_each(|n| put_text(&mut out, n.as_bytes()));
        }
        out.extend(4u32.to_le_bytes());
        for (mesh, texture) in [(0i32, 0i32), (1, -1), (2, 0), (-1, -1)] {
            out.extend(mesh.to_le_bytes());
            out.extend(texture.to_le_bytes());
            out.extend(0u32.to_le_bytes());
        }
        let store = legacy_layout::store().unwrap();
        let opened = raw_file::open(*b"MLT_", &out, LAYOUT, &store).unwrap();
        TableDocument::decode(&opened, &store).unwrap()
    }

    #[test]
    fn a_rows_files_and_the_rows_that_name_a_file_are_found_in_any_case() {
        let doc = mlt();
        let path = r"Character\Human\humf_upper.MLT";
        let paths = |row| -> Vec<String> {
            let named = of_row(path, &doc.schema, &doc.root, row).unwrap();
            named.into_iter().map(|n| n.path).collect()
        };
        assert_eq!(
            paths(0),
            [r"Character\Human\3DC\a.3DC", r"Character\Human\DDS\a.dds"]
        );
        assert_eq!(paths(1), [r"Character\Human\3DC\b.3DC"]);
        assert!(paths(3).is_empty() && paths(4).is_empty());
        assert_eq!(
            of_row(r"Item\01.ITM", &doc.schema, &doc.root, 0).unwrap()[0].path,
            r"Item\3DO\a.3DC"
        );
        // Row 2 names the same file by another place of the list.
        assert_eq!(
            rows_naming(path, &doc.schema, &doc.root, Kind::Mesh, &["A.3DC"]).unwrap(),
            [(0, 0), (2, 2)]
        );
        assert_eq!(
            rows_naming(path, &doc.schema, &doc.root, Kind::Texture, &["a.dds"]).unwrap(),
            [(0, 0), (2, 0)]
        );
        assert_eq!(
            named_from(r"Character\Human\DDS\a.dds"),
            Some((r"Character\Human".into(), "a.dds".into(), Kind::Texture))
        );
        assert_eq!(
            named_from(r"Item\3DO\x.3DO"),
            Some(("Item".into(), "x.3DO".into(), Kind::Mesh))
        );
        assert_eq!(named_from(r"Item\x.3DO"), None);
        assert_eq!(
            named_from(r"Character\Human\ANI6\w.ANI").unwrap().2,
            Kind::Clip
        );
    }

    /// ps0032 0x51f6b4 and 0x40891d.
    #[test]
    fn a_body_textures_mask_and_a_clips_other_folder_are_named_as_the_game_names_them() {
        assert_eq!(mask_of("a.dds").as_deref(), Some("a_M.dds"));
        assert_eq!(
            mask_of(r"Character\Elf\DDS\x.y.tga").as_deref(),
            Some(r"Character\Elf\DDS\x.y_M.dds")
        );
        assert_eq!(mask_of(r"DDS\dds"), None);
        let doc = mlt();
        let masked = |path, name| rows_masked_by(path, &doc.schema, &doc.root, &[name]).unwrap();
        let path = r"Character\Human\humf_upper.MLT";
        assert_eq!(masked(path, "A_m.DDS"), [(0, 0), (2, 0)]);
        assert!(masked(path, "a.dds").is_empty());
        assert!(masked(r"Item\01.ITM", "a_M.dds").is_empty());
        let (ani, ani6) = (r"Character\Elf\ANI\w.ANI", r"Character\Elf\ANI6\w.ANI");
        assert_eq!(other_ani(ani).as_deref(), Some(ani6));
        assert_eq!(other_ani(ani6).as_deref(), Some(ani));
        assert_eq!(other_ani(r"Character\Elf\3DC\w.3DC"), None);
        // Episode 8 has the list of such a body, which its game does not read: the clips are in ANI alone.
        assert_eq!(other_ani(r"Character\Tyro\ANI\w.ANI"), None);
        assert_eq!(other_ani(r"Monster\ANI\w.ANI"), None);
        assert!(in_ani6(ani6) && !in_ani6(ani));
    }

    /// `Monster.MON` (MO2): record 0 has two parts of one texture and walks; record 1 shares a part and idles on that clip.
    #[test]
    fn a_mon_records_parts_and_clips_are_its_files_and_each_row_naming_one_is_found() {
        let mut out = b"MO2".to_vec();
        out.extend(2u32.to_le_bytes());
        let records: [(usize, &[&str]); 2] = [(0, &["body.3DC", "head.3DC"]), (6, &["BODY.3dc"])];
        for (slot, meshes) in records {
            put_text(&mut out, b"label");
            out.push(255);
            for at in 0..17 {
                let clip: &[u8] = match at {
                    _ if at == slot => b"w.ANI",
                    1 => b"LOAD",
                    _ => b"",
                };
                put_text(&mut out, clip);
            }
            out.extend((meshes.len() as u32).to_le_bytes());
            for mesh in meshes {
                put_text(&mut out, mesh.as_bytes());
                put_text(&mut out, b"mob.dds");
            }
            out.extend([0u8; 8]);
        }
        let store = legacy_layout::store().unwrap();
        let opened = raw_file::open(*b"MON_", &out, LAYOUT, &store).unwrap();
        let doc = TableDocument::decode(&opened, &store).unwrap();
        let path = r"Monster\Monster.MON";
        let named = of_row(path, &doc.schema, &doc.root, 0).unwrap();
        let shown: Vec<_> = named.iter().map(|n| (&*n.what, &*n.path)).collect();
        assert_eq!(
            shown,
            [
                ("Mesh of part 1", r"Monster\3DC\body.3DC"),
                ("Texture of part 1", r"Monster\DDS\mob.dds"),
                ("Mesh of part 2", r"Monster\3DC\head.3DC"),
                ("Clip: walk", r"Monster\ANI\w.ANI"),
            ]
        );
        let naming = |kind, name| rows_naming(path, &doc.schema, &doc.root, kind, &[name]).unwrap();
        assert_eq!(naming(Kind::Mesh, "body.3DC"), [(0, 0), (1, 0)]);
        assert_eq!(naming(Kind::Texture, "mob.dds"), [(0, 0), (0, 1), (1, 0)]);
        assert_eq!(naming(Kind::Clip, "W.ani"), [(0, 0), (1, 6)]);
        assert!(naming(Kind::Mesh, "mob.dds").is_empty());
        assert_eq!(
            named_from(r"Monster\ANI\w.ANI"),
            Some(("Monster".into(), "w.ANI".into(), Kind::Clip))
        );
    }
}
