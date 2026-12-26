use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    sync::atomic::Ordering::*,
};

use sixide_core::{
    AudioCore, Command, HostEvent, Shared, audio::new_synth, banks,
    engine::{Event, Model},
    params::{Kind, index, params},
};

thread_local!(static WATCH: Cell<Option<usize>> = const { Cell::new(None) });

/// Counts the memory requests of a thread that asks for it.
struct Counting;
fn count() {
    let _ = WATCH.try_with(|w| {
        if let Some(n) = w.get() {
            w.set(Some(n + 1));
        }
    });
}
// SAFETY: passes everything on to the system's allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        count();
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOC: Counting = Counting;

fn memory_calls(f: impl FnOnce()) -> usize {
    WATCH.with(|w| w.set(Some(0)));
    f();
    WATCH.with(|w| w.take()).unwrap()
}

const RATE: f64 = 48000.0;

/// Plays a buffer and gives its loudest sample.
fn play(core: &mut AudioCore, len: usize, events: &[Event]) -> f32 {
    let (mut left, mut right) = ([0f32; 512], [0f32; 512]);
    core.process([&mut left[..len], &mut right[..len]], events);
    left[..len].iter().chain(&right[..len]).fold(0.0, |m, s| m.max(s.abs()))
}

/// A whole sound as a Juno-106 sends it.
const PATCH: [u8; 24] = [
    0xf0, 0x41, 0x30, 0, 5, 20, 49, 0, 102, 0, 35, 13, 58, 0, 86, 108, 3, 49, 45, 32, 90, 0b0101_1010, 0b0001_0100, 0xf7,
];

/// Asking the system for memory can take long, so the audio thread must not do it: not for notes, not
/// for a program change, not for a sound that arrives over MIDI.
#[test]
fn the_audio_thread_never_asks_for_memory() {
    let shared = Shared::new();
    let mut core = AudioCore::new(shared.clone(), RATE);
    for i in 0..60 {
        match i {
            5 => shared.select(Model::J60, 40),
            8 => shared.select(Model::J106, 7),
            12 => shared.set(index::VOICES, 3.0),
            15 => shared.set(index::CUTOFF, 0.3),
            18 => shared.set(index::KEYS, 1.0),
            22 => shared.set(index::KEYS, 0.0),
            30 => shared.learn(Some(index::CUTOFF)),
            40 => shared.switch_model(Model::J60),
            _ => {}
        }
        let key = 40 + i as u8;
        let messages: [&[u8]; 5] = [
            &[0x90, key, 100],
            &[0xb0, 20, key],
            &[0xe0, 0, key],
            if i % 9 == 3 { &PATCH } else { &[0xb0, 64, 127 * (i % 3) as u8 / 2] },
            if i % 7 == 6 { &[0xc0, 33] } else { &[0x80, key - 3, 0] },
        ];
        let events: Vec<Event> = messages.iter().map(|data| Event { at: 100, data }).collect();
        let n = memory_calls(|| {
            play(&mut core, 256, &events);
        });
        assert_eq!(n, 0, "buffer {i}");
    }
}

#[test]
fn parameters_are_sound() {
    let mut ids: Vec<&str> = params().iter().map(|p| p.id.as_str()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), index::COUNT);
    for p in params() {
        assert!(p.min < p.max && p.snap(p.default) == p.default, "{}", p.id);
        if p.is_stepped() {
            for v in p.min as i32..=p.max as i32 {
                assert_eq!(p.read(&p.show(v as f32)), Some(v as f32), "{} at {v}", p.id);
                assert_eq!(p.denormalize(p.normalize(v as f32)), v as f32);
            }
        }
        if let Kind::Choice(c) = p.kind {
            assert_eq!(p.max as usize, c.len() - 1);
        }
    }
    let id = |i: usize| params()[i].id.as_str();
    assert_eq!((id(index::MODEL), id(index::LFO_RATE), id(index::CUTOFF), id(index::AMP)), ("model", "lfoRate", "cutoff", "amp"));
    assert_eq!((id(index::RELEASE), id(index::CHORUS_1), id(index::ARP), id(index::CHORDS)), ("release", "chorus1", "arpOn", "chordsOn"));
}

