//! The LFO, one for all voices, with a delay before it reaches full strength.

use crate::{
    Model,
    env::{ENV_MAX, LOOP_MS, TICK_RATE, attack_step},
};

/// How far the 106's LFO moves at each tick, for the 128 positions of its slider.
static SPEED: [u16; 128] = {
    let mut t = [0u16; 128];
    let slow = [5, 15, 25, 40, 55, 70, 80, 90];
    let fast = [
        1214, 1266, 1318, 1370, 1422, 1474, 1526, 1580, 1650, 1720, 1800, 1880, 1960, 2040, 2140, 2240, 2340, 2440,
        2540, 2640, 2740, 2840, 2940, 3040, 3160, 3280, 3400, 3550, 3700, 3850, 4000, 4096,
    ];
    let mut i = 0;
    while i < 128 {
        t[i] = match i {
            0..8 => slow[i],
            8..64 => 100 + 10 * (i as u16 - 8),
            64..96 => 666 + 16 * (i as u16 - 64),
            _ => fast[i - 96],
        };
        i += 1;
    }
    t
};

/// How fast the 106's LFO fades in after the wait, by the top three bits of the delay slider.
const FADE_IN: [u16; 8] = [0xffff, 0x0419, 0x020c, 0x015e, 0x0100, 0x0100, 0x0100, 0x0100];

/// The LFO's speed in Hz.
pub fn hz(slider: f32, model: Model) -> f32 {
    match model {
        Model::J60 => {
            const R24: f32 = 4700.0;
            const R25: f32 = 330.0;
            const R32: f32 = 150000.0;
            const VR2: f32 = 50000.0;
            const C6: f32 = 1e-7;
            const SUPPLY: f32 = 13.5;
            const BETA: f32 = 33000.0 / 47000.0;
            const DOWN: f32 = 4.0 * SUPPLY * BETA * C6 * R32;
            let s = slider.clamp(0.0, 1.0);
            let alpha = (10f32.powf(2.0 * s) - 1.0) / 99.0;
            let up = (1.0 - alpha) * VR2 + R24;
            let dn = alpha * VR2 + R25;
            let volts = SUPPLY / (up * (1.0 / up + 1.0 / dn + 1.0 / R32));
            volts / DOWN
        }
        Model::J106 => {
            let i = slider * 127.0;
            let at = (i.max(0.0) as usize).min(126);
            let (a, b) = (SPEED[at] as f32, SPEED[at + 1] as f32);
            let step = ((a + (i - at as f32) * (b - a) + 0.5) as i32).max(1);
            // It moves in whole steps and stops at each end, so only some speeds exist.
            let passes = 4 * ((8192 + step - 1) / step);
            1000.0 / (passes as f32 * LOOP_MS)
        }
    }
}

/// How long the LFO waits and fades in, in milliseconds.
pub fn delay_ms(slider: f32) -> f32 {
    slider * 1500.0
}

#[derive(Clone, Debug)]
pub struct Lfo {
    sample_rate: f32,
    model: Model,
    /// Only the bender lever starts it, or any new key does.
    by_hand: bool,
    lever: bool,
    busy: bool,
    gated: bool,
    was_gated: bool,
    /// All keys have been up, so the next one starts the delay again.
    armed: bool,
    delay: f32,

    // The 60.
    phase: f32,
    step: f32,
    wave: f32,
    amp: f32,
    amp_step: f32,

    // The 106.
    tick_phase: f32,
    int: u16,
    int_step: u16,
    rising: bool,
    negative: bool,
    wave_int: f32,
    amp_int: f32,
    waiting: bool,
    wait: u16,
    wait_step: u16,
    fade: u16,
    fade_step: u16,
}

