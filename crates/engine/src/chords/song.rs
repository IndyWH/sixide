//! The chords and the line, as one block of plain data that is quick to copy to the audio thread.

use super::{
    sets::SETS,
    theory::{KINDS, Role, follows, recognise, role, spell},
};

pub const PADS: usize = 16;
pub const PARTS: usize = 8;
pub const MAX_BLOCKS: usize = 48;
/// Lengths and places are counted in sixteenths, 16 to a bar.
pub const BAR: u8 = 16;
pub const BARS: [u8; 4] = [2, 4, 8, 12];

/// A few notes, lowest first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    at: [u8; 10],
    len: u8,
}

impl Notes {
    pub fn new(notes: impl IntoIterator<Item = i32>) -> Self {
        let mut n = Self::default();
        for x in notes {
            let mut x = x;
            while x > 127 {
                x -= 12;
            }
            while x < 0 {
                x += 12;
            }
            if (n.len as usize) < n.at.len() && !n.contains(x as u8) {
                n.at[n.len as usize] = x as u8;
                n.len += 1;
            }
        }
        n.at[..n.len as usize].sort_unstable();
        n
    }

    pub fn contains(&self, note: u8) -> bool {
        self.as_slice().contains(&note)
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.at[..self.len as usize]
    }

    /// One bit for each of the twelve note names in it.
    pub fn classes(&self) -> u16 {
        self.as_slice().iter().fold(0, |s, n| s | 1 << (n % 12))
    }
}

/// One of the 16 chords. It is counted from the key note, so that it moves along with the key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pad {
    pub root: u8,
    pub kind: u8,
    /// How often the notes above the bass were turned over.
    pub turn: u8,
    /// Notes the user played in, less the key. If there are any, `root` and `kind` do not count.
    pub own: [i8; 8],
    pub own_len: u8,
}

impl Pad {
    pub fn new(root: u8, kind: u8) -> Self {
        Self { root, kind, ..Self::default() }
    }

    pub fn from_notes(notes: &[u8], key: u8) -> Self {
        let mut p = Self::default();
        for (own, n) in p.own.iter_mut().zip(notes) {
            *own = (*n as i32 - key as i32).clamp(-12, 127) as i8;
        }
        p.own_len = notes.len().min(8) as u8;
        p
    }

    pub fn notes(&self, key: u8) -> Notes {
        let mut n = if self.own_len > 0 {
            Notes::new(self.own[..self.own_len as usize].iter().map(|n| *n as i32 + key as i32))
        } else {
            // The bass stays between A flat and G, where it is deep but clear.
            let class = (self.root + key) as i32 % 12;
            let root = if class > 7 { 36 } else { 48 } + class;
            Notes::new(KINDS[self.kind as usize].notes.iter().map(|n| root + *n as i32))
        };
        for _ in 0..self.turn {
            let s = n.as_slice();
            if s.len() < 3 {
                break;
            }
            let up = s[1] as i32 + 12;
            n = Notes::new(s.iter().enumerate().filter(|(i, _)| *i != 1).map(|(_, n)| *n as i32).chain([up]));
        }
        n
    }

    /// The root, counted from the key note, and the kind. None for notes that have no name together.
    fn name_parts(&self, key: u8) -> Option<(u8, u8)> {
        if self.own_len == 0 {
            return Some((self.root % 12, self.kind));
        }
        recognise(self.notes(key).as_slice()).map(|(r, k)| ((r + 12 - key % 12) % 12, k))
    }

    pub fn name(&self, key: u8, minor: bool) -> String {
        match self.name_parts(key) {
            Some((root, kind)) => format!("{}{}", spell(root + key, key, minor), KINDS[kind as usize].label),
            None => {
                let low = self.notes(key).as_slice().first().map_or("", |n| spell(*n, key, minor));
                format!("{low} mix")
            }
        }
    }

    pub fn role(&self, key: u8, minor: bool) -> Role {
        self.name_parts(key).map_or(Role::Away, |(root, kind)| role(root, kind, minor))
    }
}

/// A chord on the line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub start: u8,
    pub len: u8,
    pub pad: u8,
}

impl Block {
    pub fn end(&self) -> u8 {
        self.start + self.len
    }
}

/// A line of chords. The blocks are in order and do not overlap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub bars: u8,
    list: [Block; MAX_BLOCKS],
    count: u8,
}