#[test]
fn every_built_in_sound_survives_the_parameters() {
    let shared = Shared::new();
    for model in [Model::J60, Model::J106] {
        let bank = banks::built_in(model);
        assert_eq!(bank.len(), banks::BANK_SIZE);
        for (slot, sound) in bank.iter().enumerate() {
            shared.select(model, slot);
            assert_eq!((&shared.sound(), shared.slot()), (sound, slot));
            assert!(!shared.is_edited() && !sound.name.is_empty());
        }
    }
    assert_eq!((banks::place(0), banks::place(6), banks::place(127)), ("A11".into(), "A17".into(), "B88".into()));
    assert_eq!(banks::built_in(Model::J106)[6].name, "Choir");
}

/// The cutoff keeps its frequency when the model changes, and a low cut that is off stays off.
#[test]
fn a_sound_changes_model() {
    use sixide_core::engine::curves::cutoff_hz;
    let shared = Shared::new();
    shared.set(index::CUTOFF, 0.5);
    shared.set(index::HPF, 1.0);
    let hz = cutoff_hz(0.5, Model::J106);
    shared.switch_model(Model::J60);
    assert!((cutoff_hz(shared.value(index::CUTOFF), Model::J60) / hz - 1.0).abs() < 0.01);
    assert_eq!((shared.model(), shared.value(index::HPF)), (Model::J60, 0.0));
    shared.switch_model(Model::J106);
    assert!((shared.value(index::CUTOFF) - 0.5).abs() < 0.01);
    assert_eq!(shared.value(index::HPF), 1.0);
}

#[test]
fn state_comes_back_whole() {
    let a = Shared::new();
    a.select(Model::J60, 12);
    a.select(Model::J106, 77);
    for (i, p) in params().iter().enumerate() {
        a.set(i, p.denormalize((i * 7 % 11) as f32 / 10.0));
    }
    a.set_name("My name");
    a.map_cc(21, Some(index::CUTOFF));
    let saved = a.save_state();

    let b = Shared::new();
    b.load_state(&saved).unwrap();
    assert_eq!(b.save_state(), saved);
    assert_eq!(b.sound(), a.sound());
    assert_eq!((b.name().as_str(), b.slot()), ("My name", a.slot()));
    assert_eq!(b.mapped_param(21), Some(index::CUTOFF));
    assert!(b.is_edited());
    for i in 0..params().len() {
        assert_eq!(a.value(i), b.value(i), "{}", params()[i].id);
    }

    let before = b.save_state();
    for bad in [&b""[..], b"{", b"[1]", b"{\"version\": 99}"] {
        assert!(b.load_state(bad).is_err());
        assert_eq!(b.save_state(), before);
    }
}

#[test]
fn a_juno_106_can_talk_to_us() {
    let shared = Shared::new();
    shared.select(Model::J60, 3);
    let mut core = AudioCore::new(shared.clone(), RATE);
    play(&mut core, 64, &[Event { at: 0, data: &PATCH }]);
    // The first sound of the 106's bank, with the sub and a few switches moved.
    let brass = &banks::built_in(Model::J106)[0];
    assert_eq!(shared.model(), Model::J106);
    for i in [index::LFO_RATE, index::WIDTH, index::CUTOFF, index::FILTER_ENV, index::RELEASE] {
        assert_eq!(shared.value(i), brass.values[i - index::SOUND], "{}", params()[i].id);
    }
    let on = |i: usize| shared.value(i);
    assert_eq!([on(index::SUB), on(index::SUB_ON)], [90.0 / 127.0, 1.0]);
    assert_eq!([on(index::OCTAVE), on(index::PULSE_ON), on(index::SAW_ON)], [1.0, 1.0, 1.0]);
    assert_eq!([on(index::CHORUS_1), on(index::CHORUS_2)], [1.0, 0.0]);
    assert_eq!([on(index::WIDTH_BY), on(index::ENV_WAY), on(index::AMP), on(index::HPF)], [0.0, 0.0, 1.0, 1.0]);

    // The same through the queue, as the desktop app sends it.
    shared.select(Model::J60, 3);
    shared.sysex(&PATCH);
    shared.sysex(&[0xf0; 100]);
    play(&mut core, 64, &[]);
    assert_eq!((shared.model(), shared.value(index::SUB)), (Model::J106, 90.0 / 127.0));

    // One slider, of which the host hears.
    while shared.host_events.pop().is_some() {}
    play(&mut core, 64, &[Event { at: 0, data: &[0xf0, 0x41, 0x32, 0, 6, 127, 0xf7] }]);
    assert_eq!(shared.value(index::RESONANCE), 1.0);
    assert_eq!(shared.host_events.pop(), Some(HostEvent::Begin(index::RESONANCE)));
}

