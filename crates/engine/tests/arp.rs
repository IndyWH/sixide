//! The arp: what it plays and when.

use sixide_engine::{
    Event,
    arp::{
        Arp, Chord, Hold, Output, Pattern, Settings, Timing, Transport,
        pattern::{CELL, SHAPES, key_of, path, pulse_steps, run_steps},
    },
};

const RATE: f64 = 48000.0;
/// A sixteenth at 120 beats a minute.
const STEP: usize = 6000;
/// The time a chord gets to come together.
const GATHER: usize = 576;

fn chord(notes: &[u8]) -> Chord {
    Chord::from_bits(notes.iter().fold(0, |b, n| b | 1 << n))
}

const AM7: [u8; 4] = [57, 60, 64, 67];

/// Plays an arp and keeps what comes out, with the time since the start.
struct Player {
    arp: Arp,
    now: usize,
    out: Vec<(usize, [u8; 3])>,
}

impl Player {
    fn new(settings: Settings, timing: Timing) -> Self {
        let mut arp = Arp::new(RATE);
        arp.set(settings, timing);
        arp.switch(true, |_| {});
        Self { arp, now: 0, out: Vec::new() }
    }

    fn play(&mut self, len: usize, events: &[(usize, [u8; 3])], transport: &Transport) {
        let events: Vec<Event> = events.iter().map(|(at, d)| Event { at: *at, data: d }).collect();
        let (now, out) = (self.now, &mut self.out);
        let mut last = 0;
        self.arp.process(len, &events, transport, |at, what| {
            assert!(at < len.max(1) && at >= last, "in order and inside the buffer");
            last = at;
            out.push((now + at, match what {
                Output::Midi(m) => m,
                Output::Passed(i) => events[i].data.try_into().unwrap(),
            }));
            true
        });
        self.now += len;
    }

    fn free(&mut self, len: usize, events: &[(usize, [u8; 3])]) {
        self.play(len, events, &Transport::default());
    }

    fn starts(&self) -> Vec<(usize, u8)> {
        self.out.iter().filter(|(_, m)| m[0] & 0xf0 == 0x90).map(|(t, m)| (*t, m[1])).collect()
    }

    /// Notes that were started and never ended. A note must not start twice without an end.
    fn hanging(&self) -> Vec<u8> {
        let mut on = Vec::new();
        for (_, m) in &self.out {
            match m[0] & 0xf0 {
                0x90 => {
                    assert!(!on.contains(&m[1]), "started twice");
                    on.push(m[1]);
                }
                0x80 => on.retain(|n| *n != m[1]),
                _ => {}
            }
        }
        on
    }
}

fn down(notes: &[u8]) -> Vec<(usize, [u8; 3])> {
    notes.iter().map(|n| (0, [0x90, *n, 100])).collect()
}

fn up(notes: &[u8]) -> Vec<(usize, [u8; 3])> {
    notes.iter().map(|n| (0, [0x80, *n, 0])).collect()
}

#[test]
fn every_shape_stays_on_the_ladder_and_is_its_own() {
    let mut seen = Vec::new();
    for shape in 0..SHAPES.len() {
        for m in 1..=48 {
            assert!(path(shape, m, 1).iter().all(|i| (*i as usize) < m), "{} with {m}", SHAPES[shape]);
        }
        let p = path(shape, 6, 1);
        assert!(!seen.contains(&p), "{} is there twice", SHAPES[shape]);
        seen.push(p);
        // More than one note is used, or it is not a shape.
        assert!(p.iter().any(|i| *i != p[0]), "{}", SHAPES[shape]);
    }
    assert_eq!(path(0, 4, 1)[..6], [0, 1, 2, 3, 0, 1]);
    assert_eq!(path(2, 4, 1)[..7], [0, 1, 2, 3, 2, 1, 0]);
    assert_eq!(path(6, 5, 1)[..9], [0, 1, 2, 1, 2, 3, 2, 3, 4]);
    assert_eq!(path(10, 5, 1)[..5], [0, 4, 1, 3, 2]);
    assert_eq!(path(11, 5, 1)[..5], [2, 3, 1, 4, 0]);
}

