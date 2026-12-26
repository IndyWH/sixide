//! When the arp plays: keys come in, notes go out, each on its sample.

use super::pattern::{Chord, Pattern, Settings, key_of};
use crate::Event;

/// What happens to the chord when the keys are let go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hold {
    #[default]
    Stop,
    /// It plays on until a new chord takes its place.
    Latch,
    /// Every new key joins the chord.
    Collect,
    /// A key puts its note in, or takes it out again.
    Toggle,
}

impl Hold {
    pub fn from_index(i: i32) -> Self {
        [Self::Stop, Self::Latch, Self::Collect, Self::Toggle][i.clamp(0, 3) as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    /// The length of a step in quarter notes.
    pub step: f64,
    /// Where the off-beat step starts in its pair: 0.5 is straight.
    pub swing: f64,
    /// 0 to 1.
    pub human: f32,
    pub hold: Hold,
    /// Keep to the song's bars instead of starting over with each chord.
    pub in_time: bool,
    /// Used when the music program gives no tempo.
    pub tempo: f64,
}

impl Default for Timing {
    fn default() -> Self {
        Self { step: 0.25, swing: 0.5, human: 0.0, hold: Hold::Stop, in_time: true, tempo: 120.0 }
    }
}

/// What the music program says about the song.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Transport {
    pub tempo: Option<f64>,
    /// The position in quarter notes, while the song plays.
    pub beat: Option<f64>,
}

/// What the synth should hear, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// The incoming event with this number, as it is.
    Passed(usize),
    Midi([u8; 3]),
}

#[derive(Clone, Copy, Debug, Default)]
struct Pending {
    at: f64,
    note: u8,
    velocity: u8,
    len: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Sounding {
    note: u8,
    off: f64,
}

const ROOM: usize = 64;
/// Fingers do not land together. A chord gets this long, in seconds, before its first step.
const GATHER: f64 = 0.012;

pub struct Arp {
    rate: f64,
    on: bool,
    pub settings: Settings,
    pub timing: Timing,
    /// Keys that are down, whether the arp is on or not.
    down: u128,
    velocities: [u8; 128],
    channels: [u8; 128],
    pedal: bool,
    /// The chord sequencer sends the chords. `melody` leaves the keys to the synth, to play along.
    driven: bool,
    melody: bool,
    /// The key of the song the chords come from.
    song_key: Option<u8>,
    /// Keys that went to the synth in that way.
    direct: u128,
    /// The chord being played.
    held: u128,
    velocity: u8,
    channel: u8,
    key: Option<u8>,
    pattern: Pattern,
    stale: bool,
    /// Position at the start of the buffer, in quarter notes.
    beat: f64,
    next: i64,
    running: bool,
    follows: bool,
    step: Option<usize>,
    pending: [Pending; ROOM],
    pending_len: usize,
    sounding: [Sounding; ROOM],
    sounding_len: usize,
    noise: u32,
}

impl Arp {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            rate: sample_rate,
            on: false,
            settings: Settings::default(),
            timing: Timing::default(),
            down: 0,
            velocities: [0; 128],
            channels: [0; 128],
            pedal: false,
            driven: false,
            melody: false,
            song_key: None,
            direct: 0,
            held: 0,
            velocity: 100,
            channel: 0,
            key: None,
            pattern: Pattern::default(),
            stale: true,
            beat: 0.0,
            next: 0,
            running: false,
            follows: false,
            step: None,
            pending: [Pending::default(); ROOM],
            pending_len: 0,
            sounding: [Sounding::default(); ROOM],
            sounding_len: 0,
            noise: 0x1234_5678,
        }
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// The notes of the chord, one bit each.
    pub fn held(&self) -> u128 {
        self.held
    }

    pub fn key(&self) -> u8 {
        self.key.unwrap_or(0)
    }

    /// Keys that are down, one bit each, whether the arp is on or not.
    pub fn down(&self) -> u128 {
        self.down | self.direct
    }

