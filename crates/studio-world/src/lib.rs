//! The history, saved copies, problems and notes of an old client's map: its server `.svmap` and its client `.wld`
//! together. Everything is kept in a folder of the studio's own, never in the client's or the server's files.
//!
//! This is the old-client arm of the private studio's world crate, made simple: each Save keeps a copy of each half
//! that changed and says, row by row, what changed. Nothing here needs Tauri.

mod clip;
mod drafts;
mod kept;
mod linked;
pub mod model_import;
mod moved;
mod notes;
mod outline;
mod placed;
mod problems;
mod rows;
mod spots;
mod stamps;
mod store;
mod unsaved;
mod walked;
mod walls;

pub use clip::{Clip, Clips};
pub use drafts::{Draft, DraftPut, Drafts, MOST_DRAFT_BYTES};
pub use linked::{Linked, LinkedCopy};
pub use moved::{How, Moved, moved, place_of};
pub use notes::{Note, Notes};
pub use outline::{Folder, Outline, Outlines, Thing};
pub use problems::{Problem, problems};
pub use rows::{Change, List, changes, client_rows, server_rows};
pub use spots::{Spot, Spots};
pub use stamps::{Stamp, Stamps, Version};
pub use store::{
    Before, Entry, Half, HalfSave, LEAST_KEPT, LONGEST_SNAPSHOT, MOST_SNAPSHOTS, Store, Usage,
};
pub use unsaved::{ClientLeft, MOST_UNSAVED_BYTES, ServerLeft, Unsaved, unsaved_under};
pub use walked::{Mark, Walked, marks_under, matters};
pub use walls::{Walls, wall_problems};

/// Every error here is plain words for the window.
pub type Result<T> = std::result::Result<T, String>;

#[cfg(test)]
mod clip_tests;
#[cfg(test)]
mod tests;