#[test]
fn beats_are_spread_evenly() {
    for beats in 1..=16u8 {
        let on = pulse_steps(&Settings { beats, ..Default::default() });
        let at: Vec<usize> = (0..CELL).filter(|i| on[*i]).collect();
        assert_eq!(at.len(), beats as usize);
        assert_eq!(at[0], 0);
        let gaps: Vec<usize> = (0..at.len()).map(|i| (at[(i + 1) % at.len()] + CELL - at[i] - 1) % CELL + 1).collect();
        assert!(gaps.iter().max().unwrap() - gaps.iter().min().unwrap() <= 1, "{beats}: {gaps:?}");
    }
    let turned = pulse_steps(&Settings { beats: 4, turn: 1, flips: 1, ..Default::default() });
    assert_eq!((0..CELL).filter(|i| turned[*i]).collect::<Vec<_>>(), [0, 1, 5, 9, 13]);
}

#[test]
fn density_only_adds_and_shift_keeps_the_order_of_notes() {
    let count = |s: &Settings| run_steps(s).iter().filter(|b| **b).count();
    for beats in 0..=16 {
        let mut before = [false; CELL];
        for density in 0..=100 {
            let on = run_steps(&Settings { beats, density, ..Default::default() });
            assert!((0..CELL).all(|i| on[i] || !before[i]));
            before = on;
        }
        let full = Settings { beats, density: 100, ..Default::default() };
        assert_eq!(count(&full), CELL - beats as usize);
        assert_eq!(count(&Settings { density: 0, ..full }), 0);
    }
    let plain = Settings::default();
    let run = |s: &Settings| -> Vec<u8> {
        Pattern::new(s, &chord(&AM7), 0).steps().iter().filter_map(|s| s.run).map(|h| h.note).collect()
    };
    for shift in -16..=16 {
        assert_eq!(run(&Settings { shift, ..plain }), run(&plain), "shift {shift}");
    }
}

#[test]
fn the_run_plays_what_the_pulse_leaves() {
    let p = Pattern::new(&Settings { density: 100, ..Default::default() }, &chord(&AM7), 0);
    for (i, s) in p.steps().iter().enumerate() {
        assert!(s.pulse.is_some() != s.run.is_some(), "step {i} has one voice");
        assert!(s.pulse.is_none_or(|h| h.note == 57));
        assert!(s.run.is_none_or(|h| [60, 64, 67, 72, 76, 79].contains(&h.note)));
    }
    // The first beat is the strongest.
    let loud: Vec<u8> = p.steps().iter().filter_map(|s| s.pulse).map(|h| h.velocity).collect();
    assert!(loud[1..].iter().all(|v| *v <= loud[0]));
}

#[test]
fn extra_notes_belong_to_the_key_and_leave_the_beats_alone() {
    for dice in 0..40 {
        for shape in 0..SHAPES.len() as u8 {
            let s = Settings { extra: 100, density: 100, beats: 3, shape, dice, ..Default::default() };
            for (i, step) in Pattern::new(&s, &chord(&AM7), 0).steps().iter().enumerate() {
                let Some(h) = step.run else { continue };
                assert!([0, 2, 4, 5, 7, 9, 11].contains(&(h.note % 12)), "C major only");
                assert_eq!(h.extra, ![0, 4, 7, 9].contains(&(h.note % 12)));
                if i % 4 == 0 {
                    assert!(!h.extra, "a chord note on beat {i}");
                }
            }
        }
    }
}

#[test]
fn chords_are_heard_in_their_key() {
    let key = |notes: &[u8], last| key_of(&chord(notes), last);
    assert_eq!(key(&AM7, None), 0, "A minor is the relative of C");
    assert_eq!(key(&[60, 64, 67], None), 0);
    assert_eq!(key(&[55, 59, 62, 65], None), 0, "G7 leads to C");
    assert_eq!(key(&[62, 66, 69], None), 2);
    // F major fits both F and C; the key does not change for nothing.
    assert_eq!(key(&[53, 57, 60], Some(0)), 0);
    assert_eq!(key(&[53, 57, 60], None), 5);
    // E major does not fit C.
    assert_ne!(key(&[52, 56, 59], Some(0)), 0);
}

