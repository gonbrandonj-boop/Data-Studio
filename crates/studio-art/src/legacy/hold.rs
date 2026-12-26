//! Where an old client's game draws the weapon or shield a character holds, and the stance it stands in with it.
//!
//! Read in the Episode 5 game (`game.exe`, static disassembly; addresses are its own):
//! - **The bone.** The game keeps four bone numbers for a character, set by its race, sex and build alone
//!   (00417220: constants, nothing read from an `.ITM`, `.MLT`, `.3DO` or `.3DC`): the weapon hand's, the bow hand's,
//!   the shield arm's and a code for the second weapon's hand. What is equipped first is drawn at the weapon hand's,
//!   a bow or crossbow (types 13 and 14) at the bow hand's (00415d23, its table 00416620); what is equipped second
//!   at the shield arm's, unless it is a second weapon (types 5 and 15), which goes to the other hand (00415cf2).
//!   A bone number is a bone of the clip being played, in the file's order.
//! - **The place.** The item's vertices are drawn with `local * bone * character` (004288b0, row vectors): the bone
//!   is its matrix in the clip's pose at that frame, before any inverse bind of a skinned mesh, and `local` is the
//!   identity, except for type 9, which is turned half round its Z axis and moved 0.04 along X (00428c39).
//! - **The stance.** The item's type picks the rows of the body's action list (`<stem>_action.ALT`): the row it
//!   stands ready in (004cb8c0) and the rows it attacks with, one of them by chance (004cb760).
//!
//! The Episode 4 game holds the same tables byte for byte. The Episode 6 and Episode 8 games hold the same bone
//! numbers and the same rows in the same two functions; the switch from an item type to its rows was not read
//! there. Only one item is drawn here: a second weapon in the other hand is another equipped item.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use crate::model::math::{IDENTITY, Mat4};

/// Where a held part is drawn: at bone `bone` of the clip being played; `turned`, half round its Z axis and 0.04
/// along X first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hold {
    pub bone: u16,
    pub turned: bool,
}

impl Hold {
    /// The matrix before the bone's (`D3DXMatrixRotationZ` of the game's own pi, then `_41 = 0.04`: 00428c39).
    pub fn local(&self) -> Mat4 {
        if !self.turned {
            return IDENTITY;
        }
        let (sin, cos) = std::f32::consts::PI.sin_cos();
        let mut m = IDENTITY;
        (m[0], m[1], m[4], m[5]) = (cos, sin, -sin, cos);
        m[12] = 0.04;
        m
    }
}

/// The item category of the model table `Item\NN.ITM` ([`crate::tables::models::item_model_table`]).
pub fn category(table: &str) -> Option<u8> {
    let name = table.rsplit(['\\', '/']).next()?;
    let digits = name.get(..2)?;
    name[2..]
        .eq_ignore_ascii_case(".itm")
        .then(|| digits.parse().ok())?
}

/// Whether a record of the model table `table` is something a hand holds: a weapon's or a shield's table.
pub fn is_held(table: &str) -> bool {
    category(table).is_some_and(|c| matches!(c, 1..=15 | 19 | 34))
}

/// The weapon hand's, the bow hand's and the shield arm's bone of the body whose files start with `stem` (00417220).
fn bones(stem: &str) -> Option<[u16; 3]> {
    Some(match stem.to_ascii_lowercase().as_str() {
        "humf" | "humm" | "vimr" | "demf" | "demr" => [24, 14, 10],
        "huwf" | "huwm" => [27, 17, 13],
        "elmr" | "vimm" => [22, 14, 10],
        "elmm" => [26, 17, 10],
        "elwr" | "elwm" => [26, 18, 14],
        "viwr" => [30, 20, 16],
        "viwm" => [28, 21, 16],
        "dewf" | "dewr" => [28, 18, 14],
        _ => return None,
    })
}

/// Where the body `stem` holds an item of `category` that is its only one: a shield (19 and 34, equipped second) on
/// the shield arm, a bow or crossbow in the bow hand, any other weapon in the weapon hand. `None`: a body the game
/// has not, or a category no hand holds (only 1 to 15, 19 and 34 have a model table:
/// [`crate::tables::models::item_model_table`]).
pub fn hold(stem: &str, category: u8) -> Option<Hold> {
    let [weapon, bow, shield] = bones(stem)?;
    Some(Hold {
        bone: match category {
            19 | 34 => shield,
            13 | 14 => bow,
            1..=15 => weapon,
            _ => return None,
        },
        turned: category == 9,
    })
}

/// The rows of a body's action list an item is held in: the one it stands ready in, and those it attacks with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stance {
    pub ready: usize,
    pub attacks: RangeInclusive<usize>,
}

