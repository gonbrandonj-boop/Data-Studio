//! How many icons across the client cuts a sheet of its icon folder into, asked by the sheet's name.
//!
//! The client has no table of sheets: a row's kind picks the sheet and how wide a cell is ([`item_icon`],
//! [`skill_icon`], [`mall_icon`]). So the answer is found by asking those rules about every kind they know, and it is
//! given only when every rule that draws from the sheet cuts it the same way.

use super::icons::{item_icon, mall_icon, skill_icon};

/// The item types a row can have: the type is a byte of the item's number.
const ITEM_TYPES: std::ops::RangeInclusive<u32> = 1..=255;
/// An icon byte of the first sheet of a kind and one of its second (`item_icon`: from 100 on the second sheet).
const ICON_BYTES: [u8; 2] = [1, 101];
/// The skill sheets the client loads and draws: `icon_skill.tga`, `icon_skill2.dds` and `icon_skill3.dds`, a
/// thousand icons a page; it draws nothing from a later page (`row_icon`, `IconRule::pages`).
const SKILL_PAGES: std::ops::Range<u16> = 0..3;
/// A product's picture of the first page of the item mall and one of its second (`mall_icon`).
const MALL_PICTURES: [u32; 2] = [1, 1001];
/// The sheets only the newer Episode 8 client has, a type each, sixteen across like the pets' (`icon_in`).
const OWN_SHEETS: [&str; 3] = [
    "icon_140_sigil.dds",
    "icon_123_pet.dds",
    "icon_125_mount.dds",
];
const OWN_COLUMNS: u32 = 16;

/// Whether `file` is one of the costume sheets of the newer Episode 8 client: `icon_<type>_skin.dds` (`icon_in`).
fn is_skin_sheet(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    lower
        .strip_prefix("icon_")
        .and_then(|rest| rest.strip_suffix("_skin.dds"))
        .and_then(|t| t.parse::<u32>().ok())
        // Only the name the client itself makes: no leading zero or sign that a number's parse would let by.
        .is_some_and(|t| {
            matches!(t, 201..=215 | 219 | 234) && lower == format!("icon_{t}_skin.dds")
        })
}

/// How many icons across the client cuts the sheet `file` of `interface\icon` into; `None` for a file no rule of the
/// client draws an icon from, and for one two rules cut differently. A cell is as high as it is wide
/// (`Rect::icon`, region.rs), so the rows follow from the sheet's own size.
pub fn sheet_columns(file: &str) -> Option<u32> {
    let is = |name: &str| name.eq_ignore_ascii_case(file);
    let mut found: Vec<u32> = Vec::new();
    let mut note = |columns: u32| {
        if !found.contains(&columns) {
            found.push(columns);
        }
    };
    for item_type in ITEM_TYPES {
        for icon in ICON_BYTES {
            let Some(cell) = item_icon(item_type, 0, icon) else {
                continue;
            };
            if is(&cell.file) || cell.fallback.as_deref().is_some_and(is) {
                note(cell.columns);
            }
        }
    }
    for page in SKILL_PAGES {
        let cell = skill_icon(page * 1000 + 1);
        if is(&cell.file) {
            note(cell.columns);
        }
    }
    for picture in MALL_PICTURES {
        let cell = mall_icon(picture);
        if is(&cell.file) {
            note(cell.columns);
        }
    }
    if OWN_SHEETS.iter().any(|name| is(name)) || is_skin_sheet(file) {
        note(OWN_COLUMNS);
    }
    match found.as_slice() {
        [columns] if *columns > 1 => Some(*columns),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_is_cut_as_the_rows_that_draw_from_it_cut_it() {
        // A sword's sheet: four across (item_icon, the default group).
        assert_eq!(sheet_columns("01.dds"), Some(4));
        assert_eq!(
            sheet_columns("101.dds"),
            Some(4),
            "the second sheet of a kind"
        );
        // The quest sheets: eight across; lapis: eight (category 30).
        assert_eq!(sheet_columns("icon_quest.dds"), Some(8));
        assert_eq!(sheet_columns("icon_rapis.dds"), Some(8));
        // The sheets cut sixteen across.
        for file in [
            "icon_somo1.dds",
            "icon_somo2.dds",
            "icon_somo3.dds",
            "icon_pet.dds",
            "icon_wing.dds",
            "icon_DualLayer.dds",
        ] {
            assert_eq!(sheet_columns(file), Some(16), "{file}");
        }
        assert_eq!(sheet_columns("icon_skill.tga"), Some(16));
        assert_eq!(sheet_columns("icon_skill2.dds"), Some(16));
        assert_eq!(sheet_columns("icon_123_pet.dds"), Some(16));
        assert_eq!(sheet_columns("icon_204_skin.dds"), Some(16));
    }

    #[test]
    fn a_name_is_matched_whatever_its_case_and_no_other_file_is_a_sheet() {
        assert_eq!(sheet_columns("ICON_PET.DDS"), Some(16));
        assert_eq!(sheet_columns("icon_dualLAYER.dds"), Some(16));
        // The backpack is one picture, not a sheet of cells.
        assert_eq!(sheet_columns("backpack.tga"), None);
        assert_eq!(sheet_columns("dem_face004.dds"), None);
        assert_eq!(sheet_columns("icon_999_skin.dds"), None);
        assert_eq!(sheet_columns("icon_0204_skin.dds"), None);
        assert_eq!(sheet_columns("icon_+204_skin.dds"), None);
        // The client draws from three skill pages; a later page's file is no sheet of its.
        assert_eq!(sheet_columns("icon_skill3.dds"), Some(16));
        assert_eq!(sheet_columns("icon_skill4.dds"), None);
        assert_eq!(sheet_columns(""), None);
    }

    #[test]
    fn every_sheet_an_item_draws_from_has_one_answer_or_none() {
        // No rule's sheet may be answered with another rule's width: where two rules disagree the answer is None.
        for item_type in ITEM_TYPES {
            for icon in ICON_BYTES {
                let Some(cell) = item_icon(item_type, 0, icon) else {
                    continue;
                };
                if let Some(columns) = sheet_columns(&cell.file) {
                    assert_eq!(columns, cell.columns, "type {item_type}, {}", cell.file);
                }
            }
        }
    }
}