#[test]
fn odd_chords_and_settings_are_harmless() {
    for notes in [&[][..], &[60], &[0], &[127], &[0, 127], &[126, 127], &[60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77]] {
        for k in 0..400u32 {
            let r = |n: u32| (k.wrapping_mul(2_654_435_761) >> (n % 24)) as u8;
            let s = Settings {
                steps: r(1), triplets: k % 2 == 0, pulse_on: k % 3 != 0, pulse_notes: r(2), beats: r(3) % 17, turn: r(4),
                flips: k as u16 * 77, pulse_len: 4.0, pulse_vel: r(5), pulse_octave: (r(6) % 5) as i8 - 2, run_on: k % 5 != 0,
                shape: r(7) % 48, density: r(8), shift: r(9) as i8, octaves: r(10), run_len: 0.1, run_vel: r(11),
                run_octave: (r(12) % 5) as i8 - 2, extra: r(13), repeats: r(14), leaps: r(15), only_run: k % 7 == 0, dice: k as u16,
            };
            let p = Pattern::new(&s, &chord(notes), (k % 12) as u8);
            assert!(p.steps().iter().flat_map(|s| [s.pulse, s.run]).flatten().all(|h| h.note < 128 && h.velocity > 0));
        }
    }
}

#[test]
fn steps_come_on_time_whatever_the_buffer() {
    let settings = Settings { beats: 16, ..Default::default() };
    let mut first: Option<Vec<(usize, [u8; 3])>> = None;
    for size in [1, 64, 97, 512, 4096] {
        let mut p = Player::new(settings, Timing::default());
        p.free(size, &down(&AM7));
        while p.now < 100_000 {
            p.free(size, &[]);
        }
        let starts = p.starts();
        for (i, (t, n)) in starts.iter().enumerate() {
            assert_eq!(*n, 57);
            assert!(t.abs_diff(GATHER + i * STEP) <= 1, "step {i} at {t} with buffers of {size}");
        }
        assert!(starts.len() >= 16);
        let upto = |v: &[(usize, [u8; 3])]| v.iter().filter(|e| e.0 < 90_000).copied().collect::<Vec<_>>();
        let first = first.get_or_insert_with(|| upto(&p.out));
        for (a, b) in first.iter().zip(upto(&p.out)) {
            assert!(a.0.abs_diff(b.0) <= 1 && a.1 == b.1);
        }
    }
}

#[test]
fn swing_moves_every_other_step() {
    let mut p = Player::new(Settings { beats: 16, ..Default::default() }, Timing { swing: 0.75, ..Default::default() });
    p.free(48_000, &down(&AM7));
    for (i, (t, _)) in p.starts().iter().enumerate() {
        let late = if i % 2 == 1 { STEP / 2 } else { 0 };
        assert!(t.abs_diff(GATHER + i * STEP + late) <= 1);
    }
}

#[test]
fn it_keeps_to_the_bars_of_a_song() {
    let mut p = Player::new(Settings { beats: 4, density: 0, ..Default::default() }, Timing::default());
    let per_sample = 120.0 / 60.0 / RATE;
    let song = |start: f64, p: &mut Player, keys: &[(usize, [u8; 3])], buffers: usize| {
        let from = p.now;
        for b in 0..buffers {
            let beat = start + (p.now - from) as f64 * per_sample;
            let t = Transport { tempo: Some(120.0), beat: Some(beat) };
            p.play(512, if b == 0 { keys } else { &[] }, &t);
        }
    };
    // The chord comes in the middle of beat 2: the next pulse is beat 3, three eighths later.
    song(1.25, &mut p, &down(&AM7), 200);
    let starts = p.starts();
    assert!(starts[0].0.abs_diff(18_000) <= 1, "{starts:?}");
    assert!(starts.windows(2).all(|w| (w[1].0 - w[0].0).abs_diff(24_000) <= 1));

    // A jump in the song: from here on the beats follow the new position.
    let (from, n) = (p.now, starts.len());
    song(8.5, &mut p, &[], 200);
    assert!(p.starts()[n].0.abs_diff(from + 12_000) <= 1);
    song(0.0, &mut p, &up(&AM7), 100);
    assert!(p.hanging().is_empty());
}

