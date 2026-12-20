//! An opened client: the files its `data.sah` names and its `data.saf` holds ([`client`]), or a folder of extracted files
//! read as that client ([`extracted`]), and what is written to a folder on the disk.

pub mod assets;
pub mod client;
pub mod extract;
mod extracted;
pub mod folder;
mod folder_held;
pub mod folder_repair;
pub mod folder_write;
mod pack;
pub mod spk;
mod spk_keys;

pub use pack::{ClientArchive, Entry};
