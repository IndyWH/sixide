//! The state shared by the audio thread, the window and the host.
//!
//! Parameter values are atomics and messages go through fixed-size lock-free queues, so the audio
//! thread never waits for the window.

use std::{
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU32, AtomicU64, AtomicUsize, Ordering::*},
    },
};

use crossbeam_queue::ArrayQueue;
use sixide_engine::{Model, Sound, chords::Song, curves, sound::PARTS};

use crate::{
    banks::{self, BANK_SIZE},
    params::{index, params},
};

/// The longest message that is passed on.
pub const SYSEX: usize = 32;

/// Something for the audio thread to do.
pub enum Command {
    Midi([u8; 3]),
    /// A long message and its length. Those of a Juno-106 are short.
    Sysex([u8; SYSEX], u8),
    Panic,
    /// The arp forgets its chord.
    LetGo,
    /// A chord pad is pressed or let go.
    Pad(u8, bool),
}

/// Something the host should hear about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HostEvent {
    Begin(usize),
    Value(usize, f32),
    End(usize),
}

#[derive(Default)]
struct Flags([AtomicU64; 4]);

impl Flags {
    fn set(&self, i: usize) {
        self.0[i / 64].fetch_or(1 << (i % 64), Release);
    }
    fn set_all(&self) {
        self.0.iter().for_each(|w| w.store(u64::MAX, Release));
    }
    fn drain(&self, mut f: impl FnMut(usize)) {
        for (w, word) in self.0.iter().enumerate() {
            let mut bits = word.swap(0, Acquire);
            while bits != 0 {
                let i = w * 64 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                if i < index::COUNT {
                    f(i);
                }
            }
        }
    }
}

/// The values of a sound, in the order of the engine's `PARTS`.
pub type Values = [f32; PARTS.len()];

/// What the audio thread reports for the display.
pub struct Meters {
    pub vu: AtomicU32,
    pub voices: AtomicUsize,
    /// Counts notes played, so that the display can show that MIDI arrives.
    pub midi: AtomicU32,
    /// The arp's chord, one bit for each note.
    pub arp_notes: [AtomicU32; 4],
    /// Keys that are down, one bit each.
    pub keys: [AtomicU32; 4],
    /// The major key the chord belongs to, 0 for C.
    pub arp_key: AtomicU8,
    /// The step that plays, or `usize::MAX`.
    pub arp_step: AtomicUsize,
    /// The music program's tempo in hundredths, or 0 if it gives none.
    pub tempo: AtomicU32,
    /// Where the line of chords is, in sixteenths times 256, or `usize::MAX`.
    pub chord_place: AtomicUsize,
    /// The chord pad that sounds, or `u8::MAX`.
    pub chord_pad: AtomicU8,
    /// Where the song was, in quarter notes, for a sound card that comes back.
    pub(crate) chord_beat: AtomicU64,
}

impl Default for Meters {
    fn default() -> Self {
        Self {
            vu: AtomicU32::new(0),
            voices: AtomicUsize::new(0),
            midi: AtomicU32::new(0),
            arp_notes: Default::default(),
            keys: Default::default(),
            arp_key: AtomicU8::new(0),
            arp_step: AtomicUsize::new(usize::MAX),
            tempo: AtomicU32::new(0),
            chord_place: AtomicUsize::new(usize::MAX),
            chord_pad: AtomicU8::new(u8::MAX),
            chord_beat: AtomicU64::new(0),
        }
    }
}

pub struct Shared {
    values: Box<[AtomicU32]>,
    /// The sound chosen last in each bank, 0 to 127.
    slot: [AtomicUsize; 2],
    name: Mutex<String>,
    /// A sound was chosen over MIDI, and `name` is still that of the one before.
    name_waits: AtomicBool,
    /// The 60's bank and the 106's.
    sounds: Mutex<[Vec<Sound>; 2]>,
    for_audio: Flags,
    pub commands: ArrayQueue<Command>,
    pub host_events: ArrayQueue<HostEvent>,
    /// The host should read all values again.
    pub rescan: AtomicBool,
    cc_map: [AtomicU16; 128],
    learning: AtomicUsize,
    pub meters: Meters,
    /// Beats of the arp's pulse that were added or taken away by hand, one bit for each of 16 steps.
    pub arp_flips: AtomicU16,
    pub(crate) song: Mutex<Song>,
    /// Goes up with every change of the song.
    pub(crate) song_count: AtomicU32,
    /// The Play button of the desktop app. In a music program the song says when to play.
    pub playing: AtomicBool,
    /// How many times the normal rate the filter runs at, and which kind of oscillator plays. These are
    /// read when the sound starts.
    pub oversample: AtomicU8,
    pub wave_tables: AtomicBool,
}

