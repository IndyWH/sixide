use std::sync::Arc;

use sixide_engine::{Event, Keys, MAX_VOICES, Model, NoHost, Param, SawTables, Synth};

const RATE: f32 = 48000.0;

/// A plain sound: a saw, the filter open, the key alone opens the amplifier.
fn plain(model: f32) -> Synth {
    let mut s = Synth::new(RATE, 2);
    for (p, v) in [(Param::Model, model), (Param::PulseOn, 0.0), (Param::SubOn, 0.0), (Param::Release, 0.0)] {
        s.set(p, v);
    }
    s
}

fn render(s: &mut Synth, seconds: f32) -> Vec<f32> {
    let mut left = vec![0.0; (seconds * RATE) as usize];
    let mut right = left.clone();
    s.process(&mut left, &mut right, &[], &mut NoHost);
    left
}

fn loudest(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |m, x| m.max(x.abs()))
}

/// Pitch from the number of times the wave jumps, as a saw does once in each cycle.
fn pitch(wave: &[f32]) -> f32 {
    let half = loudest(wave) * 0.8;
    let jumps: Vec<usize> = (4..wave.len()).filter(|i| (wave[i - 4] - wave[*i]).abs() > half).collect();
    let starts: Vec<usize> = jumps.iter().copied().filter(|i| !jumps.contains(&(i - 1))).collect();
    (starts.len() - 1) as f32 * RATE / (starts[starts.len() - 1] - starts[0]) as f32
}

#[test]
fn notes_are_in_tune() {
    for model in [0.0, 1.0] {
        for tables in [None, Some(Arc::new(SawTables::new(RATE)))] {
            for (octave, hz) in [(0.0, 220.0), (1.0, 440.0), (2.0, 880.0)] {
                let mut s = plain(model);
                s.set_tables(tables.clone());
                s.set(Param::Octave, octave);
                s.note_on(69, 100);
                let got = pitch(&render(&mut s, 1.0)[4800..]);
                assert!((got - hz).abs() < 0.5, "model {model}, octave {octave}: {got} is not {hz}");
            }
        }
    }
}

#[test]
fn a_released_note_ends() {
    for model in [0.0, 1.0] {
        let mut s = plain(model);
        s.note_on(60, 100);
        assert!(loudest(&render(&mut s, 0.2)) > 0.05);
        assert_eq!(s.active_voices(), 1);
        s.note_off(60);
        render(&mut s, 0.5);
        assert_eq!(s.active_voices(), 0);
        assert!(loudest(&render(&mut s, 0.2)) < 0.003, "only the hiss is left");
    }
}

#[test]
fn a_note_starts_at_its_own_sample() {
    for at in [0, 1, 100, 999] {
        let mut s = plain(1.0);
        render(&mut s, 0.1);
        let (mut left, mut right) = ([0f32; 1200], [0f32; 1200]);
        s.process(&mut left, &mut right, &[Event { at, data: &[0x90, 60, 100] }], &mut NoHost);
        let first = left.iter().position(|x| x.abs() > 0.01).unwrap();
        assert!((at..at + 60).contains(&first), "asked for {at}, heard at {first}");
    }
}

/// The hardware drops a new note when all its voices are held.
#[test]
fn there_are_as_many_notes_as_there_are_voices() {
    for count in [6, 8, 10, 16] {
        for keys in [Keys::Chords, Keys::ChordsFirst] {
            let mut s = plain(1.0);
            s.set_voices(count);
            s.set_keys(keys);
            (40..60).for_each(|n| s.note_on(n, 100));
            render(&mut s, 0.05);
            assert_eq!(s.active_voices(), count);
            (40..60).for_each(|n| s.note_off(n));
            render(&mut s, 0.5);
            assert_eq!(s.active_voices(), 0);
        }
    }
    let mut s = plain(1.0);
    s.set_voices(99);
    (0..99).for_each(|n| s.note_on(n, 100));
    assert_eq!(s.active_voices(), MAX_VOICES);
}

/// More voices than the six of the hardware must sound no different.
#[test]
fn every_voice_plays_the_same() {
    let mut s = plain(1.0);
    s.set_voices(16);
    let mut levels = Vec::new();
    for i in 0..16 {
        s.note_on(60, 100);
        levels.push(loudest(&render(&mut s, 0.1)[2400..]));
        s.note_off(60);
        // The next note must not find the voice that played this one.
        s.note_on(100 + i, 1);
        s.note_off(100 + i);
        render(&mut s, 0.2);
    }
    let (low, high) = levels.iter().fold((f32::MAX, 0f32), |(a, b), x| (a.min(*x), b.max(*x)));
    assert!(high / low < 1.1, "{levels:?}");
}

#[test]
fn one_note_plays_the_last_key_and_goes_back() {
    let mut s = plain(1.0);
    s.set_keys(Keys::OneNote);
    s.set(Param::Age, 0.0);
    [57, 69].iter().for_each(|n| s.note_on(*n, 100));
    let hz = pitch(&render(&mut s, 0.5)[4800..]);
    assert!((hz - 440.0).abs() < 1.0, "{hz}");
    s.note_off(69);
    let hz = pitch(&render(&mut s, 0.5)[4800..]);
    assert!((hz - 220.0).abs() < 1.0, "{hz}");
    s.note_off(57);
    render(&mut s, 0.5);
    assert_eq!(s.active_voices(), 0);
}