    /// Takes over a chord that was playing with no keys down, from an arp that is gone.
    pub fn carry_on(&mut self, held: u128) {
        if self.on && self.timing.hold != Hold::Stop && held != 0 {
            self.held |= held;
            self.stale = true;
            if !self.running {
                self.start(0.0);
            }
        }
    }

    /// The step that plays now.
    pub fn step(&self) -> Option<usize> {
        self.step
    }

    pub fn set(&mut self, settings: Settings, timing: Timing) {
        if self.settings != settings {
            self.settings = settings;
            self.stale = true;
        }
        if self.timing.hold != timing.hold && timing.hold == Hold::Stop {
            self.keep_only_keys();
        }
        if self.timing.step != timing.step {
            // Carry on from the same step at the new speed. In a song the grid is found again.
            self.beat *= timing.step / self.timing.step;
            self.follows = false;
        }
        self.timing = timing;
    }

    /// Tells the arp that its chords come from the chord sequencer. They end when it says so, whatever
    /// happens to a chord that is played by hand.
    pub fn drive(&mut self, driven: bool, melody: bool, key: u8) {
        self.melody = driven && melody;
        self.song_key = driven.then_some(key);
        if self.driven != driven {
            self.driven = driven;
            if self.on && self.hold() == Hold::Stop {
                self.keep_only_keys();
            }
        }
    }

    fn hold(&self) -> Hold {
        if self.driven { Hold::Stop } else { self.timing.hold }
    }

    /// Switches the arp on or off without leaving a note hanging. Keys that are down change sides:
    /// they join the arp, or sound as they are.
    pub fn switch(&mut self, on: bool, mut out: impl FnMut([u8; 3])) {
        if on == self.on {
            return;
        }
        self.on = on;
        let keys = self.down;
        if on {
            self.down = 0;
            for n in (0..128u8).filter(|n| keys >> n & 1 != 0) {
                out([0x80 | self.channels[n as usize], n, 0]);
                self.key_down(self.channels[n as usize], n, self.velocities[n as usize], 0.0);
            }
        } else {
            self.silence(&mut out);
            self.held = 0;
            for n in (0..128u8).filter(|n| keys >> n & 1 != 0) {
                out([0x90 | self.channels[n as usize], n, self.velocities[n as usize]]);
            }
        }
    }

    /// Forgets the chord, as the "Let go" button does. Notes that sound now end as planned.
    pub fn let_go(&mut self) {
        self.held = 0;
        self.stop();
    }

    /// Everything at once, after the synth itself was silenced.
    pub fn reset(&mut self) {
        self.let_go();
        self.down = 0;
        self.direct = 0;
        self.pedal = false;
        self.sounding_len = 0;
    }

    fn stop(&mut self) {
        self.running = false;
        self.pending_len = 0;
        self.step = None;
        self.stale = true;
    }

    fn silence(&mut self, out: &mut impl FnMut([u8; 3])) {
        for s in &self.sounding[..self.sounding_len] {
            out([0x80 | self.channel, s.note, 0]);
        }
        self.sounding_len = 0;
        self.stop();
    }

    fn keep_only_keys(&mut self) {
        self.held &= self.down;
        self.stale = true;
        if self.held == 0 {
            self.stop();
        }
    }

    /// Takes in a message that came at sample `at`. Returns true if it goes no further. With the arp
    /// off it only keeps count of the keys.
    pub fn midi(&mut self, data: &[u8], at: usize) -> bool {
        let (Some(&status), Some(&d1)) = (data.first(), data.get(1)) else { return false };
        let d2 = data.get(2).copied().unwrap_or(0) & 0x7f;
        let (channel, n) = (status & 15, d1 & 0x7f);
        if data.len() == 3 {
            // A key to play along with, and the end of one.
            let bit = 1u128 << n;
            match status & 0xf0 {
                0x90 if d2 > 0 && self.on && self.melody => {
                    self.direct |= bit;
                    return false;
                }
                0x80 | 0x90 if self.direct & bit != 0 => {
                    self.direct &= !bit;
                    return false;
                }
                0xb0 if d1 == 64 && self.on && self.melody => {
                    self.pedal &= d2 > 63;
                    return false;
                }
                _ => {}
            }
        }
        match status & 0xf0 {
            0x90 if d2 > 0 => {
                if self.on {
                    self.key_down(channel, n, d2, at as f64);
                } else {
                    self.down |= 1 << n;
                    self.velocities[n as usize] = d2;
                    self.channels[n as usize] = channel;
                }
                self.on
            }
            0x80 | 0x90 => {
                self.down &= !(1 << n);
                if self.on && self.hold() == Hold::Stop && !self.pedal {
                    self.keep_only_keys();
                }
                self.on
            }
            // The pedal holds the chord; on the synth it would smear the notes together.
            0xb0 if d1 == 64 => {
                self.pedal = d2 > 63;
                if self.on && !self.pedal && self.hold() == Hold::Stop {
                    self.keep_only_keys();
                }
                self.on
            }
            0xb0 if d1 == 120 || d1 == 123 => {
                self.down = 0;
                self.let_go();
                false
            }
            _ => false,
        }
    }