const NONE: u16 = u16::MAX;

impl Shared {
    /// Starts with the first sound of the 106's bank.
    pub fn new() -> Arc<Self> {
        let s = Arc::new(Self {
            values: params().iter().map(|p| AtomicU32::new(p.default.to_bits())).collect(),
            slot: Default::default(),
            name: Mutex::default(),
            name_waits: AtomicBool::new(false),
            sounds: Mutex::new([Model::J60, Model::J106].map(|m| banks::built_in(m).to_vec())),
            for_audio: Flags::default(),
            commands: ArrayQueue::new(1024),
            host_events: ArrayQueue::new(4096),
            rescan: AtomicBool::new(false),
            cc_map: std::array::from_fn(|_| AtomicU16::new(NONE)),
            learning: AtomicUsize::new(usize::MAX),
            meters: Meters::default(),
            arp_flips: AtomicU16::new(0),
            song: Mutex::default(),
            song_count: AtomicU32::new(1),
            playing: AtomicBool::new(false),
            oversample: AtomicU8::new(2),
            wave_tables: AtomicBool::new(false),
        });
        // The controllers that KR-106 listens to.
        for (cc, i) in [
            (3, index::VIBRATO), (5, index::GLIDE), (7, index::VOLUME), (9, index::SUB), (11, index::LEVEL), (12, index::HPF),
            (13, index::NOISE), (70, index::SUSTAIN), (71, index::RESONANCE), (72, index::RELEASE), (73, index::ATTACK),
            (74, index::CUTOFF), (75, index::DECAY), (76, index::FILTER_ENV), (77, index::FILTER_LFO),
            (78, index::FILTER_KEYS), (79, index::WIDTH), (80, index::LFO_RATE), (81, index::LFO_DELAY),
        ] {
            s.map_cc(cc, Some(i));
        }
        s.select(Model::J106, 0);
        s
    }

    pub fn value(&self, i: usize) -> f32 {
        f32::from_bits(self.values[i].load(Relaxed))
    }

    /// The value to go back to: what the bank holds for the sound, or the default.
    pub fn saved_value(&self, i: usize) -> f32 {
        match i.checked_sub(index::SOUND).filter(|i| *i < PARTS.len()) {
            Some(part) => self.saved_sound().values[part],
            None => params()[i].default,
        }
    }

    pub fn is_on(&self, i: usize) -> bool {
        self.value(i) > 0.5
    }

    /// Stores a value without telling anyone.
    pub(crate) fn store(&self, i: usize, v: f32) {
        self.values[i].store(v.to_bits(), Relaxed);
    }

    /// A change that came from the host.
    pub fn set_from_host(&self, i: usize, v: f32) {
        if let Some(p) = params().get(i) {
            self.store(i, p.snap(v));
            self.for_audio.set(i);
        }
    }

    /// A change made in the window. Put it between `begin` and `end` when it is part of a drag.
    pub fn set(&self, i: usize, v: f32) {
        let v = params()[i].snap(v);
        if v != self.value(i) {
            self.store(i, v);
            self.for_audio.set(i);
            if i == index::ARP + index::arp::BEATS {
                // A new rhythm starts clean.
                self.arp_flips.store(0, Relaxed);
            }
            let _ = self.host_events.push(HostEvent::Value(i, v));
        }
    }

    pub fn begin(&self, i: usize) {
        let _ = self.host_events.push(HostEvent::Begin(i));
    }

    pub fn end(&self, i: usize) {
        let _ = self.host_events.push(HostEvent::End(i));
    }

