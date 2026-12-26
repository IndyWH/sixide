//! The chorus: two delay lines that move against each other, one for each side.
//!
//! It keeps the faults of the hardware too: the chips hiss, and tick when their clock turns round.
//! It always runs, so that it can be switched on without a click.

use std::f32::consts::PI;

use crate::{
    filter::max,
    noise::{Hiss, Hum, next, pole},
    wave::hermite,
};

/// How long the delay is, in milliseconds, before the LFO moves it.
const CENTRE_MS: f32 = 3.3;
const DRY: f32 = 0.863;
const WET: f32 = 1.257;
/// The two chips are never quite the same.
const CLOCK_TRIM: f32 = 0.015;
const GAIN_TRIM: f32 = 0.04;
const FADE_MS: f32 = 5.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    I,
    II,
    /// Both buttons at once: a quick, shallow vibrato.
    Both,
}

impl Mode {
    pub fn new(one: bool, two: bool) -> Self {
        match (one, two) {
            (false, false) => Self::Off,
            (true, false) => Self::I,
            (false, true) => Self::II,
            (true, true) => Self::Both,
        }
    }

    /// The LFO's speed in Hz, and how far it moves the delay in milliseconds.
    pub fn sweep(self) -> (f32, f32) {
        match self {
            Self::Off => (0.0, 0.0),
            Self::I => (0.514, 2.13),
            Self::II => (0.842, 1.71),
            Self::Both => (7.85, 0.236),
        }
    }
}

/// One number for each line. They are worked out together where one has to wait for the other anyway.
type Pair = [f32; 2];

/// The filter before and after each chip.
#[derive(Clone, Debug)]
struct Smooth {
    g: f32,
    a: f32,
    g_pole: f32,
    s1: Pair,
    s2: Pair,
    s3: Pair,
}

impl Smooth {
    fn new(sample_rate: f32) -> Self {
        let g = (PI * f32::min(9661.0, sample_rate * 0.45) / sample_rate).tan();
        Self {
            g,
            a: 1.0 / (1.0 + g / 0.7071 + g * g),
            g_pole: (PI * f32::min(20000.0, sample_rate * 0.45) / sample_rate).tan(),
            s1: [0.0; 2],
            s2: [0.0; 2],
            s3: [0.0; 2],
        }
    }

    fn process(&mut self, x: &mut [Pair]) {
        let (a, ag, den) = (self.a, self.a * self.g, 1.0 + self.g_pole);
        for x in x {
            for i in 0..2 {
                let v1 = a * self.s1[i] + ag * (x[i] - self.s2[i]);
                let v2 = self.s2[i] + self.g * v1;
                self.s1[i] = 2.0 * v1 - self.s1[i];
                self.s2[i] = 2.0 * v2 - self.s2[i];
                let v = (v2 - self.s3[i]) * self.g_pole / den;
                let low = self.s3[i] + v;
                self.s3[i] = low + v;
                x[i] = low;
            }
        }
    }
}

/// The hiss that grows as the chip's clock slows down.
#[derive(Clone, Debug)]
struct Leak {
    seed: u32,
    high: f32,
    high_step: f32,
    low: f32,
    low_step: f32,
}

impl Leak {
    fn new(sample_rate: f32) -> Self {
        Self {
            seed: 0xdead_beef,
            high: 0.0,
            high_step: pole(800.0, sample_rate),
            low: 0.0,
            low_step: pole(4000.0, sample_rate),
        }
    }

    #[inline]
    fn next(&mut self) -> f32 {
        let white = 2.0 * next(&mut self.seed) as f32 / u32::MAX as f32 - 1.0;
        self.high += self.high_step * (white - self.high);
        self.low += self.low_step * (white - self.high - self.low);
        self.low
    }
}

/// The tick when the clock turns round.
#[derive(Clone, Debug)]
struct Tick {
    at: Option<u32>,
    len: u32,
    inside: bool,
}

impl Tick {
    fn new(sample_rate: f32) -> Self {
        Self { at: None, len: (180.0 * 0.001 * sample_rate) as u32, inside: false }
    }

    /// No tick for a turn that has already begun.
    fn hush(&mut self) {
        self.at = None;
        self.inside = true;
    }

    #[inline]
    fn next(&mut self, lfo: f32) -> f32 {
        let inside = lfo > 0.95;
        if inside && !self.inside {
            self.at = Some(0);
        }
        self.inside = inside;
        let Some(at) = self.at.filter(|at| *at < self.len) else {
            self.at = None;
            return 0.0;
        };
        self.at = Some(at + 1);
        let t = at as f32 / self.len as f32;
        const TURN: f32 = 0.2;
        if t < TURN {
            let u = t / TURN;
            -(-4.0 * u).exp() * (PI * u).sin()
        } else {
            let u = (t - TURN) / (1.0 - TURN);
            0.85 * (-8.0 * u).exp() * (PI * u).sin()
        }
    }
}

