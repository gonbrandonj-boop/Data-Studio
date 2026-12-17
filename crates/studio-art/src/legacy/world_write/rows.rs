//! A portal row added after the last, and the last one taken out. The
//! count rule of `world_write.rs` holds: the server finds a portal by its row, so no row before the last ever
//! moves, and there is no middle remove. Every edit is read again by the client's reader (`read_wld`).
//!
//! A new row (556 bytes, `layout.rs` `PORTAL`) holds the world's modelled columns (box, radius, target, destination), its
//! own client values once (the faction and levels, which every episode's game reads), and in every other byte
//! the fill measured in `world_facts`. A range `world_facts` marks as varying refuses the append in words; nothing is
//! guessed.

/// A new portal row's own client values, shown on the page as the row's, never part of its target: the I32
/// faction at 532 and the levels at 536 and 538. One layout in every episode (`layout.rs` `PORTAL`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortalOwn {
    pub faction: i64,
    pub min_level: u16,
    pub max_level: u16,
}

impl Default for PortalOwn {
    /// What the shipped portals for both sides hold (66 of the 67 such rows of the Episode 4, 5 and 6 samples are
    /// faction 0, levels 0 to 999).
    fn default() -> Self {
        Self {
            faction: 0,
            min_level: 0,
            max_level: 999,
        }
    }
}
