//! The registry of client profiles: for each episode the studio knows, the form each of its tables is in, and the
//! profiles a user adds on top of one of them for a client that mixes episodes or was changed by hand.
//!
//! A built-in profile is not written down here a second time. It is made of what the readers and writers already
//! hold: a table's forms are the [`episode::targets`] of its episode, its envelope [`episode::sealed`]'s answer. So
//! the registry cannot say another thing than the code does.
//!
//! A custom profile is data only: an id, a name, the profile it stands on and, table by table, the one form its
//! client keeps that table in. It holds no key, no path and nothing that runs. [`resolve`] refuses, by name, a profile
//! that stands on none, on itself through others, or that names a table or a form the studio has none of; what it
//! refuses is left out and the others still resolve.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::Kind;
use super::episode::{self, Episode, Target};

/// The version of the registry and of a custom profile's file. A file of a later one is refused, never half read.
pub const VERSION: u32 = 1;
/// A custom profile stands on a built-in one through at most this many others.
const DEPTH: usize = 8;
/// The most custom profiles read; a folder holding more says so.
pub const MOST: usize = 64;
const NAME_MAX: usize = 80;
const NOTES_MAX: usize = 2000;
const ID_MAX: usize = 40;
/// Names Windows keeps for devices: a profile is kept as `<id>.json`, and no file can be named so.
const DEVICES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

const EPISODES: [(Episode, u8, &str); 4] = [
    (Episode::Ep4, 4, "ep4"),
    (Episode::Ep5, 5, "ep5"),
    (Episode::Ep6, 6, "ep6"),
    (Episode::Ep8, 8, "ep8"),
];

/// One form a table can be in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Form {
    /// The format's id, as the Format menu sends it ([`Target::id`]).
    pub id: &'static str,
    pub label: &'static str,
    /// The client of the form's episode keeps the file in the legacy envelope.
    pub sealed: bool,
    /// What is not proven of it, or what it is written over.
    pub note: Option<&'static str>,
}

/// A table of a profile: the forms its client's file is expected in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableForms {
    /// The table's file, as the client names it (`Item.SData`).
    pub table: &'static str,
    pub forms: Vec<Form>,
    /// A custom profile (this one or one it stands on) names the one form; else the forms are the episode's own.
    pub pinned: bool,
}

/// A profile as the registry gives it: a built-in one, or a custom one with what it stands on filled in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub builtin: bool,
    /// The profile it stands on; none for a built-in one.
    pub inherits: Option<String>,
    /// The built-in profile at the end of that chain (itself, for a built-in one).
    pub base: &'static str,
    pub episode: u8,
    /// The number after `SAH` in the index of that episode's client: 0 in Episodes 4 to 6, 1 in Episode 8. It tells
    /// Episode 8 from the others and none of the others apart.
    pub index_version: u32,
    pub tables: Vec<TableForms>,
    pub notes: String,
    /// Where its rules come from.
    pub evidence: String,
}

/// A custom profile as its file holds it. An unknown key is refused, so a misspelt one is never silently dropped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Custom {
    /// The registry version the file was written for.
    pub registry: u32,
    pub id: String,
    pub name: String,
    /// The profile it stands on: a built-in one (`ep4`, `ep5`, `ep6`, `ep8`) or another custom one.
    pub inherits: String,
    /// The one form of a table, by the table's file name: `"Item.SData": "ep6-132"`.
    #[serde(default)]
    pub tables: BTreeMap<String, String>,
    #[serde(default)]
    pub notes: String,
}

/// Why a custom profile was left out, or what is odd about one that resolved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    /// The profile's id as its file gives it.
    pub profile: String,
    pub text: String,
}

fn form(target: &Target) -> Form {
    Form {
        id: target.id,
        label: target.label,
        sealed: episode::sealed(target.episode, target.file),
        note: target.note,
    }
}

