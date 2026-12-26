//! The chord sequencer's settings, read from the parameters, and its song.

use std::sync::{MutexGuard, atomic::Ordering::*};

use sixide_engine::chords::{Settings, Song, song::Bass};

use crate::{
    params::index::{ARP, CHORDS, arp, chords as c},
    shared::Shared,
};

pub fn settings(shared: &Shared) -> Settings {
    let v = |i: usize| shared.value(CHORDS + i);
    let on = |i: usize| v(i) > 0.5;
    Settings {
        on: on(c::ON),
        part: v(c::PART) as u8,
        key: v(c::KEY) as u8,
        smooth: on(c::SMOOTH),
        strum: v(c::STRUM) / 100.0,
        spread: v(c::SPREAD) as u8,
        loud: v(c::LOUDNESS) as u8,
        human: v(c::HUMAN) / 100.0,
        octave: v(c::OCTAVE) as i8,
        bass: [Bass::Written, Bass::Deep, Bass::Without][(v(c::BASS) as usize).min(2)],
        keys: on(c::KEYS),
        tempo: shared.value(ARP + arp::TEMPO) as f64,
    }
}

impl Shared {
    fn song_lock(&self) -> MutexGuard<'_, Song> {
        self.song.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn song(&self) -> Song {
        *self.song_lock()
    }

    pub fn set_song(&self, song: &Song) {
        *self.song_lock() = *song;
        self.song_count.fetch_add(1, Release);
        // The project has changed, though no parameter has.
        self.rescan.store(true, Release);
    }

    /// For the audio thread, which must not wait. If the window is busy with the song, the next buffer
    /// will do.
    pub(crate) fn try_song(&self) -> Option<Song> {
        self.song.try_lock().ok().map(|s| *s)
    }
}
