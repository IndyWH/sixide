//! The chord sequencer: the right chords, in the right order, at the right time.

use sixide_engine::{
    Event,
    arp::Transport,
    chords::{
        Chords, Notes, Output, Pad, Settings, Song,
        player::CHORD_TAG,
        sets::SETS,
        song::{Bass, PADS, join, lay_out},
        theory::{Role, find_kind, recognise, spell},
    },
};

const RATE: f64 = 48000.0;
/// A sixteenth at 120.
const SIXTEENTH: usize = 6000;

fn line(song: &Song, part: usize, key: u8) -> Vec<String> {
    song.parts[part].blocks().iter().map(|b| song.pads[b.pad as usize].name(key, song.minor)).collect()
}

/// Runs the player and keeps what it says, with the time of each note.
struct Player {
    chords: Chords,
    now: usize,
    out: Vec<(usize, [u8; 4])>,
    passed: usize,
    song: Option<f64>,
    play: bool,
    for_arp: bool,
}

impl Player {
    fn new(settings: Settings, song: &Song) -> Self {
        let mut chords = Chords::new(RATE);
        chords.set(settings);
        chords.set_song(song);
        Self { chords, now: 0, out: Vec::new(), passed: 0, song: None, play: true, for_arp: false }
    }

    fn run(&mut self, len: usize, events: &[(usize, [u8; 3])]) {
        let events: Vec<Event> = events.iter().map(|(at, d)| Event { at: *at, data: d }).collect();
        let transport = Transport { tempo: Some(120.0), beat: self.song };
        let (now, mut last) = (self.now, 0);
        self.chords.process(len, &events, &transport, self.play, self.for_arp, |at, o| {
            assert!(at >= last && at < len.max(1), "in the order of time");
            last = at;
            match o {
                Output::Passed(_) => self.passed += 1,
                Output::Note(n) => {
                    assert_eq!(n[3], CHORD_TAG);
                    self.out.push((now + at, n));
                }
            }
        });
        self.now += len;
        self.song = self.song.map(|b| b + len as f64 / (4 * SIXTEENTH) as f64);
    }

    /// The notes that start, by time.
    fn chords(&self) -> Vec<(usize, Vec<u8>)> {
        let mut all: Vec<(usize, Vec<u8>)> = Vec::new();
        for (at, n) in self.out.iter().filter(|(_, n)| n[0] == 0x90) {
            match all.last_mut().filter(|l| l.0.abs_diff(*at) <= 1) {
                Some(l) => l.1.push(n[1]),
                None => all.push((*at, vec![n[1]])),
            }
        }
        all
    }

    fn check_nothing_hangs(&self) {
        let mut on = 0u128;
        for (_, n) in &self.out {
            let bit = 1 << n[1];
            if n[0] == 0x90 {
                assert_eq!(on & bit, 0, "a note starts twice");
                on |= bit;
            } else {
                assert_ne!(on & bit, 0, "a note ends that did not start");
                on &= !bit;
            }
        }
        assert_eq!(on, 0);
    }
}

fn on() -> Settings {
    Settings { on: true, ..Default::default() }
}

#[test]
fn the_sets_hold_what_they_say() {
    let text = |i: usize| {
        let s = Song::from_set(i);
        line(&s, 0, SETS[i].key).join(" ")
    };
    let by_name = |name: &str| text(SETS.iter().position(|s| s.name == name).unwrap());
    assert_eq!(by_name("Simple"), "C G Am F");
    assert_eq!(by_name("Never Give Up"), "G♭maj7 A♭ Fm7 B♭m7");
    assert_eq!(by_name("Careless Talk"), "Dm7 Gm7 B♭maj7 Am7");
    assert_eq!(by_name("Last Countdown"), "F♯m D Bm E");
    assert_eq!(by_name("Saving It All"), "Amaj7 F♯m7 Bm7 E9sus4");
    assert_eq!(by_name("Satin Gloves"), "Dm7 G7 Dm7 G7 Em7 A7 Em7 A7 Am7 D7 A♭m7 D♭7 Cmaj7");
    assert_eq!(by_name("Leaves in Autumn"), "Cm7 F7 B♭maj7 E♭maj7 Am7♭5 D7 Gm");
    assert_eq!(by_name("Canon"), "D A Bm F♯m G D G A");
    let first: Vec<String> = Song::default().pads[..7].iter().map(|p| p.name(0, false)).collect();
    assert_eq!(first, ["C", "Dm", "Em", "F", "G", "Am", "G7"]);

    for (i, set) in SETS.iter().enumerate() {
        let song = Song::from_set(i);
        let mut names: Vec<String> = song.pads.iter().map(|p| p.name(set.key, set.minor)).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), PADS, "{}: 16 different chords", set.name);
        let blocks = song.parts[0].blocks();
        assert_eq!(blocks.iter().map(|b| b.len as u32).sum::<u32>(), set.bars as u32 * 16, "{} is full", set.name);
        assert!(blocks.windows(2).all(|w| w[0].end() == w[1].start), "{} has no gaps", set.name);
        assert!(set.name.chars().count() <= 18);
        for key in 0..12 {
            for p in &song.pads {
                let n = p.notes(key);
                assert!(n.as_slice().len() >= 4 && n.as_slice()[0] >= 36 && n.as_slice()[0] < 56);
            }
        }
    }
}

