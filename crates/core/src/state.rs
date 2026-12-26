//! What a project remembers, and the settings that hold for every project. Both are JSON.

use std::{collections::BTreeMap, fs, path::PathBuf, sync::atomic::Ordering::*};

use sixide_engine::{
    Model,
    chords::{Pad, Part, Song, sets::SETS, song::PADS, theory::{KINDS, find_kind}},
};
use serde::{Deserialize, Serialize};

use crate::{
    banks,
    params::{find, params},
    shared::Shared,
};

const VERSION: u32 = 1;

/// The first two fields must be there, so that damaged data is not taken for an empty state.
#[derive(Serialize, Deserialize)]
struct State {
    version: u32,
    params: BTreeMap<String, f32>,
    #[serde(default)]
    name: String,
    /// The places in the 60's bank and the 106's.
    #[serde(default)]
    slots: [usize; 2],
    /// Controller number to parameter id.
    #[serde(default)]
    controllers: Option<BTreeMap<u8, String>>,
    #[serde(default)]
    arp_flips: u16,
    #[serde(default)]
    chords: Option<SongState>,
}

/// The chords and the lines of the chord sequencer.
#[derive(Serialize, Deserialize)]
struct SongState {
    set: String,
    minor: bool,
    pads: Vec<PadState>,
    parts: Vec<PartState>,
}

#[derive(Serialize, Deserialize)]
struct PadState {
    root: u8,
    kind: String,
    #[serde(default)]
    turn: u8,
    /// Notes the user played in, less the key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    own: Vec<i8>,
}

#[derive(Serialize, Deserialize)]
struct PartState {
    bars: u8,
    /// Start and length in sixteenths, and the pad.
    blocks: Vec<[u8; 3]>,
}

impl SongState {
    fn new(song: &Song) -> Self {
        Self {
            set: SETS[song.set as usize % SETS.len()].name.into(),
            minor: song.minor,
            pads: song
                .pads
                .iter()
                .map(|p| PadState {
                    root: p.root,
                    kind: KINDS[p.kind as usize % KINDS.len()].code.into(),
                    turn: p.turn,
                    own: p.own[..p.own_len as usize].to_vec(),
                })
                .collect(),
            parts: song
                .parts
                .iter()
                .map(|p| PartState { bars: p.bars, blocks: p.blocks().iter().map(|b| [b.start, b.len, b.pad]).collect() })
                .collect(),
        }
    }

    /// Whatever cannot be right is left out.
    fn song(&self) -> Song {
        let set = SETS.iter().position(|s| s.name == self.set).unwrap_or(0);
        let mut song = Song { minor: self.minor, ..Song::from_set(set) };
        for (pad, p) in song.pads.iter_mut().zip(&self.pads) {
            *pad = Pad { turn: p.turn % 4, ..Pad::new(p.root % 12, find_kind(&p.kind).unwrap_or(0)) };
            pad.own_len = p.own.len().min(pad.own.len()) as u8;
            pad.own.iter_mut().zip(&p.own).for_each(|(a, b)| *a = *b);
        }
        for (part, p) in song.parts.iter_mut().zip(&self.parts) {
            *part = Part::default();
            // Blocks can lie beyond the last bar, so they go in while there is room for all.
            part.bars = 12;
            for [start, len, pad] in &p.blocks {
                part.put(*start, *len, pad % PADS as u8);
            }
            part.bars = p.bars.clamp(1, 12);
        }
        song
    }
}

impl Shared {
    /// Everything a project needs to sound the same again.
    pub fn save_state(&self) -> Vec<u8> {
        let state = State {
            version: VERSION,
            params: params().iter().enumerate().map(|(i, p)| (p.id.clone(), self.value(i))).collect(),
            name: self.name(),
            slots: self.slots(),
            controllers: Some((0..128)
                .filter_map(|cc| self.mapped_param(cc).map(|p| (cc, params()[p].id.clone())))
                .collect()),
            arp_flips: self.arp_flips.load(Relaxed),
            chords: Some(SongState::new(&self.song())),
        };
        serde_json::to_vec(&state).unwrap_or_default()
    }

    /// Puts a saved state back. Nothing changes if the data cannot be read.
    pub fn load_state(&self, data: &[u8]) -> Result<(), String> {
        let state: State = serde_json::from_slice(data).map_err(|e| e.to_string())?;
        if state.version > VERSION {
            return Err("This was saved by a newer version.".into());
        }
        self.set_slot(Model::J60, state.slots[0]);
        self.set_slot(Model::J106, state.slots[1]);
        self.set_name(&state.name);
        // Parameters this state does not know about go to their defaults.
        for (i, p) in params().iter().enumerate() {
            self.store(i, state.params.get(&p.id).map_or(p.default, |v| p.snap(*v)));
        }
        self.arp_flips.store(state.arp_flips, Relaxed);
        self.set_song(&state.chords.map_or_else(Song::default, |s| s.song()));
        self.refresh_audio();
        self.rescan.store(true, Release);
        if let Some(controllers) = &state.controllers {
            self.clear_cc_map();
            for (cc, id) in controllers.iter().filter(|(cc, _)| **cc < 128) {
                self.map_cc(*cc, find(id));
            }
        }
        Ok(())
    }
}

/// Settings that belong to the user, not to a project.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// Size of the desktop window, 1 being 1200 by 890.
    pub zoom: f32,
    pub plugin_zoom: f32,
    /// 1, 2 or 4: how many times the normal rate the filter runs at.
    pub oversample: u8,
    /// Oscillators that read their waves from tables.
    pub wave_tables: bool,
    pub audio_output: Option<String>,
    pub buffer_size: Option<u32>,
    /// None until the user makes a choice: then every keyboard is listened to.
    pub midi_inputs: Option<Vec<String>>,
    /// Octave of the computer keyboard's lower row.
    pub keyboard_octave: i32,
    pub keyboard_velocity: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            // A MacBook's screen is 900 high, and Logic puts a bar of its own above the window.
            plugin_zoom: if cfg!(target_os = "macos") { 0.85 } else { 1.0 },
            oversample: 2,
            wave_tables: false,
            audio_output: None,
            buffer_size: None,
            midi_inputs: None,
            keyboard_octave: 3,
            keyboard_velocity: 100,
        }
    }
}

impl Settings {
    fn path() -> PathBuf {
        banks::data_dir().join("settings.json")
    }

    pub fn load() -> Self {
        fs::read(Self::path()).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        fs::create_dir_all(banks::data_dir())?;
        fs::write(Self::path(), serde_json::to_vec_pretty(self)?)
    }

    pub fn listens_to(&self, input: &str) -> bool {
        self.midi_inputs.as_ref().is_none_or(|v| v.iter().any(|n| n == input))
    }

    pub fn apply(&self, shared: &Shared) {
        shared.oversample.store(self.oversample, Relaxed);
        shared.wave_tables.store(self.wave_tables, Relaxed);
    }
}
