//! The item types added on top of the original ones: a type holds at most 255 ids, so a full one goes on
//! in a second type that behaves as the first. An item's own type stays what it is (its key, its ItemID, its record's
//! bytes); only what decides how it behaves asks [`base_item_type`].

use crate::fb::Schema;

pub fn has_added(_: &Schema) -> bool {
    false
}

pub fn base_item_type(_: &Schema, item_type: u8) -> u8 {
    item_type
}
