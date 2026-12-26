//! An old client's table file's exact form in words, for the Inspector: the form its reader
//! read it in ([`super::file::open`]'s [`SDataFormat`], or an Episode 8 file by [`Ep8Format::of_name`]), never found
//! another way.

use super::ep8_file::Ep8Format;
use super::episode_item::{STUDIO_RECORD, studio_as_wide};
use super::file::{SDataFormat, own_envelope};
use super::item::{EP54_RECORD, EP64_RECORD};
use super::monster::{COLOUR, MonsterFile, TAIL};
use super::monster_ex::{BODY, MonsterExFile};
use super::npc_quest::RESULTS;
use super::skill::LEVELS;
use super::{Kind, envelope};

/// The file `name` (its bytes `bytes`) as [`super::file::open`] read it, in `format`. `episode8`: it is in an Episode 8
/// client (a version-1 index), whose `.SData` tables read here are its legacy ones.
pub fn table(name: &str, format: &SDataFormat, bytes: &[u8], episode8: bool) -> String {
    let form = match format.kind {
        Kind::Item if format.ep54 => format!(" in Episode 4/5's form ({EP54_RECORD}-byte items)"),
        // shStudio's 132-byte items open as Episode 6.4's 134 (`file::open`): named by the same test.
        Kind::Item if plain(bytes).is_some_and(|b| studio_as_wide(&b).is_some()) => {
            format!(" in Episode 6's form ({STUDIO_RECORD}-byte items)")
        }
        Kind::Item => format!(" in Episode 6's form ({EP64_RECORD}-byte items)"),
        Kind::Monster => match monster_colours(bytes) {
            true => format!(
                " in Episode 8's form ({}-byte records with a colour)",
                TAIL + COLOUR
            ),
            false => format!(" in Episode 4 to 6's form ({TAIL}-byte records)"),
        },
        Kind::Skill | Kind::NpcSkill => match format.old {
            Some(3) => " in Episode 4's form (3 levels per skill)".to_owned(),
            Some(n) => format!(" in Episode 5's form ({n} levels per skill)"),
            None => format!(" in Episode 6's form ({LEVELS} levels per skill)"),
        },
        Kind::NpcQuest => match format.old {
            Some(n) => format!(" in Episode 4/5's form ({n} results per quest)"),
            None => format!(" in Episode 6's form ({RESULTS} results per quest)"),
        },
        Kind::MonsterEx => match MonsterExFile::parse(bytes).is_ok_and(|f| f.colours.is_some()) {
            true => format!(
                ", the old server's monsters ({} bytes a record, with a colour)",
                BODY + COLOUR
            ),
            false => format!(", the old server's monsters ({BODY} bytes a record)"),
        },
        _ => String::new(),
    };
    let legacy = if episode8 {
        ", Episode 8's legacy table"
    } else {
        ""
    };
    let sealed = if format.sealed { "encrypted" } else { "plain" };
    format!("{name}{legacy}{form}, {sealed}")
}

/// A table's plain body, out of its envelope when it has one.
fn plain(bytes: &[u8]) -> Option<Vec<u8>> {
    envelope::open(bytes).ok()
}

/// Whether a Monster.SData's records carry Episode 8's colour, as [`MonsterFile::parse`] reads its plain body.
fn monster_colours(bytes: &[u8]) -> bool {
    plain(bytes)
        .and_then(|b| MonsterFile::parse(&b).ok())
        .is_some_and(|f| !f.colours.is_empty())
}

/// An Episode 8 file named `name` (its bytes `bytes`) of `format`, read as its reader reads it: one language's texts
/// (`is_text`), or the data file with `texts`, the languages of the text files read beside it (none: it was read
/// without them). Its envelope is the one the client reads it through ([`own_envelope`]).
pub fn ep8(
    name: &str,
    format: &Ep8Format,
    is_text: bool,
    bytes: &[u8],
    texts: &[String],
) -> String {
    let sealed = match envelope::is_enveloped(bytes) {
        false => "plain",
        true if own_envelope(name) => "encrypted in Episode 8's own envelope",
        true => "encrypted",
    };
    if is_text {
        let language = language(name, format).map_or(String::new(), |l| format!("{l} "));
        return format!("{name}: the {language}texts of {}, {sealed}", format.data);
    }
    let what = match format.data {
        "NpcQuest" => "Episode 8's quests",
        _ if format.own_columns() => "an Episode 8 table read by the columns it names itself",
        _ => "Episode 8 BinarySData table",
    };
    match (format.texts, texts) {
        (None, _) => format!("{name}: {what}, {sealed}"),
        (Some(_), []) => format!("{name}: {what}, {sealed}, read without texts"),
        (Some(_), texts) => format!(
            "{name}: {what}, {sealed}, with texts in {} languages beside it · {}",
            texts.len(),
            texts.join(", ")
        ),
    }
}

/// The language a text file of `format` named `name` is in: its name's part after the texts' word (`USA` of
/// `DBItemText_USA.SData`); `None` when its name has none.
pub fn language(name: &str, format: &Ep8Format) -> Option<String> {
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    let words = format.texts.map_or(0, str::len);
    let part = stem.get(words..).unwrap_or_default();
    let part = part.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    (!part.is_empty()).then(|| part.to_owned())
}