    /// A single click: the whole gesture at once.
    pub fn set_once(&self, i: usize, v: f32) {
        self.begin(i);
        self.set(i, v);
        self.end(i);
    }

    /// Makes the audio thread read every value again.
    pub fn refresh_audio(&self) {
        self.for_audio.set_all();
    }

    pub(crate) fn drain_for_audio(&self, f: impl FnMut(usize)) {
        self.for_audio.drain(f);
    }

    pub fn model(&self) -> Model {
        if self.is_on(index::MODEL) { Model::J106 } else { Model::J60 }
    }

    /// The sound as it stands, edits included.
    pub fn values(&self) -> Values {
        std::array::from_fn(|i| self.value(index::SOUND + i))
    }

    pub fn sound(&self) -> Sound {
        Sound { name: self.name(), model: self.model(), values: self.values() }
    }

    /// Puts a sound's values in the parameters. Safe on the audio thread, which then applies them.
    pub(crate) fn store_values(&self, model: Model, values: &Values) {
        self.store(index::MODEL, (model == Model::J106) as u8 as f32);
        self.for_audio.set(index::MODEL);
        for (i, v) in values.iter().enumerate() {
            let i = index::SOUND + i;
            self.store(i, params()[i].snap(*v));
            self.for_audio.set(i);
        }
        self.rescan.store(true, Release);
    }

    pub fn load_sound(&self, s: &Sound) {
        *self.name_lock() = s.name.clone();
        self.store_values(s.model, &s.values);
    }

    fn name_lock(&self) -> MutexGuard<'_, String> {
        self.name.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn name(&self) -> String {
        self.name_lock().clone()
    }

    pub fn set_name(&self, name: &str) {
        *self.name_lock() = name.trim().chars().take(24).collect();
    }

    /// The place in the bank of the model in use, 0 for A11 to 127 for B88.
    pub fn slot(&self) -> usize {
        self.slot[self.model() as usize].load(Relaxed)
    }

    /// The place chosen last in the bank of a model.
    pub fn slot_of(&self, model: Model) -> usize {
        self.slot[model as usize].load(Relaxed)
    }

    pub(crate) fn slots(&self) -> [usize; 2] {
        [0, 1].map(|m: usize| self.slot[m].load(Relaxed))
    }

    pub(crate) fn set_slot(&self, model: Model, slot: usize) {
        self.slot[model as usize].store(slot % BANK_SIZE, Relaxed);
    }

    fn sounds(&self) -> MutexGuard<'_, [Vec<Sound>; 2]> {
        self.sounds.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A copy of a bank.
    pub fn bank(&self, model: Model) -> Vec<Sound> {
        self.sounds()[model as usize].clone()
    }

    pub fn set_bank(&self, model: Model, sounds: Vec<Sound>) {
        if sounds.len() == BANK_SIZE {
            self.sounds()[model as usize] = sounds;
        }
    }

    /// What the bank holds at the place in use.
    pub fn saved_sound(&self) -> Sound {
        let model = self.model();
        self.sounds()[model as usize][self.slot()].clone()
    }

    /// Loads a sound of a bank.
    pub fn select(&self, model: Model, slot: usize) {
        let sound = self.sounds()[model as usize][slot % BANK_SIZE].clone();
        self.set_slot(model, slot);
        self.load_sound(&sound);
    }

    /// For the audio thread, which must not wait. If the window is busy with the bank, the sound that
    /// plays stays.
    pub(crate) fn try_select(&self, slot: usize) {
        let model = self.model();
        let Ok(sounds) = self.sounds.try_lock() else { return };
        let values = sounds[model as usize][slot % BANK_SIZE].values;
        drop(sounds);
        self.set_slot(model, slot);
        self.name_waits.store(true, Release);
        self.store_values(model, &values);
    }

    /// Catches up with a sound that was chosen over MIDI. Call from the window.
    pub fn catch_up(&self) {
        if self.name_waits.swap(false, Acquire) {
            let name = self.saved_sound().name;
            *self.name_lock() = name;
        }
    }

