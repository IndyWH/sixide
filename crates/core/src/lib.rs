//! What the Sixide plugin and the desktop app have in common, apart from the window.

#![deny(unsafe_code)]

pub mod arp;
pub mod audio;
pub mod banks;
pub mod chords;
pub mod denormals;
pub mod own;
pub mod params;
pub mod shared;
pub mod state;

pub use audio::{AudioCore, Transport};
pub use shared::{Command, HostEvent, Shared};
pub use state::Settings;
pub use sixide_engine as engine;