#[test]
fn notes_are_spelt_as_the_key_asks() {
    assert_eq!(spell(10, 5, false), "B♭");
    assert_eq!(spell(10, 11, false), "A♯");
    assert_eq!(spell(6, 2, false), "F♯");
    assert_eq!(spell(1, 1, false), "D♭");
    assert_eq!(spell(3, 0, true), "E♭", "C minor");
    assert_eq!(spell(6, 9, true), "F♯");
}

#[test]
fn chords_are_recognised_by_their_notes() {
    let name = |notes: &[u8]| Pad::from_notes(notes, 0).name(0, false);
    assert_eq!(name(&[60, 64, 67]), "C");
    assert_eq!(name(&[57, 60, 64]), "Am");
    assert_eq!(name(&[64, 67, 72]), "C", "turned over");
    assert_eq!(name(&[55, 59, 62, 65]), "G7");
    assert_eq!(name(&[53, 57, 60, 64]), "Fmaj7");
    assert_eq!(name(&[59, 62, 65, 69]), "Bm7♭5");
    assert_eq!(name(&[60, 61, 62]), "C mix");
    assert_eq!(recognise(&[]), None);
    // A chord that was played in moves along with the key.
    assert_eq!(Pad::from_notes(&[62, 66, 69], 2).notes(4).as_slice(), [64, 68, 71]);
}

#[test]
fn chords_lead_where_ears_expect() {
    let song = Song::default();
    let find = |name: &str| song.pads.iter().position(|p| p.name(0, false) == name).unwrap();
    let best = |from: &str, to: &str| song.next(find(from), 0)[find(to)];
    // The dominant goes home, home goes to the fourth and the fifth, and the second goes to the fifth.
    assert_eq!(best("G", "C"), 3);
    assert_eq!(best("G7", "C"), 3);
    assert_eq!(best("C", "F"), 3);
    assert_eq!(best("C", "G"), 3);
    assert_eq!(best("Dm", "G"), 3);
    assert!(best("G", "Dm") < 2);
    let roles: Vec<Role> = ["C", "F", "G"].map(|n| song.pads[find(n)].role(0, false)).into();
    assert_eq!(roles, [Role::Home, Role::Away, Role::Tension]);
    // A7 in C is on its way to D minor.
    assert_eq!(Pad::new(9, find_kind("7").unwrap()).role(0, false), Role::Tension);
}

#[test]
fn smooth_chords_move_little() {
    let travel = |v: &[Notes]| -> i32 {
        v.windows(2)
            .map(|w| {
                let (a, b) = (&w[0].as_slice()[1..], &w[1].as_slice()[1..]);
                b.iter().map(|y| a.iter().map(|x| (*x as i32 - *y as i32).abs()).min().unwrap()).sum::<i32>()
            })
            .sum()
    };
    let (mut rough, mut smooth) = (0, 0);
    for i in 0..SETS.len() {
        let song = Song::from_set(i);
        let n = song.parts[0].blocks().len();
        let (a, b) = (song.voices(0, SETS[i].key, false), song.voices(0, SETS[i].key, true));
        rough += travel(&a[..n]);
        smooth += travel(&b[..n]);
        for (a, b) in a[..n].iter().zip(&b[..n]) {
            assert_eq!(a.classes(), b.classes(), "the same chord in {}", SETS[i].name);
            assert_eq!(a.as_slice()[0], b.as_slice()[0], "the same bass");
            assert!(b.as_slice()[1..].iter().all(|x| (48..=79).contains(x)));
        }
    }
    println!("upper notes travel {rough} half steps, joined {smooth}");
    assert!(smooth * 2 < rough);
    // C to A minor: C and E stay, G goes up to A.
    let c = Notes::new([48, 60, 64, 67]);
    let am = Notes::new([45, 57, 60, 64]);
    assert_eq!(join(Some(c), am).as_slice(), [45, 60, 64, 69]);
}

