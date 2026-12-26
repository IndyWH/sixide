//! The chord sets. A progression belongs to nobody; the names here only hint at songs that made some
//! of them famous.

use super::theory::find_kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Basics,
    Pops,
    Styles,
}

impl Group {
    pub const ALL: [Self; 3] = [Self::Basics, Self::Pops, Self::Styles];

    pub fn name(self) -> &'static str {
        ["Basics", "Top of the pops", "Other styles"][self as usize]
    }
}

pub struct Set {
    pub name: &'static str,
    pub group: Group,
    /// A year or a style.
    pub about: &'static str,
    pub key: u8,
    pub minor: bool,
    pub tempo: u16,
    pub bars: u8,
    /// Chords as root, kind and, after a slash, length in sixteenths. The root counts from the key note.
    line: &'static str,
    chords: &'static str,
    /// The pads start with the chords of the key and not with the progression.
    pub(super) chords_first: bool,
}

const MAJOR: &str = "0M 2m 4m 5M 7M 9m 7:7 0maj7 2m7 4m7 5maj7 9m7 7sus4 0sus4 0add9 11dim 2:7 5m 10M";
const MINOR: &str = "0m 3M 5m 7m 8M 10M 7M 0m7 3maj7 5m7 7:7 8maj7 10:7 2m7b5 0sus2 7sus4 2dim 7m7 5M";
const JAZZ: &str = "0maj7 2m7 4m7 5maj7 7:7 9m7 11m7b5 0:6 2m9 7:9 0maj9 9:7 2:7 5m7 10:9 4:7 9m9 7sus4";
const BLUE: &str = "0m9 5m9 7:7 8maj7 10:7 3maj7 2m7b5 0m7 5m7 7m7 5:7 8maj9 3add9 7sus4 10:9 0sus2 1maj7";

#[allow(clippy::too_many_arguments)]
const fn set(
    name: &'static str, group: Group, about: &'static str, key: u8, minor: bool, tempo: u16, bars: u8,
    line: &'static str, chords: &'static str,
) -> Set {
    Set { name, group, about, key, minor, tempo, bars, line, chords, chords_first: matches!(group, Group::Basics) }
}

use Group::*;

pub const SETS: [Set; 26] = [
    set("Simple", Basics, "Major chords", 0, false, 96, 4, "0M 7M 9m 5M", MAJOR),
    set("Simple minor", Basics, "Minor chords", 9, true, 96, 4, "0m 8M 3M 10M", MINOR),
    set("Taken On", Pops, "1985", 9, false, 168, 4, "0M 7M 9m 5M", MAJOR),
    set("Never Give Up", Pops, "1987", 1, false, 113, 2, "5maj7/8 7M/8 4m7/8 9m7/8", MAJOR),
    set("Careless Talk", Pops, "1984", 2, true, 77, 4, "0m7 5m7 8maj7 7m7", MINOR),
    set("Last Countdown", Pops, "1986", 6, true, 118, 4, "0m 8M 5m 10M", MINOR),
    set("Out of Breath", Pops, "1986", 8, false, 96, 4, "0M 4m 5M 7M", MAJOR),
    set("Saving It All", Pops, "1985", 9, false, 84, 4, "0maj7 9m7 2m7 7:9sus4", MAJOR),
    set("Got to Do With It", Pops, "1984", 11, false, 98, 2, "0M/8 7M/8 5M/8 7M/8", MAJOR),
    set("Everybody Rules", Pops, "1985", 2, false, 112, 4, "2m 4m 5M 7M", MAJOR),
    set("Christmas Gone", Pops, "1984", 2, false, 107, 8, "0M/32 9m/32 2m/32 7M/32", MAJOR),
    set("Just Calling", Pops, "1984", 1, false, 114, 8, "2m7 7M 0M/32 2m7 7M 9m/32", MAJOR),
    set("Leaves in Autumn", Styles, "Jazz", 7, true, 120, 8, "5m7 10:7 3maj7 8maj7 2m7b5 7:7 0m/32", BLUE),
    set(
        "Satin Gloves", Styles, "Jazz", 0, false, 120, 8,
        "2m7/8 7:7/8 2m7/8 7:7/8 4m7/8 9:7/8 4m7/8 9:7/8 9m7/8 2:7/8 8m7/8 1:7/8 0maj7/32", JAZZ,
    ),
    set(
        "Giant Strides", Styles, "Jazz", 3, false, 140, 8,
        "8maj7/8 11:7/8 4maj7/8 7:7/8 0maj7 6m7/8 11:7/8 4maj7/8 7:7/8 0maj7/8 3:7/8 8maj7/32", JAZZ,
    ),
    set("Girl on the Beach", Styles, "Bossa nova", 5, false, 126, 8, "0maj7/32 2:9/32 2m7 1:7 0maj7 1:7", JAZZ),
    set("Twelve Bars", Styles, "Blues", 9, false, 110, 12, "0:7/64 5:7/32 0:7/32 7:7 5:7 0:7 7:7", JAZZ),
    set("Beside Me", Styles, "Soul", 9, false, 118, 8, "0M/32 9m/32 5M 7M 0M/32", MAJOR),
    set("Only Us Two", Styles, "Soul", 5, true, 96, 4, "8maj7 7:7 0m7 10m7/8 3:7/8", BLUE),
    set("Road Trip", Styles, "R and B", 9, true, 86, 2, "0m/8 10M/8 8M/8 7:7/8", MINOR),
    set("Still Surviving", Styles, "Disco", 9, true, 117, 8, "0m7 5m7 10:7 3maj7 8maj7 2m7b5 7sus4 7M", BLUE),
    set("Listen How It Goes", Styles, "Latin", 9, true, 126, 4, "0m7/8 5:9/24 0m7/8 5:9/24", BLUE),
    set("California Motel", Styles, "Rock", 11, true, 147, 8, "0m 7:7 10M 5M 8M 3M 5m 7:7", MINOR),
    set("Creeping", Styles, "Indie rock", 7, false, 92, 4, "0M 4M 5M 5m", MAJOR),
    set("Lucky Night", Styles, "House", 11, true, 116, 4, "0m7 3M 7m7 5M", MINOR),
    set("Canon", Styles, "Baroque", 2, false, 60, 4, "0M/8 7M/8 9m/8 4m/8 5M/8 0M/8 5M/8 7M/8", MAJOR),
];

impl Set {
    pub(super) fn line(&self) -> impl Iterator<Item = (u8, u8, u8)> {
        read(self.line)
    }

    pub(super) fn chords(&self) -> impl Iterator<Item = (u8, u8, u8)> {
        read(self.chords)
    }
}

fn read(text: &'static str) -> impl Iterator<Item = (u8, u8, u8)> {
    text.split(' ').filter_map(|word| {
        let (chord, len) = word.split_once('/').unwrap_or((word, "16"));
        // A kind that starts with a digit has a colon before it.
        let digits = chord.bytes().take_while(u8::is_ascii_digit).count();
        let (root, kind) = chord.split_at(digits);
        Some((root.parse().ok()?, find_kind(kind.trim_start_matches(':'))?, len.parse().ok()?))
    })
}
