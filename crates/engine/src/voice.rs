//! Sixteen voices: what moves them, and the sound they make.
//!
//! The oscillators and filters of eight voices are worked out side by side. The rest is worked out
//! voice by voice, once for each sample at the normal rate.

use std::{f32::consts::PI, sync::Arc};

use crate::{
    LANES, Lanes, MAX_VOICES, Model,
    curves,
    env::{ENV_MAX, Env, LOOP_MS, Speeds, Stage, TICK_RATE},
    filter::{Filters, Resonance, Tuning, max},
    osc::{Oscillators, Waves, pulse_edge},
    tables::{AMP_60, AMP_106},
    wave::{SawTables, WaveOsc},
};

/// What moves the pulse width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WidthBy {
    Lfo,
    #[default]
    Hand,
    Env,
}

/// The settings that all voices share.
#[derive(Clone, Debug)]
pub struct Settings {
    pub model: Model,
    pub waves: Waves,
    pub noise: f32,
    pub width: f32,
    pub width_by: WidthBy,
    /// Semitones each way.
    pub vibrato: f32,
    /// The slider, 0 to 1.
    pub cutoff: f32,
    pub resonance: Resonance,
    pub filter_env: f32,
    pub env_down: bool,
    pub filter_keys: f32,
    /// The slider, 0 to 1, and what it gives in semitones.
    pub filter_lfo: f32,
    pub filter_lfo_semis: f32,
    pub speeds: Speeds,
    /// The amplifier follows the key and not the envelope.
    pub gate: bool,
    /// Octave switch, transpose and tuning, in semitones.
    pub transpose: f32,
    /// The bender lever: left and right (-1 to 1), and pushed.
    pub bend: f32,
    pub lever: f32,
    pub bend_pitch: f32,
    pub bend_filter: f32,
    pub bend_lfo: f32,
    /// Octaves for each sample. 0 is at once.
    pub glide: f32,
}

/// The LFO and the noise for one buffer.
pub struct Moves<'a> {
    pub lfo: &'a [f32],
    pub bare_lfo: &'a [f32],
    pub noise: &'a [f32],
    pub lfo_amp: f32,
}

/// The 106's converter writes the voices one after the other. This is when, in each pass of the
/// processor, it gets to a voice's filter and amplifier, in milliseconds after the first.
const FILTER_AT: [f32; 6] = [2.2055, 2.4929, 2.7803, 3.0677, 3.3552, 3.6426];
const AMP_AT: [f32; 6] = [2.3308, 2.6182, 2.9057, 3.1931, 3.4805, 4.0451];
const FIRST_AT: f32 = 2.2055;

/// The hardware has six voices. More of them share the times of the middle four.
const PLACE: [usize; MAX_VOICES] = [0, 1, 2, 3, 4, 5, 1, 2, 3, 4, 1, 2, 3, 4, 1, 2];

/// Remembers the last answer, as most of these questions come again at the next sample.
#[derive(Clone, Copy, Debug)]
struct Memo {
    of: f32,
    is: f32,
}

impl Memo {
    const EMPTY: Self = Self { of: f32::NAN, is: 0.0 };

    #[inline(always)]
    fn get(&mut self, x: f32, f: impl FnOnce(f32) -> f32) -> f32 {
        if x != self.of {
            *self = Self { of: x, is: f(x) };
        }
        self.is
    }
}

/// How one voice differs from the others, as the parts in a real one do.
#[derive(Clone, Copy, Debug)]
pub struct Character {
    /// The 60's cutoff, as a natural logarithm.
    pub cutoff_60: f32,
    /// The 106's two filter trimmers.
    pub cutoff_106: f32,
    pub width_106: f32,
    pub gain: f32,
    pub width_low: f32,
    pub width_high: f32,
}

#[derive(Clone, Debug)]
struct Voice {
    env: Env,
    velocity: f32,
    /// Octaves from A 440: where the pitch goes, and where it is.
    target: f32,
    pitch: f32,
    amp_slew: f32,
    filter_slew: f32,

    // The 106's processor.
    pass: f32,
    env_next: f32,
    env_out: f32,
    cv_next: u16,
    cv_out: u16,
    filter_written: bool,
    amp_written: bool,
    filter_at: f32,
    amp_at: f32,

    character: Character,
    /// How far this voice is out of tune when the synth is old.
    detune: f32,
    walk: [f32; 3],
    drift: f32,