    fn key_down(&mut self, channel: u8, n: u8, velocity: u8, at: f64) {
        let first = self.down == 0;
        let bit = 1u128 << n;
        self.down |= bit;
        self.velocities[n as usize] = velocity;
        self.channels[n as usize] = channel;
        self.velocity = velocity;
        // Notes that still sound have to end on the channel they started on.
        if self.sounding_len == 0 {
            self.channel = channel;
        }
        if self.hold() == Hold::Latch && first {
            self.held = 0;
        }
        if self.hold() == Hold::Toggle {
            self.held ^= bit;
        } else {
            self.held |= bit;
        }
        self.stale = true;
        if self.held == 0 {
            return self.stop();
        }
        if !self.running || (first && !self.timing.in_time) {
            self.start(at);
        }
    }

    fn quarters_per_sample(&self, tempo: f64) -> f64 {
        tempo.clamp(10.0, 999.0) / 60.0 / self.rate
    }

    fn start(&mut self, at: f64) {
        self.running = true;
        self.pending_len = 0;
        let per_sample = self.quarters_per_sample(self.timing.tempo);
        if !self.follows {
            self.beat = -(at + GATHER * self.rate) * per_sample;
            self.next = 0;
            return;
        }
        // The song sets the grid. A chord that comes just after a step still belongs to it.
        let now = self.beat + at * per_sample;
        self.next = self.first_step_at(now);
        let late = (now - self.start_of(self.next - 1)) / per_sample;
        if late <= (0.06 * self.rate).min(0.4 * self.timing.step / per_sample) {
            self.next -= 1;
        }
    }

    /// Where a step starts, in quarter notes.
    fn start_of(&self, step: i64) -> f64 {
        let t = &self.timing;
        let swing = if step.rem_euclid(2) == 1 && !self.settings.triplets { (t.swing - 0.5) * 2.0 } else { 0.0 };
        (step as f64 + swing) * t.step
    }

    /// The first step that starts at `beat` or after it.
    fn first_step_at(&self, beat: f64) -> i64 {
        let mut s = (beat / self.timing.step).floor() as i64 - 1;
        while self.start_of(s) < beat - 1e-6 {
            s += 1;
        }
        s
    }

    fn random(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        self.noise as f32 / u32::MAX as f32
    }

