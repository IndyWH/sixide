//! The arp's settings as the panel holds them, turned into what the engine wants.

use std::sync::atomic::Ordering::Relaxed;

use sixide_engine::arp::{Chord, Hold, Settings, Timing, pattern};

use crate::{
    Shared,
    params::index::{ARP, arp as a},
};

/// Quarter notes in a step, for each choice of `ARP_RATES`.
const STEP: [f64; 6] = [1.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125];

pub fn settings(shared: &Shared) -> (Settings, Timing) {
    let v = |i: usize| shared.value(ARP + i);
    let on = |i: usize| v(i) > 0.5;
    let rate = (v(a::RATE) as usize).min(5);
    let settings = Settings {
        steps: v(a::STEPS) as u8,
        triplets: rate == 2 || rate == 4,
        pulse_on: on(a::PULSE_ON),
        pulse_notes: v(a::PULSE_NOTES) as u8,
        beats: v(a::BEATS) as u8,
        turn: v(a::TURN) as u8,
        flips: shared.arp_flips.load(Relaxed),
        pulse_len: v(a::PULSE_LENGTH) / 100.0,
        pulse_vel: v(a::PULSE_LOUDNESS) as u8,
        pulse_octave: v(a::PULSE_OCTAVE) as i8,
        run_on: on(a::RUN_ON),
        shape: v(a::SHAPE) as u8 - 1,
        density: v(a::DENSITY) as u8,
        shift: v(a::SHIFT) as i8,
        octaves: v(a::OCTAVES) as u8,
        run_len: v(a::RUN_LENGTH) / 100.0,
        run_vel: v(a::RUN_LOUDNESS) as u8,
        run_octave: v(a::RUN_OCTAVE) as i8,
        extra: v(a::EXTRA) as u8,
        repeats: v(a::REPEATS) as u8,
        leaps: v(a::LEAPS) as u8,
        only_run: on(a::ONLY_RUN),
        dice: v(a::DICE) as u16,
    };
    let timing = Timing {
        step: STEP[rate],
        swing: v(a::SWING) as f64 / 100.0,
        human: v(a::HUMAN) / 100.0,
        hold: Hold::from_index(v(a::HOLD) as i32),
        in_time: on(a::START),
        tempo: v(a::TEMPO) as f64,
    };
    (settings, timing)
}

/// The chord the arp holds at this moment.
pub fn chord(shared: &Shared) -> Chord {
    let bits = shared.meters.arp_notes.iter().enumerate();
    Chord::from_bits(bits.fold(0, |all, (i, part)| all | (part.load(Relaxed) as u128) << (32 * i)))
}

/// The pattern the arp plays for a chord, for the display.
pub fn pattern(shared: &Shared, chord: &Chord) -> pattern::Pattern {
    let key = pattern::key_of(chord, Some(shared.meters.arp_key.load(Relaxed)));
    pattern::Pattern::new(&settings(shared).0, chord, key)
}
