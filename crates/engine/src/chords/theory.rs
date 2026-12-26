//! What chords are made of, what they are called, and which one likes to come next.

/// A kind of chord: a short code, what is written after the root, and the notes above the root. The
/// notes are spread the way hands play them, with room at the bottom.
pub struct Kind {
    pub code: &'static str,
    pub label: &'static str,
    pub notes: &'static [u8],
}

const fn kind(code: &'static str, label: &'static str, notes: &'static [u8]) -> Kind {
    Kind { code, label, notes }
}

pub const KINDS: [Kind; 16] = [
    kind("M", "", &[0, 12, 16, 19]),
    kind("m", "m", &[0, 12, 15, 19]),
    kind("dim", "dim", &[0, 12, 15, 18]),
    kind("7", "7", &[0, 7, 10, 16]),
    kind("maj7", "maj7", &[0, 7, 11, 16]),
    kind("m7", "m7", &[0, 7, 10, 15]),
    kind("m7b5", "m7♭5", &[0, 6, 10, 15]),
    kind("9", "9", &[0, 7, 10, 14, 16]),
    kind("maj9", "maj9", &[0, 7, 11, 14, 16]),
    kind("m9", "m9", &[0, 7, 10, 14, 15]),
    kind("6", "6", &[0, 7, 9, 16]),
    kind("add9", "add9", &[0, 7, 14, 16]),
    kind("sus2", "sus2", &[0, 7, 12, 14]),
    kind("sus4", "sus4", &[0, 7, 12, 17]),
    kind("9sus4", "9sus4", &[0, 10, 14, 17]),
    // Only heard in chords the user plays in.
    kind("aug", "aug", &[0, 12, 16, 20]),
];

pub fn find_kind(code: &str) -> Option<u8> {
    KINDS.iter().position(|k| k.code == code).map(|i| i as u8)
}

/// Dominant chords: a major third and a minor seventh, which pull towards another chord.
fn pulls(kind: u8) -> bool {
    matches!(KINDS[kind as usize].code, "7" | "9" | "9sus4")
}

/// What a chord does in its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Home,
    Away,
    Tension,
}

impl Role {
    pub fn name(self) -> &'static str {
        ["home", "away", "tension"][self as usize]
    }
}

/// `root` is counted from the key note.
pub fn role(root: u8, kind: u8, minor: bool) -> Role {
    // A suspended chord waits to be let down, wherever it stands.
    if KINDS[kind as usize].code == "sus4" || (pulls(kind) && !matches!(root, 0 | 5)) {
        return Role::Tension;
    }
    match (root % 12, minor) {
        (0 | 3, true) | (0 | 4 | 9, false) => Role::Home,
        (7 | 10, true) | (7 | 11, false) => Role::Tension,
        _ => Role::Away,
    }
}

/// How naturally one chord follows another. More is more natural. Three things count: what the two do
/// in the key, how the root moves (down a fifth is the strongest move there is), and shared notes.
pub fn follows(from: (Role, u8, u16), to: (Role, u8, u16)) -> f32 {
    use Role::*;
    let flow = match (from.0, to.0) {
        (Home, Home) => 0.12,
        (Home, Away) => 0.32,
        (Home, Tension) => 0.28,
        (Away, Home) => 0.18,
        (Away, Away) => 0.12,
        (Away, Tension) => 0.4,
        (Tension, Home) => 0.5,
        (Tension, Away) => 0.08,
        (Tension, Tension) => 0.12,
    };
    let root = match (to.1 + 12 - from.1) % 12 {
        5 => 0.3,
        7 => 0.28,
        9 => 0.2,
        1 | 2 | 10 | 11 => 0.12,
        3 | 4 | 8 => 0.1,
        _ => 0.0,
    };
    flow + root + 0.07 * (from.2 & to.2).count_ones() as f32
}

/// The name of a note in a key: B♭ in F major, A♯ in B major.
pub fn spell(note: u8, key: u8, minor: bool) -> &'static str {
    const FLAT: [&str; 12] = ["C", "D♭", "D", "E♭", "E", "F", "G♭", "G", "A♭", "A", "B♭", "B"];
    const SHARP: [&str; 12] = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"];
    let n = note as usize % 12;
    let major = (key + if minor { 3 } else { 0 }) % 12;
    let in_key = 0b1010_1011_0101u16 >> ((n as u8 + 12 - major) % 12) & 1 != 0;
    match major {
        1 | 3 | 5 | 8 | 10 => FLAT[n],
        0 if n != 6 => FLAT[n],
        _ if in_key || n == 1 || n == 6 => SHARP[n],
        _ => FLAT[n],
    }
}

/// What these notes are called as a chord: the root and the kind. The lowest note is tried as the
/// root first.
pub fn recognise(notes: &[u8]) -> Option<(u8, u8)> {
    let low = *notes.iter().min()?;
    let set = notes.iter().fold(0u16, |s, n| s | 1 << (n % 12));
    (0..12u8).map(|i| (low + i) % 12).find_map(|root| {
        let kind = KINDS.iter().position(|k| {
            let all = k.notes.iter().fold(0u16, |s, n| s | 1 << ((root + n) % 12));
            // The fifth is often left out, and the ear fills it in.
            let fifth = 1u16 << ((root + 7) % 12);
            all == set || (all & fifth != 0 && all & !fifth == set && set.count_ones() > 2)
        })?;
        Some((root, kind as u8))
    })
}
