//! The audio thread's side: applies changes, runs the engine and reports back.

use std::sync::{Arc, atomic::{AtomicU32, Ordering::*}};

use sixide_engine::{
    Event, Host, Keys, Param, SawTables, Synth, arp::{Arp, Output}, chords::{self, Chords}, sound::from_byte,
};

use crate::{
    denormals::NoDenormals,
    params::{Target, index, params, place_of, voice_count},
    shared::{Command, HostEvent, Shared},
};

pub use sixide_engine::arp::Transport;

pub struct AudioCore {
    pub synth: Synth,
    arp: Arp,
    chords: Chords,
    /// The change of the song that `chords` has.
    song_count: u32,
    /// What the chords send on in one buffer.
    chord_plan: Box<[(usize, chords::Output); MAX_PLAN]>,
    /// What the arp sends to the synth in one buffer.
    plan: Box<[(usize, Output); MAX_PLAN]>,
    link: Link,
}

/// Everything beside the synth, so that the two can be borrowed apart.
struct Link {
    shared: Arc<Shared>,
}

const MAX_PLAN: usize = 1024;

/// The left and the right side of a buffer.
pub type Out<'a> = [&'a mut [f32]; 2];

/// A synth with the settings that are read at its start: the filter's rate and the kind of oscillator.
pub fn new_synth(shared: &Shared, sample_rate: f32) -> Synth {
    let mut synth = Synth::new(sample_rate, shared.oversample.load(Relaxed) as usize);
    if shared.wave_tables.load(Relaxed) {
        synth.set_tables(Some(Arc::new(SawTables::new(sample_rate))));
    }
    synth
}

impl AudioCore {
    pub fn new(shared: Arc<Shared>, sample_rate: f64) -> Self {
        Self::make(shared, sample_rate, false)
    }

    /// Takes the place of an earlier one, whose sound card went away. Keys that are down and a chord
    /// that was playing carry on.
    pub fn again(shared: Arc<Shared>, sample_rate: f64) -> Self {
        Self::make(shared, sample_rate, true)
    }

    fn make(shared: Arc<Shared>, sample_rate: f64, again: bool) -> Self {
        let synth = new_synth(&shared, sample_rate as f32);
        shared.refresh_audio();
        let mut core =
            Self {
                synth,
                arp: Arp::new(sample_rate),
                chords: Chords::new(sample_rate),
                song_count: 0,
                chord_plan: Box::new([(0, chords::Output::Passed(0)); MAX_PLAN]),
                plan: Box::new([(0, Output::Passed(0)); MAX_PLAN]),
                link: Link { shared },
            };
        let bits = |parts: &[AtomicU32; 4]| parts.iter().enumerate().fold(0, |all, (i, p)| all | (p.load(Relaxed) as u128) << (32 * i));
        let meters = &core.link.shared.meters;
        let (down, held) = if again { (bits(&meters.keys), bits(&meters.arp_notes)) } else { (0, 0) };
        if down != 0 {
            // Before the messages that wait, as some of these keys may be let go in them.
            core.link.shared.drain_for_audio(|i| core.link.apply(&mut core.synth, i));
            for n in (0..128u8).filter(|n| down >> n & 1 != 0) {
                core.arp.midi(&[0x90, n, 100], 0);
                core.synth.midi(&[0x90, n, 100], &mut core.link);
            }
        }
        if again {
            core.chords.go_to(f64::from_bits(core.link.shared.meters.chord_beat.load(Relaxed)));
        }
        core.sync();
        core.synth.settle();
        core.arp.carry_on(held);
        core
    }

    /// Plays on with another synth, made by [`new_synth`], and leaves the old one in its place. Keys that
    /// are down carry on. Safe on the audio thread: nothing is made or freed here.
    pub fn change_synth(&mut self, fresh: &mut Synth) {
        std::mem::swap(&mut self.synth, fresh);
        let Self { synth, link, arp, .. } = self;
        let shared = link.shared.clone();
        shared.refresh_audio();
        shared.drain_for_audio(|i| link.apply(synth, i));
        synth.settle();
        // An arp that is on starts its own notes, at its next step.
        if !arp.is_on() {
            let down = arp.down();
            (0..128u8).filter(|n| down >> n & 1 != 0).for_each(|n| synth.midi(&[0x90, n, 100], link));
        }
    }

