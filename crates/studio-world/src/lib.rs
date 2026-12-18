//! The history, saved copies, problems and notes of an old client's map: its server `.svmap` and its client `.wld`
//! together. Everything is kept in a folder of the studio's own, never in the client's or the server's files.
//!
//! This is the old-client arm of the private studio's world crate, made simple: each Save keeps a copy of each half
//! that changed and says, row by row, what changed. Nothing here needs Tauri.

mod notes;
mod problems;
mod rows;
mod store;
mod walls;

pub use notes::{Note, Notes};
pub use problems::{Problem, problems};
pub use rows::{Change, List, changes, client_rows, server_rows};
pub use store::{Entry, Half, HalfSave, Store};
pub use walls::{Walls, wall_problems};

/// Every error here is plain words for the window.
pub type Result<T> = std::result::Result<T, String>;

#[cfg(test)]
mod tests;
