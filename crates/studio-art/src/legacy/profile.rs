//! A client's format profile: the named set of rules its files are read and written by. Two are verified, and a
//! client is one or the other by the number after `SAH` in its index (`studio-sah`, `sah/mod.rs`: 0 in Episodes 4
//! to 6, 1 in Episode 8); an extracted folder keeps the answer with the folder. Episodes 4, 5 and 6 are one
//! profile because no reader or writer here found a file of theirs that differs: where their game code was read
//! (the `.wld` reader cites all three), it is one layout.
//!
//! [`Profile::differences`] lists every place a reader or writer of this crate takes the profile, format by
//! format, so the difference is said in one place and not only where the code branches.

use serde::Serialize;

/// The rules a client's files are read and written by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Profile {
    /// Episodes 4, 5 and 6: an index of version 0.
    #[serde(rename = "ep4-6")]
    Episodes4To6,
    /// Episode 8: an index of version 1.
    #[serde(rename = "ep8")]
    Episode8,
}

/// One format the profiles read differently, and this profile's rule for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Difference {
    /// The format, as its files are named (`.wld`).
    pub format: &'static str,
    /// The rule, in plain words.
    pub rule: &'static str,
}

/// The formats a profile has a rule of its own for, in the order [`Profile::differences`] lists them.
pub const FORMATS: [&str; 4] = ["data.sah", ".wld", ".smod", ".ani"];

impl Profile {
    /// Both profiles.
    pub const ALL: [Profile; 2] = [Profile::Episodes4To6, Profile::Episode8];

    /// The profile of a client whose index holds `version` after `SAH`; none for a number no known client has.
    pub fn by_index(version: u32) -> Option<Profile> {
        match version {
            0 => Some(Profile::Episodes4To6),
            1 => Some(Profile::Episode8),
            _ => None,
        }
    }

    /// The profile the readers' `episode8` names.
    pub fn of(episode8: bool) -> Profile {
        match episode8 {
            true => Profile::Episode8,
            false => Profile::Episodes4To6,
        }
    }

    /// What the readers and writers of this crate are given.
    pub fn episode8(self) -> bool {
        self == Profile::Episode8
    }

    /// Its name, as shown.
    pub fn name(self) -> &'static str {
        match self {
            Profile::Episodes4To6 => "Episodes 4 to 6",
            Profile::Episode8 => "Episode 8",
        }
    }

    /// This profile's rule for each of [`FORMATS`], in that order. Every other format this crate reads is read
    /// by one rule in both. Tables are not this crate's: an `.SData` has a form of its own in each of Episodes
    /// 4, 5, 6 and 8 (`studio-tables`, `sdata/episode.rs`), chosen table by table.
    pub fn differences(self) -> [Difference; 4] {
        let rules = match self {
            Profile::Episodes4To6 => [
                // `studio-sah`, `sah/mod.rs`: the version and the root folder.
                "The number after SAH is 0, and the root folder has no name.",
                // `world.rs`, `read_by`: "The one place the episodes differ".
                "Twelve bytes follow the effects: kept as they are, not read. Counts are plain numbers.",
                // `smod.rs`, `parse`: `counted`.
                "The collision is a count, then that many meshes.",
                // `uses.rs` and the studio's `ani6.rs`: Episodes 4 to 6 have no second folder.
                "A character's clips are in its race's ANI folder.",
            ],
            Profile::Episode8 => [
                "The number after SAH is 1, and the root folder is named data.",
                // `world.rs`: `ep8_dynamic_objects`, `ep8_records`, and the FL2 refusal.
                "Three lists of moving objects follow the effects (names, 76-byte records, 152-byte pairs): kept as \
                 they are, not read. A field whose first bytes are FL2 is not read.",
                // `smod.rs`, `parse`: `flagged`.
                "The collision is a flag, then one mesh when the flag is not 0.",
                "A character's clips are in its race's ANI folder, or in ANI6 when CONFIG.INI says so.",
            ],
        };
        std::array::from_fn(|i| Difference {
            format: FORMATS[i],
            rule: rules[i],
        })
    }
}

#[cfg(test)]
#[path = "profile_tests.rs"]
mod tests;