/// The stance of an item of `category` (004cb8c0, 004cb760). A shield, like any type without rows of its own, stands
/// in row 0 and has no attack here: for such a type 004cb760 answers row 1, which every body's action list names
/// its walk (`<stem>_001_walk.ANI`, as each weapon's rows are named `..._onready`, `..._thattack01` and so on), and
/// in the game a shield is carried in the stance of the weapon in the other hand.
pub fn stance(category: u8) -> Stance {
    let (ready, last) = match category {
        1 | 3 | 7 => (34, 38),
        2 | 4 | 8 => (23, 27),
        5 => (41, 45),
        6 => (48, 52),
        9 => (64, 68),
        10 => (78, 82),
        11 | 14 => (55, 56),
        12 => (59, 61),
        13 => (30, 31),
        15 => (71, 75),
        _ => (0, 0),
    };
    Stance {
        ready,
        attacks: ready + 1..=last,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::model::math::multiply;

    #[test]
    fn a_model_table_names_its_category() {
        assert_eq!(category(r"Item\01.ITM"), Some(1));
        assert_eq!(category(r"item\34.itm"), Some(34));
        assert_eq!(category("19.ITM"), Some(19));
        assert_eq!(category(r"Item\Item.SData"), None);
        assert_eq!(category(r"Item\1.ITM"), None);
        assert_eq!(category(""), None);
        assert!(is_held(r"Item\15.ITM") && is_held(r"Item\19.ITM") && is_held(r"data\Item\34.ITM"));
        assert!(!is_held(r"Item\16.ITM") && !is_held(r"Item\00.ITM") && !is_held("Monster.MON"));
    }

    #[test]
    fn each_body_holds_by_its_own_bones() {
        // The sixteen bodies, each with the bones the game sets for it (00417220).
        let all = [
            ("humf", [24, 14, 10]),
            ("humm", [24, 14, 10]),
            ("huwf", [27, 17, 13]),
            ("huwm", [27, 17, 13]),
            ("elmr", [22, 14, 10]),
            ("elmm", [26, 17, 10]),
            ("elwr", [26, 18, 14]),
            ("elwm", [26, 18, 14]),
            ("vimr", [24, 14, 10]),
            ("vimm", [22, 14, 10]),
            ("viwr", [30, 20, 16]),
            ("viwm", [28, 21, 16]),
            ("demf", [24, 14, 10]),
            ("demr", [24, 14, 10]),
            ("dewf", [28, 18, 14]),
            ("dewr", [28, 18, 14]),
        ];
        for (stem, [weapon, bow, shield]) in all {
            let at = |category| hold(stem, category).unwrap().bone;
            assert_eq!(
                (at(1), at(13), at(14), at(19), at(34)),
                (weapon, bow, bow, shield, shield),
                "{stem}"
            );
            assert_eq!(
                at(15),
                weapon,
                "{stem}: a second-hand type alone is in the weapon hand"
            );
        }
        assert_eq!(hold("HUMF", 6).unwrap().bone, 24);
        assert!(hold("orcm", 1).is_none());
        // Only type 9 is turned.
        assert!((1..=15).all(|c| hold("humf", c).unwrap().turned == (c == 9)));
        // A category without a model table is in no hand.
        assert!([0, 16, 18, 20, 33, 35, 150].map(|c| hold("humf", c)) == [None; 7]);
    }

    #[test]
    fn a_turned_item_is_half_round_its_z_axis_and_moved_along_x() {
        assert_eq!(
            Hold {
                bone: 0,
                turned: false
            }
            .local(),
            IDENTITY
        );
        let m = Hold {
            bone: 0,
            turned: true,
        }
        .local();
        // A point on +X comes out on -X, moved by 0.04; +Z stays.
        let at = |p: [f32; 3]| {
            let mut v = IDENTITY;
            (v[12], v[13], v[14]) = (p[0], p[1], p[2]);
            let out = multiply(&v, &m);
            [out[12], out[13], out[14]]
        };
        let [x, y, z] = at([1.0, 2.0, 3.0]);
        assert!((x + 0.96).abs() < 1e-5 && (y + 2.0).abs() < 1e-5 && (z - 3.0).abs() < 1e-6);
    }

    #[test]
    fn each_category_has_its_rows() {
        let rows = |c| {
            let s = stance(c);
            (s.ready, *s.attacks.start(), *s.attacks.end())
        };
        assert_eq!(rows(1), (34, 35, 38));
        assert_eq!(rows(3), rows(1));
        assert_eq!(rows(7), rows(1));
        assert_eq!(rows(2), (23, 24, 27));
        assert_eq!(rows(4), rows(2));
        assert_eq!(rows(8), rows(2));
        assert_eq!(rows(5), (41, 42, 45));
        assert_eq!(rows(6), (48, 49, 52));
        assert_eq!(rows(9), (64, 65, 68));
        assert_eq!(rows(10), (78, 79, 82));
        assert_eq!(rows(11), (55, 56, 56));
        assert_eq!(rows(14), rows(11));
        assert_eq!(rows(12), (59, 60, 61));
        assert_eq!(rows(13), (30, 31, 31));
        assert_eq!(rows(15), (71, 72, 75));
        // A shield, and any type without rows of its own: it stands, and attacks with nothing.
        assert_eq!((stance(19).ready, stance(19).attacks.count()), (0, 0));
        assert_eq!(stance(34), stance(19));
        assert_eq!(stance(1).attacks.count(), 4);
        assert_eq!(stance(0), stance(19));
    }
}
