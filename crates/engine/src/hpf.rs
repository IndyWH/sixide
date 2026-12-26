//! The low cut: a switch with four positions, after the voices are mixed.

use std::f32::consts::PI;

use crate::Model;

/// Samples to fade from one position to the next.
const FADE: u32 = 64;

/// What a switch position does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cut {
    MoreBass,
    Flat,
    Below(f32),
}

impl Cut {
    fn new(model: Model, position: usize) -> Self {
        match (model, position) {
            (Model::J60, 0) | (Model::J106, 1) => Cut::Flat,
            (Model::J106, 0) => Cut::MoreBass,
            (Model::J60, 1) => Cut::Below(122.0),
            (Model::J60, 2) => Cut::Below(269.0),
            (Model::J60, _) => Cut::Below(571.0),
            (Model::J106, 2) => Cut::Below(236.0),
            (Model::J106, _) => Cut::Below(754.0),
        }
    }
}

/// The 106's bass boost, worked out from the parts in its circuit.
#[derive(Clone, Copy, Debug)]
struct Boost {
    b: [f32; 3],
    a: [f32; 2],
    z: [f64; 2],
}

impl Boost {
    fn new(sample_rate: f32) -> Self {
        const R1: f32 = 47e3;
        const C1: f32 = 0.047e-6;
        const CA: f32 = 0.01e-6;
        const RG: f32 = 10e3;
        const RF: f32 = 100e3;
        const CF: f32 = 0.022e-6;
        const R43: f32 = 47e3;
        const R44: f32 = 220e3;
        const R45: f32 = 47e3;
        let tau_1z = R1 * C1;
        let tau_1p = R1 * (C1 + CA);
        let tau_2z = (RG * RF / (RG + RF)) * CF;
        let tau_2p = RF * CF;
        let gain = (R45 / R44) * (1.0 + RF / RG);
        let direct = R45 / R43;
        let d = [1.0, tau_1p + tau_2p, tau_1p * tau_2p];
        let n = [
            direct * d[0] + gain,
            direct * d[1] + gain * (tau_1z + tau_2z),
            direct * d[2] + gain * (tau_1z * tau_2z),
        ];
        let k = 2.0 * sample_rate;
        let k2 = k * k;
        let a0 = d[0] + d[1] * k + d[2] * k2;
        Self {
            b: [(n[0] + n[1] * k + n[2] * k2) / a0, 2.0 * (n[0] - n[2] * k2) / a0, (n[0] - n[1] * k + n[2] * k2) / a0],
            a: [2.0 * (d[0] - d[2] * k2) / a0, (d[0] - d[1] * k + d[2] * k2) / a0],
            z: [0.0; 2],
        }
    }

    #[inline]
    fn next(&mut self, x: f32) -> f32 {
        let y = ((self.b[0] * x) as f64 + self.z[0]) as f32;
        self.z[0] = (self.b[1] * x - self.a[0] * y) as f64 + self.z[1];
        self.z[1] = (self.b[2] * x - self.a[1] * y) as f64;
        y
    }
}

/// Takes the slow part out of a signal.
#[inline]
pub fn high_pass(x: f32, state: &mut f32, g: f32) -> f32 {
    let v = (x - *state) * g / (1.0 + g);
    let low = *state + v;
    *state = low + v;
    x - low
}

#[derive(Clone, Copy, Debug)]
struct Path {
    cut: Cut,
    g: f32,
    state: f32,
    dc: f32,
    boost: Boost,
}

impl Path {
    #[inline]
    fn next(&mut self, x: f32, dc_g: f32) -> f32 {
        let x = if self.cut == Cut::MoreBass { self.boost.next(x) } else { x };
        let x = high_pass(x, &mut self.dc, dc_g);
        if let Cut::Below(_) = self.cut { high_pass(x, &mut self.state, self.g) } else { x }
    }
}

#[derive(Clone, Debug)]
pub struct Hpf {
    sample_rate: f32,
    dc_g: f32,
    now: Path,
    before: Path,
    fade: u32,
}

impl Hpf {
    pub fn new(sample_rate: f32) -> Self {
        let path = Path { cut: Cut::Flat, g: 0.0, state: 0.0, dc: 0.0, boost: Boost::new(sample_rate) };
        let dc = (0.35 / (sample_rate * 0.5)).clamp(0.0, 0.9);
        Self { sample_rate, dc_g: (dc * PI * 0.5).tan(), now: path, before: path, fade: 0 }
    }

    pub fn set(&mut self, model: Model, position: usize) {
        let cut = Cut::new(model, position);
        if cut == self.now.cut {
            return;
        }
        self.before = self.now;
        self.fade = FADE;
        self.now.cut = cut;
        self.now.g = match cut {
            Cut::Below(hz) => ((hz / (self.sample_rate * 0.5)).clamp(0.001, 0.9) * PI * 0.5).tan(),
            _ => 0.0,
        };
    }

    #[inline]
    pub fn next(&mut self, x: f32) -> f32 {
        let mut out = self.now.next(x, self.dc_g);
        if self.fade > 0 {
            let old = self.before.next(x, self.dc_g);
            let t = self.fade as f32 / FADE as f32;
            out = out * (1.0 - t) + old * t;
            self.fade -= 1;
        }
        out
    }
}
