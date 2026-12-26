//! What the arp plays: a held chord turned into steps.
//!
//! Two voices share the chord. The pulse plays one to three of its notes on beats that are spread as
//! evenly as they can be. The run plays the notes the pulse leaves free, in the steps between, along
//! one of 48 shapes. Strong beats are louder than weak ones, and notes of the scale that are not in
//! the chord never fall on a beat.

pub const MAX_STEPS: usize = 64;
pub const MAX_NOTES: usize = 16;
/// The pulse and the rhythm of the run repeat after this many steps.
pub const CELL: usize = 16;

pub const PULSE_NOTES: &[&str] = &["Lowest", "Low, top", "Two low", "Climb"];

pub const SHAPES: [&str; 48] = [
    "Up", "Down", "Up, then down", "Down, then up", "Climbing thirds", "Falling thirds", "Climbing threes",
    "Falling threes", "Climbing fours", "Falling fours", "Outside in", "Inside out", "Low drone", "High drone",
    "Reaching up", "Reaching down", "Octave hop", "Octave drop", "Two up, one back", "Two down, one back", "Leapfrog",
    "Leapfrog down", "Rolling", "Rolling down", "Trill climb", "Echo steps", "Bouncing ball", "Wave", "Ripple",
    "Five against four", "Call and answer", "Golden drift",
    // From here on each shape is a formula: see `formula`.
    "Infinity", "Tune on a tune", "Beat tower", "Stepping stones", "Pink tune", "Leap and fill", "Golden peak",
    "Fibonacci", "Widening steps", "Fifth wave", "Major wave", "Paper fold", "Edge of chaos", "Night walk",
    "Halves of halves", "Mirror tune",
];

/// The first shape that is a formula.
pub const FORMULAS: usize = 32;

/// What each formula does, in a few words.
pub const FORMULA_NOTES: [&str; 16] = [
    "a series that hides inside itself",
    "the same tune again, one note higher",
    "the stronger the beat, the higher the note",
    "every move is one step",
    "1/f, the balance that melodies have",
    "one leap up, then steps back down",
    "one peak, at the golden section",
    "each number is the last two added",
    "each move is one longer than the last",
    "the wave of a perfect fifth, 3 to 2",
    "the wave of a major chord, 4 to 5 to 6",
    "a strip of paper, folded and opened",
    "x becomes 3.9 x (1 - x)",
    "wanders, and is pulled back home",
    "always the middle of the widest gap",
    "a tune, then backwards, mirrored, both",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub steps: u8,
    /// Three steps to a beat instead of four.
    pub triplets: bool,
    pub pulse_on: bool,
    /// Which chord notes the pulse takes: see `PULSE_NOTES`.
    pub pulse_notes: u8,
    /// 0 to 16 beats in 16 steps.
    pub beats: u8,
    /// Moves the beats later by this many steps.
    pub turn: u8,
    /// Steps where a beat was added or taken away by hand, one bit each.
    pub flips: u16,
    /// Note lengths are in steps.
    pub pulse_len: f32,
    pub pulse_vel: u8,
    pub pulse_octave: i8,
    pub run_on: bool,
    pub shape: u8,
    /// How many of the free steps are played, in percent.
    pub density: u8,
    /// Slides the rhythm of the run, but not the order of its notes.
    pub shift: i8,
    pub octaves: u8,
    pub run_len: f32,
    pub run_vel: u8,
    pub run_octave: i8,
    /// Chances in percent.
    /// Notes of the scale that are not in the chord.
    pub extra: u8,
    pub repeats: u8,
    pub leaps: u8,
    /// Repeats and leaps leave the pulse alone.
    pub only_run: bool,
    /// Another number gives other surprises.
    pub dice: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            steps: 16,
            triplets: false,
            pulse_on: true,
            pulse_notes: 0,
            beats: 5,
            turn: 0,
            flips: 0,
            pulse_len: 0.9,
            pulse_vel: 104,
            pulse_octave: 0,
            run_on: true,
            shape: 6,
            density: 80,
            shift: 0,
            octaves: 2,
            run_len: 0.55,
            run_vel: 78,
            run_octave: 0,
            extra: 0,
            repeats: 0,
            leaps: 0,
            only_run: true,
            dice: 1,
        }
    }
}

/// The held notes, lowest first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chord {
    notes: [u8; MAX_NOTES],
    len: usize,
}

impl Chord {
    /// Takes the lowest 16 notes set in `bits`.
    pub fn from_bits(bits: u128) -> Self {
        let mut c = Self::default();
        for n in (0..128).filter(|n| bits >> n & 1 != 0).take(MAX_NOTES) {
            c.notes[c.len] = n;
            c.len += 1;
        }
        c
    }