    /// Sounds like the other synth from now on. The sound stays as close as it can: the cutoff keeps its
    /// frequency, and a low cut that is off stays off.
    pub fn switch_model(&self, to: Model) {
        let from = self.model();
        if to == from {
            return;
        }
        let hz = curves::cutoff_hz(self.value(index::CUTOFF), from);
        let (mut low, mut high) = (0.0f32, 1.0f32);
        for _ in 0..32 {
            let mid = (low + high) * 0.5;
            if curves::cutoff_hz(mid, to) < hz { low = mid } else { high = mid }
        }
        let cut = self.value(index::HPF);
        let cut = match to {
            Model::J60 if cut <= 1.0 => 0.0,
            Model::J106 if cut == 0.0 => 1.0,
            _ => cut,
        };
        self.set_once(index::MODEL, (to == Model::J106) as u8 as f32);
        self.set_once(index::CUTOFF, (low + high) * 0.5);
        self.set_once(index::HPF, cut);
    }

    /// True if the sound is no longer what the bank holds.
    pub fn is_edited(&self) -> bool {
        let saved = self.saved_sound();
        saved.values != self.values() || (!self.name_waits.load(Relaxed) && saved.name != self.name())
    }

    /// Stores the sound as it stands in the bank of its model, under a name.
    pub fn store_sound(&self, slot: usize, name: &str) {
        self.set_name(name);
        let sound = self.sound();
        let bank = sound.model as usize;
        self.set_slot(sound.model, slot);
        self.sounds()[bank][slot % BANK_SIZE] = sound;
    }

    /// Queues a command. If the audio is not running the queue fills up; then the oldest goes.
    pub fn push(&self, c: Command) {
        self.commands.force_push(c);
    }

    /// A number that changes when anything the window shows has changed. Cheap enough to ask often.
    pub fn fingerprint(&self) -> u64 {
        let m = &self.meters;
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut add = |v: u64| hash = (hash ^ v).wrapping_mul(0x100_0000_01b3).rotate_left(23);
        self.values.iter().chain(&m.arp_notes).chain([&m.vu, &m.midi, &m.tempo]).for_each(|v| add(v.load(Relaxed) as u64));
        self.cc_map.iter().for_each(|v| add(v.load(Relaxed) as u64));
        add(self.arp_flips.load(Relaxed) as u64);
        add((self.song_count.load(Relaxed) as u64) << 1 | self.playing.load(Relaxed) as u64);
        add((m.chord_place.load(Relaxed) as u64) << 8 | m.chord_pad.load(Relaxed) as u64);
        [&self.slot[0], &self.slot[1], &self.learning, &m.voices, &m.arp_step].into_iter().for_each(|v| add(v.load(Relaxed) as u64));
        hash
    }

    /// A long MIDI message. One that is too long is not for us.
    pub fn sysex(&self, data: &[u8]) {
        let mut all = [0; SYSEX];
        if let Some(part) = all.get_mut(..data.len()) {
            part.copy_from_slice(data);
            self.push(Command::Sysex(all, data.len() as u8));
        }
    }

    pub fn midi(&self, data: [u8; 3]) {
        self.push(Command::Midi(data));
    }

    // Controller mapping.

    /// The next controller that moves will be tied to this parameter.
    pub fn learn(&self, param: Option<usize>) {
        self.learning.store(param.unwrap_or(usize::MAX), Relaxed);
    }

    pub fn learning(&self) -> Option<usize> {
        Some(self.learning.load(Relaxed)).filter(|i| *i < index::COUNT)
    }

    pub fn mapped_param(&self, cc: u8) -> Option<usize> {
        Some(self.cc_map[cc as usize & 127].load(Relaxed)).filter(|i| *i != NONE).map(|i| i as usize)
    }

    pub fn mapped_cc(&self, param: usize) -> Option<u8> {
        (0..128u8).find(|cc| self.mapped_param(*cc) == Some(param))
    }

    pub fn map_cc(&self, cc: u8, param: Option<usize>) {
        self.cc_map[cc as usize & 127].store(param.map_or(NONE, |p| p as u16), Relaxed);
    }

    pub fn clear_cc_map(&self) {
        self.cc_map.iter().for_each(|c| c.store(NONE, Relaxed));
    }
}