/// The tables of `episode`: each kind that has a form in it, with those forms in the Format menu's order.
fn tables_of(episode: Episode) -> Vec<TableForms> {
    let table = |kind: Kind| {
        let own = episode::targets(kind)
            .iter()
            .filter(|t| t.episode == episode);
        let forms: Vec<Form> = own.map(form).collect();
        (!forms.is_empty()).then(|| TableForms {
            table: kind.file_name(),
            forms,
            pinned: false,
        })
    };
    Kind::ALL.into_iter().filter_map(table).collect()
}

/// The built-in profiles: Episodes 4, 5, 6 and 8, each with the forms the studio's own readers and writers hold.
pub fn builtins() -> Vec<Profile> {
    let one = |(episode, number, id): (Episode, u8, &'static str)| Profile {
        id: id.to_owned(),
        name: format!("Episode {number}"),
        builtin: true,
        inherits: None,
        base: id,
        episode: number,
        index_version: u32::from(episode == Episode::Ep8),
        tables: tables_of(episode),
        notes: String::new(),
        evidence: format!(
            "Built in (registry version {VERSION}): each table's forms are the ones the studio reads and writes for \
             Episode {number}, and a form that is not proven on a real file says so."
        ),
    };
    EPISODES.into_iter().map(one).collect()
}

/// Why `id` is no id of a custom profile, or `None`: lower-case letters, digits and hyphens, a letter or digit first.
fn bad_id(id: &str) -> Option<String> {
    let first = id
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let rest = id
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if first && rest && id.len() <= ID_MAX && !DEVICES.contains(&id) {
        return None;
    }
    if DEVICES.contains(&id) {
        return Some(
            "its id is a name Windows keeps for a device, so no file can have it".to_owned(),
        );
    }
    Some(format!(
        "its id must be 1 to {ID_MAX} lower-case letters, digits or hyphens, starting with a letter or digit"
    ))
}

/// What is wrong with `custom` by itself, before what it stands on is looked up; empty when nothing is.
fn own_faults(custom: &Custom) -> Vec<String> {
    let mut faults = Vec::new();
    if custom.registry == 0 || custom.registry > VERSION {
        faults.push(format!(
            "it is written for registry version {}, and this studio reads version {VERSION}",
            custom.registry
        ));
    }
    faults.extend(bad_id(&custom.id));
    if EPISODES.iter().any(|(_, _, id)| *id == custom.id) {
        faults.push("its id is a built-in profile's".to_owned());
    }
    let name = custom.name.trim();
    if name.is_empty() || name.chars().count() > NAME_MAX {
        faults.push(format!("its name must be 1 to {NAME_MAX} characters"));
    }
    if custom.notes.chars().count() > NOTES_MAX {
        faults.push(format!("its notes are longer than {NOTES_MAX} characters"));
    }
    for (table, wanted) in &custom.tables {
        let Some(kind) = Kind::of_name(table).filter(|k| !episode::targets(*k).is_empty()) else {
            faults.push(format!("{table} is no table the studio has a form of"));
            continue;
        };
        let ids: Vec<&str> = episode::targets(kind).iter().map(|t| t.id).collect();
        if !ids.contains(&wanted.as_str()) {
            faults.push(format!(
                "{table} has no form \"{wanted}\" (its forms: {})",
                ids.join(", ")
            ));
        }
    }
    faults
}

