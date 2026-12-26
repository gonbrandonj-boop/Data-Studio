//! What the rules know of one record naming another, as a list, and what they do not know.
//!
//! [`relations`] is every reference rule there is ([`RootRules::refs`]), with how far it is followed. [`GAPS`] is what
//! is not followed at all: no rule, the server's own data, or words in a text. A list of what uses a record is whole
//! only where neither a gap nor an unread table stands in it, and `docs/DEPENDENCIES.md` is written from both
//! (`relations_tests.rs` holds the file to them).

use serde::Serialize;

use super::characters::CHAR_ROOTS;
use super::labels::{Formula, Target};
use super::rules::{ROOTS, RootRules};
use super::server_map::map_rules;
use crate::sdata::Kind;
use crate::sdata::episode::{Episode, targets};

/// How far a reference is followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Followed {
    /// Looked up in the table it names: found, or said to lead nowhere.
    LookedUp,
    /// A map: named, and no table says which maps there are.
    NamedOnly,
    /// A drop grade: only the server's items have one.
    ServerOnly,
    /// A place in a list of the same file: followed inside that file, not across the client.
    OwnFile,
}

/// One reference rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Relation {
    /// The table's schema id.
    pub schema: &'static str,
    /// The table or struct that holds the fields.
    pub object: &'static str,
    pub fields: &'static [&'static str],
    pub target: Target,
    pub formula: Formula,
    pub followed: Followed,
}

/// Whether `target` is a place in a list of its own file.
pub fn is_own_file(target: Target) -> bool {
    matches!(
        target,
        Target::MeshFile | Target::TextureFile | Target::Action
    )
}

fn followed(target: Target) -> Followed {
    match target {
        Target::Map => Followed::NamedOnly,
        Target::Grade => Followed::ServerOnly,
        t if is_own_file(t) => Followed::OwnFile,
        _ => Followed::LookedUp,
    }
}

fn every_root() -> impl Iterator<Item = &'static RootRules> {
    ROOTS.iter().chain(CHAR_ROOTS).chain(map_rules())
}

/// Every reference rule, in the order of the rules.
pub fn relations() -> Vec<Relation> {
    every_root()
        .flat_map(|root| {
            root.refs.iter().map(|r| Relation {
                schema: root.schema_id,
                object: r.object,
                fields: r.fields,
                target: r.target,
                formula: r.formula,
                followed: followed(r.target),
            })
        })
        .collect()
}

/// The episodes the studio has a form of the table `schema` for, of the tables that are `.SData` files; `None` for
/// what is no such file (a server's map, a model list, Episode 8's own tables).
pub fn episodes_of(schema: &str) -> Option<Vec<Episode>> {
    // The sigils are a table of Episode 8's `BinarySData` alone (`sdata/ep8_file.rs` `FILES`).
    if schema == "SIGL" {
        return Some(vec![Episode::Ep8]);
    }
    let id: [u8; 4] = schema.as_bytes().try_into().ok()?;
    let kinds = Kind::of_table(id);
    if kinds.is_empty() {
        return None;
    }
    let mut out: Vec<Episode> = Vec::new();
    for target in kinds.iter().flat_map(|&k| targets(k)) {
        if !out.contains(&target.episode) {
            out.push(target.episode);
        }
    }
    Some(out)
}

/// The tables of a client whose every reference rule the made-up client of the tests holds, line for line
/// (`src-tauri/src/checks/graph_tests.rs`). The other rules are of a server's files or of places inside one file,
/// which the index of a client does not read.
pub const HELD_TO_THE_FIXTURE: &[&str] = &["ITEM", "CASH", "SETI", "SKIL", "NPCQ", "SIGL"];

/// Why something is not followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GapWhy {
    /// The studio has no rule for it. Whether the game follows it is not established here.
    NoRule,
    /// It is in the server's data, which a client does not hold.
    Server,
    /// It is words in a text, not a number.
    Text,
    /// Files that no reader of the studio names.
    Files,
    /// Maps: they are read and listed under Maps ([`routes`]), and are no part of what a change reaches.
    Maps,
}

/// Which way a relation that is not followed points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GapSide {
    /// Something may name the record: taking the record away, or giving it another number, may leave that
    /// pointing nowhere, and nothing here can say whether it does.
    NamesIt,
    /// The record names it: files, mostly. Taking the record away leaves nothing of this pointing nowhere.
    ItNames,
    /// A remark on the rules: no relation that is left out.
    Note,
}