    /// Takes in what changed since the last buffer.
    fn sync(&mut self) {
        let Self { synth, link, arp, chords, song_count, .. } = self;
        let shared = link.shared.clone();
        while let Some(c) = shared.commands.pop() {
            match c {
                Command::Midi(m) => {
                    if !arp.midi(&m, 0) {
                        synth.midi(&m, link);
                    }
                }
                Command::Sysex(m, len) => synth.midi(&m[..len as usize], link),
                Command::Panic => {
                    synth.panic();
                    arp.reset();
                    chords.reset();
                    shared.playing.store(false, Relaxed);
                }
                Command::LetGo => arp.let_go(),
                Command::Pad(pad, down) => chords.press(pad, down),
            }
        }
        shared.drain_for_audio(|i| link.apply(synth, i));
        let (settings, timing) = crate::arp::settings(&shared);
        arp.set(settings, timing);
        chords.set(crate::chords::settings(&shared));
        let count = shared.song_count.load(Acquire);
        if count != *song_count && let Some(song) = shared.try_song() {
            chords.set_song(&song);
            *song_count = count;
        }
        arp.switch(shared.is_on(index::ARP + index::arp::ON), |m| synth.midi(&m, link));
    }

    /// Fills both sides.
    pub fn process(&mut self, out: Out, events: &[Event]) {
        self.process_in_song(out, events, &Transport::default());
    }

    /// The same, with the music program's tempo and position for the arp.
    pub fn process_in_song(&mut self, out: Out, events: &[Event], transport: &Transport) {
        let _guard = NoDenormals::new();
        self.sync();
        let Self { synth, link, arp, plan, chords, chord_plan, .. } = self;
        if chords.is_idle() {
            arp.drive(false, false, 0);
            play(synth, link, arp, plan, out, events, transport);
        } else {
            let playing = link.shared.playing.load(Relaxed);
            let song = chords.transport(transport, playing);
            let mut driven = chords.is_sounding();
            let mut n = 0;
            chords.process(out[0].len(), events, transport, playing, arp.is_on(), |at, what| {
                if n < MAX_PLAN {
                    chord_plan[n] = (at, what);
                    n += 1;
                }
            });
            driven |= chords.is_sounding() || chords.is_running();
            // While the line plays, the keys are free for a tune on top.
            arp.drive(driven, chords.is_running(), chords.major_key());
            // Only the arp has to know which notes are chords.
            let size = if arp.is_on() { 4 } else { 3 };
            let mut list = [Event { at: 0, data: &[] }; MAX_PLAN];
            for (event, (at, what)) in list.iter_mut().zip(&chord_plan[..n]) {
                let data = match what {
                    chords::Output::Passed(i) => events[*i].data,
                    chords::Output::Note(m) => &m[..size],
                };
                *event = Event { at: *at, data };
            }
            play(synth, link, arp, plan, out, &list[..n], &song);
        }
        let m = &link.shared.meters;
        for (i, part) in m.arp_notes.iter().enumerate() {
            part.store((arp.held() >> (32 * i)) as u32, Relaxed);
        }
        for (i, part) in m.keys.iter().enumerate() {
            part.store(((arp.down() & !chords.sounding()) >> (32 * i)) as u32, Relaxed);
        }
        m.chord_place.store(chords.place().map_or(usize::MAX, |p| (p * 256.0) as usize), Relaxed);
        m.chord_pad.store(chords.pad().unwrap_or(u8::MAX), Relaxed);
        m.chord_beat.store(chords.beat().to_bits(), Relaxed);
        m.arp_key.store(arp.key(), Relaxed);
        m.arp_step.store(arp.step().unwrap_or(usize::MAX), Relaxed);
        m.tempo.store(transport.tempo.map_or(0, |t| (t * 100.0).round() as u32), Relaxed);
        if !events.is_empty() {
            m.midi.fetch_add(1, Relaxed);
        }
        // The hiss alone does not move the meter, so the window can rest.
        m.vu.store(if synth.vu > 0.003 { synth.vu } else { 0.0 }.to_bits(), Relaxed);
        m.voices.store(synth.active_voices(), Relaxed);
    }

    /// Stops everything, as when the music program goes back to the start.
    pub fn reset(&mut self) {
        self.synth.panic();
        self.arp.reset();
        self.chords.reset();
    }

    /// True while there may be notes to come, even if nothing sounds right now.
    pub fn is_awake(&self) -> bool {
        self.arp_is_playing() || !self.chords.is_idle()
    }

    /// True while the arp has a chord to play.
    pub fn arp_is_playing(&self) -> bool {
        self.arp.is_on() && self.arp.held() != 0
    }
}

/// The events go through the arp, if it is on, and into the synth.
fn play(
    synth: &mut Synth,
    link: &mut Link,
    arp: &mut Arp,
    plan: &mut [(usize, Output); MAX_PLAN],
    [left, right]: Out,
    events: &[Event],
    transport: &Transport,
) {
    if !arp.is_on() {
        for e in events {
            arp.midi(e.data, e.at);
        }
        return synth.process(left, right, events, link);
    }
    let mut n = 0;
    arp.process(left.len().min(right.len()), events, transport, |at, what| {
        let room = n < MAX_PLAN;
        if room {
            plan[n] = (at, what);
            n += 1;
        }
        room
    });
    let mut list = [Event { at: 0, data: &[] }; MAX_PLAN];
    for (event, (at, what)) in list.iter_mut().zip(&plan[..n]) {
        let data = match what {
            Output::Passed(i) => events[*i].data,
            Output::Midi(m) => &m[..],
        };
        *event = Event { at: *at, data };
    }
    synth.process(left, right, &list[..n], link);
}