#[test]
fn the_pedal_holds_notes() {
    let mut s = plain(1.0);
    let midi = |s: &mut Synth, m: [u8; 3]| s.midi(&m, &mut NoHost);
    midi(&mut s, [0xb0, 64, 127]);
    midi(&mut s, [0x90, 60, 100]);
    midi(&mut s, [0x80, 60, 0]);
    render(&mut s, 0.5);
    assert_eq!(s.active_voices(), 1);
    midi(&mut s, [0xb0, 64, 0]);
    render(&mut s, 0.5);
    assert_eq!(s.active_voices(), 0);
}

#[test]
fn a_harder_key_is_louder_if_you_want() {
    let level = |on: bool, velocity: u8| {
        let mut s = plain(1.0);
        s.velocity = on;
        s.note_on(60, velocity);
        loudest(&render(&mut s, 0.3)[4800..])
    };
    assert_eq!(level(false, 20), level(false, 120));
    assert!(level(true, 120) > 2.0 * level(true, 20));
}

/// KR-106 can lose its chorus here.
#[test]
fn the_chorus_comes_back() {
    let mut s = plain(1.0);
    s.note_on(60, 100);
    s.set(Param::ChorusI, 1.0);
    render(&mut s, 0.2);
    s.set(Param::ChorusII, 1.0);
    render(&mut s, 0.001);
    s.set(Param::ChorusII, 0.0);
    render(&mut s, 0.1);
    let (mut left, mut right) = (vec![0f32; 4800], vec![0f32; 4800]);
    s.process(&mut left, &mut right, &[], &mut NoHost);
    let apart = left.iter().zip(&right).fold(0f32, |m, (l, r)| m.max((l - r).abs()));
    assert!(apart > 0.02, "the two sides are the same");
}

/// A simple random generator, so that failures repeat.
struct Random(u64);
impl Random {
    fn next(&mut self) -> u8 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u8
    }
}

/// Nonsense MIDI and wild settings must never crash the engine or make it produce a non-number.
#[test]
fn garbage_does_no_harm() {
    use Param::*;
    let all = [
        Model, LfoRate, LfoDelay, LfoByHand, Vibrato, Width, WidthBy, Sub, Noise, PulseOn, SawOn, SubOn, Octave, Hpf, Cutoff,
        Resonance, FilterEnv, EnvDown, FilterLfo, FilterKeys, Level, Gate, Attack, Decay, Sustain, Release, ChorusI, ChorusII,
        Bender, BendPitch, BendFilter, BendLfo, Glide, Tune, Volume, Age,
    ];
    let mut r = Random(1);
    let rounds = std::env::var("SIXIDE_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(150);
    for round in 0..rounds {
        let mut s = Synth::new([8000.0, 44100.0, 192000.0][round % 3], [1, 2, 4][round / 3 % 3]);
        for _ in 0..12 {
            let messages: Vec<[u8; 3]> = (0..12).map(|_| [r.next() | 0x80, r.next(), r.next()]).collect();
            let events: Vec<Event> =
                messages.iter().enumerate().map(|(i, m)| Event { at: i * 50, data: &m[..] }).collect();
            let (mut left, mut right) = ([0f32; 700], [0f32; 700]);
            s.process(&mut left, &mut right, &events, &mut NoHost);
            assert!(left.iter().chain(&right).all(|x| x.abs() < 1000.0), "round {round}");
            for _ in 0..8 {
                let p = all[r.next() as usize % all.len()];
                s.set(p, if matches!(p, Octave | WidthBy | Hpf) { (r.next() % 3) as f32 } else { r.next() as f32 / 255.0 });
            }
            match r.next() % 16 {
                0 => s.set_voices(r.next() as usize % 20),
                1 => s.set_keys([Keys::OneNote, Keys::Chords, Keys::ChordsFirst][r.next() as usize % 3]),
                2 => s.panic(),
                3 => s.set_transpose(r.next() as i32 % 100 - 50),
                _ => {}
            }
        }
    }
}

/// What the display draws of the filter: flat below the cutoff, steep above it, with a peak between.
#[test]
fn the_picture_of_the_filter_is_right() {
    use sixide_engine::filter::response;
    for model in [Model::J60, Model::J106] {
        assert!(response(20.0, 1000.0, 0.0, model).abs() < 0.1);
        let fall = response(8000.0, 1000.0, 0.0, model) - response(16000.0, 1000.0, 0.0, model);
        assert!((20.0..24.5).contains(&fall), "24 dB in an octave, not {fall}");
        let peak = |r: f32| (100..4000).map(|hz| response(hz as f32, 1000.0, r, model)).fold(f32::MIN, f32::max);
        assert!(peak(0.8) - response(20.0, 1000.0, 0.8, model) > 10.0);
        assert!(peak(1.0) < 70.0 && peak(1.0) > peak(0.5));
    }
}

/// No music program runs this slowly, but plugin checkers do.
#[test]
fn low_sample_rates_are_harmless() {
    for rate in [1000.0, 1234.57, 4000.0, 7800.0] {
        let mut s = Synth::new(rate, 2);
        s.set(Param::Noise, 1.0);
        s.note_on(60, 100);
        let (mut left, mut right) = (vec![0.0; 20000], vec![0.0; 20000]);
        s.process(&mut left, &mut right, &[], &mut NoHost);
        assert!(left.iter().chain(&right).all(|x| x.is_finite()) && loudest(&left) < 3.0, "{rate}");
    }
}