    pub fn notes(&self) -> &[u8] {
        &self.notes[..self.len]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub note: u8,
    pub velocity: u8,
    /// In steps, for all the repeats together.
    pub len: f32,
    pub repeats: u8,
    /// Not a note of the chord.
    pub extra: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    pub pulse: Option<Hit>,
    pub run: Option<Hit>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pattern {
    steps: [Step; MAX_STEPS],
    len: usize,
}

impl Default for Pattern {
    fn default() -> Self {
        Self { steps: [Step::default(); MAX_STEPS], len: CELL }
    }
}

/// The steps the pulse plays. `beats` hits over 16 steps, as even as whole steps allow.
pub fn pulse_steps(s: &Settings) -> [bool; CELL] {
    std::array::from_fn(|i| {
        let j = (i + CELL - s.turn as usize % CELL) % CELL;
        let beat = s.beats > 0 && j * s.beats as usize % CELL < s.beats as usize;
        beat != (s.flips >> i & 1 != 0)
    })
}

/// The steps the run plays. Turning the density up only ever adds steps.
pub fn run_steps(s: &Settings) -> [bool; CELL] {
    // Halfway between beats first, then the beats, then the rest: the order in which a rhythm fills.
    const ORDER: [usize; CELL] = [2, 6, 10, 14, 4, 12, 8, 0, 3, 11, 7, 15, 1, 9, 5, 13];
    let pulse = pulse_steps(s);
    let free = ORDER.iter().filter(|i| !pulse[**i]);
    let count = (free.clone().count() * s.density.min(100) as usize + 50) / 100;
    let mut on = [false; CELL];
    for i in free.take(count) {
        on[(*i as i32 + s.shift as i32).rem_euclid(CELL as i32) as usize] = true;
    }
    on
}

/// A fixed-size list, as the audio thread must not ask for memory.
struct Path {
    at: [u8; 256],
    len: usize,
}

impl Path {
    fn push(&mut self, i: usize) {
        if self.len < self.at.len() {
            self.at[self.len] = i as u8;
            self.len += 1;
        }
    }
}

/// Melodies from formulas. What they share is what singable melodies share: mostly small steps, a leap
/// that is answered by steps the other way, a phrase that comes back changed, and one high point.
/// `dice` gives another tune where chance has a part.
fn formula(which: usize, m: usize, dice: u16) -> [u8; MAX_STEPS] {
    use std::f32::consts::TAU;
    let top = m as i32 - 1;
    // Past either end the way turns back, so that a step stays a step.
    let fold = |x: i32| if top == 0 { 0 } else { top - (x.rem_euclid(2 * top) - top).abs() };
    let part = |x: f32| (x.clamp(0.0, 1.0) * top as f32).round() as i32;
    let bits = |n: usize| n.count_ones() as i32;
    let mut walk = top / 2;
    let mut chaos = 0.5f32;
    let mut fibonacci = (0, 1 % m as i32);
    std::array::from_fn(|n| {
        let t = (n % 16) as f32 / 16.0;
        let i = match which {
            // Per Norgard's infinity series: a(2n) = -a(n), a(2n + 1) = a(n) + 1. Every other note, turned
            // upside down, is the whole melody again.
            0 => {
                let a = (0..6).rev().fold(0, |a, b| if n >> b & 1 == 0 { -a } else { a + 1 });
                fold(top / 2 + a)
            }
            // The ones in n, written in twos. The second half is the first half one note up, at every size.
            1 => fold(bits(n)),
            // How often two divides n: the beat's place in the bar, heard as height.
            2 => fold(if n % 16 == 0 { 4 } else { n.trailing_zeros() as i32 }),
            // The same count for Gray's code, where one digit changes at a time.
            3 => fold(bits(n % 16 ^ n % 16 >> 1)),
            // Voss's dice: one thrown at every step, one at every second, every fourth, every eighth.
            4 => {
                let sum: f32 = (0..4).map(|k| roll(dice, n >> k, 16 + k as u32)).sum();
                part((sum / 4.0 - 0.5) * 1.7 + 0.5)
            }
            5 => fold((n / 4 % 4 + (4 - n % 4) % 4) as i32),
            // Two parabolas that meet at 0.618 of the phrase, with a neighbour note on every other step.
            6 => {
                let g = 0.618_034;
                let d = if t < g { (g - t) / g } else { (t - g) / (1.0 - g) };
                let high = part(1.0 - d * d);
                if n % 16 == 10 { top } else { (high - 1 - (n % 2) as i32).max(0) }
            }
            7 => {
                let now = fibonacci.0;
                fibonacci = (fibonacci.1, (fibonacci.0 + fibonacci.1) % m as i32);
                now
            }
            8 => ((n % 16 * (n % 16 + 1) / 2) % m) as i32,
            9 => part(0.5 + ((TAU * 2.0 * t).sin() + (TAU * 3.0 * t).sin()) / 3.8),
            10 => {
                let t = n as f32 / 32.0;
                part(0.5 + ((TAU * 4.0 * t).sin() + (TAU * 5.0 * t).sin() + (TAU * 6.0 * t).sin()) / 5.2)
            }
            // The creases of a strip of paper folded in half again and again: up here, down there.
            11 => {
                let now = fold(walk);
                let k = n + 1;
                walk += if (k >> k.trailing_zeros()) % 4 == 1 { 1 } else { -1 };
                now
            }
            12 => {
                let now = part(chaos);
                chaos *= 3.9 * (1.0 - chaos);
                now
            }
            // One step up or down. The further from the middle, the more likely the way back.
            13 => {
                let now = walk;
                let away = if top == 0 { 0.0 } else { walk as f32 / top as f32 - 0.5 };
                walk = fold(walk + if roll(dice, n % 32, 24) > 0.5 + away * 0.8 { 1 } else { -1 });
                now
            }
            // n written in twos and read backwards.
            14 => (n % 16).reverse_bits().wrapping_shr(usize::BITS - 4) as i32 * m as i32 / 16,
            // Bach's four ways to use a tune. Together they are what mathematics calls a group.
            _ => {
                let j = if n / 4 % 2 == 0 { n % 4 } else { 3 - n % 4 };
                let a = fold([0, 1, 3, 2][j]);
                if n / 8 % 2 == 0 { a } else { top - a }
            }
        };
        i as u8
    })
}

/// The order in which a shape visits `m` notes, going round as often as needed.
pub fn path(shape: usize, m: usize, dice: u16) -> [u8; MAX_STEPS] {
    let m = m.clamp(1, 48);
    if shape >= FORMULAS {
        return formula(shape - FORMULAS, m, dice);
    }
    let mut p = Path { at: [0; 256], len: 0 };
    // Shapes in pairs: the second of each is the first one upside down.
    let flip = matches!(shape, 1 | 3 | 5 | 7 | 9 | 13 | 15 | 17 | 19 | 21 | 23);
    let up = if flip { shape - 1 } else { shape };
    let wave = |p: &mut Path, f: &dyn Fn(f32) -> f32| {
        for i in 0..16 {
            p.push(((f(i as f32 * std::f32::consts::PI) + 1.0) / 2.0 * (m - 1) as f32).round() as usize);
        }
    };
    match up {
        0 => (0..m).for_each(|i| p.push(i)),
        2 => (0..m).chain((1..m.max(2) - 1).rev()).for_each(|i| p.push(i)),
        4 => (0..m).for_each(|i| [i, i + 2].into_iter().for_each(|i| p.push(i))),
        6 | 8 => {
            let k = if up == 6 { 3 } else { 4 };
            (0..=m.saturating_sub(k)).for_each(|a| (a..a + k).for_each(|i| p.push(i)));
        }
        10 => (0..m).for_each(|i| p.push(if i % 2 == 0 { i / 2 } else { m - 1 - i / 2 })),
        11 => (0..m).rev().for_each(|i| p.push(if i % 2 == 0 { i / 2 } else { m - 1 - i / 2 })),
        12 => (1..m.max(2)).for_each(|i| [0, i].into_iter().for_each(|i| p.push(i))),
        14 => (0..m).for_each(|i| [i, m - 1].into_iter().for_each(|i| p.push(i))),
        16 => {
            let half = m.div_ceil(2);
            (0..half).for_each(|i| [i, i + half].into_iter().for_each(|i| p.push(i)));
        }
        18 => {
            let mut i = 0;
            while i < m {
                [i, i + 1, i + 2, i + 1].into_iter().for_each(|i| p.push(i));
                i += 2;
            }
        }
        20 => (0..m).step_by(2).chain((1..m).step_by(2)).for_each(|i| p.push(i)),
        22 => (0..m.max(3) - 2).for_each(|i| [i, i + 2, i + 1, i + 2].into_iter().for_each(|i| p.push(i))),
        24 => (0..m.max(2) - 1).for_each(|i| [i, i + 1, i, i + 1].into_iter().for_each(|i| p.push(i))),
        25 => (0..m).for_each(|i| [i, i].into_iter().for_each(|i| p.push(i))),
        26 => (2..=m.max(2)).rev().for_each(|k| (0..k).for_each(|i| p.push(i))),
        27 => wave(&mut p, &|t| (t / 4.0).sin()),
        28 => wave(&mut p, &|t| (t / 8.0).sin() * 0.6 + (t * 5.0 / 8.0).sin() * 0.4),
        29 => (0..5).for_each(|i| p.push(i * 2 % 5)),
        30 => [0, 1, 2, 1, m + m - 1, m + m - 2, m + m.max(3) - 3, m + m - 2].into_iter().for_each(|i| p.push(i)),
        // Steps of the golden ratio never settle into a loop that the ear can predict.
        _ => (0..16).for_each(|i| p.push((i as f32 * 0.618_034 % 1.0 * m as f32) as usize)),
    }
    std::array::from_fn(|i| {
        let at = p.at[i % p.len.max(1)] as usize % m;
        (if flip { m - 1 - at } else { at }) as u8
    })
}

const MAJOR: u16 = 0b1010_1011_0101;

fn major(tonic: u8) -> u16 {
    let t = tonic as u32 % 12;
    (MAJOR << t | MAJOR >> (12 - t)) & 0xfff
}

/// The major key (or its relative minor) a chord most likely belongs to, 0 for C. Music tends to
/// stay in its key, so `last` is kept for as long as it holds every note of the chord.
pub fn key_of(chord: &Chord, last: Option<u8>) -> u8 {
    let mut notes = 0u16;
    chord.notes().iter().for_each(|n| notes |= 1 << (n % 12));
    if let Some(k) = last.filter(|k| notes & !major(*k) == 0) {
        return k;
    }
    let root = chord.notes().first().map_or(0, |n| n % 12) as i32;
    let has = |interval: i32| notes >> (root + interval).rem_euclid(12) & 1 != 0;
    // How far the root is above the key note, likeliest first.
    let likely: [i32; 3] = match (has(3) && !has(4), has(10)) {
        (true, _) => [9, 2, 4],
        (false, true) => [7, 0, 5],
        _ => [0, 5, 7],
    };
    (0..12u8)
        .max_by_key(|k| {
            let inside = (notes & major(*k)).count_ones() as i32;
            let degree = (root - *k as i32).rem_euclid(12);
            let place = likely.iter().position(|d| *d == degree).map_or(0, |p| 3 - p as i32);
            // The lower key wins a tie, so that the answer never depends on the order here.
            (inside * 4 + place, -(*k as i32))
        })
        .unwrap_or(0)
}

/// How much a step weighs in the bar, as a factor on loudness.
fn weight(step: usize, triplets: bool) -> f32 {
    match (step, triplets) {
        (0, _) => 1.1,
        (i, false) if i % 8 == 0 => 1.05,
        (i, false) if i % 4 == 0 => 1.0,
        (i, false) if i % 2 == 0 => 0.9,
        (_, false) => 0.78,
        (i, true) if i % 6 == 0 => 1.05,
        (i, true) if i % 3 == 0 => 1.0,
        _ => 0.82,
    }
}

/// A die that always falls the same way for the same throw. Returns 0 to 1.
fn roll(dice: u16, step: usize, what: u32) -> f32 {
    let mut x = (dice as u32) << 16 ^ (step as u32) << 4 ^ what ^ 0x9e37_79b9;
    for k in [0x85eb_ca6b_u32, 0xc2b2_ae35] {
        x = (x ^ x >> 15).wrapping_mul(k);
    }
    (x ^ x >> 16) as f32 / u32::MAX as f32
}

/// Brings a note back into the keyboard by octaves.
fn fit(note: i32) -> u8 {
    let mut n = note;
    while n > 127 {
        n -= 12;
    }
    while n < 0 {
        n += 12;
    }
    n as u8
}

impl Pattern {
    /// Works the pattern out. `key` is what `key_of` gives.
    pub fn new(s: &Settings, chord: &Chord, key: u8) -> Self {
        let mut p = Self { steps: [Step::default(); MAX_STEPS], len: (s.steps as usize).clamp(1, MAX_STEPS) };
        let held = chord.notes();
        let Some((&low, &top)) = held.first().zip(held.last()) else { return p };
        let taken: &[u8] = &match s.pulse_notes {
            0 => [low, low, low],
            1 => [low, top, low],
            2 => [low, held[1 % held.len()], low],
            _ => [low, held[1 % held.len()], held[2 % held.len()]],
        }[..[1, 2, 2, 3][s.pulse_notes.min(3) as usize].min(held.len())];

        // The run gets what is left; if that is nothing, it shares.
        let mut ladder = [0i32; MAX_NOTES * 4];
        let mut m = 0;
        let shared = held.iter().all(|n| taken.contains(n));
        for octave in 0..s.octaves.clamp(1, 4) as i32 {
            for n in held.iter().filter(|n| shared || !taken.contains(n)) {
                ladder[m] = *n as i32 + 12 * octave;
                m += 1;
            }
        }
        let m = m.min(48);
        let path = path(s.shape as usize, m, s.dice);
        let (pulse, run) = (pulse_steps(s), run_steps(s));
        let scale = major(key);
        let chance = |step, what, percent: u8| roll(s.dice, step, what) * 100.0 < percent as f32;

        let (mut pulses, mut runs, mut last) = (0, 0, None);
        for i in 0..p.len {
            // Repeats and leaps belong to a note, so in the run they move along when it is shifted.
            let home = i - i % CELL + (i as i32 % CELL as i32 - s.shift as i32).rem_euclid(CELL as i32) as usize;
            let hit = |note: i32, velocity: u8, len: f32, from: usize, plain: bool| {
                let leap = !plain && chance(from, 3, s.leaps);
                let repeats = if !plain && chance(from, 1, s.repeats) { 2 + (roll(s.dice, from, 2) > 0.6) as u8 } else { 1 };
                let velocity = (velocity as f32 * weight(i, s.triplets)).round().clamp(1.0, 127.0) as u8;
                Hit { note: fit(note + if leap { 12 } else { 0 }), velocity, len, repeats, extra: false }
            };
            if pulse[i % CELL] {
                if s.pulse_on {
                    let note = taken[pulses % taken.len()] as i32 + 12 * s.pulse_octave as i32;
                    p.steps[i].pulse = Some(hit(note, s.pulse_vel, s.pulse_len, i, s.only_run));
                }
                pulses += 1;
            }
            if run[i % CELL] {
                let target = ladder[path[runs % MAX_STEPS] as usize];
                let next = ladder[path[(runs + 1) % MAX_STEPS] as usize];
                let mut note = target;
                let beat = if s.triplets { 3 } else { 4 };
                // Notes from outside the chord never fall on a beat, so the chord stays clear. In the
                // middle of a beat they need the dial past half way.
                let odds = match i % beat {
                    0 => 0,
                    2 if beat == 4 => s.extra.saturating_sub(40),
                    _ => s.extra,
                };
                let mut extra = false;
                if chance(i, 4, odds) {
                    let inside = held.iter().fold(0u16, |all, n| all | 1 << (n % 12));
                    let free = |z: i32| (scale & !inside) >> z.rem_euclid(12) & 1 != 0;
                    let pick = |list: &mut dyn Iterator<Item = i32>, what| {
                        let mut some = [0i32; 32];
                        let mut n = 0;
                        for z in list.filter(|z| free(*z)).take(some.len()) {
                            some[n] = z;
                            n += 1;
                        }
                        (n > 0).then(|| some[((roll(s.dice, i, what) * n as f32) as usize).min(n - 1)])
                    };
                    // Low on the dial: the scale's step between the last note and the next. If there is
                    // none, a neighbour. High on the dial: any note of the scale nearby.
                    let wild = chance(i, 5, s.extra.saturating_sub(50).saturating_mul(2));
                    let between = last.filter(|_| !wild).and_then(|from: i32| {
                        let way = if next > from { 1 } else { -1 };
                        (1..=2).map(|k| from + way * k).find(|z| scale >> z.rem_euclid(12) & 1 != 0)
                            .filter(|z| free(*z) && (z - next).abs() <= 4)
                    });
                    let reach = if wild { 7 } else { 2 };
                    let found = between.or_else(|| pick(&mut (target - reach..=target + reach), 6));
                    if let Some(z) = found {
                        (note, extra) = (z, true);
                    }
                }
                last = Some(note);
                if s.run_on {
                    let mut h = hit(note + 12 * s.run_octave as i32, s.run_vel, s.run_len, home, false);
                    h.extra = extra;
                    if p.steps[i].pulse.is_some_and(|b| b.note == h.note) {
                        h.note = fit(h.note as i32 + 12);
                    }
                    p.steps[i].run = Some(h);
                }
                runs += 1;
            }
        }
        p
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps[..self.len]
    }
}