impl Default for Part {
    fn default() -> Self {
        Self { bars: 4, list: [Block::default(); MAX_BLOCKS], count: 0 }
    }
}

impl Part {
    /// The length in sixteenths.
    pub fn len(&self) -> u8 {
        self.bars.clamp(1, 12) * BAR
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Blocks beyond the last bar are kept, for when the part is made longer again.
    pub fn blocks(&self) -> &[Block] {
        &self.list[..self.count as usize]
    }

    /// The free room around a place, not counting block `but`.
    fn room(&self, at: u8, but: Option<usize>) -> Option<(u8, u8)> {
        let others = || self.blocks().iter().enumerate().filter(|(i, _)| Some(*i) != but).map(|(_, b)| b);
        if at >= self.len() || others().any(|b| (b.start..b.end()).contains(&at)) {
            return None;
        }
        let from = others().map(|b| b.end()).filter(|e| *e <= at).max().unwrap_or(0);
        let to = others().map(|b| b.start).filter(|s| *s > at).min().unwrap_or(self.len()).min(self.len());
        Some((from, to))
    }

    fn insert(&mut self, b: Block) -> bool {
        let n = self.count as usize;
        if n == MAX_BLOCKS || b.len == 0 {
            return false;
        }
        self.list[n] = b;
        self.count += 1;
        self.list[..=n].sort_unstable_by_key(|b| b.start);
        true
    }

    /// Puts a block at a free place, shortened if need be.
    pub fn put(&mut self, start: u8, len: u8, pad: u8) -> bool {
        let Some((_, to)) = self.room(start, None) else { return false };
        self.insert(Block { start, len: len.min(to - start), pad })
    }

    /// Puts a block after the last one, if the whole of it fits.
    pub fn append(&mut self, len: u8, pad: u8) -> bool {
        let start = self.blocks().iter().map(|b| b.end()).max().unwrap_or(0);
        start as u16 + len as u16 <= self.len() as u16 && self.put(start, len, pad)
    }

    pub fn remove(&mut self, i: usize) {
        if i < self.count as usize {
            self.list.copy_within(i + 1..self.count as usize, i);
            self.count -= 1;
            self.list[self.count as usize] = Block::default();
        }
    }

    pub fn clear(&mut self) {
        *self = Self { bars: self.bars, ..Self::default() };
    }

    pub fn set_pad(&mut self, i: usize, pad: u8) {
        if let Some(b) = self.list[..self.count as usize].get_mut(i) {
            b.pad = pad;
        }
    }

    /// Moves a block, or changes its length, as far as its neighbours allow. The order stays.
    pub fn reshape(&mut self, i: usize, start: i32, len: i32) {
        let Some(b) = self.blocks().get(i).copied() else { return };
        let Some((from, to)) = self.room(b.start, Some(i)) else { return };
        let (from, to) = (from as i32, to as i32);
        let len = len.clamp(1, to - from);
        let start = start.clamp(from, to - len);
        self.list[i] = Block { start: start as u8, len: len as u8, ..b };
    }
}

/// Everything the chord sequencer remembers beside its dials.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Song {
    /// The set the chords came from.
    pub set: u8,
    pub minor: bool,
    pub pads: [Pad; PADS],
    pub parts: [Part; PARTS],
}

impl Default for Song {
    fn default() -> Self {
        Self::from_set(0)
    }
}

impl Song {
    /// The chords of a set, with its progression in part A.
    pub fn from_set(i: usize) -> Self {
        let i = i.min(SETS.len() - 1);
        let set = &SETS[i];
        let mut song =
            Self { set: i as u8, minor: set.minor, pads: [Pad::default(); PADS], parts: [Part::default(); PARTS] };
        let mut n = 0;
        let mut pad = |root, kind| {
            let p = Pad::new(root, kind);
            let at = song.pads[..n].iter().position(|q| *q == p);
            at.or_else(|| {
                (n < PADS).then(|| {
                    song.pads[n] = p;
                    n += 1;
                    n - 1
                })
            })
        };
        if set.chords_first {
            set.chords().for_each(|(root, kind, _)| {
                pad(root, kind);
            });
        }
        let part = &mut song.parts[0];
        part.bars = set.bars;
        for (root, kind, len) in set.line() {
            if let Some(p) = pad(root, kind) {
                part.append(len, p as u8);
            }
        }
        set.chords().for_each(|(root, kind, _)| {
            pad(root, kind);
        });
        song
    }