#[test]
fn chords_are_laid_out_as_asked() {
    let c = Notes::new([48, 60, 64, 67]);
    assert_eq!(lay_out(c, 1, Bass::Written, 0), c);
    assert_eq!(lay_out(c, 1, Bass::Deep, 0).as_slice(), [36, 48, 60, 64, 67]);
    assert_eq!(lay_out(c, 1, Bass::Without, 1).as_slice(), [72, 76, 79]);
    assert_eq!(lay_out(c, 2, Bass::Written, 0).as_slice(), [48, 60, 67, 76]);
    let turned = Pad { turn: 1, ..Pad::new(0, 0) }.notes(0);
    assert_eq!(turned.as_slice(), [48, 64, 67, 72]);
}

#[test]
fn the_line_can_be_edited() {
    let mut p = Song::default().parts[0];
    assert!(!p.append(4, 0), "it is full");
    p.remove(1);
    assert_eq!(p.blocks().len(), 3);
    assert!(p.put(20, 16, 5));
    assert_eq!((p.blocks()[1].start, p.blocks()[1].len), (20, 12), "cut off at the next block");
    assert!(!p.put(25, 4, 1), "taken");
    p.reshape(1, 0, 12);
    assert_eq!(p.blocks()[1].start, 16);
    p.reshape(1, 16, 99);
    assert_eq!(p.blocks()[1].len, 16);
    p.reshape(1, 18, 4);
    assert_eq!((p.blocks()[1].start, p.blocks()[1].len), (18, 4));
    p.clear();
    assert!(p.is_empty() && p.append(16, 3));
    p.bars = 2;
    assert!(p.append(16, 3) && !p.append(2, 3));
}

#[test]
fn chords_come_on_time_whatever_the_buffer() {
    let song = Song::default();
    let expected: Vec<Vec<u8>> = song.voices(0, 0, true)[..4].iter().map(|n| n.as_slice().to_vec()).collect();
    let mut first = None;
    for size in [1, 64, 97, 480, 5000] {
        let mut p = Player::new(on(), &song);
        while p.now < SIXTEENTH * 16 * 5 {
            p.run(size, &[]);
        }
        p.play = false;
        p.run(size, &[]);
        p.check_nothing_hangs();
        let c = p.chords();
        assert!(c.len() >= 5);
        for (i, (at, notes)) in c.iter().enumerate() {
            assert!(at.abs_diff(i * 16 * SIXTEENTH) <= 1, "chord {i} at {at} with buffers of {size}");
            assert_eq!(*notes, expected[i % 4]);
        }
        let c: Vec<Vec<u8>> = c.into_iter().take(5).map(|c| c.1).collect();
        assert_eq!(*first.get_or_insert(c.clone()), c);
        // It starts from the top the next time.
        p.play = true;
        p.run(size.max(64), &[]);
        assert_eq!(p.chords().last().unwrap().1, expected[0]);
    }
}

#[test]
fn the_line_follows_the_song() {
    let song = Song::default();
    let voices = song.voices(0, 0, true);
    // The song starts in the middle of the second chord.
    let mut p = Player { song: Some(6.0), play: false, ..Player::new(on(), &song) };
    p.run(256, &[]);
    assert_eq!(p.chords(), [(0, voices[1].as_slice().to_vec())]);
    while p.song.unwrap() < 8.1 {
        p.run(256, &[]);
    }
    assert_eq!(p.chords()[1].1, voices[2].as_slice());
    assert!(p.chords()[1].0.abs_diff(2 * 4 * SIXTEENTH) <= 1);
    // It jumps back to the top, and stops.
    p.song = Some(16.0);
    p.run(256, &[]);
    assert_eq!(p.chords()[2].1, voices[0].as_slice());
    p.song = None;
    p.run(256, &[]);
    assert!(!p.chords.is_sounding());
    p.check_nothing_hangs();
}

