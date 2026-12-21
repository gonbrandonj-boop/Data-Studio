//! Sounds: RIFF waves, read with the checks a client applies before it plays one.

pub mod import;
pub mod legacy_wave;
pub mod shape;
pub mod wave;

pub use import::ImportReport;
pub use wave::{WaveInfo, inspect as read_sound, wave_to_pcm16_wav};
