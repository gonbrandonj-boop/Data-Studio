//! The small tables in each episode's form. Each has one legacy form in every
//! client that has it, so a change between the episodes' legacy files is the same body and only the envelope changes
//! ([`super::episode::sealed`]):
//! - `Cash.SData`, in all four clients;
//! - `Character\KillStatus.SData`, in all four, and in Episode 8's
//!   BinarySData as the same legacy file;
//! - `Npc\GuildHouse.SData`, read raw, never in the envelope, Episodes 5, 6 and 8;
//! - `Item\SetItem.SData`, Episodes 6 and 8;
//! - `Item\DualLayerClothes.SData`, Episodes 6 and 8;
//! - `Npc\PriestTalk.SData`, the same 50,985 bytes in all four (no game reader); no target is a table document.
//!
//! A client whose sample has no such file is listed and refused in words: "Episode 4's client has no
//! GuildHouse.SData". Episode 8's BinarySData `DBItemSellData`, `DBSetItemData` (each with six text files) and
//! `DBDualLayerClothesData` are Cash, SetItem and DualLayerClothes as a source and a target ([`db`]).

use super::cash::CashFile;
use super::episode::{Change, Episode, Form, Target};
use super::kill_status::{self, KillStatusFile};
use super::priest_talk::PriestTalkFile;
use super::set_item::SetItemFile;
use super::{Kind, Output, envelope, plain, plain_tables};
use crate::error::{FormatError, Result};

mod db;

/// Episode 8's BinarySData.
const DB: &str = "ep8-db";
/// The bytes of a DualLayerClothes.SData record.
pub(super) const CLOTHES_RECORD: usize = 14;
const OVER: Option<&str> = Some("written over Episode 8's own files, which you choose");

/// A target `id` of `episode`, written as `file`.
const fn target(
    id: &'static str,
    episode: Episode,
    file: &'static str,
    label: &'static str,
) -> Target {
    Target {
        id,
        label,
        episode,
        file,
        note: None,
    }
}

const CASH: &[Target] = &[
    target("ep4", Episode::Ep4, "Cash.SData", "Episode 4 (Cash.SData)"),
    target(
        "ep5",
        Episode::Ep5,
        "Cash.SData",
        "Episode 5 (Cash.SData, as Episode 4's, encrypted)",
    ),
    target(
        "ep6",
        Episode::Ep6,
        "Cash.SData",
        "Episode 6 (Cash.SData, as Episode 4's, encrypted)",
    ),
    target(
        "ep8",
        Episode::Ep8,
        "Cash.SData",
        "Episode 8, legacy file (Cash.SData, as Episode 4's, encrypted)",
    ),
    Target {
        note: Some(
            "written over Episode 8's own files, which you choose; a product whose unknown08 the files have keeps \
             Episode 8's name and texts there, even where its numbers differ (listed)",
        ),
        ..target(
            "ep8-db",
            Episode::Ep8,
            "DBItemSellData.SData",
            "Episode 8, BinarySData (DBItemSellData with its six text files)",
        )
    },
];

const KILL_STATUS: &[Target] = &[
    target(
        "ep4",
        Episode::Ep4,
        "KillStatus.SData",
        "Episode 4 (KillStatus.SData)",
    ),
    target(
        "ep5",
        Episode::Ep5,
        "KillStatus.SData",
        "Episode 5 (KillStatus.SData, as Episode 4's)",
    ),
    target(
        "ep6",
        Episode::Ep6,
        "KillStatus.SData",
        "Episode 6 (KillStatus.SData, as Episode 4's)",
    ),
    target(
        "ep8",
        Episode::Ep8,
        "KillStatus.SData",
        "Episode 8, legacy file (KillStatus.SData, as Episode 4's)",
    ),
    target(
        "ep8-db",
        Episode::Ep8,
        "KillStatus.SData",
        "Episode 8, BinarySData (KillStatus.SData, as Episode 4's)",
    ),
];

const GUILD_HOUSE: &[Target] = &[
    target(
        "ep4",
        Episode::Ep4,
        "GuildHouse.SData",
        "Episode 4 (its client has no GuildHouse.SData)",
    ),
    target(
        "ep5",
        Episode::Ep5,
        "GuildHouse.SData",
        "Episode 5 (GuildHouse.SData)",
    ),
    target(
        "ep6",
        Episode::Ep6,
        "GuildHouse.SData",
        "Episode 6 (GuildHouse.SData, as Episode 5's)",
    ),
    target(
        "ep8",
        Episode::Ep8,
        "GuildHouse.SData",
        "Episode 8, legacy file (GuildHouse.SData, as Episode 5's)",
    ),
];

