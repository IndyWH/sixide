//! The filter: four stages in a row, with the last fed back to the first.
//!
//! It models the IR3109 and BA662 chips, each stage with its own soft limit, and rings by itself at
//! high resonance as the hardware does. Eight voices are worked out side by side.

use std::f32::consts::PI;

use crate::{LANES, Lanes, Model, math::tan};

/// As C++ does it, which is also what processors do.
#[inline(always)]
pub fn max(a: f32, b: f32) -> f32 {
    if a < b { b } else { a }
}

#[inline(always)]
pub fn min(a: f32, b: f32) -> f32 {
    if b < a { b } else { a }
}

const OTA: f32 = 0.35;
/// How much of the input goes straight into the filter, and how much through the resonance.
const DIRECT: f32 = 0.142;
const THROUGH: f32 = 0.065;
const OUT_GAIN: f32 = 8.59;

/// The soft limit of a chip's input: close to tanh.
#[inline(always)]
fn limit(x: f32) -> f32 {
    let x2 = x * x;
    let y = x * (27.0 + x2) / (27.0 + 9.0 * x2);
    if x > 3.0 {
        1.0
    } else if x < -3.0 {
        -1.0
    } else {
        y
    }
}

/// How steep `limit` is.
#[inline(always)]
fn limit_slope(x: f32) -> f32 {
    let x2 = x * x;
    let d = 27.0 + 9.0 * x2;
    let y = 27.0 * (27.0 - 3.0 * x2) / (d * d);
    if (x > 3.0) | (x < -3.0) { 0.0 } else { y }
}

/// One stage: a guess, then one step of Newton's method.
#[inline(always)]
fn stage(s: &mut f32, x: f32, g: f32, g1: f32) -> f32 {
    let y = *s + g1 * (x - *s);
    let d = (x - y) * OTA;
    let f = y - *s - g * (limit(d) / OTA);
    let y = y - f / (1.0 + g * limit_slope(d));
    *s = 2.0 * y - *s;
    y
}

/// The feedback for a resonance slider from 0 to 1. Both curves were fitted to measurements.
fn feedback(r: f32, model: Model) -> f32 {
    match model {
        Model::J60 => {
            let k = 0.811 * ((2.128 * r).exp() - 1.0);
            let k = if k > 3.0 { 3.0 + (k - 3.0) / (1.0 + (k - 3.0) * 0.2) } else { k };
            min(k, 6.6)
        }
        Model::J106 => {
            let r2 = r * r;
            let mut k = 4.6265 * r + 4.3866 * r2 - 8.9869 * (r2 * r) + 3.3902 * (r2 * r2);
            if r > 0.7 {
                let knee = (r - 0.7) / 0.3;
                k += min(knee * knee * 1.2, 0.35);
            }
            k * (1.0 + max(0.0, (r - 0.898) * (0.17 / 0.102)))
        }
    }
}

/// Moves the filter up a little, as the resonance pulls its peak down.
fn peak_shift(k: f32) -> f32 {
    let fit = k.clamp(0.0, 5.0);
    let mut log = 0.20646 + fit * (-0.04140 + fit * (0.00602 - fit * 0.00127));
    if k < 1.0 {
        log *= max(k, 0.0);
    }
    if k > 3.7 {
        log *= min(1.0, max(0.0, (4.4 - k) / 0.7));
    }
    log.exp()
}

/// How much of a quiet, steady tone comes through, in decibels, for the display. 0 is all of it.
pub fn response(hz: f32, cutoff_hz: f32, resonance: f32, model: Model) -> f32 {
    let k = feedback(resonance, model);
    let w = hz / (cutoff_hz * peak_shift(k));
    // Four stages in a row are 1 / (1 + jw)^4, and the resonance feeds their sum back.
    let (re, im) = (1.0 - w * w, 2.0 * w);
    let (re, im) = (re * re - im * im, 2.0 * re * im);
    let through = (DIRECT + k * THROUGH) / DIRECT;
    20.0 * (through / (re + k).hypot(im).max(1e-3)).log10()
}

/// What follows from the resonance slider alone.
#[derive(Clone, Copy, Debug, Default)]
pub struct Resonance {
    k: f32,
    shift: f32,
}

impl Resonance {
    pub fn new(slider: f32, model: Model) -> Self {
        let k = feedback(slider, model);
        Self { k, shift: peak_shift(k) }
    }
}

/// What a cutoff and a resonance come to, for eight voices at one sample.
#[derive(Clone, Copy, Debug)]
pub struct Tuning {
    k: Lanes,
    g1: Lanes,
    den: Lanes,
    drive: Lanes,
    undrive: Lanes,
}

impl Tuning {
    pub const NONE: Self =
        Self { k: [0.0; LANES], g1: [0.0; LANES], den: [0.0; LANES], drive: [0.0; LANES], undrive: [0.0; LANES] };