impl Lfo {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            model: Model::J106,
            by_hand: false,
            lever: false,
            busy: false,
            gated: false,
            was_gated: false,
            armed: true,
            delay: 0.0,
            phase: 0.0,
            step: 0.0,
            wave: 0.0,
            amp: 0.0,
            amp_step: 0.0,
            tick_phase: 0.0,
            int: 0,
            int_step: 0,
            rising: true,
            negative: false,
            wave_int: 0.0,
            amp_int: 0.0,
            waiting: false,
            wait: 0,
            wait_step: 0,
            fade: 0,
            fade_step: 0,
        }
    }

    pub fn set_model(&mut self, model: Model) {
        self.model = model;
    }

    pub fn set_rate(&mut self, slider: f32) {
        self.step = hz(slider, self.model) / self.sample_rate;
        if self.model == Model::J106 {
            self.int_step = SPEED[((slider * 127.0 + 0.5) as i32).clamp(0, 127) as usize];
        }
    }

    pub fn set_delay(&mut self, slider: f32) {
        self.delay = slider;
        self.restart_delay();
    }

    pub fn set_by_hand(&mut self, by_hand: bool) {
        self.by_hand = by_hand;
    }

    pub fn set_lever(&mut self, pushed: bool) {
        self.lever = pushed;
    }

    fn restart_delay(&mut self) {
        match self.model {
            Model::J60 => {
                let seconds = self.delay * 1.5;
                self.amp_step = if seconds <= 0.0 { 0.0 } else { 1.0 - (-1.0 / (seconds * self.sample_rate)).exp() };
            }
            Model::J106 => {
                self.wait_step = attack_step(self.delay);
                self.wait = 0;
                self.waiting = self.wait_step < ENV_MAX;
                self.fade_step = FADE_IN[((self.delay * 127.0 + 0.5) as usize >> 4).min(7)];
                self.fade = 0;
                self.amp_int = 0.0;
            }
        }
    }

    /// The strength at the end of the last buffer, 0 to 1.
    pub fn amp(&self) -> f32 {
        self.amp
    }

    /// Fills a buffer with the LFO after its delay, and one with the bare wave.
    pub fn process(&mut self, busy: bool, gated: bool, out: &mut [f32], bare: &mut [f32]) {
        self.busy = busy;
        self.gated = gated;
        let gated = self.gated || self.lever;
        if !self.by_hand && !gated {
            self.armed = true;
        }
        if gated && !self.was_gated && (self.by_hand || self.armed) {
            self.amp = 0.0;
            self.amp_int = 0.0;
            self.armed &= self.by_hand;
            self.restart_delay();
        }
        self.was_gated = gated;

        match self.model {
            Model::J60 => {
                let running = self.busy || self.lever;
                for (o, b) in out.iter_mut().zip(bare) {
                    *o = self.next_60(running);
                    *b = self.wave;
                }
            }
            Model::J106 => {
                let step = TICK_RATE / self.sample_rate;
                for (o, b) in out.iter_mut().zip(bare) {
                    self.tick_phase += step;
                    if self.tick_phase >= 1.0 {
                        self.tick_phase -= 1.0;
                        self.tick();
                    }
                    *o = self.wave_int * self.amp_int;
                    *b = self.wave_int;
                }
                self.amp = self.amp_int;
            }
        }
    }

    #[inline]
    fn next_60(&mut self, running: bool) -> f32 {
        self.phase += self.step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        if running && self.amp < 1.0 {
            if self.amp_step <= 0.0 {
                self.amp = 1.0;
            } else {
                self.amp += self.amp_step * (1.0 - self.amp);
            }
        }
        let tri = 1.0 - 4.0 * (self.phase - 0.5).abs();
        // The capacitor rounds the corners.
        self.wave = tri * (1.5 - 0.5 * tri * tri);
        self.wave * self.amp
    }

    /// One pass of the 106's processor.
    fn tick(&mut self) {
        if self.rising {
            let sum = self.int as u32 + self.int_step as u32;
            if sum >= 0x2000 {
                self.int = 0x1fff;
                self.rising = false;
            } else {
                self.int = sum as u16;
            }
        } else if self.int_step > self.int {
            self.int = 0;
            self.rising = true;
            self.negative = !self.negative;
        } else {
            self.int -= self.int_step;
        }
        let size = self.int as f32 / 8191.0;
        self.wave_int = if self.negative { -size } else { size };

        if self.waiting {
            let sum = self.wait as u32 + self.wait_step as u32;
            self.waiting = sum < 0x4000;
            self.wait = sum.min(0x4000) as u16;
            self.amp_int = 0.0;
        } else {
            let sum = self.fade as u32 + self.fade_step as u32;
            if sum >= 0x10000 {
                self.fade = 0xffff;
                self.amp_int = 1.0;
            } else {
                self.fade = sum as u16;
                self.amp_int = (self.fade >> 8) as f32 / 255.0;
            }
        }
    }
}