    base: Memo,
    bent: Memo,
    keys: Memo,
    key_log: Memo,
    open: Memo,
}

impl Voice {
    fn new(index: usize) -> Self {
        let place = PLACE[index];
        let mut seed = (index as u32).wrapping_mul(2_654_435_761).wrapping_add(0x4675_6e6b);
        let mut roll = || {
            seed = seed.wrapping_mul(196_314_165).wrapping_add(907_633_515);
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        let character = Character {
            cutoff_60: roll() * (10.0 / 1200.0),
            cutoff_106: roll() * 10.0,
            width_106: 1.0 + roll() * (10.0 / 1200.0),
            gain: 1.0 + roll() * 0.024,
            width_low: roll() * 0.02,
            width_high: roll() * 0.02,
        };
        let detune = roll() + roll() + roll();
        let walk = std::array::from_fn(|_| (roll() + 1.0) * PI);
        Self {
            env: Env::default(),
            velocity: 0.0,
            target: 0.0,
            pitch: -100.0,
            amp_slew: 0.0,
            filter_slew: 0.0,
            pass: 0.0,
            env_next: 0.0,
            env_out: 0.0,
            cv_next: 0,
            cv_out: 0,
            filter_written: false,
            amp_written: false,
            filter_at: (FILTER_AT[place] - FIRST_AT) / LOOP_MS,
            amp_at: (AMP_AT[place] - FIRST_AT) / LOOP_MS,
            character,
            detune,
            walk,
            drift: 0.0,
            base: Memo::EMPTY,
            bent: Memo::EMPTY,
            keys: Memo::EMPTY,
            key_log: Memo::EMPTY,
            open: Memo::EMPTY,
        }
    }

    /// The pitch as the 106's processor holds it: semitones in 256ths.
    fn semis(&self) -> u16 {
        (((self.pitch * 12.0 + 69.0) * 256.0) as i32).clamp(0, 127 << 8) as u16
    }

    /// The cutoff the 106 works out for this voice.
    fn cutoff_cv(&self, s: &Settings, lfo: f32, lfo_amp: f32) -> u16 {
        let byte = |x: f32, top: f32| (x * top) as u8 as u32;
        let depth = byte(s.filter_lfo, 254.0) * byte(lfo_amp, 255.0) >> 8;
        let lfo_size = (depth * (lfo.abs() * 0x1fff as f32) as u16 as u32 >> 9) as u16;
        let bend_size = (byte(s.bend_filter, 255.0) * byte(s.bend.abs(), 255.0) >> 4) as u16;
        let env_size = (byte(s.filter_env, 254.0) * self.env.int as u32 >> 8) as u16;
        // The keys count from middle C, at 3/8 of a step for each step.
        const MIDDLE_C: u16 = 0x1680;
        let semis = self.semis();
        let key = (semis >> 2) + (semis >> 3);
        let key_size = (byte(s.filter_keys, 254.0) * key.abs_diff(MIDDLE_C) as u32 >> 8) as u16;

        let mut cv = (s.cutoff * 0x3f80 as f32) as u16;
        let mut below = false;
        for (size, down) in
            [(lfo_size, lfo < 0.0), (bend_size, s.bend < 0.0), (env_size, s.env_down), (key_size, key <= MIDDLE_C)]
        {
            let (v, over) = if down { cv.overflowing_sub(size) } else { cv.overflowing_add(size) };
            // The processor's flag: set when the sum falls below zero, cleared when it comes back.
            if over {
                below = down;
            }
            cv = v;
        }
        match cv {
            0..=0x3fff => cv,
            _ if below => 0,
            _ => 0x3fff,
        }
    }

    fn start(&mut self, s: &Settings, velocity: f32) {
        self.velocity = velocity.sqrt();
        if self.pitch < -10.0 {
            self.pitch = self.target;
        }
        self.env.note_on(&s.speeds, s.model);
        if s.model == Model::J106 {
            self.env_next = self.env.int as f32 / ENV_MAX as f32;
            self.env_out = self.env_next;
            self.cv_next = self.cutoff_cv(s, 0.0, 0.0);
            self.cv_out = self.cv_next;
        }
    }

    /// The envelope at this sample.
    #[inline]
    fn next_env(&mut self, s: &Settings, step: f32, bare_lfo: f32, lfo_amp: f32) -> f32 {
        if s.model == Model::J60 {
            return self.env.next_60(&s.speeds);
        }
        self.pass += step;
        if self.pass >= 1.0 {
            self.pass -= 1.0;
            self.env.tick(&s.speeds);
            self.env_next = self.env.int as f32 / ENV_MAX as f32;
            self.cv_next = self.cutoff_cv(s, bare_lfo, lfo_amp);
            self.filter_written = false;
            self.amp_written = false;
        }
        if !self.filter_written && self.pass >= self.filter_at {
            self.cv_out = self.cv_next;
            self.filter_written = true;
        }
        if !self.amp_written && self.pass >= self.amp_at {
            self.env_out = self.env_next;
            self.amp_written = true;
        }
        self.env.level = self.env_out;
        self.env.next_gate();
        self.env_out
    }

    fn set_drift(&mut self, age: f32, walk: f32) {
        self.drift = self.detune * age * 12.0 / 1200.0 + walk;
    }
}

/// Octaves the pitch wanders, by three slow waves.
const WALK_HZ: [f32; 3] = [0.07, 0.13, 0.31];

/// Eight voices' worth of sound.
#[derive(Clone)]
struct Group {
    osc: Oscillators,
    filters: Filters,
    /// The capacitors before and after the filter.
    dc_in: Lanes,
    dc_out: Lanes,
    peak: Lanes,
}

impl Group {
    fn copy_lane(&mut self, from: &Self, i: usize) {
        self.osc.copy_lane(&from.osc, i);
        self.filters.copy_lane(&from.filters, i);
        self.dc_in[i] = from.dc_in[i];
        self.dc_out[i] = from.dc_out[i];
        self.peak[i] = from.peak[i];
    }
}

/// Takes the slow part out of eight signals.
#[inline(always)]
fn block_dc(x: &mut Lanes, state: &mut Lanes, g: f32) {
    let den = 1.0 + g;
    for i in 0..LANES {
        let v = (x[i] - state[i]) * g / den;
        let low = state[i] + v;
        state[i] = low + v;
        x[i] -= low;
    }
}

pub struct Voices {
    sample_rate: f32,
    oversample: usize,
    voices: Vec<Voice>,
    groups: Vec<Group>,
    waves: Vec<WaveOsc>,
    /// The other kind of oscillator is used while this is here.
    pub tables: Option<Arc<SawTables>>,
    dc_g: f32,
    amp_step: f32,
    filter_step: f32,
}

impl Voices {
    pub fn new(sample_rate: f32, oversample: usize) -> Self {
        let over = sample_rate * oversample as f32;
        let group = Group {
            osc: Oscillators::new(over),
            filters: Filters::new(sample_rate),
            dc_in: [0.0; LANES],
            dc_out: [0.0; LANES],
            peak: [0.0; LANES],
        };
        let slew = |seconds: f32| 1.0 - (-1.0 / (seconds * sample_rate)).exp();
        Self {
            sample_rate,
            oversample,
            voices: (0..MAX_VOICES).map(Voice::new).collect(),
            groups: vec![group; MAX_VOICES / LANES],
            waves: vec![WaveOsc::new(sample_rate); MAX_VOICES],
            tables: None,
            dc_g: (1.59 / (over * 0.5) * PI * 0.5).tan(),
            amp_step: slew(0.000687),
            filter_step: slew(0.000522),
        }
    }