#[test]
fn gaps_are_silent_and_parts_change() {
    let mut song = Song::default();
    song.parts[0].remove(1);
    song.parts[2].put(0, 8, 3);
    song.parts[2].bars = 2;
    let mut p = Player::new(on(), &song);
    while p.now < SIXTEENTH * 20 {
        p.run(100, &[]);
    }
    assert!(!p.chords.is_sounding(), "nothing in the gap");
    p.chords.set(Settings { part: 2, ..on() });
    while p.now < SIXTEENTH * 33 {
        p.run(100, &[]);
    }
    assert_eq!(p.chords().last().unwrap().1[0] % 12, 5, "part C has F");
    p.play = false;
    p.run(1, &[]);
    p.check_nothing_hangs();
}

#[test]
fn pads_answer_to_the_mouse_and_to_keys() {
    let song = Song::default();
    let mut p = Player { play: false, ..Player::new(Settings { on: false, ..on() }, &song) };
    p.chords.press(4, true);
    assert!(!p.chords.is_idle());
    p.run(64, &[]);
    assert_eq!(p.chords()[0].1[0] % 12, 7, "G");
    assert_eq!(p.chords.pad(), Some(4));
    p.chords.press(4, false);
    p.run(64, &[]);
    assert!(p.chords.is_idle());

    // Keys play notes, until they are asked to play chords.
    let mut p = Player { play: false, ..Player::new(on(), &song) };
    p.run(64, &[(3, [0x90, 60, 100]), (9, [0x80, 60, 0])]);
    assert_eq!((p.passed, p.out.len()), (2, 0));
    p.chords.set(Settings { keys: true, ..on() });
    p.run(64, &[(10, [0x90, 61, 100]), (20, [0x90, 48, 100])]);
    assert_eq!(p.chords()[0].0, 64 + 10);
    assert_eq!(p.chords()[0].1[0] % 12, 2, "the second key plays D minor");
    assert_eq!(p.passed, 3, "keys below middle C are free");
    p.chords.set(on());
    p.run(64, &[(5, [0x80, 61, 0])]);
    assert!(!p.chords.is_sounding());
    p.check_nothing_hangs();
}

#[test]
fn a_hand_on_a_pad_goes_before_the_line() {
    let mut p = Player::new(on(), &Song::default());
    p.run(64, &[]);
    p.chords.press(3, true);
    while p.now < SIXTEENTH * 17 {
        p.run(64, &[]);
    }
    assert_eq!(p.chords().len(), 2, "the second chord of the line waits");
    p.chords.press(3, false);
    while p.now < SIXTEENTH * 33 {
        p.run(64, &[]);
    }
    assert_eq!(p.chords().len(), 3);
    p.play = false;
    p.run(64, &[]);
    p.check_nothing_hangs();
}

#[test]
fn strum_spreads_a_chord_and_never_hangs() {
    let s = Settings { strum: 0.5, human: 0.5, spread: 3, bass: Bass::Deep, ..on() };
    let mut p = Player::new(s, &Song::default());
    while p.now < SIXTEENTH * 64 {
        p.run(333, &[]);
    }
    let first: Vec<usize> = p.out.iter().filter(|(_, n)| n[0] == 0x90).take(5).map(|n| n.0).collect();
    assert!(first[4] - first[0] > 8000, "{first:?}");
    // Stopping in the middle of a strum, at every moment.
    for stop in (0..15000).step_by(700) {
        let mut p = Player::new(s, &Song::default());
        while p.now < stop {
            p.run(100, &[]);
        }
        p.play = false;
        (0..300).for_each(|_| p.run(100, &[]));
        p.check_nothing_hangs();
    }
    // The arp does its own spreading.
    let mut p = Player { for_arp: true, ..Player::new(s, &Song::default()) };
    p.run(64, &[]);
    assert_eq!(p.chords()[0].1.len(), 5);
}