/// Something that may name a record, or that a record may name, and is not followed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gap {
    /// The kind of record it is about.
    pub about: Target,
    pub why: GapWhy,
    pub side: GapSide,
    /// What it is, as a line of a list.
    pub what: &'static str,
}

impl Gap {
    /// Whether taking a record of the kind away, or giving it another number, may break this without the studio
    /// seeing it: something names the record by its number, and is not read. Words in a text name no number.
    pub fn may_break(&self) -> bool {
        self.side == GapSide::NamesIt && self.why != GapWhy::Text
    }
}

const fn gap(about: Target, why: GapWhy, side: GapSide, what: &'static str) -> Gap {
    Gap {
        about,
        why,
        side,
        what,
    }
}

/// What is not followed, by the record it is about. Each line is a fact about the studio's rules (`rules.rs` has no
/// rule for it), not a claim about the game.
pub const GAPS: &[Gap] = &[
    gap(
        Target::Item,
        GapWhy::Server,
        GapSide::NamesIt,
        "The monsters that drop it: drops are the server's, by drop grade",
    ),
    gap(
        Target::Item,
        GapWhy::NoRule,
        GapSide::NamesIt,
        "A monster's quest item (its number is counted within item types 27, 28, 29 and 99)",
    ),
    gap(
        Target::Item,
        GapWhy::NoRule,
        GapSide::NamesIt,
        "Episode 8's weapon skins, transformed weapons and sigil effects",
    ),
    gap(
        Target::Item,
        GapWhy::Text,
        GapSide::NamesIt,
        "Quest and NPC text that names it in words",
    ),
    gap(
        Target::Item,
        GapWhy::Files,
        GapSide::ItNames,
        "Its effect and sound files, and a cloak's cloth profile",
    ),
    gap(
        Target::Monster,
        GapWhy::Maps,
        GapSide::NamesIt,
        "The maps that place it: a server's map files, listed under Maps when they can be read",
    ),
    gap(
        Target::Monster,
        GapWhy::NoRule,
        GapSide::NamesIt,
        "A skill that turns its caster into it",
    ),
    gap(
        Target::Monster,
        GapWhy::Files,
        GapSide::ItNames,
        "Its effect and sound files",
    ),
    gap(
        Target::Npc,
        GapWhy::Maps,
        GapSide::NamesIt,
        "The maps that place it: a client's world files and a server's map files, listed under Maps",
    ),
    gap(
        Target::Npc,
        GapWhy::Text,
        GapSide::NamesIt,
        "Quest and NPC text that names it in words",
    ),
    gap(
        Target::Quest,
        GapWhy::NoRule,
        GapSide::NamesIt,
        "A quest's second and third earlier quests",
    ),
    gap(
        Target::Quest,
        GapWhy::Text,
        GapSide::NamesIt,
        "Quest and NPC text that names it in words",
    ),
    gap(
        Target::PlayerSkill,
        GapWhy::NoRule,
        GapSide::NamesIt,
        "The items that teach or cast it, and a monster's \"skills that never hit it\"",
    ),
    gap(
        Target::PlayerSkill,
        GapWhy::Files,
        GapSide::ItNames,
        "Its effect and sound files",
    ),
    gap(
        Target::NpcSkill,
        GapWhy::NoRule,
        GapSide::NamesIt,
        "A monster's attack skills in the client's own monster table (only the server's monster file has a rule)",
    ),
    gap(
        Target::Set,
        GapWhy::NoRule,
        GapSide::Note,
        "Nothing but an item's set number names a set in the rules",
    ),
    gap(
        Target::Map,
        GapWhy::NoRule,
        GapSide::Note,
        "Which maps there are: no table lists them, so a map's number is named and never looked up",
    ),
    gap(
        Target::Map,
        GapWhy::Server,
        GapSide::NamesIt,
        "The portals that lead to it: a client's world files and a server's map files",
    ),
];

/// How far the studio follows a kind of reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    /// Followed both ways, with every state said, and held to a made-up client in the tests.
    Supported,
    /// Followed with a limit that is said where the list is shown.
    Partial,
    /// Not followed: the studio has no reader that names it.
    Unsupported,
    /// It is in data a client does not hold: followed only when that data is given.
    Blocked,
}

