//! An item's 134-byte `fixed_record`. Some of its values have no column of their own (STR, attack, the set): they are
//! columns of the grid here, read and written in the record. The others repeat a column ([`EP64_SLOTS`]): the game's
//! rules read the column, its tooltip the record, so an edit of the column writes both.

use crate::fb::{BaseType, Object};
use crate::sdata::fields::Slot;
use crate::sdata::item::EP64_SLOTS;

/// The list the values are in.
pub const RECORD: &str = "fixed_record";
/// The column that holds an item set's id: the set's name is shown there.
pub const SET_ID: &str = "set_id";

/// A value of the record that no column of the table holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stat {
    pub name: &'static str,
    pub at: usize,
    pub base: BaseType,
    pub note: &'static str,
}

impl Stat {
    pub fn range(&self) -> std::ops::Range<usize> {
        self.at..self.at + self.base.size()
    }
}

const fn word(name: &'static str, at: usize, note: &'static str) -> Stat {
    Stat {
        name,
        at,
        base: BaseType::UShort,
        note,
    }
}

const fn byte(name: &'static str, at: usize, note: &'static str) -> Stat {
    Stat {
        name,
        at,
        base: BaseType::UByte,
        note,
    }
}

/// Offsets (element, effects, constants, speed, absorption, set). `random_stats` is the
/// server's. Values only some kinds of item have (mounts, wings, pets) are in the record editor.
pub const STATS: &[Stat] = &[
    word("attack", 42, "the lowest attack"),
    word("attack_spread", 44, "highest attack = attack + this"),
    word("defense", 46, ""),
    word("resistance", 48, ""),
    word("str", 56, ""),
    word("dex", 58, ""),
    word("rec", 60, ""),
    word("int", 62, ""),
    word("wis", 64, ""),
    word("luc", 66, ""),
    byte("absorption", 69, ""),
    byte("move_speed", 68, "the tooltip shows no number"),
    byte(
        "element",
        37,
        "0 none, 1 to 4 fire, water, earth, wind, 5 to 8 the same at II",
    ),
    word(SET_ID, 80, "a set of the set table; 0 is none"),
    byte(
        "random_stats",
        82,
        "how many; read by the server from its own table",
    ),
    // Episode 8's DBItemData column of that name, at record bytes 114-117: each of the newer client's weapon skins holds
    // the skin of its DBWeaponSkinData rows there (112 of 112 items).
    Stat {
        name: "arg10",
        at: 114,
        base: BaseType::UInt,
        note: "a weapon skin's skin (types 201 to 215, 219, 234: its DBWeaponSkinData rows); a wing's model; others use it otherwise",
    },
];

/// The record's own columns of `object`: those of an item table that has no field of the same name.
pub fn stats(object: &Object) -> impl Iterator<Item = &'static Stat> {
    let item = object.short_name() == "Item" && object.field_index(RECORD).is_some();
    let taken = |s: &&Stat| object.field_index(s.name).is_some();
    STATS.iter().filter(move |s| item && !taken(s))
}

/// An item's key in the numbers people know it by, columns of their own: the key is `(type << 8) | type id`,
/// and the server's ItemID is `type * 1000 + type id` (all 28,782 rows of its Items.csv).
#[derive(Debug, Clone, Copy)]
pub struct KeyPart {
    pub name: &'static str,
    pub base: BaseType,
    pub note: &'static str,
    /// What a refused value should have been.
    pub wants: &'static str,
    /// The part of a key.
    pub of: fn(u64) -> u64,
    /// A key with the part set to a value; `None` when no key has it.
    pub put: fn(u64, u64) -> Option<u64>,
}

/// The column of an item that says the same as `column`: its other name, or its name color, which `record18` and `stroke`
/// both hold.
pub fn twin(column: &str) -> Option<&'static str> {
    Some(match column {
        "name" => "name_text",
        "name_text" => "name",
        "record18" => "stroke",
        "stroke" => "record18",
        _ => return None,
    })
}

pub const KEY: &str = "key";
pub const KEY_PARTS: &[KeyPart] = &[
    KeyPart {
        name: "type",
        base: BaseType::UByte,
        note: "the kind of item; a new one changes the key",
        wants: "a number from 0 to 255",
        of: |key| key >> 8 & 0xFF,
        put: |key, v| (v < 256).then_some(v << 8 | key & 0xFF),
    },
    KeyPart {
        name: "type_id",
        base: BaseType::UByte,
        note: "the item's number in its type; a new one changes the key",
        wants: "a number from 0 to 255",
        of: |key| key & 0xFF,
        put: |key, v| (v < 256).then_some(key & 0xFF00 | v),
    },
    KeyPart {
        name: "item_id",
        base: BaseType::UInt,
        note: "the server's ItemID: type x 1000 + type id; a new one changes the key",
        wants: "type x 1000 + type id, each from 0 to 255",
        of: |key| (key >> 8 & 0xFF) * 1000 + (key & 0xFF),
        put: |_, v| (v / 1000 < 256 && v % 1000 < 256).then_some(((v / 1000) << 8) | (v % 1000)),
    },
];

/// The key's parts as columns of `object`: in an item table that has no field of the same name.
pub fn key_parts(object: &Object) -> impl Iterator<Item = &'static KeyPart> {
    let key = object.field_index(KEY).map(|i| object.fields[i].ty.base);
    let item = object.short_name() == "Item" && key == Some(BaseType::UShort);
    let taken = |p: &&KeyPart| object.field_index(p.name).is_some();
    KEY_PARTS.iter().filter(move |p| item && !taken(p))
}

/// Where the record repeats `column` (its number `index` when the column is a list, else all of it): the first byte and
/// the width of each number.
pub fn copies(column: &str, index: Option<usize>) -> Vec<(usize, usize)> {
    let slot = EP64_SLOTS.iter().find(|(name, _)| *name == column);
    match slot {
        Some(&(_, Slot::Int { at, width })) => vec![(at, width)],
        Some(&(
            _,
            Slot::List {
                at,
                stride,
                count,
                width,
            },
        )) => (0..count)
            .filter(|i| index.is_none_or(|only| only == *i))
            .map(|i| (at + i * stride, width))
            .collect(),
        None => Vec::new(),
    }
}

/// The bytes of a record of `len` bytes that no column holds or repeats: not a column's copy ([`copies`]), not one of
/// [`STATS`], not the type or the id ([`ids`]). What only some kinds of item use is among them (a mount's speed).
pub fn unnamed(len: usize) -> Vec<usize> {
    let mut named = vec![false; len];
    let slots = EP64_SLOTS.iter().flat_map(|(name, _)| copies(name, None));
    let stats = STATS.iter().map(|s| (s.at, s.base.size()));
    let own = ids(0, 0).into_iter().map(|(at, _)| (at, 1));
    for (at, width) in slots.chain(stats).chain(own) {
        named
            .iter_mut()
            .skip(at)
            .take(width)
            .for_each(|n| *n = true);
    }
    (0..len).filter(|&at| !named[at]).collect()
}

/// The bytes that repeat an item's type and id: the tooltip, mounts and wings read the type
/// at 0, the mall and the guild store at 15.
pub fn ids(kind: u8, id: u8) -> [(usize, u8); 4] {
    [(0, kind), (1, id), (14, kind), (15, kind)]
}