    /// Plays `len` samples. `out` gets each message with its sample, in order, and returns false when
    /// it is full.
    pub fn process(
        &mut self,
        len: usize,
        events: &[Event],
        transport: &Transport,
        mut out: impl FnMut(usize, Output) -> bool,
    ) {
        if let Some(t) = transport.tempo {
            self.timing.tempo = t;
        }
        let per_sample = self.quarters_per_sample(self.timing.tempo);
        let song = transport.beat.filter(|_| self.timing.in_time);
        if let Some(beat) = song {
            // A jump, a loop, or the song starting.
            if !self.follows || (beat - self.beat).abs() > per_sample * 32.0 {
                self.next = self.first_step_at(beat);
                self.pending_len = 0;
            }
            self.beat = beat;
        }
        self.follows = song.is_some();

        if len == 0 {
            for (i, e) in events.iter().enumerate() {
                if !self.midi(e.data, 0) {
                    out(0, Output::Passed(i));
                }
            }
            return;
        }
        let mut events = events.iter().enumerate().peekable();
        let mut now = 0.0f64;
        loop {
            // What comes first: a key, the end of a note, a step or a planned note?
            let key = events.peek().map_or(f64::MAX, |(_, e)| e.at.min(len.saturating_sub(1)) as f64);
            let (off, off_at) = first(self.sounding[..self.sounding_len].iter().map(|s| s.off));
            let step_at = if self.running { ((self.start_of(self.next) - self.beat) / per_sample).max(now) } else { f64::MAX };
            let (on, on_at) = first(self.pending[..self.pending_len].iter().map(|p| p.at));
            let at = key.min(off_at).min(step_at).min(on_at).max(now);
            if at >= len as f64 {
                break;
            }
            now = at;
            let sample = at as usize;
            if key <= at {
                let Some((i, e)) = events.next() else { break };
                if !self.midi(e.data, sample) {
                    out(sample, Output::Passed(i));
                }
            } else if off_at <= at {
                if !out(sample, Output::Midi([0x80 | self.channel, self.sounding[off].note, 0])) {
                    break; // it ends in the next buffer
                }
                self.sounding_len -= 1;
                self.sounding.swap(off, self.sounding_len);
            } else if step_at <= at {
                self.play_step(at, per_sample);
            } else {
                let p = self.pending[on];
                self.pending_len -= 1;
                self.pending.swap(on, self.pending_len);
                self.sound(p, sample, &mut out);
            }
        }
        for s in &mut self.sounding[..self.sounding_len] {
            s.off -= len as f64;
        }
        for p in &mut self.pending[..self.pending_len] {
            p.at -= len as f64;
        }
        self.beat += len as f64 * per_sample;
    }

    fn play_step(&mut self, at: f64, per_sample: f64) {
        if self.stale {
            self.stale = false;
            let chord = Chord::from_bits(self.held);
            let key = key_of(&chord, self.song_key.or(self.key));
            self.key = Some(key);
            self.pattern = Pattern::new(&self.settings, &chord, key);
        }
        let steps = self.pattern.steps().len() as i64;
        let i = self.next.rem_euclid(steps) as usize;
        self.next += 1;
        self.step = Some(i);
        let length = self.timing.step / per_sample;
        let step = self.pattern.steps()[i];
        let human = self.timing.human;
        for hit in [step.pulse, step.run].into_iter().flatten() {
            let delay = (self.random() * human) as f64 * 0.02 * self.rate;
            let touch = 1.0 + (self.random() - 0.5) * human * 0.4;
            let velocity = hit.velocity as f32 * self.velocity as f32 / 100.0 * touch;
            let part = length / hit.repeats as f64;
            for r in 0..hit.repeats {
                if self.pending_len < ROOM {
                    self.pending[self.pending_len] = Pending {
                        at: at + delay.min(part * 0.5) + part * r as f64,
                        note: hit.note,
                        velocity: velocity.round().clamp(1.0, 127.0) as u8,
                        len: (hit.len as f64 * part).max(0.002 * self.rate),
                    };
                    self.pending_len += 1;
                }
            }
        }
    }

    fn sound(&mut self, p: Pending, sample: usize, out: &mut impl FnMut(usize, Output) -> bool) {
        if let Some(i) = self.sounding[..self.sounding_len].iter().position(|s| s.note == p.note) {
            if !out(sample, Output::Midi([0x80 | self.channel, p.note, 0])) {
                return;
            }
            self.sounding_len -= 1;
            self.sounding.swap(i, self.sounding_len);
        }
        if self.sounding_len < ROOM && out(sample, Output::Midi([0x90 | self.channel, p.note, p.velocity])) {
            self.sounding[self.sounding_len] = Sounding { note: p.note, off: p.at + p.len };
            self.sounding_len += 1;
        }
    }
}

/// The place and the time of the earliest.
fn first(times: impl Iterator<Item = f64>) -> (usize, f64) {
    times.enumerate().fold((0, f64::MAX), |best, t| if t.1 < best.1 { t } else { best })
}
