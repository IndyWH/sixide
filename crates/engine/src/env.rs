//! The envelope: attack, decay, sustain, release.
//!
//! The 60 has an analogue circuit, so its stages are charging curves. In the 106 a small processor
//! works the envelope out in whole numbers, about 236 times a second.

use crate::Model;

/// One pass of the 106 processor's main loop. Everything it does moves at this pace.
pub const LOOP_MS: f32 = 4.2335;
pub const TICK_RATE: f32 = 1000.0 / LOOP_MS;

/// The 106 envelope's highest value: 14 bits.
pub const ENV_MAX: u16 = 0x3fff;

const GATE_SLOPE: f32 = 1.0 / 32.0;
const SILENCE: f32 = 1e-5;
/// The analogue attack aims above the top, and the release below zero, so that both arrive.
const ATTACK_TARGET: f32 = 1.2;
const RELEASE_TARGET: f32 = -0.1;

/// How much of the level is left after each tick of a decay or release, in 65536ths.
static FALL: [u16; 128] = {
    let counts = [4, 1, 10, 28, 22, 58, 4];
    let steps = [0x2000, 0x1000, 0x0800, 0x0080, 0x000c, 0x0004, 0x0001];
    let mut t = [0u16; 128];
    t[0] = 0x1000;
    let (mut i, mut seg) = (1, 0);
    while seg < 7 {
        let mut n = 0;
        while n < counts[seg] {
            t[i] = t[i - 1].wrapping_add(steps[seg]);
            i += 1;
            n += 1;
        }
        seg += 1;
    }
    t
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    Attack,
    Decay,
    Release,
    #[default]
    Finished,
}

/// What the 106 adds at each tick of the attack, for a slider from 0 to 1.
pub fn attack_step(slider: f32) -> u16 {
    let s = slider.clamp(0.0, 1.0);
    if s < 0.003937 {
        ENV_MAX
    } else if s <= 0.5 {
        (8192.0 / (s * 127.0) + 0.5) as u16
    } else if s <= 0.681102 {
        (305.03 - 352.26 * s + 0.5) as u16
    } else if s <= 0.846457 {
        (194.74 - 190.5 * s + 0.5) as u16
    } else if s <= 0.956693 {
        (86.37 - 62.52 * s + 0.5) as u16
    } else {
        ((148.0 - 127.0 * s + 0.5) as i32).max(1) as u16
    }
}

/// The processor multiplies in three steps of 8 bits and leaves out the fourth, so each tick loses a
/// little more than it should. That is part of how the 106 fades.
fn multiply(value: u16, by: u16) -> u16 {
    let (vh, vl) = (value as u32 >> 8, value as u32 & 0xff);
    let (ch, cl) = (by as u32 >> 8, by as u32 & 0xff);
    (vh * ch + (vh * cl >> 8) + (vl * ch >> 8)) as u16
}

fn slider_to_index(slider: f32) -> usize {
    ((slider * 127.0 + 0.5) as i32).clamp(0, 127) as usize
}

/// Seconds for the 60's attack curve, measured on the hardware at eleven slider positions.
pub fn attack_seconds_60(slider: f32) -> f32 {
    const T: [f32; 11] = [
        0.000558, 0.001674, 0.008762, 0.029468, 0.064015, 0.120998, 0.238481, 0.495993, 0.607950, 1.392486, 1.674332,
    ];
    let s = slider * 10.0;
    let i = (s as usize).min(9);
    let frac = s - i as f32;
    (T[i].ln() + frac * (T[i + 1].ln() - T[i].ln())).exp()
}

pub fn fall_seconds_60(slider: f32) -> f32 {
    0.003577 * (12.946 * slider - 5.0638 * slider * slider).exp()
}

/// How long the attack takes, in milliseconds.
pub fn attack_ms(slider: f32, model: Model) -> f32 {
    match model {
        Model::J60 => attack_seconds_60(slider) * 1791.8,
        Model::J106 => {
            let step = attack_step(slider) as i32;
            let ticks = (ENV_MAX as i32 + step - 1) / step;
            1.0 + (ticks - 1) as f32 * (1000.0 / TICK_RATE)
        }
    }
}

/// How long a decay or release takes to sound finished, in milliseconds.
pub fn fall_ms(slider: f32, model: Model) -> f32 {
    match model {
        Model::J60 => fall_seconds_60(slider) * 2397.9,
        Model::J106 => {
            let by = FALL[slider_to_index(slider)];
            let mut value = ENV_MAX;
            let mut ticks = 0;
            while value > ENV_MAX / 10 {
                value = multiply(value, by);
                ticks += 1;
            }
            (ticks as f32 / TICK_RATE * 1000.0).max(1.5)
        }
    }
}