#[test]
fn a_controller_can_be_learned() {
    let shared = Shared::new();
    let mut core = AudioCore::new(shared.clone(), RATE);
    let mut turn = |v: u8| play(&mut core, 64, &[Event { at: 0, data: &[0xb0, 30, v] }]);
    shared.learn(Some(index::RESONANCE));
    turn(64);
    assert_eq!((shared.learning(), shared.mapped_param(30)), (None, Some(index::RESONANCE)));
    turn(127);
    assert_eq!(shared.value(index::RESONANCE), 1.0);
}

#[test]
fn a_program_change_over_midi_shows_on_the_panel() {
    let shared = Shared::new();
    let mut core = AudioCore::new(shared.clone(), RATE);
    play(&mut core, 64, &[Event { at: 0, data: &[0xc0, 9] }]);
    assert_eq!(shared.slot(), 9);
    shared.catch_up();
    assert_eq!(shared.sound(), banks::built_in(Model::J106)[9]);
    assert!(shared.rescan.load(Relaxed));
}

#[test]
fn fingerprint_changes_only_with_the_state() {
    let shared = Shared::new();
    let before = shared.fingerprint();
    assert_eq!(before, shared.fingerprint());
    let i = index::CUTOFF;
    shared.set(i, 0.25);
    let after = shared.fingerprint();
    assert_ne!(before, after);
    shared.select(Model::J106, 5);
    assert_ne!(after, shared.fingerprint());

    // In silence the audio thread must leave it alone, or the window would redraw for nothing.
    let mut core = AudioCore::new(shared.clone(), RATE);
    (0..50).for_each(|_| _ = play(&mut core, 256, &[]));
    let quiet = shared.fingerprint();
    (0..50).for_each(|_| _ = play(&mut core, 256, &[]));
    assert_eq!(quiet, shared.fingerprint());
}

#[test]
fn the_arp_plays_through_the_whole_machine() {
    use sixide_core::params::index::{ARP, arp};
    let shared = Shared::new();
    let mut core = AudioCore::new(shared.clone(), RATE);
    shared.set(ARP + arp::ON, 1.0);
    shared.set(ARP + arp::HOLD, 1.0);
    let keys: [[u8; 3]; 4] = [[0x90, 57, 100], [0x90, 60, 100], [0x90, 64, 100], [0x90, 67, 100]];
    let events: Vec<Event> = keys.iter().map(|k| Event { at: 0, data: k }).collect();
    let (mut steps, mut loudest) = (Vec::new(), 0f32);
    for i in 0..400 {
        let calls = memory_calls(|| loudest = loudest.max(play(&mut core, 256, if i == 0 { &events } else { &[] })));
        assert_eq!(calls, 0, "no memory requests with the arp on, buffer {i}");
        let step = shared.meters.arp_step.load(Relaxed);
        if steps.last() != Some(&step) {
            steps.push(step);
        }
    }
    assert!(loudest > 0.01);
    steps.retain(|s| *s != usize::MAX);
    assert!(steps.len() > 16 && steps.windows(2).all(|w| w[1] == (w[0] + 1) % 16), "{steps:?}");
    assert_eq!(sixide_core::arp::chord(&shared).notes(), [57, 60, 64, 67]);

    // The keys come up and the chord plays on. "Let go" ends it and the sound dies away.
    [57, 60, 64, 67].iter().for_each(|n| shared.midi([0x80, *n, 0]));
    play(&mut core, 256, &[]);
    assert!(core.arp_is_playing());
    shared.push(Command::LetGo);
    (0..4000).for_each(|_| _ = play(&mut core, 256, &[]));
    assert!(!core.arp_is_playing() && core.synth.active_voices() == 0);

    // The computer keyboard and MIDI ports come by another road.
    shared.midi([0x90, 60, 100]);
    play(&mut core, 256, &[]);
    assert!(core.arp_is_playing());
    shared.set(ARP + arp::ON, 0.0);
    play(&mut core, 256, &[]);
    assert!(!core.arp_is_playing() && core.synth.active_voices() > 0, "the key sounds as it is");
    shared.midi([0x80, 60, 0]);
    (0..4000).for_each(|_| _ = play(&mut core, 256, &[]));
    assert_eq!(core.synth.active_voices(), 0);

    // The sound card goes away in the middle of a chord, and one key comes up before it is back.
    for on in [1.0, 0.0] {
        shared.set(ARP + arp::ON, on);
        shared.set(ARP + arp::HOLD, 0.0);
        [60, 64, 67].iter().for_each(|n| shared.midi([0x90, *n, 100]));
        play(&mut core, 256, &[]);
        shared.midi([0x80, 64, 0]);
        core = AudioCore::again(shared.clone(), 44100.0);
        (0..8).for_each(|_| _ = play(&mut core, 256, &[]));
        assert_eq!(core.arp_is_playing(), on > 0.5);
        if on > 0.5 {
            assert_eq!(sixide_core::arp::chord(&shared).notes(), [60, 67]);
        }
        [60, 67].iter().for_each(|n| shared.midi([0x80, *n, 0]));
        (0..4000).for_each(|_| _ = play(&mut core, 256, &[]));
        assert_eq!(core.synth.active_voices(), 0, "nothing hangs");
    }

    // Lights set by hand belong to the project, and a new rhythm clears them.
    shared.arp_flips.store(0b101, Relaxed);
    let other = Shared::new();
    other.load_state(&shared.save_state()).unwrap();
    assert_eq!(other.arp_flips.load(Relaxed), 0b101);
    other.set(ARP + arp::BEATS, 7.0);
    assert_eq!(other.arp_flips.load(Relaxed), 0);
}