/// The output stage rings at 30 Hz after a tick.
#[derive(Clone, Debug)]
struct Ring {
    step: f32,
    low: f32,
    band: f32,
}

impl Ring {
    fn new(sample_rate: f32) -> Self {
        Self { step: 2.0 * (PI * 30.0 / sample_rate).sin(), low: 0.0, band: 0.0 }
    }

    #[inline]
    fn next(&mut self, x: f32) -> f32 {
        self.low += self.step * self.band;
        let high = x - self.low - (1.0 / 18.0) * self.band;
        self.band += self.step * high;
        self.low
    }
}

/// One chip and what is around it.
#[derive(Clone, Debug)]
struct Line {
    buf: Box<[f32]>,
    leak: Leak,
    hiss: Hiss,
    fast_tick: Tick,
    slow_tick: Tick,
    ring: Ring,
}

impl Line {
    fn new(sample_rate: f32) -> Self {
        let len = ((sample_rate * 0.020) as usize + 4).next_power_of_two();
        Self {
            buf: vec![0.0; len].into(),
            leak: Leak::new(sample_rate),
            hiss: Hiss::new(sample_rate, 3000.0, 6.0, false),
            fast_tick: Tick::new(sample_rate),
            slow_tick: Tick::new(sample_rate),
            ring: Ring::new(sample_rate),
        }
    }

    fn hush(&mut self) {
        self.fast_tick.hush();
        self.slow_tick.hush();
        self.ring.low = 0.0;
        self.ring.band = 0.0;
    }

}

/// The longest stretch worked out in one go.
const CHUNK: usize = 32;

/// Where the LFO is at one sample, and how far it reaches.
#[derive(Clone, Copy, Default)]
struct Sweep {
    lfo: f32,
    depth: f32,
    per_depth: f32,
    fade: f32,
}

#[derive(Clone, Debug)]
pub struct Chorus {
    sample_rate: f32,
    lines: [Line; 2],
    /// Where the lines are written.
    at: usize,
    before: Smooth,
    after: Smooth,
    hum: Hum,
    mode: Mode,
    /// The mode to go to once the sound has faded out.
    next_mode: Mode,
    phase: f32,
    step: f32,
    /// A sine moves the delay, and not a triangle.
    sine: bool,
    fade: f32,
    fade_to: f32,
    fade_step: f32,
    depth: f32,
    depth_to: f32,
    tick_gain: f32,
}