/// A way from a record to something that is no row of a table: a file, a text, a map. What "What uses this"
/// shows under Files, Texts and Maps, and what it does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route {
    pub about: Target,
    /// What it leads to, as a line of a list.
    pub what: &'static str,
    pub coverage: Coverage,
    /// The limit, or where it is read, in a sentence.
    pub note: &'static str,
}

const fn route(about: Target, what: &'static str, coverage: Coverage, note: &'static str) -> Route {
    Route {
        about,
        what,
        coverage,
        note,
    }
}

const PER_LANGUAGE: &str = "Episode 8 keeps each language in a file of its own, and every one that is read is \
    listed, with the languages that have no text; an older client's table holds one language";
const FREE_TEXT: &str =
    "Find searches the texts for words; a hit is words that match, never a reference";
const SERVER_MAPS: &str = "the server maps inside the client and those of a linked server Data folder; with no \
    folder linked the window says that a server's maps are not known";

/// The ways that are no reference by number, by the record they start at ([`Route`]).
pub const ROUTES: &[Route] = &[
    route(
        Target::Item,
        "Its icon sheet",
        Coverage::Supported,
        "found, missing, or the sheet the game takes in its place",
    ),
    route(
        Target::Item,
        "The model it picks, and that model's mesh and texture files",
        Coverage::Supported,
        "the list its type reads; an item worn on the body, its row in every body's list; a wing or a pet, through its monster template",
    ),
    route(
        Target::Item,
        "A cloak's cloth profile",
        Coverage::Unsupported,
        "a profile's control records are no rows of a table",
    ),
    route(
        Target::Item,
        "Its name and description",
        Coverage::Supported,
        PER_LANGUAGE,
    ),
    route(
        Target::Item,
        "Texts that mention it in words",
        Coverage::Unsupported,
        FREE_TEXT,
    ),
    route(
        Target::Item,
        "The monsters that drop it",
        Coverage::Blocked,
        "drops are in the server's database, by drop grade: the item's grade is shown as not connected",
    ),
    route(
        Target::Monster,
        "Its model, and that model's mesh, texture and animation files",
        Coverage::Supported,
        "the record of the monsters' model list it picks",
    ),
    route(
        Target::Monster,
        "Its name",
        Coverage::Supported,
        PER_LANGUAGE,
    ),
    route(
        Target::Monster,
        "The maps that place it",
        Coverage::Blocked,
        SERVER_MAPS,
    ),
    route(
        Target::Npc,
        "Its model, and that model's mesh, texture and animation files",
        Coverage::Supported,
        "the record of the NPCs' model list it picks",
    ),
    route(
        Target::Npc,
        "Its name and its talk",
        Coverage::Supported,
        PER_LANGUAGE,
    ),
    route(
        Target::Npc,
        "The client's maps that place it",
        Coverage::Supported,
        "the NPC rows of every world file of the client",
    ),
    route(
        Target::Npc,
        "A server's maps that place it",
        Coverage::Blocked,
        SERVER_MAPS,
    ),
    route(
        Target::Quest,
        "Its name and its texts",
        Coverage::Supported,
        PER_LANGUAGE,
    ),
    route(
        Target::Quest,
        "Texts that mention it in words",
        Coverage::Unsupported,
        FREE_TEXT,
    ),
    route(
        Target::PlayerSkill,
        "Its icon sheet",
        Coverage::Supported,
        "found, missing, or the sheet the game takes in its place",
    ),
    route(
        Target::PlayerSkill,
        "Its name and description",
        Coverage::Supported,
        PER_LANGUAGE,
    ),
    route(
        Target::PlayerSkill,
        "Its effect and sound files",
        Coverage::Unsupported,
        "no reader of the studio names them from a skill",
    ),
    route(
        Target::Costume,
        "Its six part rows, and their mesh and texture files",
        Coverage::Partial,
        "on each body an item wears it on; a costume no item wears draws nothing and lists nothing",
    ),
    route(
        Target::Map,
        "The records a map file names",
        Coverage::Partial,
        "from the file: a world file's NPCs, a server map's monsters, NPCs and portals; a map has no row, so nothing is listed from a map's number",
    ),
];

/// The routes that start at `target`.
pub fn routes_of(target: Target) -> Vec<Route> {
    let about = |r: &&Route| r.about == target;
    ROUTES.iter().filter(about).copied().collect()
}

/// The gaps about `target`.
pub fn gaps_of(target: Target) -> Vec<Gap> {
    let about = |g: &&Gap| g.about == target;
    GAPS.iter().filter(about).copied().collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "relations_tests.rs"]
mod tests;