#[test]
fn the_chords_play_through_the_whole_machine() {
    use sixide_core::{
        Transport,
        engine::chords::{Pad, Song},
        params::index::{ARP, CHORDS, arp, chords},
    };
    let shared = Shared::new();
    let mut core = AudioCore::new(shared.clone(), RATE);
    let in_song = |core: &mut AudioCore, t: &Transport| {
        let (mut a, mut b) = ([0f32; 480], [0f32; 480]);
        core.process_in_song([&mut a, &mut b], &[], t);
    };
    let place = |s: &Shared| s.meters.chord_place.load(Relaxed);
    shared.set(CHORDS + chords::ON, 1.0);
    play(&mut core, 480, &[]);
    assert_eq!((place(&shared), core.synth.active_voices()), (usize::MAX, 0), "it waits for Play");

    // Two bars at 120 are 4 seconds.
    shared.playing.store(true, Relaxed);
    let (mut pads, mut loudest) = (Vec::new(), 0f32);
    for i in 0..400 {
        let calls = memory_calls(|| loudest = loudest.max(play(&mut core, 480, &[])));
        assert_eq!(calls, 0, "no memory requests, buffer {i}");
        let pad = shared.meters.chord_pad.load(Relaxed);
        if pads.last() != Some(&pad) {
            pads.push(pad);
        }
    }
    assert!(loudest > 0.01);
    assert_eq!(pads, [0, 4], "C, then G");
    assert!((31 * 256..=32 * 256).contains(&place(&shared)), "{}", place(&shared));

    // With the arp on, it takes the chords, and a key plays a tune on top.
    shared.set(ARP + arp::ON, 1.0);
    shared.set(ARP + arp::HOLD, 1.0);
    play(&mut core, 480, &[]);
    shared.midi([0x90, 84, 100]);
    for i in 0..190 {
        let calls = memory_calls(|| loudest = loudest.max(play(&mut core, 480, &[])));
        assert_eq!(calls, 0, "no memory requests with the arp on, buffer {i}");
    }
    let held = |s: &Shared| sixide_core::arp::chord(s).notes().iter().map(|n| n % 12).collect::<Vec<_>>();
    assert_eq!(held(&shared), [9, 0, 4, 9], "A minor, and not the key");
    assert_ne!(shared.meters.arp_step.load(Relaxed), usize::MAX);
    assert_eq!(shared.meters.keys[2].load(Relaxed), 1 << (84 - 64), "only the key counts as a key");

    // The sound card goes away and comes back: the line goes on where it was.
    let before = place(&shared);
    core = AudioCore::again(shared.clone(), 48000.0);
    play(&mut core, 480, &[]);
    assert!(place(&shared).abs_diff(before) < 256, "{before} {}", place(&shared));
    shared.midi([0x80, 84, 0]);

    // Stop: all of it ends, even with an arp that keeps playing by hand.
    shared.playing.store(false, Relaxed);
    (0..2000).for_each(|_| _ = play(&mut core, 480, &[]));
    assert!(!core.arp_is_playing());
    assert_eq!(core.synth.active_voices(), 0, "nothing hangs");

    // A pad sounds even when the line is off.
    shared.set(ARP + arp::ON, 0.0);
    shared.set(CHORDS + chords::ON, 0.0);
    shared.push(Command::Pad(3, true));
    (0..10).for_each(|_| _ = play(&mut core, 480, &[]));
    assert_eq!(core.synth.active_voices(), 4);
    shared.push(Command::Pad(3, false));
    (0..2000).for_each(|_| _ = play(&mut core, 480, &[]));
    assert!(core.synth.active_voices() == 0 && !core.is_awake());

    // In a music program the song says when, and the arp keeps to its bars.
    shared.set(ARP + arp::ON, 1.0);
    shared.set(CHORDS + chords::ON, 1.0);
    in_song(&mut core, &Transport { tempo: Some(100.0), beat: Some(5.0) });
    assert_eq!(shared.meters.chord_pad.load(Relaxed), 4, "bar 2 has G");
    assert_eq!(shared.meters.arp_step.load(Relaxed), 4);
    in_song(&mut core, &Transport { tempo: Some(100.0), beat: None });
    assert_eq!(place(&shared), usize::MAX);
    assert!(core.is_awake(), "it listens for the song to start");

    // The song is saved with the project.
    let mut song = Song::from_set(12);
    song.pads[2] = Pad { turn: 2, ..Pad::from_notes(&[50, 57, 65], 7) };
    song.parts[0].remove(1);
    song.parts[5].bars = 2;
    song.parts[5].append(12, 7);
    shared.set_song(&song);
    let other = Shared::new();
    other.load_state(&shared.save_state()).unwrap();
    assert_eq!(other.song(), song);
    // A part that was made shorter keeps what lies beyond its end.
    song.parts[0].bars = 2;
    shared.set_song(&song);
    other.load_state(&shared.save_state()).unwrap();
    assert_eq!(other.song(), song);
    // Projects from before there were chords get the first set.
    let old = br#"{"version":1,"params":{}}"#;
    other.load_state(old).unwrap();
    assert_eq!(other.song(), Song::default());
}

