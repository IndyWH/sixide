//! The whole instrument: keys, voices, and everything the mixed sound goes through.
//!
//! Ported from KR-106's `KR106_DSP.h` and `KR106_DSP_SetParam.h`.

use std::{f32::consts::PI, sync::Arc};

use crate::{
    MAX_BLOCK, MAX_VOICES, Model,
    chorus::{Chorus, Mode},
    curves,
    env::Speeds,
    filter::Resonance,
    hpf::Hpf,
    lfo::Lfo,
    noise::{Hiss, Hum, Noise},
    osc::{MIX_60, MIX_106, Waves},
    resample::Down,
    voice::{Character, Moves, Settings, Voices, WidthBy},
    wave::SawTables,
};

/// A MIDI message at a sample position in the buffer.
#[derive(Clone, Copy, Debug)]
pub struct Event<'a> {
    pub at: usize,
    pub data: &'a [u8],
}

/// What the synth passes on instead of handling itself.
pub trait Host {
    /// A controller the synth has no use for. It may be mapped to a parameter.
    fn controller(&mut self, _synth: &mut Synth, _cc: u8, _value: u8) {}
    fn sysex(&mut self, _synth: &mut Synth, _data: &[u8]) {}
    fn program(&mut self, _synth: &mut Synth, _number: u8) {}
}

/// For when nothing needs passing on.
pub struct NoHost;
impl Host for NoHost {}

/// What can be set. Sliders go from 0 to 1. Switches are on above 0.5.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Param {
    /// 0 is the 60 and 1 the 106.
    Model,
    LfoRate,
    LfoDelay,
    /// 0 starts the delay with a key, 1 with the bender lever.
    LfoByHand,
    Vibrato,
    Width,
    /// 0 is the LFO, 1 by hand, 2 the envelope.
    WidthBy,
    Sub,
    Noise,
    PulseOn,
    SawOn,
    SubOn,
    /// 0 is 16', 1 is 8' and 2 is 4'.
    Octave,
    /// The low cut's switch, 0 to 3.
    Hpf,
    Cutoff,
    Resonance,
    FilterEnv,
    EnvDown,
    FilterLfo,
    FilterKeys,
    Level,
    /// 0 is the envelope and 1 the key alone.
    Gate,
    Attack,
    Decay,
    Sustain,
    Release,
    ChorusI,
    ChorusII,
    /// -1 to 1.
    Bender,
    BendPitch,
    BendFilter,
    BendLfo,
    Glide,
    /// Semitones, -1 to 1.
    Tune,
    Volume,
    /// How far the voices are out of tune with each other in [`Keys::OneNote`].
    Age,
}

/// How keys find a voice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Keys {
    /// All voices play the last key together.
    OneNote,
    /// A key goes to the voice that played it last, or else to the one that has rested longest.
    #[default]
    Chords,
    /// A key goes to the first voice that is free, so its tail is cut off.
    ChordsFirst,
}

/// Slider positions that mean different things on the two models.
#[derive(Clone, Debug)]
struct Sliders {
    attack: f32,
    decay: f32,
    release: f32,
    lfo_rate: f32,
    lfo_delay: f32,
    vibrato: f32,
    sub: f32,
    noise: f32,
    resonance: f32,
    filter_lfo: f32,
    hpf: usize,
    octave: i32,
    tune: f32,
    transpose: i32,
}

pub struct Synth {
    sample_rate: f32,
    oversample: usize,
    settings: Settings,
    sliders: Sliders,
    voices: Voices,
    lfo: Lfo,
    noise: Noise,
    down: [Down; 2],
    mix_low: f32,
    mix_low_step: f32,
    hpf: Hpf,
    hiss: Hiss,
    hum: Hum,
    level: f32,
    level_now: f32,
    level_step: f32,
    out_low: f32,
    out_low_step: f32,
    chorus: Chorus,
    chorus_on: [bool; 2],
    volume: f32,
    volume_now: f32,
    age: f32,