    pub fn is_busy(&self, i: usize) -> bool {
        self.voices[i].env.is_busy()
    }

    pub fn character(&mut self, i: usize) -> &mut Character {
        &mut self.voices[i].character
    }

    pub fn set_note(&mut self, i: usize, note: u8) {
        self.voices[i].target = ((note as i32 - 69) as f64 / 12.0) as f32;
    }

    pub fn start(&mut self, i: usize, s: &Settings, velocity: f32, was_busy: bool) {
        self.voices[i].start(s, velocity);
        if !was_busy {
            self.waves[i].restart();
            self.voices[i].amp_slew = 0.0;
        }
    }

    pub fn release(&mut self, i: usize) {
        self.voices[i].env.note_off();
    }

    /// Ends a voice that is no longer played at all.
    pub fn finish(&mut self, i: usize) {
        self.voices[i].env.finish();
    }

    /// The amplifier changes from envelope to gate or back. Sounding voices go on from where they are.
    pub fn change_gate(&mut self, gate: bool) {
        for v in self.voices.iter_mut().filter(|v| v.env.is_busy()) {
            if gate {
                v.env.gate = v.env.level;
            } else {
                v.env.level = v.env.gate;
            }
        }
    }

    /// Lets the pitch wander on for one buffer.
    pub fn wander(&mut self, age: f32, seconds: f32) {
        for v in &mut self.voices {
            let mut sum = 0.0;
            for (phase, hz) in v.walk.iter_mut().zip(WALK_HZ) {
                *phase += 2.0 * PI * hz * seconds;
                if *phase > 2.0 * PI {
                    *phase -= 2.0 * PI;
                }
                sum += phase.sin();
            }
            v.set_drift(age, (sum * (1.0 / 3.0)) * age * 3.0 / 1200.0);
        }
    }