    /// A cutoff of 1 is half the normal sample rate.
    #[inline(always)]
    pub fn new(cutoff: &Lanes, r: Resonance, oversample: usize) -> Self {
        let mut angle = [0.0; LANES];
        let mut far = false;
        for i in 0..LANES {
            angle[i] = min(cutoff[i] * (1.0 / oversample as f32), 0.85) * PI * 0.5;
            far |= angle[i] > PI / 4.0;
        }
        // A cutoff above what we can hear goes beyond the angles that `tan` is for.
        let tan = if far { angle.map(f32::tan) } else { tan(&angle) };
        let mut k = [r.k; LANES];
        let mut shift = [r.shift; LANES];
        if oversample == 1 {
            // Nothing cleans up after the filter then, so a peak this high must go.
            for i in (0..LANES).filter(|i| cutoff[*i] > 0.7) {
                k[i] *= max(1.0 - (cutoff[i] - 0.7) / 0.2, 0.0);
                shift[i] = peak_shift(k[i]);
            }
        }
        let [g1, den, drive, undrive] = [[0.0; LANES]; 4];
        let mut t = Self { k, g1, den, drive, undrive };
        for i in 0..LANES {
            let g = min(tan[i] * shift[i], 10.0);
            let g1 = g / (1.0 + g);
            let g2 = g1 * g1;
            t.g1[i] = g1;
            t.den[i] = 1.0 / (1.0 + k[i] * (g2 * g2));
            t.drive[i] = 4.2 * min(max(k[i] - 2.5, 0.3), 1.0);
            t.undrive[i] = 1.0 / t.drive[i];
        }
        t
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Filters {
    s: [Lanes; 4],
    seed: [u32; LANES],
    /// Follows the loudness of the input.
    loud: Lanes,
    loud_keep: f32,
    hiss: Lanes,
}

impl Filters {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            s: [[0.0; LANES]; 4],
            seed: [123_456_789; LANES],
            loud: [0.0; LANES],
            loud_keep: (-1.0 / (0.022 * sample_rate)).exp(),
            hiss: [0.0; LANES],
        }
    }

    /// Once for each sample at the normal rate, with the loudest input of the sample before. A little
    /// hiss lets a quiet filter start to ring; it shrinks as the sound grows.
    #[inline(always)]
    pub fn follow(&mut self, peak: &Lanes, oversample: usize) {
        let [s0, s1, s2, s3] = &self.s;
        for i in 0..LANES {
            self.loud[i] = max(peak[i].abs(), self.loud[i] * self.loud_keep);
            let inside = s0[i].abs() + s1[i].abs() + s2[i].abs() + s3[i].abs();
            let energy = max(self.loud[i], inside);
            self.hiss[i] = 1e-2 / (oversample as f32 * (1.0 + energy * 1000.0));
        }
    }

    /// One sample of each voice, at the oversampled rate.
    #[inline(always)]
    pub fn next(&mut self, x: &Lanes, t: &Tuning) -> Lanes {
        let mut out = [0.0; LANES];
        let [s0, s1, s2, s3] = &mut self.s;
        for i in 0..LANES {
            self.seed[i] = self.seed[i].wrapping_mul(196_314_165).wrapping_add(907_633_515);
        }
        for i in 0..LANES {
            let white = f32::from_bits(self.seed[i] >> 9 | 0x4000_0000) - 3.0;
            let x = x[i] + white * self.hiss[i];
            // Keeps the numbers from becoming too small to work out quickly.
            s0[i] += 1e-20;

            let g1 = t.g1[i];
            let g2 = g1 * g1;
            let back = (1.0 - g1) * (s0[i] * (g2 * g1) + s1[i] * g2 + s2[i] * g1 + s3[i]);
            let ota = limit((x * THROUGH - back) * t.drive[i]) * t.undrive[i];
            let u = (x * DIRECT + t.k[i] * ota) * t.den[i];

            // The limits lower the pitch of a loud ring. This puts it back.
            let loud = s3[i].abs();
            let gain = max(1.0 / (1.0 + 0.6 * loud * loud).sqrt(), 0.65);
            let g1 = min(g1 / gain, 0.98);
            let g = g1 / (1.0 - g1);

            let y = stage(&mut s0[i], u, g, g1);
            let y = stage(&mut s1[i], y, g, g1);
            let y = stage(&mut s2[i], y, g, g1);
            out[i] = stage(&mut s3[i], y, g, g1) * OUT_GAIN;
        }
        out
    }

    pub fn copy_lane(&mut self, from: &Self, i: usize) {
        for (a, b) in self.s.iter_mut().zip(&from.s) {
            a[i] = b[i];
        }
        self.seed[i] = from.seed[i];
        self.loud[i] = from.loud[i];
    }
}
