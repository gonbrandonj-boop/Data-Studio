//! Monsters copied or exported from an Episode 8 client's own list ([`crate::fb::Schema::columns`]) and given to another
//! monster list: what that list has no column for is left out, as a save in the other file's form leaves it out.

use super::{BaseType, ColumnView, Session};
use crate::sdata::ep8_tables::MONSTER_WIDE;

/// What a paste of such monsters says, `cut` the columns whose values were cut.
pub(super) fn monsters_left(cut: &[String]) -> String {
    let left =
        "the copied monsters have columns this list does not have: those values were left out";
    match cut.is_empty() {
        true => left.to_owned(),
        false => format!(
            "{left}; only the low byte of {} fits here and was kept",
            cut.join(", ")
        ),
    }
}

/// The colour, which the lists of the older files only show.
const COLOUR: [&str; 4] = ["colortype", "colorhue", "colorsaturation", "colorlight"];

impl Session {
    /// Whether the column names `header` are of such a list, with columns this one, `columns`, does not have.
    pub(super) fn of_wider_monsters(&self, header: &[String], columns: &[ColumnView]) -> bool {
        let names = |name: &str| header.iter().any(|h| h.trim().eq_ignore_ascii_case(name));
        let has = |name: &str| columns.iter().any(|c| c.key.eq_ignore_ascii_case(name));
        let unknown = |h: &String| !h.trim().is_empty() && !has(h.trim());
        self.doc.schema_id == *b"MONS"
            && COLOUR
                .iter()
                .chain(MONSTER_WIDE)
                .all(|n| names(n) && has(n))
            && header.iter().any(unknown)
    }

    /// Cuts the values of `rows`, the lines under `header`, as this list's file does: an attack's skill to its low byte.
    /// Returns the columns where that changed a number.
    pub(super) fn cut_monsters<'a>(
        &self,
        header: &[String],
        columns: &[ColumnView],
        rows: impl Iterator<Item = &'a mut Vec<String>>,
    ) -> Vec<String> {
        let byte = |h: &String| {
            let name = MONSTER_WIDE
                .iter()
                .find(|n| h.trim().eq_ignore_ascii_case(n))?;
            let column = columns.iter().find(|c| c.key == **name)?;
            Some(column.ty == BaseType::UByte.fbs_name())
        };
        let cut: Vec<usize> = (header.iter().enumerate())
            .filter(|(_, h)| byte(h) == Some(true))
            .map(|(i, _)| i)
            .collect();
        let mut changed = vec![false; header.len()];
        for row in rows {
            for &i in &cut {
                if let Some(value) = row.get_mut(i)
                    && let Ok(n) = value.trim().parse::<i64>()
                {
                    changed[i] |= n & 0xFF != n;
                    *value = (n & 0xFF).to_string();
                }
            }
        }
        let names = header.iter().zip(changed).filter(|(_, changed)| *changed);
        names.map(|(h, _)| h.trim().to_owned()).collect()
    }

    /// Whether the column `name` is the colour and only shown here: such a list's own is left out.
    pub(super) fn shown_colour(&self, column: &ColumnView) -> bool {
        !column.editable && COLOUR.contains(&column.key.as_str())
    }
}