    /// Adds the first `count` voices to the mix, which runs at the oversampled rate.
    pub fn process(&mut self, count: usize, s: &Settings, m: &Moves, mix: &mut [f32]) {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: the processor has what this function was built for.
            #[allow(unsafe_code)]
            return unsafe { self.process_wide(count, s, m, mix) };
        }
        self.process_plain(count, s, m, mix);
    }

    /// The same, built for processors that work on eight numbers at once. The answers are the same too.
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    fn process_wide(&mut self, count: usize, s: &Settings, m: &Moves, mix: &mut [f32]) {
        self.process_plain(count, s, m, mix);
    }

    #[inline(always)]
    fn process_plain(&mut self, count: usize, s: &Settings, m: &Moves, mix: &mut [f32]) {
        match self.oversample {
            1 => self.run::<1>(count, s, m, mix),
            2 => self.run::<2>(count, s, m, mix),
            _ => self.run::<4>(count, s, m, mix),
        }
    }

    #[inline(always)]
    fn run<const OVER: usize>(&mut self, count: usize, s: &Settings, m: &Moves, mix: &mut [f32]) {
        let k = Constants::new(s, self);
        let used = count.div_ceil(LANES);
        let groups = &mut self.groups[..used];
        // Lanes without a voice are worked out too, and put back afterwards.
        let spare = count % LANES;
        let kept = (spare != 0).then(|| groups[used - 1].clone());
        let mut controls: [Controls; GROUPS] = std::array::from_fn(|_| Controls::new());
        let mut sound = [[[[0.0; LANES]; OVER]; CHUNK]; GROUPS];
        let mut peaks = [[[0.0; LANES]; CHUNK]; GROUPS];
        for (n, mix) in mix.chunks_mut(CHUNK * OVER).enumerate() {
            let at = n * CHUNK;
            let len = mix.len() / OVER;
            let (lfo, bare, noise) = (&m.lfo[at..at + len], &m.bare_lfo[at..at + len], &m.noise[at..at + len]);
            for (g, group) in groups.iter_mut().enumerate() {
                let first = g * LANES;
                let last = (first + LANES).min(count);
                let c = &mut controls[g];
                c.skipped = [0; CHUNK];
                for (i, v) in self.voices[first..last].iter_mut().enumerate() {
                    v.control(i, c, s, &k, lfo, bare, m.lfo_amp);
                }
                let waves = self.tables.as_deref().map(|t| (t, &mut self.waves[first..last]));
                group.sound(c, s, &k, noise, waves, &mut sound[g], &mut peaks[g]);
            }
            // Each step of a filter waits for the one before, and meanwhile there is time for another group.
            for n in 0..len {
                let before = if controls.iter().any(|c| c.skipped[n] != 0) { Some([groups[0].filters, groups[used - 1].filters]) } else { None };
                let mut tuning = [Tuning::NONE; GROUPS];
                for (g, group) in groups.iter_mut().enumerate() {
                    tuning[g] = Tuning::new(&controls[g].cutoff[n], s.resonance, OVER);
                    group.filters.follow(&peaks[g][n], OVER);
                }
                for k in 0..OVER {
                    for (g, group) in groups.iter_mut().enumerate() {
                        let x = &mut sound[g][n][k];
                        *x = group.filters.next(x, &tuning[g]);
                    }
                }
                if let Some(before) = before {
                    for (g, group) in groups.iter_mut().enumerate() {
                        lanes_of(controls[g].skipped[n]).for_each(|i| group.filters.copy_lane(&before[g], i));
                    }
                }
            }
            for (g, group) in groups.iter_mut().enumerate() {
                group.mix((count - g * LANES).min(LANES), &controls[g], &k, &mut sound[g], mix);
            }
        }
        if let Some(kept) = kept {
            (spare..LANES).for_each(|i| groups[used - 1].copy_lane(&kept, i));
        }
    }
}

