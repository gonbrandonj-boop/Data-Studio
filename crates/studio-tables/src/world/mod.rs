//! The world data of the original client (`studio-worldfiles`) and the server's maps, which the grid edits.

pub mod svmap;
pub mod svmap_check;
pub mod walk;

pub use studio_worldfiles::world::{codec, scene};