impl Link {
    /// Hands a parameter's value to the synth.
    fn apply(&self, synth: &mut Synth, i: usize) {
        let v = self.shared.value(i);
        match params()[i].target {
            Target::Sound(p) | Target::Play(p) => synth.set(p, v),
            Target::Transpose => synth.set_transpose(v as i32),
            Target::Keys => synth.set_keys(if v > 0.5 { Keys::OneNote } else { Keys::Chords }),
            Target::Voices => synth.set_voices(voice_count(v)),
            Target::Velocity => synth.velocity = v > 0.5,
            // Read all together in `sync`.
            Target::Arp => {}
        }
    }

    /// A value changed by MIDI: it goes to the engine, the window and the host at once.
    fn set(&self, synth: &mut Synth, i: usize, v: f32) {
        let v = params()[i].snap(v);
        self.shared.store(i, v);
        self.apply(synth, i);
        for e in [HostEvent::Begin(i), HostEvent::Value(i, v), HostEvent::End(i)] {
            let _ = self.shared.host_events.push(e);
        }
    }

    fn set_part(&self, synth: &mut Synth, p: Param, v: f32) {
        if let Some(i) = place_of(p) {
            self.set(synth, i, v);
        }
    }

    /// The two bytes of a Juno-106 message that hold its switches.
    fn switches(&self, synth: &mut Synth, second: bool, v: u8) {
        let on = |bit: u8| (v >> bit & 1) as f32;
        if second {
            // The bit does not say whether by hand or by the envelope. KR-106 takes it for by hand.
            self.set_part(synth, Param::WidthBy, on(0));
            self.set_part(synth, Param::EnvDown, on(1));
            self.set_part(synth, Param::Gate, on(2));
            self.set_part(synth, Param::Hpf, (3 - (v >> 3 & 3)) as f32);
        } else {
            let octave = if v & 4 != 0 { 2.0 } else { on(1) };
            self.set_part(synth, Param::Octave, octave);
            self.set_part(synth, Param::PulseOn, on(3));
            self.set_part(synth, Param::SawOn, on(4));
            let chorus = v & 0x20 == 0;
            self.set_part(synth, Param::ChorusI, (chorus && v & 0x40 != 0) as u8 as f32);
            self.set_part(synth, Param::ChorusII, (chorus && v & 0x40 == 0) as u8 as f32);
        }
    }

    fn slider(&self, synth: &mut Synth, number: u8, v: u8) {
        use Param::*;
        const ORDER: [Param; 16] = [
            LfoRate, LfoDelay, Vibrato, Width, Noise, Cutoff, Resonance, FilterEnv, FilterLfo, FilterKeys, Level, Attack,
            Decay, Sustain, Release, Sub,
        ];
        let p = ORDER[number as usize & 15];
        self.set_part(synth, p, from_byte(p, v & 0x7f, sixide_engine::Model::J106));
        if p == Sub {
            self.set_part(synth, SubOn, (v > 0) as u8 as f32);
        }
    }
}

impl Host for Link {
    fn controller(&mut self, synth: &mut Synth, cc: u8, value: u8) {
        if let Some(p) = self.shared.learning() {
            self.shared.map_cc(cc, Some(p));
            self.shared.learn(None);
        } else if let Some(i) = self.shared.mapped_param(cc) {
            self.set(synth, i, params()[i].denormalize(value as f32 / 127.0));
        }
    }

    fn program(&mut self, synth: &mut Synth, number: u8) {
        self.shared.try_select(number as usize);
        let shared = self.shared.clone();
        shared.drain_for_audio(|i| self.apply(synth, i));
    }

    /// Messages of the Juno-106: a whole sound, or one slider or group of switches.
    fn sysex(&mut self, synth: &mut Synth, d: &[u8]) {
        match d {
            [0xf0, 0x41, 0x30 | 0x31, _, _, rest @ ..] if rest.len() >= 18 => {
                self.set_part(synth, Param::Model, 1.0);
                for (n, v) in rest[..16].iter().enumerate() {
                    self.slider(synth, n as u8, *v);
                }
                self.switches(synth, false, rest[16]);
                self.switches(synth, true, rest[17]);
            }
            [0xf0, 0x41, 0x32, _, number, v, ..] => match number {
                0..=15 => self.slider(synth, *number, *v),
                16 => self.switches(synth, false, *v),
                17 => self.switches(synth, true, *v),
                _ => {}
            },
            _ => {}
        }
    }
}