const GROUPS: usize = MAX_VOICES / LANES;

/// Samples worked out before going on to the next step. The steps each go through all of them, which
/// is quicker than all the steps for each sample.
const CHUNK: usize = 32;

/// What moves eight voices, for each sample at the normal rate.
struct Controls {
    step: [Lanes; CHUNK],
    width: [Lanes; CHUNK],
    cutoff: [Lanes; CHUNK],
    gain: [Lanes; CHUNK],
    /// Voices with a pitch too high to play: they stand still for the sample. One bit each.
    skipped: [u32; CHUNK],
}

impl Controls {
    fn new() -> Self {
        Self {
            step: [[0.001; LANES]; CHUNK],
            width: [[0.5; LANES]; CHUNK],
            cutoff: [[0.1; LANES]; CHUNK],
            gain: [[0.0; LANES]; CHUNK],
            skipped: [0; CHUNK],
        }
    }
}

/// What stays the same for a whole buffer.
struct Constants {
    sample_rate: f32,
    to_cutoff: f32,
    pass_step: f32,
    amp_step: f32,
    filter_step: f32,
    dc_g: f32,
    amp_curve: &'static [f32; 256],
    /// The 60's cutoff slider, as a natural logarithm.
    open_60: f32,
    env_reach: f32,
    env_side: f32,
}

impl Constants {
    fn new(s: &Settings, v: &Voices) -> Self {
        Self {
            sample_rate: v.sample_rate,
            to_cutoff: 1.0 / (v.sample_rate * 0.5),
            pass_step: TICK_RATE / v.sample_rate,
            amp_step: v.amp_step,
            filter_step: v.filter_step,
            dc_g: v.dc_g,
            amp_curve: if s.model == Model::J106 { &AMP_106 } else { &AMP_60 },
            open_60: curves::cutoff_60(s.cutoff).ln(),
            env_reach: if s.env_down { 7.766 } else { 6.931 },
            env_side: if s.env_down { -1.0 } else { 1.0 },
        }
    }
}

impl Voice {
    /// Works out pitch, width, cutoff and loudness for lane `i`.
    #[allow(clippy::too_many_arguments)]
    fn control(&mut self, i: usize, out: &mut Controls, s: &Settings, k: &Constants, lfo: &[f32], bare: &[f32], lfo_amp: f32) {
        let c = self.character;
        let is_106 = s.model == Model::J106;
        let (low, high) = (0.5 + c.width_low, 0.95 + c.width_high);
        let still = s.transpose / 12.0 + self.drift;
        let (vibrato, bend) = (s.vibrato + s.lever * s.bend_lfo, s.bend * s.bend_pitch);
        for (n, (lfo, bare)) in lfo.iter().zip(bare).enumerate() {
            let far = self.target - self.pitch;
            if s.glide > 0.0 && far.abs() > s.glide {
                self.pitch += if far > 0.0 { s.glide } else { -s.glide };
            } else {
                self.pitch = self.target;
            }
            let base = self.base.get(self.pitch, |p| 440.0 * p.exp2());
            let env = self.next_env(s, k.pass_step, *bare, lfo_amp);
            let hz = base * self.bent.get(still + lfo * vibrato / 12.0 + bend, f32::exp2);
            let step = hz / k.sample_rate;
            if !(step > 0.0 && step < 0.5) {
                out.skipped[n] |= 1 << i;
                continue;
            }
            out.step[n][i] = step;

            let w = match s.width_by {
                WidthBy::Lfo => s.width * (1.0 + bare) * 0.5,
                WidthBy::Hand => s.width,
                WidthBy::Env => s.width * env,
            };
            out.width[n][i] = pulse_edge(low + w * (high - low), is_106);

            let cutoff = if is_106 {
                curves::cutoff_106(self.cv_out, c.cutoff_106, c.width_106)
            } else {
                let key = base * self.keys.get(still, f32::exp2);
                let mut log = k.open_60 + c.cutoff_60;
                log += self.key_log.get(key / 261.626, f32::ln) * s.filter_keys;
                log += env * s.filter_env * k.env_reach * k.env_side;
                log += lfo * s.filter_lfo_semis * 0.05776;
                log += 4.15888 * s.bend * s.bend_filter;
                self.open.get(log, f32::exp)
            };
            self.filter_slew += k.filter_step * (cutoff * k.to_cutoff - self.filter_slew);
            out.cutoff[n][i] = self.filter_slew;

            let open = if s.gate {
                if matches!(self.env.stage, Stage::Attack | Stage::Decay) { 1.0 } else { 0.0 }
            } else {
                env
            };
            self.amp_slew += k.amp_step * (open - self.amp_slew);
            let at = self.amp_slew * 255.0;
            let j = (at as i32).min(254) as usize;
            let amp = k.amp_curve[j] + (at - j as f32) * (k.amp_curve[j + 1] - k.amp_curve[j]);
            out.gain[n][i] = amp * self.velocity * c.gain;
        }
    }
}