#[test]
fn a_chord_right_on_the_beat_is_not_missed() {
    // Hosts round differently: the note can come a sample before the beat, on it or after it.
    for at in [0usize, 1, 2, 300] {
        let mut p = Player::new(Settings { beats: 4, density: 0, ..Default::default() }, Timing::default());
        let keys: Vec<_> = AM7.iter().map(|n| (at, [0x90, *n, 100])).collect();
        p.play(1024, &keys, &Transport { tempo: Some(120.0), beat: Some(4.0) });
        assert_eq!(p.starts().first().map(|s| s.0), Some(at), "chord at {at}");
    }
}

#[test]
fn no_note_is_left_hanging() {
    let settings = Settings { pulse_len: 4.0, run_len: 4.0, repeats: 60, leaps: 50, extra: 50, density: 100, ..Default::default() };
    for hold in [Hold::Stop, Hold::Latch, Hold::Collect, Hold::Toggle] {
        let mut p = Player::new(settings, Timing { hold, human: 1.0, swing: 0.66, ..Default::default() });
        let mut x = 7u32;
        for _ in 0..600 {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let n = 40 + (x >> 16) as u8 % 40;
            let status = if x >> 9 & 1 == 0 { 0x90 } else { 0x80 };
            p.free(300 + (x >> 20) as usize % 900, &[((x >> 8) as usize % 300, [status, n, 100])]);
        }
        assert!(p.starts().len() > 100);
        p.arp.let_go();
        for _ in 0..200 {
            p.free(512, &[]);
        }
        assert!(p.hanging().is_empty(), "{hold:?}");
    }
}

#[test]
fn letting_go_does_what_was_chosen() {
    let held = |p: &Player| p.arp.held().count_ones();
    let start = |hold| {
        let mut p = Player::new(Settings::default(), Timing { hold, ..Default::default() });
        p.free(2000, &down(&AM7));
        p.free(2000, &up(&AM7));
        p
    };
    assert_eq!(held(&start(Hold::Stop)), 0);

    let mut p = start(Hold::Latch);
    assert_eq!(held(&p), 4);
    p.free(100, &down(&[60, 65]));
    assert_eq!(held(&p), 2, "a new chord takes over");

    let mut p = start(Hold::Collect);
    p.free(100, &down(&[60, 65]));
    assert_eq!(held(&p), 5);

    let mut p = start(Hold::Toggle);
    p.free(100, &down(&[60, 65]));
    assert_eq!(held(&p), 4, "one out, one in");

    // The pedal holds as well.
    let mut p = Player::new(Settings::default(), Timing::default());
    p.free(100, &down(&AM7));
    p.free(100, &[(0, [0xb0, 64, 127])]);
    p.free(100, &up(&AM7));
    assert_eq!(held(&p), 4);
    p.free(100, &[(0, [0xb0, 64, 0])]);
    assert_eq!(held(&p), 0);
    assert!(p.out.iter().all(|(_, m)| m[0] != 0xb0), "the synth does not see the pedal");
}

#[test]
fn switching_with_keys_down_hands_them_over() {
    let mut arp = Arp::new(RATE);
    for n in AM7 {
        assert!(!arp.midi(&[0x92, n, 90], 0), "off: the synth plays the keys");
    }
    let mut out = Vec::new();
    arp.switch(true, |m| out.push(m));
    assert_eq!(out, AM7.map(|n| [0x82, n, 0]));
    assert_eq!(arp.held().count_ones(), 4);
    assert!(arp.midi(&[0x82, 57, 0], 0));

    let mut on = Vec::new();
    arp.process(4096, &[], &Transport::default(), |_, o| {
        on.push(o);
        true
    });
    out.clear();
    arp.switch(false, |m| out.push(m));
    let (ends, starts): (Vec<[u8; 3]>, Vec<_>) = out.iter().partition(|m| m[0] == 0x82);
    assert!(!ends.is_empty());
    assert_eq!(starts, [60, 64, 67].map(|n| [0x92, n, 90]));
}

