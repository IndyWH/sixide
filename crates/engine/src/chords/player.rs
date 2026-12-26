//! When the chords play: from the line, from a pad, or from a key.

use super::song::{Bass, MAX_BLOCKS, Notes, PADS, PARTS, Song, join, lay_out};
use crate::{Event, arp::Transport};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub on: bool,
    pub part: u8,
    pub key: u8,
    pub smooth: bool,
    /// 0 to 1: how slowly the notes of a chord follow each other, like a thumb over strings.
    pub strum: f32,
    /// 1 to 3.
    pub spread: u8,
    pub loud: u8,
    /// 0 to 1.
    pub human: f32,
    pub octave: i8,
    pub bass: Bass,
    /// The 16 keys from middle C play the 16 chords.
    pub keys: bool,
    /// For when the music program gives no tempo.
    pub tempo: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            on: false,
            part: 0,
            key: 0,
            smooth: true,
            strum: 0.0,
            spread: 1,
            loud: 96,
            human: 0.0,
            octave: 0,
            bass: Bass::Written,
            keys: false,
            tempo: 120.0,
        }
    }
}

/// The key that plays the first chord.
pub const FIRST_KEY: u8 = 60;
/// The fourth byte of a note that comes from a chord, by which the arp tells it from a key.
pub const CHORD_TAG: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// The incoming event with this number, as it is.
    Passed(usize),
    /// A MIDI note and `CHORD_TAG`.
    Note([u8; 4]),
}

#[derive(Clone, Copy, Debug, Default)]
struct Pending {
    at: f64,
    note: u8,
    velocity: u8,
}

pub struct Chords {
    rate: f64,
    settings: Settings,
    song: Song,
    voices: [Notes; MAX_BLOCKS],
    stale: bool,
    /// Position at the start of the buffer, in quarter notes.
    beat: f64,
    /// The next sixteenth, counted from the start of the song.
    next: i64,
    running: bool,
    /// The sixteenth at which the chord of the line ends.
    until: i64,
    /// Notes that sound, one bit each.
    struck: u128,
    pending: [Pending; 10],
    pending_len: usize,
    /// The last chord, which the next one joins on to.
    heard: Option<Notes>,
    /// Pads that are pressed, by the mouse and by keys.
    mouse: u16,
    keys: u16,
    /// Presses and releases of pads that wait for the next buffer.
    waiting: [(u8, bool); 16],
    waiting_len: usize,
    pad: Option<u8>,
    noise: u32,
}