/// The chain of `custom` down to its built-in profile: the customs it stands on, nearest first, and that built-in.
fn chain<'a>(
    custom: &'a Custom,
    customs: &'a [Custom],
    builtins: &'a [Profile],
) -> Result<(Vec<&'a Custom>, &'a Profile), String> {
    let mut seen = vec![custom.id.as_str()];
    let mut over = Vec::new();
    let mut parent = custom.inherits.as_str();
    loop {
        if let Some(base) = builtins.iter().find(|b| b.id == parent) {
            return Ok((over, base));
        }
        if seen.contains(&parent) {
            return Err(format!(
                "it stands on itself: {} -> {parent}",
                seen.join(" -> ")
            ));
        }
        if over.len() >= DEPTH {
            return Err(format!(
                "it stands on more than {DEPTH} profiles, one on the other"
            ));
        }
        let Some(next) = customs.iter().find(|c| c.id == parent) else {
            return Err(format!(
                "it stands on \"{parent}\", which is no profile here"
            ));
        };
        if !own_faults(next).is_empty() {
            return Err(format!(
                "it stands on \"{parent}\", which is itself refused"
            ));
        }
        seen.push(parent);
        over.push(next);
        parent = next.inherits.as_str();
    }
}

/// `tables` with `pins`: a pinned table has that one form, whatever episode it is of.
fn pinned(mut tables: Vec<TableForms>, pins: &BTreeMap<String, String>) -> Vec<TableForms> {
    for (table, wanted) in pins {
        let Some(kind) = Kind::of_name(table) else {
            continue;
        };
        let Some(target) = episode::targets(kind).iter().find(|t| t.id == wanted) else {
            continue;
        };
        let one = TableForms {
            table: kind.file_name(),
            forms: vec![form(target)],
            pinned: true,
        };
        match tables.iter_mut().find(|t| t.table == one.table) {
            Some(held) => *held = one,
            None => tables.push(one),
        }
    }
    tables
}

/// Every profile: the built-in ones, then each of `customs` that resolves, in their order; and what is said of the
/// others. One refused profile refuses those that stand on it and no other.
pub fn resolve(customs: &[Custom]) -> (Vec<Profile>, Vec<Diagnostic>) {
    let builtins = builtins();
    let mut profiles = builtins.clone();
    let mut said = Vec::new();
    let mut say = |custom: &Custom, text: String| {
        said.push(Diagnostic {
            profile: custom.id.clone(),
            text,
        });
    };
    for (at, custom) in customs.iter().enumerate() {
        if at >= MOST {
            say(
                custom,
                format!("left out: more than {MOST} custom profiles"),
            );
            continue;
        }
        let mut faults = own_faults(custom);
        if customs[..at].iter().any(|c| c.id == custom.id) {
            faults.push("another profile here has its id".to_owned());
        }
        let found = chain(custom, customs, &builtins);
        if let Err(why) = &found {
            faults.push(why.clone());
        }
        let (Ok((over, base)), true) = (found, faults.is_empty()) else {
            say(custom, format!("left out: {}", faults.join("; ")));
            continue;
        };
        // The pins of what it stands on first, the farthest first, then its own over them.
        let mut tables = base.tables.clone();
        for parent in over.iter().rev() {
            tables = pinned(tables, &parent.tables);
        }
        profiles.push(Profile {
            id: custom.id.clone(),
            name: custom.name.trim().to_owned(),
            builtin: false,
            inherits: Some(custom.inherits.clone()),
            base: base.base,
            episode: base.episode,
            index_version: base.index_version,
            tables: pinned(tables, &custom.tables),
            notes: custom.notes.clone(),
            evidence: format!(
                "A custom profile on {}: the forms it names are its own word, the others {}'s.",
                base.name, base.name
            ),
        });
    }
    (profiles, said)
}

/// Whether a table of `kind` whose bytes are the forms `own` (the ids [`episode::form`] gives) is in a form
/// `profile` expects: `None` when it is, or when the profile says nothing of that table; else the forms it expects.
pub fn expected<'a>(profile: &'a Profile, kind: Kind, own: &[&str]) -> Option<&'a TableForms> {
    let table = profile
        .tables
        .iter()
        .find(|t| t.table == kind.file_name())?;
    let fits = table.forms.iter().any(|f| own.contains(&f.id));
    (!fits).then_some(table)
}

#[cfg(test)]
#[path = "profiles_tests.rs"]
mod tests;
