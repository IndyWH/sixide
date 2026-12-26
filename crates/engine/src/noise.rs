//! Every source of noise: the one on the panel, and the ones nobody asked for.
//!
//! All start from fixed seeds, so that the same notes always give the same samples.

use std::f32::consts::PI;

/// The random numbers KR-106 uses throughout.
#[inline]
pub fn next(seed: &mut u32) -> u32 {
    *seed = seed.wrapping_mul(196_314_165).wrapping_add(907_633_515);
    *seed
}

const TOP: f32 = u32::MAX as f32;

/// The share of the way a one-pole filter goes in one sample.
pub fn pole(hz: f32, sample_rate: f32) -> f32 {
    1.0 - (-2.0 * PI * hz / sample_rate).exp()
}

/// The noise source on the panel. One serves all the voices, as in the hardware.
#[derive(Clone, Debug)]
pub struct Noise {
    seed: u32,
    low: f32,
    high: f32,
    low_keep: f32,
    high_keep: f32,
    /// Four filters, far apart, that together tilt the noise towards the bass.
    tilt: [f32; 4],
    tilt_keep: [f32; 4],
}

impl Noise {
    pub fn new(sample_rate: f32) -> Self {
        const LOW: f32 = 5305.0;
        let r = LOW / sample_rate;
        let keep = |hz: f32| (-2.0 * PI * hz / sample_rate).exp();
        Self {
            seed: 22222,
            low: 0.0,
            high: 0.0,
            // The floor matters below 8 kHz only. There KR-106's correction goes below zero and the noise
            // would grow without end.
            low_keep: keep(LOW * f32::max(1.0 - 2.2 * r * r, 0.03)),
            high_keep: keep(34.0),
            tilt: [0.0; 4],
            tilt_keep: [30.0, 300.0, 3000.0, 15000.0].map(keep),
        }
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        let mut g = 0.0;
        for _ in 0..4 {
            g += 2.0 * next(&mut self.seed) as f32 / TOP - 1.0;
        }
        let white = g * 0.5;
        let mut tilt = 0.0;
        for (state, keep) in self.tilt.iter_mut().zip(self.tilt_keep) {
            *state = keep * *state + (1.0 - keep) * white;
            tilt += *state;
        }
        tilt *= 0.25;
        let shaped = white + 1.5 * tilt;
        self.low = self.low_keep * self.low + (1.0 - self.low_keep) * shaped;
        self.high = self.high_keep * self.high + (1.0 - self.high_keep) * self.low;
        self.low - self.high
    }
}

/// The hiss of the output stage and of the chorus.
#[derive(Clone, Debug)]
pub struct Hiss {
    seed: u32,
    low: f32,
    low_step: f32,
    shelf: f32,
    shelf_step: f32,
    shelf_gain: f32,
    pink: Option<[f32; 7]>,
}

impl Hiss {
    /// A shelf that lifts or lowers everything above `shelf_hz`.
    pub fn new(sample_rate: f32, shelf_hz: f32, shelf_db: f32, pink: bool) -> Self {
        Self {
            seed: 0x1234_5678,
            low: 0.0,
            low_step: pole(f32::min(20000.0, sample_rate * 0.45), sample_rate),
            shelf: 0.0,
            shelf_step: pole(shelf_hz.min(sample_rate * 0.45), sample_rate),
            shelf_gain: 10f32.powf(shelf_db / 20.0) - 1.0,
            pink: pink.then_some([0.0; 7]),
        }
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        let white = 2.0 * next(&mut self.seed) as f32 / TOP - 1.0;
        let x = if let Some(p) = &mut self.pink {
            // Paul Kellet's pink filter.
            p[0] = 0.99886 * p[0] + white * 0.0555179;
            p[1] = 0.99332 * p[1] + white * 0.0750759;
            p[2] = 0.96900 * p[2] + white * 0.1538520;
            p[3] = 0.86650 * p[3] + white * 0.3104856;
            p[4] = 0.55000 * p[4] + white * 0.5329522;
            p[5] = -0.7616 * p[5] - white * 0.0168980;
            let sum = p[0] + p[1] + p[2] + p[3] + p[4] + p[5] + p[6] + white * 0.5362;
            p[6] = white * 0.115926;
            sum * 0.11
        } else {
            self.low += self.low_step * (white - self.low);
            self.low
        };
        self.shelf += self.shelf_step * (x - self.shelf);
        x + self.shelf_gain * (x - self.shelf)
    }
}

/// The hum of the power supply: 120 Hz and two harmonics.
#[derive(Clone, Debug)]
pub struct Hum {
    phase: f32,
    step: f32,
    gains: [f32; 3],
}

impl Hum {
    pub fn new(sample_rate: f32, gains: [f32; 3]) -> Self {
        Self { phase: 0.0, step: 2.0 * 60.0 / sample_rate, gains }
    }

    #[inline]
    pub fn next(&mut self) -> f32 {
        self.phase += self.step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let p = 2.0 * PI * self.phase;
        self.gains[0] * p.sin() + self.gains[1] * (2.0 * p).sin() + self.gains[2] * (3.0 * p).sin()
    }
}
