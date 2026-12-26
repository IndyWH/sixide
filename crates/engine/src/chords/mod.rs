//! The chord sequencer: 16 chords to choose from, and a line of them that plays in time.

pub mod player;
pub mod sets;
pub mod song;
pub mod theory;

pub use player::{Chords, Output, Settings};
pub use song::{Block, Notes, Pad, Part, Song};
