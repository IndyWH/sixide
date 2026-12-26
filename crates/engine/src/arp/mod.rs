//! The arpeggiator: it takes the keys that are held and plays them one after the other.

pub mod pattern;
pub mod player;

pub use pattern::{Chord, Pattern, Settings};
pub use player::{Arp, Hold, Output, Timing, Transport};