impl Chorus {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            lines: std::array::from_fn(|_| Line::new(sample_rate)),
            at: 0,
            before: Smooth::new(sample_rate),
            after: Smooth::new(sample_rate),
            hum: Hum::new(sample_rate, [7.9e-5, 2.2e-5, 9.8e-6]),
            mode: Mode::Off,
            next_mode: Mode::Off,
            phase: 0.0,
            step: 0.0,
            sine: false,
            fade: 0.0,
            fade_to: 0.0,
            fade_step: 1.0 / (FADE_MS * 0.001 * sample_rate),
            depth: 0.0,
            depth_to: 0.0,
            tick_gain: 1.0,
        }
    }

    pub fn mode(&self) -> Mode {
        self.next_mode
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if mode == self.mode && mode == self.next_mode {
            return;
        }
        self.next_mode = mode;
        if self.mode != Mode::Off && mode != Mode::Off {
            // KR-106 stays silent if the button goes there and back within the fade.
            self.fade_to = if mode == self.mode { 1.0 } else { 0.0 };
            return;
        }
        self.mode = mode;
        if mode == Mode::Off {
            self.fade_to = 0.0;
            return;
        }
        self.begin();
        if self.fade <= 0.0 {
            self.fade = self.fade_step;
        }
    }

    fn begin(&mut self) {
        let (hz, depth) = self.mode.sweep();
        self.step = hz / self.sample_rate;
        self.sine = self.mode == Mode::Both;
        self.depth_to = depth;
        self.tick_gain = depth / Mode::I.sweep().1;
        self.fade_to = 1.0;
        self.lines.iter_mut().for_each(Line::hush);
    }

    /// Fills both sides from one.
    pub fn process(&mut self, x: &[f32], left: &mut [f32], right: &mut [f32]) {
        for ((x, left), right) in x.chunks(CHUNK).zip(left.chunks_mut(CHUNK)).zip(right.chunks_mut(CHUNK)) {
            let mut sweep = [Sweep::default(); CHUNK];
            let mut from = 0;
            for n in 0..x.len() {
                if self.fade < self.fade_to {
                    self.fade = f32::min(self.fade + self.fade_step, self.fade_to);
                } else if self.fade > self.fade_to {
                    self.fade = f32::max(self.fade - self.fade_step, self.fade_to);
                }
                if self.fade <= 0.0 && self.next_mode != self.mode {
                    self.mode = self.next_mode;
                    if self.mode != Mode::Off {
                        self.stretch(&x[from..n], &sweep[from..n], &mut left[from..n], &mut right[from..n]);
                        from = n;
                        self.begin();
                        self.depth = self.depth_to;
                    }
                }
                sweep[n] = self.sweep();
            }
            self.stretch(&x[from..], &sweep[from..x.len()], &mut left[from..], &mut right[from..]);
        }
    }

    #[inline]
    fn sweep(&mut self) -> Sweep {
        self.depth += (self.depth_to - self.depth) * self.fade_step;
        self.phase += self.step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let lfo =
            if self.sine { (2.0 * PI * self.phase).sin() } else { 1.0 - 4.0 * (self.phase - 0.5).abs() };
        let per_depth = if self.depth > 1e-9 { 1.0 / self.depth } else { 0.0 };
        Sweep { lfo, depth: self.depth, per_depth, fade: self.fade }
    }

    /// Works out a stretch with one setting. Each step goes through all of it before the next begins,
    /// which is quicker.
    fn stretch(&mut self, x: &[f32], sweep: &[Sweep], left: &mut [f32], right: &mut [f32]) {
        const LEAST: f32 = 0.0126;
        const DRIVE: f32 = 0.12;
        /// The lines move against each other, and no two chips are the same.
        const TURN: Pair = [1.0, -1.0];
        const CLOCK: Pair = [1.0 - CLOCK_TRIM, 1.0 + CLOCK_TRIM];
        const GAIN: Pair = [1.0 + GAIN_TRIM, 1.0 - GAIN_TRIM];
        let n = x.len();
        let mut ms = [[0.0; 2]; CHUNK];
        let mut leak = [[0.0; 2]; CHUNK];
        for ((ms, leak), s) in ms.iter_mut().zip(&mut leak).zip(sweep) {
            for i in 0..2 {
                ms[i] = max((CENTRE_MS + s.depth * (s.lfo * TURN[i])) * CLOCK[i], 0.1);
                let place = ((ms[i] - CENTRE_MS) * s.per_depth + 1.0) * 0.5;
                leak[i] = s.depth * (LEAST + (1.0 - LEAST) * place);
            }
        }
        let mut ring = [[0.0; 2]; CHUNK];
        let mut y = [[0.0; 2]; CHUNK];
        for (i, line) in self.lines.iter_mut().enumerate() {
            for k in 0..n {
                let lfo = sweep[k].lfo * TURN[i];
                let hiss = line.hiss.next() * 1.8e-3;
                let fast = line.fast_tick.next(-lfo) * 0.11 * self.tick_gain;
                let slow = line.slow_tick.next(lfo) * 0.022 * self.tick_gain;
                y[k][i] = x[k] + (hiss + line.leak.next() * 8.8e-3 * leak[k][i] + fast - slow);
                ring[k][i] = line.ring.next(fast) * 0.06;
            }
        }
        self.before.process(&mut y[..n]);
        for (i, line) in self.lines.iter_mut().enumerate() {
            // The longest delay and a stretch fit in the buffer together, so all of the stretch can be
            // written before any of it is read.
            let len = line.buf.len();
            let mask = len - 1;
            for (k, y) in y[..n].iter().enumerate() {
                // The chip's soft limit.
                line.buf[(self.at + k) & mask] = (y[i] * DRIVE).tanh() / DRIVE;
            }
            for k in 0..n {
                let mut from = ((self.at + k) & mask) as f32 - ms[k][i] * 0.001 * self.sample_rate;
                if from < 0.0 {
                    from += len as f32;
                }
                let j = from as usize;
                let tap = |n: usize| line.buf[(j + mask + n) & mask];
                y[k][i] = hermite(from - j as f32, tap(0), tap(1), tap(2), tap(3));
            }
        }
        self.at = (self.at + n) & (self.lines[0].buf.len() - 1);
        self.after.process(&mut y[..n]);
        for k in 0..n {
            let hum = self.hum.next();
            let mut out = [0.0; 2];
            for i in 0..2 {
                let clock = max(256.0 / (2.0 * ms[k][i] * 0.001), 5000.0);
                let gain = GAIN[i] * (1.0 - 4468.0 * (1.0 / clock - 1.0 / 40000.0));
                let wet = y[k][i] * gain + ring[k][i] + hum;
                let fade = sweep[k].fade;
                out[i] = (1.0 - fade * (1.0 - DRY)) * x[k] + fade * WET * wet;
            }
            [left[k], right[k]] = out;
        }
    }
}
