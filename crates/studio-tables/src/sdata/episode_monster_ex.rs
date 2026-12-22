//! The two forms of monsterEx.SData (`monster_ex.rs`): 168 bytes a record, and shStudio2's 173 with Episode 8's
//! monster colour behind them. To 173: each monster gets the colour the game draws one without a colour with, as
//! Monster.SData's change does (`episode_monster.rs`). To 168: another colour than that is listed.

use super::episode::{Change, Episode, Form, Lost, Target};
use super::monster::{COLOUR, NEW_COLOUR};
use super::monster_ex::{BODY, MonsterExFile};
use super::{Kind, Output};
use crate::error::{FormatError, Result};

const WIDE: &str = "ex-colour";

pub(super) const TARGETS: &[Target] = &[
    Target {
        id: "ex",
        label: "Without a colour (monsterEx.SData, 168 bytes a monster, Episode 4 to 6)",
        episode: Episode::Ep5,
        file: "monsterEx.SData",
        note: None,
    },
    Target {
        id: WIDE,
        label: "With a colour (monsterEx.SData, 173 bytes a monster, Episode 8)",
        episode: Episode::Ep8,
        file: "monsterEx.SData",
        note: None,
    },
];

pub(super) fn row_of(target: &str) -> Option<usize> {
    let found = TARGETS.iter().find(|t| t.id == target)?;
    Some(if found.id == WIDE {
        BODY + COLOUR
    } else {
        BODY
    })
}

fn read(source: &[(String, Vec<u8>)]) -> Result<MonsterExFile> {
    let [(_, bytes)] = source else {
        return Err(FormatError::invalid("monsterEx.SData is one file"));
    };
    MonsterExFile::parse(bytes)
}

pub(super) fn form(source: &[(String, Vec<u8>)]) -> Option<Form> {
    let wide = read(source).ok()?.colours.is_some();
    let target = TARGETS.iter().find(|t| (t.id == WIDE) == wide)?;
    Some(Form {
        row: row_of(target.id),
        levels: None,
        targets: vec![target.id],
    })
}

pub(super) fn change(source: &[(String, Vec<u8>)], target: &Target) -> Result<Change> {
    let file = read(source)?;
    let wide = target.id == WIDE;
    let same = file.colours.is_some() == wide;
    let mut lost = Vec::new();
    if !wide {
        let colours = file.monsters.iter().zip(file.colours.iter().flatten());
        let other = colours.filter(|(_, c)| **c != NEW_COLOUR);
        let rows: Vec<String> = other.map(|(m, _)| m.id.to_string()).collect();
        if !rows.is_empty() {
            let what = "a colour other than 1, 0, 50, 0 (a 168-byte record has none)";
            lost.push(Lost::monsters(what, rows));
        }
    }
    let mut filled = Vec::new();
    if wide && !same && !file.monsters.is_empty() {
        filled.push(
            "colour 1, 0, 50, 0 (colortype, colorhue, colorsaturation, colorlight) in every monster: what the game \
             draws a monster without a colour with"
                .to_owned(),
        );
    }
    let made = file.with_colour(wide);
    let bytes = made.write();
    if !made.monsters.is_empty() && MonsterExFile::parse(&bytes)? != made {
        return Err(FormatError::invalid(
            "monsterEx.SData does not read back as written, so nothing was made",
        ));
    }
    Ok(Change {
        outputs: vec![Output {
            name: Kind::MonsterEx.file_name().to_owned(),
            bytes,
        }],
        lost,
        filled,
        same,
        fields: Vec::new(),
    })
}
