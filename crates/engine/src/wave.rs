//! The other kind of oscillator: saw waves read from tables, one for each octave.
//!
//! It runs at the normal rate and is then brought up to the filter's rate.

use std::f64::consts::PI;

use crate::{
    osc::{SILENT, Waves},
    resample::Up,
};

const SIZE: usize = 4096;
const TABLES: usize = 12;
/// The lowest MIDI note.
const LOWEST_HZ: f32 = 8.176;

/// The tables for one sample rate. They take a moment to work out, so do that away from the audio.
pub struct SawTables {
    tables: Box<[[f32; SIZE]; TABLES]>,
    sample_rate: f32,
}

impl SawTables {
    pub fn new(sample_rate: f32) -> Self {
        let mut tables = Box::new([[0.0; SIZE]; TABLES]);
        for (t, table) in tables.iter_mut().enumerate() {
            let top = LOWEST_HZ * ((t + 1) as f32).exp2();
            let harmonics = ((sample_rate * 0.5 / top) as i32).max(1);
            for (n, out) in table.iter_mut().enumerate() {
                let phase = n as f64 / SIZE as f64;
                let mut v = 0.0;
                for h in 1..=harmonics {
                    v -= (2.0 * PI * h as f64 * phase).sin() / h as f64;
                }
                *out = (v * (2.0 / PI)) as f32;
            }
        }
        Self { tables, sample_rate }
    }

    fn read(table: &[f32; SIZE], phase: f32) -> f32 {
        let at = phase * SIZE as f32;
        let i = at as usize;
        let t = at - i as f32;
        let y = |n: usize| table[(i + SIZE - 1 + n) % SIZE];
        hermite(t, y(0), y(1), y(2), y(3))
    }

    fn blend(&self, phase: f32, (table, share): (usize, f32)) -> f32 {
        let phase = phase - phase.floor();
        let a = Self::read(&self.tables[table], phase);
        let b = Self::read(&self.tables[table + 1], phase);
        a + (b - a) * share
    }

    /// The table for an octave above the lowest note, and how far to go to the next one.
    fn pick(octave: f32) -> (usize, f32) {
        let at = (octave - 1.0).clamp(0.0, (TABLES - 2) as f32);
        (at as usize, at - (at as usize) as f32)
    }
}

/// A smooth curve through four points, between the second and the third.
#[inline]
pub fn hermite(t: f32, y0: f32, y1: f32, y2: f32, y3: f32) -> f32 {
    let c1 = 0.5 * (y2 - y0);
    let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
    ((c3 * t + c2) * t + c1) * t + y1
}

/// One voice.
#[derive(Clone, Copy, Debug)]
pub struct WaveOsc {
    phase: f32,
    odd: bool,
    fades: [f32; 3],
    fade_step: f32,
    up: [Up; 2],
}

impl WaveOsc {
    pub fn new(sample_rate: f32) -> Self {
        let fade_step = 1.0 - (-1.0 / (0.00145 * sample_rate)).exp();
        Self { phase: 0.0, odd: false, fades: [1.0, 1.0, 0.0], fade_step, up: Default::default() }
    }

    pub fn restart(&mut self) {
        self.phase = 0.0;
        self.odd = false;
    }

    /// One sample at the normal rate. `step` is cycles per sample.
    pub fn next(&mut self, tables: &SawTables, step: f32, width: f32, w: &Waves) -> f32 {
        let octave = (f32::max(step * tables.sample_rate, 1.0) / LOWEST_HZ).log2();
        let (high, low) = (SawTables::pick(octave), SawTables::pick(octave - 1.0));
        self.phase += step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.odd = !self.odd;
        }
        for (fade, on) in self.fades.iter_mut().zip([w.saw, w.pulse, w.sub]) {
            *fade += (if on { 1.0 } else { 0.0 } - *fade) * self.fade_step;
        }
        let [saw, pulse, sub] = self.fades;
        let mut out = 0.0;
        let here = tables.blend(self.phase, high);
        if w.saw || saw > SILENT {
            out += here * w.mix.saw * saw;
        }
        if w.pulse || pulse > SILENT {
            // Two saws, one turned over and moved along, make a pulse.
            let mut p = here - tables.blend(self.phase - width, high);
            p += 1.0 - 2.0 * width;
            out += p * w.mix.pulse * pulse;
        }
        if w.sub || sub > SILENT {
            let phase = (self.phase + if self.odd { 1.0 } else { 0.0 }) * 0.5;
            let s = tables.blend(phase - 0.5, low) - tables.blend(phase, low);
            out += s * w.mix.sub * w.sub_level * sub;
        }
        out
    }

    /// The samples at the filter's rate that stand for one at the normal rate.
    pub fn raise(&mut self, x: f32, oversample: usize) -> [f32; 4] {
        match oversample {
            1 => [x, 0.0, 0.0, 0.0],
            2 => {
                let [a, b] = self.up[0].next(x);
                [a, b, 0.0, 0.0]
            }
            _ => {
                let [a, b] = self.up[0].next(x);
                let ([p, q], [r, s]) = (self.up[1].next(a), self.up[1].next(b));
                [p, q, r, s]
            }
        }
    }
}