    /// The notes of each block of a part. With `smooth`, each chord moves as little as it can from the
    /// one before.
    pub fn voices(&self, part: usize, key: u8, smooth: bool) -> [Notes; MAX_BLOCKS] {
        let mut all = [Notes::default(); MAX_BLOCKS];
        let mut last = None;
        for (out, b) in all.iter_mut().zip(self.parts[part.min(PARTS - 1)].blocks()) {
            let n = self.pads[b.pad as usize % PADS].notes(key);
            *out = if smooth { join(last, n) } else { n };
            last = Some(*out);
        }
        all
    }

    /// How well each chord follows chord `from`: 3 is best, 0 is least.
    pub fn next(&self, from: usize, key: u8) -> [u8; PADS] {
        let what = |i: usize| {
            let p = &self.pads[i];
            let n = p.notes(key);
            let root = p.name_parts(key).map_or(n.as_slice().first().copied().unwrap_or(0) % 12, |(r, _)| (r + key) % 12);
            (p.role(key, self.minor), root, n.classes())
        };
        let start = what(from);
        let score: [f32; PADS] =
            std::array::from_fn(|i| if what(i) == start { -1.0 } else { follows(start, what(i)) });
        std::array::from_fn(|i| {
            let better = (0..PADS).filter(|j| score[*j] > score[i] || (score[*j] == score[i] && *j < i)).count();
            [3, 2, 1, 0][better / 4]
        })
    }
}

/// Puts the upper notes of a chord where the fingers have the least way to go from the chord before.
/// The bass is free to leap.
pub fn join(last: Option<Notes>, chord: Notes) -> Notes {
    let c = chord.as_slice();
    let (Some(last), true) = (last, c.len() > 1) else { return chord };
    let from = &last.as_slice()[1.min(last.as_slice().len())..];
    if from.is_empty() {
        return chord;
    }
    let mut upper = [0u8; 4];
    let mut n = 0;
    for x in &c[1..] {
        if n < 4 && !upper[..n].contains(&(x % 12)) {
            upper[n] = x % 12;
            n += 1;
        }
    }
    let near = |x: i32, all: &mut dyn Iterator<Item = i32>| all.map(|y| (x - y).abs()).min().unwrap_or(0) as f32;
    let (mut best, mut cost) = (chord, f32::MAX);
    // Each note can be in one of three octaves, from C3 up to G5.
    for choice in 0..3usize.pow(n as u32) {
        let mut v = [0i32; 4];
        let mut k = choice;
        for (v, class) in v.iter_mut().zip(&upper[..n]) {
            *v = 48 + 12 * (k % 3) as i32 + *class as i32;
            k /= 3;
        }
        let v = &mut v[..n];
        v.sort_unstable();
        if v[n - 1] > 79 || v[0] <= c[0] as i32 {
            continue;
        }
        let mut c = v.iter().map(|x| near(*x, &mut from.iter().map(|y| *y as i32))).sum::<f32>();
        c += from.iter().map(|x| 0.5 * near(*x as i32, &mut v.iter().copied())).sum::<f32>();
        c += v.windows(2).filter(|w| w[1] - w[0] < 2).count() as f32 * 1.5;
        c += (v[n - 1] - v[0] - 16).max(0) as f32 * 0.6 + (52 - v[0]).max(0) as f32 * 1.5;
        if c < cost {
            cost = c;
            best = Notes::new([chord.as_slice()[0] as i32].into_iter().chain(v.iter().copied()));
        }
    }
    best
}

/// How a chord is laid out when it is played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bass {
    #[default]
    Written,
    /// One more root, an octave down.
    Deep,
    Without,
}

pub fn lay_out(chord: Notes, spread: u8, bass: Bass, octave: i8) -> Notes {
    let s = chord.as_slice();
    let (first, last) = (s.first().map_or(0, |n| *n as i32), s.len());
    let open = |i: usize| (spread >= 2 && last > 3 && i == 2) || (spread >= 3 && i == 1);
    let notes = s.iter().enumerate().map(|(i, n)| *n as i32 + if open(i) { 12 } else { 0 });
    let skip = (bass == Bass::Without && last > 1) as usize;
    let deep = (bass == Bass::Deep && last > 0).then_some(first - 12);
    Notes::new(deep.into_iter().chain(notes.skip(skip)).map(|n| n + 12 * octave as i32))
}