/// The slider positions turned into speeds. All voices share them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Speeds {
    attack: f32,
    decay: f32,
    release: f32,
    sustain: f32,
    attack_step: u16,
    decay_by: u16,
    release_by: u16,
    sustain_int: u16,
}

impl Speeds {
    fn curve(seconds: f32, sample_rate: f32) -> f32 {
        1.0 - (-1.0 / (seconds * sample_rate)).exp()
    }

    pub fn set_attack(&mut self, slider: f32, model: Model, sample_rate: f32) {
        match model {
            Model::J60 => self.attack = Self::curve(attack_seconds_60(slider), sample_rate),
            Model::J106 => self.attack_step = attack_step(slider),
        }
    }

    pub fn set_decay(&mut self, slider: f32, model: Model, sample_rate: f32) {
        match model {
            Model::J60 => self.decay = Self::curve(fall_seconds_60(slider), sample_rate),
            Model::J106 => self.decay_by = FALL[slider_to_index(slider)],
        }
    }

    pub fn set_release(&mut self, slider: f32, model: Model, sample_rate: f32) {
        match model {
            Model::J60 => self.release = Self::curve(fall_seconds_60(slider), sample_rate),
            Model::J106 => self.release_by = FALL[slider_to_index(slider)],
        }
    }

    pub fn set_sustain(&mut self, slider: f32) {
        self.sustain = slider.max(0.001);
        self.sustain_int = (self.sustain * 0x3f80 as f32) as u16;
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Env {
    pub stage: Stage,
    pub level: f32,
    /// Follows the key itself, with short ramps.
    pub gate: f32,
    /// The 106's level, 0 to `ENV_MAX`.
    pub int: u16,
}

impl Env {
    pub fn note_on(&mut self, speeds: &Speeds, model: Model) {
        self.stage = Stage::Attack;
        if model == Model::J106 {
            // The processor sees the key and moves the envelope in the same pass.
            self.tick(speeds);
        }
    }

    pub fn note_off(&mut self) {
        self.stage = Stage::Release;
    }

    pub fn finish(&mut self) {
        *self = Self::default();
    }

    pub fn is_busy(&self) -> bool {
        self.stage != Stage::Finished || self.gate > 0.0
    }

    /// One sample of the 60's envelope.
    #[inline]
    pub fn next_60(&mut self, s: &Speeds) -> f32 {
        match self.stage {
            Stage::Attack => {
                self.level += (ATTACK_TARGET - self.level) * s.attack;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
                self.gate += GATE_SLOPE;
            }
            Stage::Decay => {
                self.level += (s.sustain - self.level) * s.decay;
                self.gate += GATE_SLOPE;
            }
            Stage::Release => {
                self.gate -= GATE_SLOPE;
                self.level += (RELEASE_TARGET - self.level) * s.release;
                if self.level < SILENCE {
                    self.level = 0.0;
                    self.stage = Stage::Finished;
                }
            }
            Stage::Finished => self.gate -= GATE_SLOPE,
        }
        self.gate = self.gate.clamp(0.0, 1.0);
        self.level
    }

    /// One sample of the gate, for the 106.
    #[inline]
    pub fn next_gate(&mut self) {
        let up = matches!(self.stage, Stage::Attack | Stage::Decay);
        self.gate = (self.gate + if up { GATE_SLOPE } else { -GATE_SLOPE }).clamp(0.0, 1.0);
    }

    /// One pass of the 106's processor.
    pub fn tick(&mut self, s: &Speeds) {
        match self.stage {
            Stage::Attack => {
                let sum = self.int as u32 + s.attack_step as u32;
                if sum >= ENV_MAX as u32 {
                    self.int = ENV_MAX;
                    self.stage = Stage::Decay;
                } else {
                    self.int = sum as u16;
                }
            }
            Stage::Decay => {
                self.int = if self.int > s.sustain_int {
                    multiply(self.int - s.sustain_int, s.decay_by) + s.sustain_int
                } else {
                    s.sustain_int
                };
            }
            Stage::Release => {
                self.int = multiply(self.int, s.release_by);
                if self.int == 0 {
                    self.stage = Stage::Finished;
                }
            }
            Stage::Finished => {}
        }
    }
}