const SET_ITEM: &[Target] = &[
    target(
        "ep4",
        Episode::Ep4,
        "SetItem.SData",
        "Episode 4 (its client has no SetItem.SData)",
    ),
    target(
        "ep5",
        Episode::Ep5,
        "SetItem.SData",
        "Episode 5 (its client has no SetItem.SData)",
    ),
    target(
        "ep6",
        Episode::Ep6,
        "SetItem.SData",
        "Episode 6 (SetItem.SData, encrypted)",
    ),
    target(
        "ep8",
        Episode::Ep8,
        "SetItem.SData",
        "Episode 8, legacy file (SetItem.SData, as Episode 6's, encrypted)",
    ),
    Target {
        note: OVER,
        ..target(
            "ep8-db",
            Episode::Ep8,
            "DBSetItemData.SData",
            "Episode 8, BinarySData (DBSetItemData with its six text files)",
        )
    },
];

const CLOTHES: &[Target] = &[
    target(
        "ep4",
        Episode::Ep4,
        "DualLayerClothes.SData",
        "Episode 4 (its client has no DualLayerClothes.SData)",
    ),
    target(
        "ep5",
        Episode::Ep5,
        "DualLayerClothes.SData",
        "Episode 5 (its client has no DualLayerClothes.SData)",
    ),
    target(
        "ep6",
        Episode::Ep6,
        "DualLayerClothes.SData",
        "Episode 6 (DualLayerClothes.SData, 14 bytes a record, encrypted)",
    ),
    target(
        "ep8",
        Episode::Ep8,
        "DualLayerClothes.SData",
        "Episode 8, legacy file (DualLayerClothes.SData, as Episode 6's, encrypted)",
    ),
    Target {
        note: OVER,
        ..target(
            "ep8-db",
            Episode::Ep8,
            "DBDualLayerClothesData.SData",
            "Episode 8, BinarySData (DBDualLayerClothesData)",
        )
    },
];

const PRIEST_TALK: &[Target] = &[
    target(
        "ep4",
        Episode::Ep4,
        "PriestTalk.SData",
        "Episode 4 (PriestTalk.SData)",
    ),
    target(
        "ep5",
        Episode::Ep5,
        "PriestTalk.SData",
        "Episode 5 (PriestTalk.SData, the same file)",
    ),
    target(
        "ep6",
        Episode::Ep6,
        "PriestTalk.SData",
        "Episode 6 (PriestTalk.SData, the same file)",
    ),
    target(
        "ep8",
        Episode::Ep8,
        "PriestTalk.SData",
        "Episode 8, legacy file (PriestTalk.SData, the same file)",
    ),
];

/// Whether `kind` is one of the small tables.
pub(super) fn is_small(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Cash
            | Kind::KillStatus
            | Kind::GuildHouse
            | Kind::SetItem
            | Kind::DualLayerClothes
            | Kind::PriestTalk
    )
}

pub(super) fn targets(kind: Kind) -> &'static [Target] {
    match kind {
        Kind::Cash => CASH,
        Kind::KillStatus => KILL_STATUS,
        Kind::GuildHouse => GUILD_HOUSE,
        Kind::SetItem => SET_ITEM,
        Kind::DualLayerClothes => CLOTHES,
        Kind::PriestTalk => PRIEST_TALK,
        _ => &[],
    }
}

/// Whether the client of `episode` has no file of `kind`: none in the real samples.
fn absent(kind: Kind, episode: Episode) -> bool {
    match kind {
        Kind::GuildHouse => episode == Episode::Ep4,
        Kind::SetItem | Kind::DualLayerClothes => matches!(episode, Episode::Ep4 | Episode::Ep5),
        _ => false,
    }
}

fn number(episode: Episode) -> u8 {
    match episode {
        Episode::Ep4 => 4,
        Episode::Ep5 => 5,
        Episode::Ep6 => 6,
        Episode::Ep8 => 8,
    }
}

/// Whether `target` is the legacy form of `kind`: a client that has the file, and no BinarySData table of its own.
pub(super) fn legacy(kind: Kind, target: &Target) -> bool {
    !absent(kind, target.episode) && (target.id != DB || db::of(kind).is_none())
}

/// The bytes a record of `kind` has, when its records have one length.
fn record(kind: Kind) -> Option<usize> {
    match kind {
        Kind::KillStatus => Some(kill_status::RECORD),
        Kind::DualLayerClothes => Some(CLOTHES_RECORD),
        _ => None,
    }
}

