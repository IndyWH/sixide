//! One sound: where every slider and switch stands.

use crate::{
    Model, Synth,
    curves::vibrato_slider,
    synth::Param::{self, *},
};

/// What a sound consists of, in the order in which it is set.
pub const PARTS: [Param; 27] = [
    LfoRate, LfoDelay, Vibrato, Width, Sub, Noise, Hpf, Cutoff, Resonance, FilterEnv, FilterLfo, FilterKeys, Level, Attack,
    Decay, Sustain, Release, PulseOn, SawOn, SubOn, ChorusI, ChorusII, Octave, LfoByHand, WidthBy, EnvDown, Gate,
];

/// True for the parts that are switches, stored as 0, 1, 2 or 3.
pub fn is_switch(p: Param) -> bool {
    matches!(
        p,
        LfoByHand | WidthBy | PulseOn | SawOn | SubOn | Octave | Hpf | EnvDown | Gate | ChorusI | ChorusII
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub name: String,
    pub model: Model,
    /// In the order of `PARTS`.
    pub values: [f32; PARTS.len()],
}

/// The highest pulse width the 106's slider reaches, of 127.
const WIDTH_TOP: f32 = 105.0;

/// Turns a stored number, 0 to 127, into a slider position.
pub fn from_byte(p: Param, byte: u8, model: Model) -> f32 {
    let v = byte as f32;
    match (p, model) {
        _ if is_switch(p) => v,
        (Vibrato, Model::J106) => vibrato_slider(v / 127.0),
        (Width, Model::J106) => f32::min(1.0, v / 127.0 * (127.0 / WIDTH_TOP)),
        _ => v / 127.0,
    }
}

impl Sound {
    pub fn get(&self, p: Param) -> Option<f32> {
        PARTS.iter().position(|q| *q == p).map(|i| self.values[i])
    }

    pub fn apply(&self, synth: &mut Synth) {
        synth.set(Param::Model, if self.model == Model::J60 { 0.0 } else { 1.0 });
        for (p, v) in PARTS.iter().zip(self.values) {
            synth.set(*p, v);
        }
    }
}