    keys: Keys,
    count: usize,
    /// How hard a key is hit makes a difference.
    pub velocity: bool,
    /// In [`Keys::OneNote`], a new key starts the envelope again while another is held.
    pub retrigger: bool,
    down_keys: u128,
    held_keys: u128,
    hold: bool,
    note_of: [Option<u8>; MAX_VOICES],
    last_note: [Option<u8>; MAX_VOICES],
    /// The voices, from the one played last to the one that has rested longest.
    order: [u8; MAX_VOICES],
    one_note: Option<u8>,
    /// Keys that wait under the one that sounds, the latest at the end.
    under: Vec<u8>,

    /// The loudest sample lately, for the display.
    pub vu: f32,
    vu_keep: f32,
    buf: Box<Buffers>,
}

struct Buffers {
    lfo: [f32; MAX_BLOCK],
    bare_lfo: [f32; MAX_BLOCK],
    noise: [f32; MAX_BLOCK],
    mix: [f32; MAX_BLOCK * 4],
    mono: [f32; MAX_BLOCK],
}

impl Synth {
    /// `oversample` is 1, 2 or 4: how many times the normal rate the filter runs at.
    pub fn new(sample_rate: f32, oversample: usize) -> Self {
        let oversample = match oversample {
            0 | 1 => 1,
            2 | 3 => 2,
            _ => 4,
        };
        let model = Model::J106;
        let step = |hz: f32, rate: f32| 1.0 - (-2.0 * PI * hz / rate).exp();
        let mut synth = Self {
            sample_rate,
            oversample,
            settings: Settings {
                model,
                waves: Waves { saw: true, pulse: true, sub: true, sub_level: 1.0, mix: MIX_106 },
                noise: 0.0,
                width: 0.5,
                width_by: WidthBy::Hand,
                vibrato: 0.0,
                cutoff: 1.0,
                resonance: Resonance::default(),
                filter_env: 0.0,
                env_down: false,
                filter_keys: 0.0,
                filter_lfo: 0.0,
                filter_lfo_semis: 0.0,
                speeds: Speeds::default(),
                gate: false,
                transpose: 0.0,
                bend: 0.0,
                lever: 0.0,
                bend_pitch: 0.0,
                bend_filter: 0.0,
                bend_lfo: 0.0,
                glide: 0.0,
            },
            sliders: Sliders {
                attack: 0.25,
                decay: 0.25,
                release: 0.25,
                lfo_rate: 0.24,
                lfo_delay: 0.0,
                vibrato: 0.0,
                sub: 1.0,
                noise: 0.0,
                resonance: 0.0,
                filter_lfo: 0.0,
                hpf: 1,
                octave: 0,
                tune: 0.0,
                transpose: 0,
            },
            voices: Voices::new(sample_rate, oversample),
            lfo: Lfo::new(sample_rate),
            noise: Noise::new(sample_rate),
            down: Default::default(),
            mix_low: 0.0,
            mix_low_step: step(30000.0, sample_rate * oversample as f32),
            hpf: Hpf::new(sample_rate),
            hiss: Hiss::new(sample_rate, 500.0, -16.0, true),
            hum: Hum::new(sample_rate, [1.8e-5, 8.9e-6, 6.3e-6]),
            level: 1.0,
            level_now: 1.0,
            level_step: 1.0 - (-1.0 / (0.001 * sample_rate)).exp(),
            out_low: 0.0,
            out_low_step: step(100000.0, sample_rate),
            chorus: Chorus::new(sample_rate),
            chorus_on: [false; 2],
            volume: 0.25,
            volume_now: 0.25,
            age: 0.25,
            keys: Keys::Chords,
            count: 6,
            velocity: false,
            retrigger: true,
            down_keys: 0,
            held_keys: 0,
            hold: false,
            note_of: [None; MAX_VOICES],
            last_note: [None; MAX_VOICES],
            order: std::array::from_fn(|i| i as u8),
            one_note: None,
            under: Vec::with_capacity(128),
            vu: 0.0,
            vu_keep: (-1.0 / (0.03 * sample_rate)).exp(),
            buf: Box::new(Buffers {
                lfo: [0.0; MAX_BLOCK],
                bare_lfo: [0.0; MAX_BLOCK],
                noise: [0.0; MAX_BLOCK],
                mix: [0.0; MAX_BLOCK * 4],
                mono: [0.0; MAX_BLOCK],
            }),
        };
        synth.set(Param::Model, 1.0);
        for (p, v) in [
            (Param::Width, 0.5),
            (Param::Cutoff, 1.0),
            (Param::Sustain, 0.9),
            (Param::Octave, 1.0),
            (Param::WidthBy, 1.0),
            (Param::Gate, 1.0),
            (Param::Level, 0.5),
        ] {
            synth.set(p, v);
        }
        synth
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn oversample(&self) -> usize {
        self.oversample
    }

    pub fn model(&self) -> Model {
        self.settings.model
    }

    /// Uses the other kind of oscillator, or the usual one if there are no tables. Gives back the old
    /// tables, so that they can be freed elsewhere.
    pub fn set_tables(&mut self, tables: Option<Arc<SawTables>>) -> Option<Arc<SawTables>> {
        std::mem::replace(&mut self.voices.tables, tables)
    }

    /// How one voice differs from the ideal.
    pub fn character(&mut self, voice: usize) -> &mut Character {
        self.voices.character(voice)
    }

    pub fn set(&mut self, p: Param, v: f32) {
        let on = v > 0.5;
        let (model, rate) = (self.settings.model, self.sample_rate);
        let (s, k) = (&mut self.settings, &mut self.sliders);
        match p {
            Param::Model => {
                s.model = if v < 1.0 { Model::J60 } else { Model::J106 };
                s.waves.mix = if v < 1.0 { MIX_60 } else { MIX_106 };
                self.lfo.set_model(s.model);
                let k = self.sliders.clone();
                for (p, v) in [
                    (Param::Attack, k.attack),
                    (Param::Decay, k.decay),
                    (Param::Release, k.release),
                    (Param::LfoRate, k.lfo_rate),
                    (Param::LfoDelay, k.lfo_delay),
                    (Param::Vibrato, k.vibrato),
                    (Param::FilterLfo, k.filter_lfo),
                    (Param::Resonance, k.resonance),
                    (Param::Sub, k.sub),
                    (Param::Noise, k.noise),
                    (Param::Hpf, k.hpf as f32),
                ] {
                    self.set(p, v);
                }
            }
            Param::LfoRate => {
                k.lfo_rate = v;
                self.lfo.set_rate(v);
            }
            Param::LfoDelay => {
                k.lfo_delay = v;
                self.lfo.set_delay(v);
            }
            Param::LfoByHand => self.lfo.set_by_hand(on),
            Param::Vibrato => {
                k.vibrato = v;
                s.vibrato = curves::vibrato(v, model);
            }
            Param::Width => s.width = v,
            Param::WidthBy => {
                s.width_by = match v as i32 {
                    0 => WidthBy::Lfo,
                    1 => WidthBy::Hand,
                    _ => WidthBy::Env,
                }
            }
            Param::Sub => {
                k.sub = v;
                s.waves.sub_level = curves::sub_level(v, model);
            }
            Param::Noise => {
                k.noise = v;
                s.noise = curves::noise_level(v, model);
            }
            Param::PulseOn => s.waves.pulse = on,
            Param::SawOn => s.waves.saw = on,
            Param::SubOn => s.waves.sub = on,
            Param::Octave => {
                k.octave = v as i32 - 1;
                self.transpose_voices();
            }
            Param::Tune => {
                k.tune = v;
                self.transpose_voices();
            }
            Param::Hpf => {
                k.hpf = ((v + 0.5) as usize).min(3);
                self.hpf.set(model, k.hpf);
            }
            Param::Cutoff => s.cutoff = v,
            Param::Resonance => {
                k.resonance = v;
                s.resonance = Resonance::new(v, model);
            }
            Param::FilterEnv => s.filter_env = v,
            Param::EnvDown => s.env_down = on,
            Param::FilterLfo => {
                k.filter_lfo = v;
                s.filter_lfo = v;
                s.filter_lfo_semis = curves::filter_lfo(v, model);
            }
            Param::FilterKeys => s.filter_keys = v,
            Param::Level => self.level = curves::level_gain(v),
            Param::Gate => {
                if on != s.gate {
                    s.gate = on;
                    self.voices.change_gate(on);
                }
            }
            Param::Attack => {
                k.attack = v;
                s.speeds.set_attack(v, model, rate);
            }
            Param::Decay => {
                k.decay = v;
                s.speeds.set_decay(v, model, rate);
            }
            Param::Sustain => s.speeds.set_sustain(v),
            Param::Release => {
                k.release = v;
                s.speeds.set_release(v, model, rate);
            }
            Param::ChorusI | Param::ChorusII => {
                self.chorus_on[(p == Param::ChorusII) as usize] = on;
                self.chorus.set_mode(Mode::new(self.chorus_on[0], self.chorus_on[1]));
            }
            Param::Bender => s.bend = v,
            Param::BendPitch => s.bend_pitch = v,
            Param::BendFilter => s.bend_filter = v,
            Param::BendLfo => s.bend_lfo = v,
            Param::Glide => s.glide = curves::glide_speed(v) / (12.0 * rate),
            Param::Volume => self.volume = v * v,
            Param::Age => self.age = v.clamp(0.0, 1.0),
        }
    }

    /// Brings the level and the volume to where they are set, with no slide.
    pub fn settle(&mut self) {
        self.level_now = self.level;
        self.volume_now = self.volume;
    }

    fn transpose_voices(&mut self) {
        let k = &self.sliders;
        self.settings.transpose = k.octave as f32 * 12.0 + k.tune + k.transpose as f32;
    }

    /// Moves all keys by semitones.
    pub fn set_transpose(&mut self, semitones: i32) {
        self.sliders.transpose = semitones;
        self.transpose_voices();
    }

    /// The bender lever pushed away: it starts the LFO.
    pub fn set_lever(&mut self, pushed: bool) {
        self.lfo.set_lever(pushed);
        self.settings.lever = if pushed { 1.0 } else { 0.0 };
    }

    /// How many voices there are, 1 to 16.
    pub fn set_voices(&mut self, count: usize) {
        let count = count.clamp(1, MAX_VOICES);
        if count == self.count {
            return;
        }
        for i in count..MAX_VOICES {
            self.voices.finish(i);
            self.note_of[i] = None;
        }
        self.count = count;
        self.order = std::array::from_fn(|i| i as u8);
    }

    // Keys.

    fn trigger(&mut self, i: usize, note: u8, velocity: u8) {
        let busy = self.voices.is_busy(i);
        self.voices.set_note(i, note);
        self.voices.start(i, &self.settings, self.loudness(velocity), busy);
        self.note_of[i] = Some(note);
        self.last_note[i] = Some(note);
    }

    fn loudness(&self, velocity: u8) -> f32 {
        if self.velocity { velocity as f32 / 127.0 } else { 1.0 }
    }

    fn glide_all(&mut self, note: u8) {
        (0..self.count).for_each(|i| self.voices.set_note(i, note));
    }

    fn release_all(&mut self) {
        (0..MAX_VOICES).for_each(|i| self.voices.release(i));
    }

    /// The place in the order of the voice for a new note, as the 106's own program finds it, and
    /// whether that voice was the last to play the note.
    fn place_for(&self, note: u8) -> Option<(usize, bool)> {
        let busy = |place: usize| self.note_of[self.order[place] as usize].is_some();
        if busy(self.count - 1) {
            return None;
        }
        for place in (0..self.count).rev() {
            if busy(place) {
                return Some((place + 1, false));
            }
            if self.last_note[self.order[place] as usize] == Some(note) {
                return Some((place, true));
            }
        }
        Some((0, false))
    }

    fn play(&mut self, note: u8, velocity: u8) {
        match self.keys {
            Keys::OneNote => {
                self.under.retain(|n| *n != note);
                self.under.push(note);
                let legato = self.one_note.replace(note).is_some() && !self.retrigger;
                if legato {
                    return self.glide_all(note);
                }
                let busy = (0..self.count).any(|i| self.voices.is_busy(i));
                let loudness = self.loudness(velocity);
                for i in 0..self.count {
                    self.voices.set_note(i, note);
                    self.voices.start(i, &self.settings, loudness, busy);
                }
            }
            Keys::Chords => {
                // With all voices held, the new note is dropped, as the hardware does.
                let Some((place, again)) = self.place_for(note) else { return };
                let i = self.order[place];
                if again {
                    self.order.copy_within(0..place, 1);
                    self.order[0] = i;
                }
                self.trigger(i as usize, note, velocity);
            }
            Keys::ChordsFirst => {
                if let Some(i) = self.note_of[..self.count].iter().position(Option::is_none) {
                    self.trigger(i, note, velocity);
                }
            }
        }
    }

    fn stop(&mut self, note: u8) {
        match self.keys {
            Keys::OneNote => {
                self.under.retain(|n| *n != note);
                if self.one_note == Some(note) {
                    self.one_note = self.under.last().copied();
                    match self.one_note {
                        Some(n) => self.glide_all(n),
                        None => self.release_all(),
                    }
                }
            }
            Keys::Chords => {
                let found = self.order[..self.count].iter().position(|i| self.note_of[*i as usize] == Some(note));
                if let Some(place) = found {
                    let i = self.order[place];
                    self.let_go(i as usize);
                    self.order.copy_within(place + 1..self.count, place);
                    self.order[self.count - 1] = i;
                }
            }
            Keys::ChordsFirst => {
                if let Some(i) = self.note_of[..self.count].iter().position(|n| *n == Some(note)) {
                    self.let_go(i);
                }
            }
        }
    }

    fn let_go(&mut self, i: usize) {
        self.voices.release(i);
        self.note_of[i] = None;
    }

    pub fn note_on(&mut self, note: u8, velocity: u8) {
        if velocity == 0 {
            return self.note_off(note);
        }
        let bit = 1u128 << (note & 127);
        if self.down_keys & bit == 0 {
            self.down_keys |= bit;
            self.play(note & 127, velocity);
        }
    }

    pub fn note_off(&mut self, note: u8) {
        let bit = 1u128 << (note & 127);
        if self.down_keys & bit == 0 {
            return;
        }
        self.down_keys &= !bit;
        if self.hold {
            self.held_keys |= bit;
        } else {
            self.stop(note & 127);
        }
    }

    /// The sustain pedal.
    pub fn set_hold(&mut self, hold: bool) {
        self.hold = hold;
        if hold {
            return;
        }
        let held = notes(std::mem::take(&mut self.held_keys));
        if self.keys == Keys::OneNote {
            let mut sounds_on = true;
            for n in held {
                self.under.retain(|u| *u != n);
                sounds_on &= self.one_note != Some(n);
            }
            if self.one_note.is_some() && self.under.is_empty() {
                self.release_all();
                self.one_note = None;
            } else if self.one_note.is_some() && sounds_on {
                // The key that sounds is still down.
            } else if let Some(n) = self.under.last().copied() {
                self.one_note = Some(n);
                self.glide_all(n);
            }
        } else {
            held.for_each(|n| self.stop(n));
        }
        for i in 0..MAX_VOICES {
            if self.note_of[i].is_some_and(|n| self.down_keys >> n & 1 == 0) {
                self.let_go(i);
            }
        }
    }

    pub fn set_keys(&mut self, keys: Keys) {
        let old = std::mem::replace(&mut self.keys, keys);
        if old == keys || (old != Keys::OneNote && keys != Keys::OneNote) {
            return;
        }
        let sounding = self.down_keys | self.held_keys;
        if old == Keys::OneNote {
            self.release_all();
            self.one_note = None;
            self.under.clear();
        } else {
            for i in 0..MAX_VOICES {
                if self.note_of[i].is_some() {
                    self.let_go(i);
                }
            }
        }
        self.held_keys = sounding & !self.down_keys;
        notes(sounding).for_each(|n| self.play(n, 127));
    }

    /// Lets go of every key. The notes fade as they would.
    pub fn all_notes_off(&mut self) {
        self.down_keys = 0;
        self.held_keys = 0;
        self.release_all();
        self.note_of = [None; MAX_VOICES];
        self.order = std::array::from_fn(|i| i as u8);
        self.one_note = None;
        self.under.clear();
    }

    /// Stops everything at once.
    pub fn panic(&mut self) {
        self.all_notes_off();
        (0..MAX_VOICES).for_each(|i| self.voices.finish(i));
    }

    /// Handles one MIDI message.
    pub fn midi(&mut self, data: &[u8], host: &mut dyn Host) {
        let Some(&first) = data.first() else { return };
        if first == 0xf0 {
            return host.sysex(self, data);
        }
        let d1 = data.get(1).copied().unwrap_or(0) & 0x7f;
        let d2 = data.get(2).copied().unwrap_or(0) & 0x7f;
        match first & 0xf0 {
            0x80 => self.note_off(d1),
            0x90 => self.note_on(d1, d2),
            0xb0 => match d1 {
                1 => self.set_lever(d2 > 0),
                64 => self.set_hold(d2 >= 64),
                120 | 123 => self.all_notes_off(),
                _ => host.controller(self, d1, d2),
            },
            0xc0 => host.program(self, d1),
            0xe0 => self.set(Param::Bender, ((d1 as i32 | (d2 as i32) << 7) - 8192) as f32 / 8192.0),
            _ => {}
        }
    }

    // Sound.

    /// Fills both sides. Events must be in time order, and take effect at their own sample.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32], events: &[Event], host: &mut dyn Host) {
        let len = left.len().min(right.len());
        let mut events = events.iter().peekable();
        let mut at = 0;
        while at < len {
            while let Some(e) = events.next_if(|e| e.at <= at) {
                self.midi(e.data, host);
            }
            let next = events.peek().map_or(len, |e| e.at.min(len));
            let end = next.min(at + MAX_BLOCK);
            self.block(&mut left[at..end], &mut right[at..end]);
            at = end;
        }
        for e in events {
            self.midi(e.data, host);
        }
    }