impl Chords {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            rate: sample_rate,
            settings: Settings::default(),
            song: Song::default(),
            voices: [Notes::default(); MAX_BLOCKS],
            stale: true,
            beat: 0.0,
            next: 0,
            running: false,
            until: 0,
            struck: 0,
            pending: Default::default(),
            pending_len: 0,
            heard: None,
            mouse: 0,
            keys: 0,
            waiting: Default::default(),
            waiting_len: 0,
            pad: None,
            noise: 0x2468_ace1,
        }
    }

    pub fn set(&mut self, settings: Settings) {
        if settings != self.settings {
            self.settings = settings;
            self.stale = true;
        }
    }

    pub fn set_song(&mut self, song: &Song) {
        self.song = *song;
        self.stale = true;
    }

    /// Presses a pad, or lets it go.
    pub fn press(&mut self, pad: u8, down: bool) {
        if self.waiting_len < self.waiting.len() {
            self.waiting[self.waiting_len] = (pad % PADS as u8, down);
            self.waiting_len += 1;
        }
    }

    /// True while there is nothing to do and nothing to listen for.
    pub fn is_idle(&self) -> bool {
        !self.settings.on && !self.running && !self.is_sounding() && self.waiting_len == 0
    }

    pub fn is_sounding(&self) -> bool {
        self.struck != 0 || self.pending_len > 0 || self.mouse | self.keys != 0
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    /// Notes that sound, one bit each.
    pub fn sounding(&self) -> u128 {
        self.struck
    }

    /// The pad that was heard last, while it sounds.
    pub fn pad(&self) -> Option<u8> {
        self.pad.filter(|_| self.is_sounding())
    }

    /// What the arp should take for the song: the line itself, if it plays without one.
    pub fn transport(&self, song: &Transport, play: bool) -> Transport {
        if self.settings.on && play && song.beat.is_none() {
            Transport { tempo: Some(song.tempo.unwrap_or(self.settings.tempo)), beat: Some(self.beat) }
        } else {
            *song
        }
    }

    /// The major key with the same notes as the song's.
    pub fn major_key(&self) -> u8 {
        (self.settings.key + if self.song.minor { 3 } else { 0 }) % 12
    }

    /// Where the line is, in sixteenths from its start.
    pub fn place(&self) -> Option<f64> {
        self.running.then(|| (self.beat * 4.0).rem_euclid(self.length() as f64))
    }

    /// The position in quarter notes, to go on from in another life.
    pub fn beat(&self) -> f64 {
        self.beat
    }

    pub fn go_to(&mut self, beat: f64) {
        self.beat = beat;
    }

    /// Forgets everything that sounds, after the synth itself was silenced.
    pub fn reset(&mut self) {
        self.struck = 0;
        self.pending_len = 0;
        self.waiting_len = 0;
        self.mouse = 0;
        self.keys = 0;
        self.heard = None;
        self.running = false;
    }

    fn length(&self) -> i64 {
        self.song.parts[self.settings.part as usize % PARTS].len() as i64
    }

    fn random(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        self.noise as f32 / u32::MAX as f32
    }

    fn release(&mut self, at: usize, out: &mut impl FnMut(usize, Output)) {
        for n in (0..128u8).filter(|n| self.struck >> n & 1 != 0) {
            out(at, Output::Note([0x80, n, 0, CHORD_TAG]));
        }
        self.struck = 0;
        self.pending_len = 0;
    }

    /// Ends the last chord and starts this one. For the arp the notes come together, as it does the
    /// spreading itself.
    fn strike(&mut self, chord: Notes, at: f64, for_arp: bool, out: &mut impl FnMut(usize, Output)) {
        self.release(at as usize, out);
        self.heard = Some(chord);
        let s = self.settings;
        for (i, n) in lay_out(chord, s.spread, s.bass, s.octave).as_slice().iter().enumerate() {
            let late = (i as f32 * s.strum * 0.12 + self.random() * s.human * 0.02) as f64 * self.rate;
            let touch = 1.0 + (self.random() - 0.5) * s.human * 0.4;
            self.pending[self.pending_len] = Pending {
                at: at + if for_arp { 0.0 } else { late },
                note: *n,
                velocity: (s.loud as f32 * touch).round().clamp(1.0, 127.0) as u8,
            };
            self.pending_len += 1;
        }
    }

    fn touch_pad(&mut self, pad: u8, down: bool, by_key: bool, at: f64, for_arp: bool, out: &mut impl FnMut(usize, Output)) {
        let bit = 1 << pad;
        let held = if by_key { &mut self.keys } else { &mut self.mouse };
        if down {
            *held |= bit;
            let n = self.song.pads[pad as usize].notes(self.settings.key);
            let n = if self.settings.smooth { join(self.heard, n) } else { n };
            self.pad = Some(pad);
            self.strike(n, at, for_arp, out);
        } else if *held & bit != 0 {
            *held &= !bit;
            if self.mouse | self.keys == 0 {
                self.release(at as usize, out);
            }
        }
    }

    /// The block that covers a sixteenth of the line.
    fn block_at(&self, place: i64) -> Option<(usize, i64, i64)> {
        let blocks = self.song.parts[self.settings.part as usize % PARTS].blocks();
        let i = blocks.iter().position(|b| (b.start as i64..b.end() as i64).contains(&place))?;
        Some((i, blocks[i].start as i64, (blocks[i].end() as i64).min(self.length())))
    }

    /// Plays block `i` until sixteenth `until`, unless a pad is held: the hand goes first.
    fn play_block(&mut self, i: usize, until: i64, at: f64, for_arp: bool, out: &mut impl FnMut(usize, Output)) {
        if self.mouse | self.keys == 0 {
            self.until = until;
            self.pad = Some(self.song.parts[self.settings.part as usize % PARTS].blocks()[i].pad);
            self.strike(self.voices[i], at, for_arp, out);
        }
    }

    /// Works out one buffer. `play` starts the line by itself, when there is no song to follow. `out`
    /// is called in the order of time.
    pub fn process(
        &mut self,
        len: usize,
        events: &[Event],
        transport: &Transport,
        play: bool,
        for_arp: bool,
        mut out: impl FnMut(usize, Output),
    ) {
        let out = &mut out;
        if std::mem::take(&mut self.stale) {
            let s = &self.settings;
            self.voices = self.song.voices(s.part as usize, s.key, s.smooth);
        }
        let per_sample = transport.tempo.unwrap_or(self.settings.tempo).clamp(10.0, 999.0) / 60.0 / self.rate;
        let run = self.settings.on && (transport.beat.is_some() || play);
        if run {
            let beat = transport.beat.unwrap_or(self.beat);
            if !self.running || (beat - self.beat).abs() > per_sample * 32.0 {
                // The start of the line, or a place in the middle: then the chord there comes in at once.
                self.running = true;
                let here = (beat * 4.0 + 1e-6).floor() as i64;
                let on_grid = beat * 4.0 - here as f64 <= 1e-6;
                self.next = if on_grid { here } else { here + 1 };
                let place = here.rem_euclid(self.length());
                // One that starts right here is found below.
                match self.block_at(place).filter(|b| !(on_grid && b.1 == place)) {
                    Some((i, _, end)) if len > 0 => self.play_block(i, here - place + end, 0.0, for_arp, out),
                    _ if self.mouse | self.keys == 0 => self.release(0, out),
                    _ => {}
                }
            }
            self.beat = beat;
        } else if self.running {
            self.running = false;
            self.beat = 0.0;
            if self.mouse | self.keys == 0 {
                self.release(0, out);
            }
        }
        for i in 0..std::mem::take(&mut self.waiting_len) {
            let (pad, down) = self.waiting[i];
            self.touch_pad(pad, down, false, 0.0, for_arp, out);
        }

        let mut events = events.iter().enumerate().peekable();
        let mut now = 0.0f64;
        loop {
            let key = events.peek().map_or(f64::MAX, |(_, e)| e.at.min(len.saturating_sub(1)) as f64);
            let grid = if self.running { ((self.next as f64 / 4.0 - self.beat) / per_sample).max(now) } else { f64::MAX };
            let (soon, note) = self.pending[..self.pending_len]
                .iter()
                .enumerate()
                .fold((0, f64::MAX), |best, (i, p)| if p.at < best.1 { (i, p.at) } else { best });
            let at = key.min(grid).min(note).max(now);
            if at >= len as f64 && !(len == 0 && key < f64::MAX) {
                break;
            }
            now = at;
            if key <= at {
                let Some((i, e)) = events.next() else { break };
                if !self.key(e.data, at, for_arp, out) {
                    out(at as usize, Output::Passed(i));
                }
            } else if grid <= at {
                let place = self.next.rem_euclid(self.length());
                match self.block_at(place).filter(|b| b.1 == place) {
                    Some((i, start, end)) => self.play_block(i, self.next + end - start, at, for_arp, out),
                    None if self.next >= self.until && self.mouse | self.keys == 0 => self.release(at as usize, out),
                    None => {}
                }
                self.next += 1;
            } else {
                let p = self.pending[soon];
                self.pending.copy_within(soon + 1..self.pending_len, soon);
                self.pending_len -= 1;
                self.struck |= 1 << p.note;
                out(at as usize, Output::Note([0x90, p.note, p.velocity, CHORD_TAG]));
            }
        }
        for p in &mut self.pending[..self.pending_len] {
            p.at -= len as f64;
        }
        if self.running {
            self.beat += len as f64 * per_sample;
        }
    }

    /// Keys that play chords. Returns true if the message goes no further.
    fn key(&mut self, data: &[u8], at: f64, for_arp: bool, out: &mut impl FnMut(usize, Output)) -> bool {
        let &[status, note, velocity, ..] = data else { return false };
        let Some(pad) = note.checked_sub(FIRST_KEY).filter(|p| *p < PADS as u8) else { return false };
        match status & 0xf0 {
            0x90 if velocity > 0 && self.settings.on && self.settings.keys => {
                self.touch_pad(pad, true, true, at, for_arp, out);
                true
            }
            0x80 | 0x90 if self.keys >> pad & 1 != 0 && (status < 0x90 || velocity == 0) => {
                self.touch_pad(pad, false, true, at, for_arp, out);
                true
            }
            _ => false,
        }
    }
}