/// The numbers of the lanes in a set.
fn lanes_of(set: u32) -> impl Iterator<Item = usize> {
    (0..LANES).filter(move |i| set >> i & 1 != 0)
}

// No closures in the next two: they would not get the wider build of `process_wide`.
impl Group {
    /// The oscillators' part of a chunk, and the loudest of it at each sample, one sample late.
    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn sound<const OVER: usize>(
        &mut self,
        c: &Controls,
        s: &Settings,
        k: &Constants,
        noise: &[f32],
        mut waves: Option<(&SawTables, &mut [WaveOsc])>,
        sound: &mut [[Lanes; OVER]; CHUNK],
        peaks: &mut [Lanes; CHUNK],
    ) {
        for (n, noise) in noise.iter().enumerate() {
            peaks[n] = self.peak;
            let noise = if s.noise > 0.0 { noise * s.waves.mix.noise * s.noise } else { 0.0 };
            let skipped = c.skipped[n];
            let before = if skipped != 0 { Some((self.osc, self.dc_in, self.peak)) } else { None };
            let sound = &mut sound[n];
            if let Some((tables, waves)) = &mut waves {
                for (i, wave) in waves.iter_mut().enumerate() {
                    if skipped >> i & 1 != 0 {
                        continue;
                    }
                    let x = wave.next(tables, c.step[n][i], c.width[n][i], &s.waves) + noise;
                    self.peak[i] = x.abs();
                    for (x, up) in sound.iter_mut().zip(wave.raise(x, OVER)) {
                        x[i] = up;
                    }
                }
                for x in sound {
                    block_dc(x, &mut self.dc_in, k.dc_g);
                }
            } else {
                let mut step = c.step[n];
                for step in &mut step {
                    *step /= OVER as f32;
                }
                self.peak = [0.0; LANES];
                for x in sound {
                    *x = self.osc.next(&step, &c.width[n], &s.waves);
                    for x in x.iter_mut() {
                        *x += noise;
                    }
                    block_dc(x, &mut self.dc_in, k.dc_g);
                    for i in 0..LANES {
                        self.peak[i] = max(self.peak[i], x[i].abs());
                    }
                }
            }
            if let Some((osc, dc_in, peak)) = before {
                for i in lanes_of(skipped) {
                    self.osc.copy_lane(&osc, i);
                    self.dc_in[i] = dc_in[i];
                    self.peak[i] = peak[i];
                }
            }
        }
    }

    /// The amplifiers: adds the chunk to the mix.
    #[inline(always)]
    fn mix<const OVER: usize>(
        &mut self,
        lanes: usize,
        c: &Controls,
        k: &Constants,
        sound: &mut [[Lanes; OVER]; CHUNK],
        mix: &mut [f32],
    ) {
        for (n, (sound, mix)) in sound.iter_mut().zip(mix.chunks_exact_mut(OVER)).enumerate() {
            let skipped = c.skipped[n];
            let dc_out = self.dc_out;
            for (x, out) in sound.iter_mut().zip(mix) {
                block_dc(x, &mut self.dc_out, k.dc_g);
                for i in 0..LANES {
                    x[i] *= c.gain[n][i];
                }
                for (i, x) in x[..lanes].iter().enumerate() {
                    if skipped >> i & 1 == 0 {
                        *out += x;
                    }
                }
            }
            lanes_of(skipped).for_each(|i| self.dc_out[i] = dc_out[i]);
        }
    }
}