    fn block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len();
        let b = &mut *self.buf;
        let busy = (0..self.count).any(|i| self.voices.is_busy(i));
        let one = self.keys == Keys::OneNote;
        let gated = self.note_of[..self.count].iter().any(Option::is_some) || (one && self.one_note.is_some());
        self.lfo.process(busy, gated, &mut b.lfo[..n], &mut b.bare_lfo[..n]);
        b.noise[..n].iter_mut().for_each(|x| *x = self.noise.next());
        self.voices.wander(if one { self.age } else { 0.0 }, n as f32 / self.sample_rate);

        let over = self.oversample;
        let mix = &mut b.mix[..n * over];
        mix.fill(0.0);
        let moves =
            Moves { lfo: &b.lfo[..n], bare_lfo: &b.bare_lfo[..n], noise: &b.noise[..n], lfo_amp: self.lfo.amp() };
        self.voices.process(self.count, &self.settings, &moves, mix);

        let mono = &mut b.mono[..n];
        let [half, quarter] = &mut self.down;
        for (out, x) in mono.iter_mut().zip(mix.chunks_exact_mut(over)) {
            for x in x.iter_mut() {
                self.mix_low += self.mix_low_step * (*x - self.mix_low);
                *x = self.mix_low;
            }
            let y = match *x {
                [a, b, c, d] => {
                    let first = quarter.next([a, b]);
                    half.next([first, quarter.next([c, d])])
                }
                [a, b] => half.next([a, b]),
                _ => x[0],
            };
            let y = self.hpf.next(y) + (self.hiss.next() * 1.5e-3 + self.hum.next());
            self.level_now += (self.level - self.level_now) * self.level_step;
            self.out_low += self.out_low_step * (y * self.level_now - self.out_low);
            *out = self.out_low;
        }
        self.chorus.process(mono, left, right);
        for (l, r) in left.iter_mut().zip(right) {
            self.volume_now += (self.volume - self.volume_now) * 0.001;
            *l *= self.volume_now;
            *r *= self.volume_now;
            let peak = l.abs().max(r.abs());
            self.vu = if peak > self.vu { peak } else { self.vu * self.vu_keep };
        }
    }

    /// How many voices are sounding.
    pub fn active_voices(&self) -> usize {
        (0..self.count).filter(|i| self.voices.is_busy(*i)).count()
    }
}

/// The notes of a set, from low to high.
fn notes(mut set: u128) -> impl Iterator<Item = u8> {
    std::iter::from_fn(move || {
        let n = set.trailing_zeros() as u8;
        (set != 0).then(|| {
            set &= set - 1;
            n
        })
    })
}
