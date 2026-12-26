//! The Sixide sound engine.
//!
//! A Rust port of the engine of [Ultramaster KR-106](https://github.com/kayrockscreenprinting/ultramaster_kr106)
//! by Karl LaRocca and David Mansfield (GPL v3), which models the Roland Juno-60 and Juno-106. Gordon
//! Pearce took apart the 106's own program, on which its envelope, LFO and filter follow. This port has
//! no dependencies and no global state, and allocates nothing while it plays. Its only `unsafe` line picks
//! the build of the voices that suits the processor.

#![deny(unsafe_code)]

pub mod arp;
pub mod chords;
pub mod chorus;
pub mod curves;
pub mod env;
pub mod filter;
pub mod hpf;
pub mod lfo;
pub mod math;
pub mod noise;
pub mod osc;
pub mod resample;
pub mod sound;
pub mod synth;
pub mod tables;
pub mod voice;
pub mod wave;

pub use sound::Sound;
pub use synth::{Event, Host, Keys, NoHost, Param, Synth};
pub use wave::SawTables;

/// The most voices that can sound at once. The hardware has 6 and KR-106 has 10.
pub const MAX_VOICES: usize = 16;
/// The longest stretch worked out in one go. Longer buffers are cut up.
pub const MAX_BLOCK: usize = 512;

/// Voices that are worked out side by side.
pub const LANES: usize = 8;
pub type Lanes = [f32; LANES];

/// Which synth it sounds like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Model {
    J60,
    #[default]
    J106,
}
