//! The oscillators: saw, pulse and sub, all from one ramp as in the hardware.
//!
//! The steps in the waves are rounded with a fourth-order polyBLEP, so that they do not fold back into
//! the range we hear. Eight voices are worked out side by side.

use crate::{LANES, Lanes};

/// How loud each wave is.
#[derive(Clone, Copy, Debug)]
pub struct Mix {
    pub saw: f32,
    pub pulse: f32,
    pub sub: f32,
    pub noise: f32,
}

pub const MIX_60: Mix = Mix { saw: 0.5, pulse: 0.5, sub: 0.5942, noise: 1.0 };
pub const MIX_106: Mix = Mix { saw: 0.6, pulse: 0.5, sub: 0.75, noise: 1.2 };

/// Which waves are on, and how strong the sub is.
#[derive(Clone, Copy, Debug)]
pub struct Waves {
    pub saw: bool,
    pub pulse: bool,
    pub sub: bool,
    pub sub_level: f32,
    pub mix: Mix,
}

/// Below this a wave that was switched off is no longer worked out.
pub const SILENT: f32 = 1e-4;

/// The correction for a step of height 2 in the samples around it. `t` is the place in the cycle and
/// `dt` how far one sample moves.
#[inline]
fn blep(t: f32, dt: f32) -> f32 {
    let dt2 = dt + dt;
    if t < dt {
        let n = t / dt;
        let n2 = n * n;
        0.25 * n2 * n2 - 0.66666667 * n2 * n + 1.33333333 * n - 1.0
    } else if t < dt2 {
        let u = 1.0 - (t - dt) / dt;
        let u2 = u * u;
        -0.08333333 * u2 * u2
    } else if t > 1.0 - dt {
        let n = (t - 1.0) / dt;
        let n2 = n * n;
        -0.25 * n2 * n2 - 0.66666667 * n2 * n + 1.33333333 * n + 1.0
    } else if t > 1.0 - dt2 {
        let u = 1.0 + (t - 1.0 + dt) / dt;
        let u2 = u * u;
        0.08333333 * u2 * u2
    } else {
        0.0
    }
}

/// The same for all lanes. Most of the time no lane is near a step.
#[inline(always)]
fn bleps(t: &Lanes, dt: &Lanes) -> Lanes {
    let mut near = 0u32;
    for i in 0..LANES {
        let dt2 = dt[i] + dt[i];
        near |= (t[i] < dt2) as u32 | (t[i] > 1.0 - dt2) as u32;
    }
    let mut out = [0.0; LANES];
    if near != 0 {
        for i in 0..LANES {
            out[i] = blep(t[i], dt[i]);
        }
    }
    out
}

/// Fades a wave in or out when its switch is moved.
#[derive(Clone, Copy, Debug)]
pub struct Fades {
    pub saw: Lanes,
    pub pulse: Lanes,
    pub sub: Lanes,
    step: f32,
}

impl Fades {
    pub fn new(sample_rate: f32) -> Self {
        let step = 1.0 - (-1.0 / (0.00145 * sample_rate)).exp();
        Self { saw: [1.0; LANES], pulse: [1.0; LANES], sub: [0.0; LANES], step }
    }

    #[inline(always)]
    fn next(&mut self, w: &Waves) {
        let to = |on: bool| if on { 1.0 } else { 0.0 };
        let (saw, pulse, sub) = (to(w.saw), to(w.pulse), to(w.sub));
        for i in 0..LANES {
            self.saw[i] += (saw - self.saw[i]) * self.step;
            self.pulse[i] += (pulse - self.pulse[i]) * self.step;
            self.sub[i] += (sub - self.sub[i]) * self.step;
        }
    }
}

/// `x` where the wave is on or still fading out, else nothing.
#[inline]
fn gated(on: bool, fade: f32, x: f32) -> f32 {
    if on | (fade > SILENT) { x } else { 0.0 }
}

#[derive(Clone, Copy, Debug)]
pub struct Oscillators {
    phase: Lanes,
    /// +1 or -1: the sub changes sides at every other cycle.
    side: Lanes,
    fades: Fades,
}

impl Oscillators {
    pub fn new(sample_rate: f32) -> Self {
        Self { phase: [0.0; LANES], side: [1.0; LANES], fades: Fades::new(sample_rate) }
    }

    /// One sample of each voice. `step` is cycles per sample and `width` where the pulse goes up.
    #[inline(always)]
    pub fn next(&mut self, step: &Lanes, width: &Lanes, w: &Waves) -> Lanes {
        for i in 0..LANES {
            let p = self.phase[i] + step[i];
            let wrap = p >= 1.0;
            self.phase[i] = if wrap { p - 1.0 } else { p };
            self.side[i] = if wrap { -self.side[i] } else { self.side[i] };
        }
        self.fades.next(w);
        let f = &self.fades;
        let edge = bleps(&self.phase, step);
        let mut out = [0.0; LANES];
        for i in 0..LANES {
            let saw = 2.0 * self.phase[i] - 1.0 - edge[i];
            out[i] = saw * w.mix.saw * f.saw[i];
        }
        if w.pulse || f.pulse.iter().any(|g| *g > SILENT) {
            let mut after = [0.0; LANES];
            for i in 0..LANES {
                let d = self.phase[i] - width[i];
                after[i] = if d < 0.0 { d + 1.0 } else { d };
            }
            let up = bleps(&after, step);
            for i in 0..LANES {
                let level = if self.phase[i] < width[i] { -1.0 } else { 1.0 };
                let pulse = level - edge[i] + up[i];
                out[i] += gated(w.pulse, f.pulse[i], pulse * w.mix.pulse * f.pulse[i]);
            }
        }
        if w.sub || f.sub.iter().any(|g| *g > SILENT) {
            for i in 0..LANES {
                let sub = self.side[i] * (1.0 - edge[i].abs());
                out[i] += gated(w.sub, f.sub[i], sub * w.mix.sub * w.sub_level * f.sub[i]);
            }
        }
        out
    }

    pub fn copy_lane(&mut self, from: &Self, i: usize) {
        self.phase[i] = from.phase[i];
        self.side[i] = from.side[i];
        self.fades.saw[i] = from.fades.saw[i];
        self.fades.pulse[i] = from.fades.pulse[i];
        self.fades.sub[i] = from.fades.sub[i];
    }
}

/// Where the pulse goes up, as a share of the cycle. The 106's pulse is the 60's turned round.
#[inline]
pub fn pulse_edge(width: f32, turned: bool) -> f32 {
    (if turned { 1.0 - width } else { width }).clamp(0.01, 0.99)
}