#[test]
fn other_messages_pass_in_their_place() {
    let mut p = Player::new(Settings::default(), Timing::default());
    p.free(1000, &[(10, [0xe0, 1, 2]), (20, [0x90, 60, 100]), (30, [0xb0, 1, 90]), (40, [0xc0, 5, 0])]);
    let passed: Vec<_> = p.out.iter().filter(|(_, m)| m[0] & 0xf0 > 0x90).map(|(t, m)| (*t, m[0])).collect();
    assert_eq!(passed, [(10, 0xe0), (30, 0xb0), (40, 0xc0)]);
}

/// The formulas keep what their names promise.
#[test]
fn the_formulas_make_melodies() {
    let find = |name| SHAPES.iter().position(|s| *s == name).unwrap();
    let at = |name, m, dice| path(find(name), m, dice).map(|i| i as i32);
    let moves = |p: &[i32]| p.windows(2).map(|w| (w[1] - w[0]).abs()).collect::<Vec<_>>();

    for name in ["Stepping stones", "Paper fold", "Night walk"] {
        assert!((3..20).all(|m| moves(&at(name, m, 7)).iter().all(|d| *d == 1)), "{name}");
    }
    let p = at("Tune on a tune", 9, 1);
    assert!((0..8).all(|i| p[i + 8] == p[i] + 1) && (0..4).all(|i| p[i + 4] == p[i] + 1), "{p:?}");
    let p = at("Infinity", 15, 1);
    assert!((0..32).all(|i| p[2 * i] - 7 == 7 - p[i] && p[2 * i + 1] == p[i] + 1), "{p:?}");
    for m in [4, 6, 9, 12] {
        let p = at("Golden peak", m, 1);
        assert_eq!(p[..16].iter().filter(|i| **i == m as i32 - 1).count(), 1, "one high point: {p:?}");
        let p = at("Mirror tune", m, 1);
        assert!((0..4).all(|i| p[7 - i] == p[i] && p[8 + i] == m as i32 - 1 - p[i]), "{p:?}");
    }
    // Pink: less jumpy than dice, livelier than a walk, and every roll is another tune.
    let mut sum = 0.0;
    let mut tunes = Vec::new();
    for dice in 0..200 {
        let p = at("Pink tune", 9, dice);
        sum += moves(&p).iter().sum::<i32>() as f32 / 63.0;
        tunes.push(p);
    }
    assert!((1.05..2.4).contains(&(sum / 200.0)), "{}", sum / 200.0);
    tunes.sort();
    tunes.dedup();
    assert_eq!(tunes.len(), 200);
}

/// Shift slides the rhythm. It must not make other notes stutter or leap.
#[test]
fn shift_takes_the_repeats_along() {
    let chord = Chord::from_bits(1 << 60 | 1 << 64 | 1 << 67);
    let repeats = |shift: i8, dice| {
        let s = Settings { shift, repeats: 40, dice, ..Default::default() };
        let p = Pattern::new(&s, &chord, 0);
        let mut r: Vec<u8> = p.steps().iter().map(|s| s.run.map_or(0, |h| h.repeats)).collect();
        r.rotate_left(shift.rem_euclid(CELL as i8) as usize);
        r
    };
    for dice in 0..50 {
        assert!((-16..=16).all(|shift| repeats(shift, dice) == repeats(0, dice)));
    }
}

/// The further the dial, the more notes from outside the chord, and at the end all of them come by.
#[test]
fn extra_notes_grow_with_the_dial() {
    let count = |extra| {
        let mut heard = 0u16;
        let mut n = 0;
        for dice in 0..100 {
            let s = Settings { extra, dice, ..Default::default() };
            let p = Pattern::new(&s, &chord(&[60, 64, 67]), 0);
            p.steps().iter().filter_map(|s| s.run).filter(|h| h.extra).for_each(|h| {
                heard |= 1 << (h.note % 12);
                n += 1;
            });
        }
        (n as f32 / 100.0, heard)
    };
    let all = [0, 20, 40, 60, 80, 100].map(count);
    println!("{all:?}");
    assert_eq!(all[0].0, 0.0);
    assert!(all.windows(2).all(|w| w[1].0 > w[0].0 + 0.5), "{all:?}");
    assert_eq!(all[5].1, 1 << 2 | 1 << 5 | 1 << 9 | 1 << 11, "D, F, A and B over C");
}