/// How much of the plain `body` of `kind` its client reads; refused when `body` is no such table.
fn read(kind: Kind, body: &[u8]) -> Result<usize> {
    Ok(match kind {
        Kind::Cash => CashFile::parse(body)?.write()?.len(),
        Kind::KillStatus => KillStatusFile::parse(body)?.write().len(),
        Kind::SetItem => SetItemFile::parse(body)?.write()?.len(),
        Kind::PriestTalk => PriestTalkFile::parse(body)?.write().len(),
        Kind::DualLayerClothes => {
            let length = plain_tables::clothes_length(body)?;
            if length > body.len() {
                return Err(FormatError::invalid(
                    "DualLayerClothes.SData: its count runs past its records",
                ));
            }
            length
        }
        _ => body.len(),
    })
}

/// The bytes a record of `target`'s one file has; `None` for a table whose records have no one length, a target of
/// several files, or a client without the file.
pub(super) fn row_of(kind: Kind, target: &str) -> Option<usize> {
    let target = targets(kind).iter().find(|t| t.id == target)?;
    legacy(kind, target).then(|| record(kind)).flatten()
}

/// The [`Form`] of `source`: every client's legacy file is the same form; Episode 8's BinarySData has none.
pub(super) fn form(kind: Kind, source: &[(String, Vec<u8>)]) -> Option<Form> {
    if db::of(kind).is_some_and(|t| t.is_db(source)) {
        return Some(Form {
            row: None,
            levels: None,
            targets: vec![DB],
        });
    }
    let [(_, bytes)] = source else { return None };
    read(kind, &plain(kind, bytes).ok()?).ok()?;
    let same = targets(kind).iter().filter(|t| legacy(kind, t));
    Some(Form {
        row: record(kind),
        levels: None,
        targets: same.map(|t| t.id).collect(),
    })
}

/// The files `target` is written over (Episode 8's BinarySData data file, and its six text files when it has texts).
pub(super) fn base_of(kind: Kind, target: &str) -> Vec<String> {
    match db::of(kind) {
        Some(table) if target == DB => table.base_names(),
        _ => Vec::new(),
    }
}

/// The small table `kind` held in `source` (its one file, or Episode 8's BinarySData data file with its text file) in
/// `target`'s form, in the envelope when `sealed`; Episode 8's BinarySData is written over `base` ([`db`]).
pub(super) fn change(
    kind: Kind,
    source: &[(String, Vec<u8>)],
    target: &Target,
    sealed: bool,
    base: &[(String, Vec<u8>)],
) -> Result<Change> {
    if absent(kind, target.episode) {
        return Err(FormatError::invalid(format!(
            "Episode {}'s client has no {}",
            number(target.episode),
            kind.file_name()
        )));
    }
    let table = db::of(kind);
    if let Some(table) = table.filter(|t| t.is_db(source)) {
        if target.id == DB {
            return Err(FormatError::invalid(
                "the table is already Episode 8's BinarySData",
            ));
        }
        let (body, lost, filled) = table.legacy_body(source)?;
        let made = same_body(kind, &body, target, sealed)?;
        return Ok(Change {
            lost,
            filled,
            same: false,
            fields: Vec::new(),
            ..made
        });
    }
    let [(_, bytes)] = source else {
        return Err(FormatError::invalid(format!(
            "this table is one file, {}",
            kind.file_name()
        )));
    };
    match table {
        Some(table) if target.id == DB => table.write_over(&plain(kind, bytes)?, base),
        _ => same_body(kind, bytes, target, sealed),
    }
}

/// `bytes`, a file of `kind`, as `target`'s file: the same body, in the envelope when `sealed` (GuildHouse.SData never);
/// a file already in that state is kept as it is.
fn same_body(kind: Kind, bytes: &[u8], target: &Target, sealed: bool) -> Result<Change> {
    let body = plain(kind, bytes)?;
    read(kind, &body)?;
    let sealed = sealed && kind != Kind::GuildHouse;
    let written = if kind == Kind::GuildHouse || sealed == envelope::is_enveloped(bytes) {
        bytes.to_vec()
    } else if sealed {
        envelope::seal(&body)?
    } else {
        body.clone()
    };
    if plain(kind, &written)? != body {
        return Err(FormatError::invalid(format!(
            "{} does not read back as written, so nothing was made",
            kind.file_name()
        )));
    }
    Ok(Change {
        outputs: vec![Output {
            name: target.file.to_owned(),
            bytes: written,
        }],
        lost: Vec::new(),
        filled: Vec::new(),
        same: true,
        fields: Vec::new(),
    })
}

#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod tests;