#[test]
fn zero_has_no_sign() {
    for p in params().iter().filter(|p| p.min < 0.0) {
        for v in [-0.0, -0.3] {
            let shown = p.show(p.snap(v));
            assert!(!shown.starts_with("-0") || p.kind == Kind::Float, "{}: {shown}", p.name);
        }
    }
}

/// The Settings page of the plugin changes how the synth is made while it plays.
#[test]
fn a_new_synth_takes_over_while_keys_are_down() {
    let shared = Shared::new();
    let mut core = AudioCore::new(shared.clone(), RATE);
    shared.set(index::VOLUME, 0.3);
    let chord = [[0x90, 48, 100], [0x90, 55, 100], [0x90, 64, 100]];
    play(&mut core, 256, &chord.each_ref().map(|m| Event { at: 0, data: m }));
    (0..100).for_each(|_| _ = play(&mut core, 256, &[]));

    for (oversample, wave_tables) in [(4, false), (1, true), (2, false)] {
        shared.oversample.store(oversample, Relaxed);
        shared.wave_tables.store(wave_tables, Relaxed);
        let mut fresh = new_synth(&shared, RATE as f32);
        assert_eq!(memory_calls(|| core.change_synth(&mut fresh)), 0, "the audio thread must not wait for memory");
        assert_eq!(core.synth.oversample(), oversample as usize);
        assert_eq!(core.synth.active_voices(), 3, "the keys carry on");
        // The settings are the same as those of a synth that starts now.
        let mut other = AudioCore::new(shared.clone(), RATE);
        shared.refresh_audio();
        play(&mut other, 256, &chord.each_ref().map(|m| Event { at: 0, data: m }));
        let (mut a, mut b) = (0.0f32, 0.0f32);
        for _ in 0..100 {
            a = a.max(play(&mut core, 256, &[]));
            b = b.max(play(&mut other, 256, &[]));
        }
        assert!(a > 0.01 && (a / b - 1.0).abs() < 0.05, "{a} {b}");
    }
    let off = [[0x80, 48, 0], [0x80, 55, 0], [0x80, 64, 0]];
    play(&mut core, 256, &off.each_ref().map(|m| Event { at: 0, data: m }));
    (0..4000).for_each(|_| _ = play(&mut core, 256, &[]));
    assert_eq!(core.synth.active_voices(), 0, "nothing hangs");
}
