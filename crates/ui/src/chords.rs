//! The page of the chord sequencer.

use std::sync::atomic::Ordering::Relaxed;

use sixide_core::{
    Command,
    engine::chords::{
        Pad, Song,
        sets::{Group, SETS},
        song::{BAR, BARS, PADS, PARTS, Part},
        theory::spell,
    },
    params::index::{ARP, CHORDS, arp, chords as k},
};
use egui::{Align2, CursorIcon, Id, Key, Pos2, Rect, Sense, pos2, vec2};

use crate::{
    Gui,
    panel::{EDGE, INNER, TOP},
    theme::*,
    widgets::Cx,
};

/// Lengths for new chords, in sixteenths.
const LENGTHS: [(u8, &str); 4] = [(16, "1 bar"), (8, "1/2"), (4, "1/4"), (2, "1/8")];
/// Steps to go back.
const HISTORY: usize = 60;

/// What the page remembers while it is open.
pub struct View {
    pub sets_open: bool,
    /// The pad chosen last.
    pad: usize,
    /// The chord of the line that is being changed.
    block: Option<usize>,
    /// Length of new chords.
    length: u8,
    /// The pad the mouse holds down.
    pressed: Option<u8>,
    /// Earlier songs, with their key and tempo.
    history: Vec<(Song, f32, f32)>,
    /// Where a block was when the mouse took hold of it, and whether by its end.
    grip: Option<(f32, i32, i32, bool)>,
}

impl Default for View {
    fn default() -> Self {
        Self { sets_open: false, pad: 0, block: None, length: BAR, pressed: None, history: Vec::new(), grip: None }
    }
}

impl Gui {
    fn key_and_mode(&self, song: &Song) -> (u8, bool) {
        (self.shared.value(CHORDS + k::KEY) as u8, song.minor)
    }

    fn part(&self) -> usize {
        self.shared.value(CHORDS + k::PART) as usize % PARTS
    }

    /// Keeps the song as it is, for Undo.
    fn remember(&mut self) {
        let now = (self.shared.song(), self.shared.value(CHORDS + k::KEY), self.shared.value(ARP + arp::TEMPO));
        if self.chords.history.last() != Some(&now) {
            if self.chords.history.len() == HISTORY {
                self.chords.history.remove(0);
            }
            self.chords.history.push(now);
        }
    }

    fn undo(&mut self) {
        if let Some((song, key, tempo)) = self.chords.history.pop() {
            self.shared.set_song(&song);
            self.shared.set_once(CHORDS + k::KEY, key);
            self.shared.set_once(ARP + arp::TEMPO, tempo);
            self.chords.block = None;
        }
    }

    fn change_part(&mut self, change: impl FnOnce(&mut Part)) {
        self.remember();
        let mut song = self.shared.song();
        change(&mut song.parts[self.part()]);
        self.shared.set_song(&song);
    }

    fn load_set(&mut self, i: usize) {
        self.remember();
        let set = &SETS[i];
        let song = Song::from_set(i);
        self.shared.set_song(&song);
        self.shared.set_once(CHORDS + k::KEY, set.key as f32);
        self.shared.set_once(CHORDS + k::PART, 0.0);
        self.shared.set_once(ARP + arp::TEMPO, set.tempo as f32);
        self.chords.pad = song.parts[0].blocks().first().map_or(0, |b| b.pad as usize);
        self.chords.block = None;
        self.chords.sets_open = false;
    }

    /// Starts the line from the top, or stops it. Play switches the chords on if they are off.
    pub(crate) fn play_or_stop(&mut self) {
        let play = !self.shared.playing.load(Relaxed);
        if play && !self.shared.is_on(CHORDS + k::ON) {
            self.shared.set_once(CHORDS + k::ON, 1.0);
        }
        self.shared.playing.store(play, Relaxed);
    }

    /// Beside the tempo, on every page of the desktop app.
    pub(crate) fn play_button(&mut self, cx: &mut Cx, r: Rect) {
        let c = cx.c.clone();
        let on = self.shared.playing.load(Relaxed) && self.shared.is_on(CHORDS + k::ON);
        let label = if on { "Stop" } else { "Play" };
        let resp = cx.ui.interact(r, Id::unique("play"), cx.clicks());
        let color = if on { CREAM } else { ORANGE };
        c.fill(r, 5.0, if cx.live && resp.hovered() { mix(color, egui::Color32::WHITE, 0.35) } else { color });
        let words = c.width_of(label, 16.0, true);
        let at = pos2(r.center().x - (words + 17.0 * c.s) / 2.0 + 6.0 * c.s, r.center().y);
        if on {
            c.fill(square(at, 11.0 * c.s), 1.0, DARK_INK);
        } else {
            let corner = |x: f32, y: f32| at + vec2(x, y) * c.s;
            let shape = vec![corner(-5.0, -6.5), corner(6.5, 0.0), corner(-5.0, 6.5)];
            c.p.add(egui::Shape::convex_polygon(shape, DARK_INK, egui::Stroke::NONE));
        }
        c.text(at + vec2(11.0 * c.s, 0.0), Align2::LEFT_CENTER, 16.0, true, DARK_INK, label);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        if resp.on_hover_text("Plays the line of chords. The space bar does the same.").clicked() {
            self.shared.playing.store(false, Relaxed);
            if !on {
                self.play_or_stop();
            }
        }
    }

    pub(crate) fn chords(&mut self, cx: &mut Cx) {
        let song = self.shared.song();
        // While the line plays, the chord that sounds is the chosen one.
        let playing = self.shared.meters.chord_place.load(Relaxed) != usize::MAX;
        let sounding = self.shared.meters.chord_pad.load(Relaxed) as usize;
        let chosen = if playing && sounding < PADS { sounding } else { self.chords.pad.min(PADS - 1) };
        cx.c.section(cx.c.rect(EDGE, TOP, INNER, 294.0), RED, "CHORDS", "to choose from");
        self.chord_choice(cx, &song, chosen);
        if self.chords.sets_open {
            self.chord_sets(cx, &song);
        } else {
            self.chord_pads(cx, &song, chosen);
        }
        self.chord_line(cx, &song);
        self.chord_playing(cx);
        self.chord_way(cx);

        let typing = cx.ui.ctx().egui_wants_keyboard_input();
        if cx.live && !typing {
            let pressed = |key| cx.ui.input(|i| i.key_pressed(key) && !i.modifiers.any());
            if pressed(Key::Delete) || pressed(Key::Backspace) {
                self.remove_block();
            }
            if self.standalone && cx.ui.input(|i| i.key_pressed(Key::Z) && i.modifiers.command) {
                self.undo();
            }
        }
        // The mouse can come up anywhere.
        if let Some(pad) = self.chords.pressed
            && !cx.ui.input(|i| i.pointer.primary_down())
        {
            self.shared.push(Command::Pad(pad, false));
            self.chords.pressed = None;
        }
    }

    fn remove_block(&mut self) {
        if let Some(i) = self.chords.block.take() {
            self.change_part(|p| p.remove(i));
        }
    }

    fn press(&mut self, pad: usize) {
        self.shared.push(Command::Pad(pad as u8, true));
        self.chords.pressed = Some(pad as u8);
    }

    /// The set, the key and the chosen chord, on the left.
    fn chord_choice(&mut self, cx: &mut Cx, song: &Song, chosen: usize) {
        let c = cx.c.clone();
        let (x, y, w) = (EDGE + 16.0, TOP, 224.0);
        for (n, label) in ["‹", "›"].iter().enumerate() {
            if cx.button(c.rect(x + n as f32 * (w - 34.0), y + 38.0, 34.0, 38.0), label, TURQUOISE, 22.0).clicked() {
                let all = SETS.len();
                self.load_set((song.set as usize + if n == 0 { all - 1 } else { 1 }) % all);
            }
        }
        // The name opens the list of all sets.
        let r = c.rect(x + 39.0, y + 38.0, w - 78.0, 38.0);
        let sense = if cx.live { Sense::click() } else { Sense::hover() };
        let resp = cx.ui.interact(r, Id::unique("chord set"), sense);
        c.fill(r, 5.0, if cx.live && resp.hovered() { PLATE_EDGE } else { GROOVE });
        let name = SETS[song.set as usize % SETS.len()].name;
        c.text(r.center(), Align2::CENTER_CENTER, 15.0, true, INK, name);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Chord set {name}. Show all sets.")));
        if resp.on_hover_text("Click to see all the sets.").clicked() {
            self.chords.sets_open = !self.chords.sets_open;
        }

        let (key, minor) = self.key_and_mode(song);
        c.text(c.pos(x, y + 105.0), Align2::LEFT_CENTER, 14.5, false, SOFT, "Key");
        for (n, label) in ["−", "+"].iter().enumerate() {
            if cx.button(c.rect(x + 42.0 + n as f32 * (w - 76.0), y + 86.0, 34.0, 38.0), label, TURQUOISE, 20.0).clicked() {
                self.shared.set_once(CHORDS + k::KEY, ((key + if n == 0 { 11 } else { 1 }) % 12) as f32);
            }
        }
        let text = format!("{} {}", spell(key, key, minor), if minor { "minor" } else { "major" });
        c.text(c.pos(x + 42.0 + (w - 42.0) / 2.0, y + 105.0), Align2::CENTER_CENTER, 18.0, true, INK, text);

        // The chosen chord and its notes.
        let pad = song.pads[chosen];
        let r = c.rect(x, y + 136.0, w, 74.0);
        c.fill(r, 6.0, GROOVE);
        c.text(r.left_top() + vec2(12.0, 23.0) * c.s, Align2::LEFT_CENTER, 22.0, true, INK, pad.name(key, minor));
        let mut names: Vec<&str> = Vec::new();
        for n in pad.notes(key).as_slice() {
            let name = spell(*n, key, minor);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        c.text(r.left_top() + vec2(12.0, 52.0) * c.s, Align2::LEFT_CENTER, 16.0, false, INK, names.join("  "));

        let turn = cx.button(c.rect(x, y + 222.0, 108.0, 34.0), "Turn over", TURQUOISE, 14.5);
        if turn.on_hover_text("Moves the lowest note above the bass up an octave.").clicked() {
            self.remember();
            let mut song = *song;
            let upper = pad.notes(key).as_slice().len().saturating_sub(1).max(1) as u8;
            song.pads[chosen].turn = (pad.turn + 1) % upper;
            self.shared.set_song(&song);
            self.shared.push(Command::Pad(chosen as u8, true));
            self.chords.pressed = Some(chosen as u8);
        }
        let mine = cx.button(c.rect(x + 116.0, y + 222.0, 108.0, 34.0), "Use my keys", ORANGE, 14.5);
        let down = self.keys_down();
        if mine.on_hover_text("Hold a chord on your keyboard and click here. It takes the place of the chosen one.").clicked()
            && down.len() > 1
        {
            self.remember();
            let mut song = *song;
            song.pads[chosen] = Pad::from_notes(&down[..down.len().min(8)], key);
            self.shared.set_song(&song);
        }
        let hint = if down.len() > 1 {
            let notes: Vec<&str> = down.iter().map(|n| spell(*n, key, minor)).collect();
            format!("You hold  {}", notes.join(" "))
        } else {
            "Hold keys first, then click Use my keys".into()
        };
        c.text(c.pos(x, y + 275.0), Align2::LEFT_CENTER, 12.0, false, SOFT, hint);
    }

    /// The keys that are held, lowest first.
    fn keys_down(&self) -> Vec<u8> {
        let bits = self.shared.meters.keys.iter().enumerate();
        let all = bits.fold(0u128, |all, (i, p)| all | (p.load(Relaxed) as u128) << (32 * i));
        (0..128).filter(|n| all >> n & 1 != 0).collect()
    }

    /// All the sets, in three groups.
    fn chord_sets(&mut self, cx: &mut Cx, song: &Song) {
        let c = cx.c.clone();
        let (left, y) = (EDGE + 258.0, TOP);
        let (cell, gap) = (140.0, 6.0);
        let mut x = left;
        for (group, columns) in Group::ALL.into_iter().zip([1, 2, 3]) {
            c.text(c.pos(x + 2.0, y + 14.0), Align2::LEFT_CENTER, 14.0, true, egui::Color32::WHITE, group.name());
            for (n, (i, set)) in SETS.iter().enumerate().filter(|(_, s)| s.group == group).enumerate() {
                let at = (x + (n % columns) as f32 * (cell + gap), y + 37.0 + (n / columns) as f32 * 50.0);
                let r = c.rect(at.0, at.1, cell, 44.0);
                let here = i == song.set as usize;
                let sense = if cx.live { Sense::click() } else { Sense::hover() };
                let resp = cx.ui.interact(r, Id::unique(("chord set", i)), sense);
                let color = if here { INK } else { TURQUOISE };
                c.key(r, color, cx.live && resp.hovered(), resp.is_pointer_button_down_on());
                c.text(r.left_top() + vec2(9.0, 15.0) * c.s, Align2::LEFT_CENTER, 14.0, true, DARK_INK, set.name);
                c.text(r.left_top() + vec2(9.0, 32.0) * c.s, Align2::LEFT_CENTER, 12.0, false, DARK_INK, set.about);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{}, {}", set.name, set.about)));
                if resp.clicked() {
                    self.load_set(i);
                }
            }
            x += columns as f32 * (cell + gap) + 6.0;
        }
    }

    /// The 16 pads. The better a chord follows the chosen one, the brighter it is.
    fn chord_pads(&mut self, cx: &mut Cx, song: &Song, chosen: usize) {
        let c = cx.c.clone();
        let (left, y) = (EDGE + 258.0, TOP);
        let hint = match self.chords.block {
            Some(_) => "Click a chord to put it in the place that is marked on the line.",
            None => "Click a chord to hear it. The brighter it is, the more naturally it follows the chosen one.",
        };
        c.text(c.pos(left + 2.0, y + 14.5), Align2::LEFT_CENTER, 13.0, false, egui::Color32::WHITE, hint);
        let (key, minor) = self.key_and_mode(song);
        let next = song.next(chosen, key);
        let sounding = self.shared.meters.chord_pad.load(Relaxed) as usize;
        let (w, h, gap) = (104.2, 120.0, 8.0);
        for (i, pad) in song.pads.iter().enumerate() {
            let r = c.rect(left + (i % 8) as f32 * (w + gap), y + 37.0 + (i / 8) as f32 * (h + gap), w, h);
            let sense = if cx.live { Sense::click_and_drag() } else { Sense::hover() };
            let resp = cx.ui.interact(r, Id::unique(("chord pad", i)), sense);
            let light = [0.0, 0.2, 0.62, 1.0][next[i] as usize];
            let (mut color, mut ink) = (mix(mix(GROOVE, TURQUOISE, 0.22), TURQUOISE, light), if light > 0.5 { DARK_INK } else { INK });
            if i == chosen {
                (color, ink) = (INK, DARK_INK);
            }
            if cx.live && resp.hovered() {
                color = mix(color, INK, 0.18);
            }
            c.fill(r, 9.0, color);
            if i == chosen || i == sounding {
                c.outline(r, 9.0, 3.0, ORANGE);
            }
            let name = pad.name(key, minor);
            let role = pad.role(key, minor).name();
            c.text(r.left_top() + vec2(11.0, 18.0) * c.s, Align2::LEFT_CENTER, 13.0, false, ink, i + 1);
            c.text(r.right_top() + vec2(-11.0, 18.0) * c.s, Align2::RIGHT_CENTER, 13.0, false, ink, role);
            let size = if name.chars().count() > 6 { 17.5 } else { 20.0 };
            c.text(r.left_top() + vec2(11.0, 52.0) * c.s, Align2::LEFT_CENTER, size, true, ink, &name);
            // Its notes from low to high, as on a keyboard.
            for n in pad.notes(key).as_slice() {
                let x = r.left() + (13.0 + (*n as f32 - 36.0).clamp(0.0, 50.0) / 50.0 * 80.0) * c.s;
                c.p.line_segment(
                    [pos2(x, r.bottom() - 36.0 * c.s), pos2(x, r.bottom() - 13.0 * c.s)],
                    egui::Stroke::new(3.6 * c.s, ink),
                );
            }
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Chord {}: {name}, {role}", i + 1)));
            if cx.live && resp.is_pointer_button_down_on() && self.chords.pressed.is_none() && cx.ui.input(|i| i.pointer.primary_pressed()) {
                self.press(i);
                self.chords.pad = i;
                let length = self.chords.length;
                match self.chords.block {
                    Some(b) => self.change_part(|p| p.set_pad(b, i as u8)),
                    None if song.parts[self.part()].blocks().last().map_or(0, |b| b.end()) + length <= song.parts[self.part()].len() => {
                        self.change_part(|p| {
                            p.append(length, i as u8);
                        });
                    }
                    None => {}
                }
            }
        }
    }

    /// The line of chords, its eight parts and its tools.
    fn chord_line(&mut self, cx: &mut Cx, song: &Song) {
        let c = cx.c.clone();
        let (x, y) = (EDGE, TOP + 302.0);
        let r = c.rect(x, y, INNER, 176.0);
        c.plate(r);
        c.strip(r, 50.0, INK);
        c.text(c.pos(x + 12.0, y + 25.0), Align2::LEFT_CENTER, 17.0, true, DARK_INK, "SONG LINE");
        let here = self.part();
        let part = song.parts[here];
        for (i, other) in song.parts.iter().enumerate() {
            let name = ["A", "B", "C", "D", "E", "F", "G", "H"][i];
            let r = c.rect(x + 112.0 + i as f32 * 39.0, y + 7.0, 36.0, 36.0);
            // A part with chords in it is brighter than an empty one.
            let color = if i == here { ORANGE } else if other.is_empty() { mix(INK, TURQUOISE, 0.45) } else { TURQUOISE };
            if cx.button(r, name, color, 16.0).clicked() {
                self.shared.set_once(CHORDS + k::PART, i as f32);
                self.chords.block = None;
            }
        }

        let mut left = x + 440.0;
        let label = if self.chords.block.is_some() { "This chord lasts" } else { "New chords last" };
        c.text(c.pos(left, y + 25.0), Align2::LEFT_CENTER, 14.0, false, DARK_INK, label);
        left += 112.0;
        c.fill(c.rect(left, y + 7.0, 200.0, 36.0), 5.0, GROOVE);
        let marked = self.chords.block.and_then(|i| part.blocks().get(i).copied());
        for (i, (len, name)) in LENGTHS.into_iter().enumerate() {
            let on = marked.map_or(self.chords.length, |b| b.len) == len;
            if cx.pick(c.rect(left + i as f32 * 50.0, y + 7.0, 50.0, 36.0), ("length", i), on, name, 14.0) {
                match (self.chords.block, marked) {
                    (Some(i), Some(b)) => self.change_part(|p| p.reshape(i, b.start as i32, len as i32)),
                    _ => self.chords.length = len,
                }
            }
        }
        left += 214.0;
        c.text(c.pos(left, y + 25.0), Align2::LEFT_CENTER, 14.0, false, DARK_INK, "Bars");
        left += 38.0;
        c.fill(c.rect(left, y + 7.0, 152.0, 36.0), 5.0, GROOVE);
        for (i, bars) in BARS.into_iter().enumerate() {
            let r = c.rect(left + i as f32 * 38.0, y + 7.0, 38.0, 36.0);
            if cx.pick(r, ("bars", i), part.bars == bars, &bars.to_string(), 14.0) {
                self.change_part(|p| p.bars = bars);
            }
        }
        left += 162.0;
        let (word, color) = if self.chords.block.is_some() { ("Remove", ORANGE) } else { ("Clear", ORANGE) };
        if cx.button(c.rect(left, y + 8.0, 74.0, 34.0), word, color, 14.5).clicked() {
            match self.chords.block {
                Some(_) => self.remove_block(),
                None if !part.is_empty() => self.change_part(Part::clear),
                None => {}
            }
        }
        let faded = self.chords.history.is_empty();
        let color = if faded { mix(INK, ORANGE, 0.35) } else { ORANGE };
        if cx.button(c.rect(left + 82.0, y + 8.0, 64.0, 34.0), "Undo", color, 14.5).clicked() {
            self.undo();
        }

        let area = c.rect(x + 16.0, y + 59.0, INNER - 32.0, 108.0);
        c.fill(area, 6.0, GROOVE);
        let step = area.width() / part.len() as f32;
        for beat in 1..part.bars as usize * 4 {
            let at = area.left() + step * 4.0 * beat as f32;
            let color = if beat % 4 == 0 { LINE } else { mix(GROOVE, PLATE, 1.0) };
            c.p.vline(at, area.y_range(), egui::Stroke::new(c.s, color));
        }
        self.chord_blocks(cx, song, &part, area, step);

        let place = self.shared.meters.chord_place.load(Relaxed);
        if place != usize::MAX {
            let at = area.left() + step * place as f32 / 256.0;
            c.p.vline(at, area.y_range(), egui::Stroke::new(3.0 * c.s, INK));
            // It glides, so it needs drawing more often than the notes change.
            cx.ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }
        if part.is_empty() {
            let text = "This part is empty. Click chords above to fill it.";
            c.text(area.center(), Align2::CENTER_CENTER, 15.0, false, SOFT, text);
        }
    }

    fn chord_blocks(&mut self, cx: &mut Cx, song: &Song, part: &Part, area: Rect, step: f32) {
        let c = cx.c.clone();
        let (key, minor) = self.key_and_mode(song);
        let voices = song.voices(self.part(), key, self.shared.is_on(CHORDS + k::SMOOTH));
        let place = self.shared.meters.chord_place.load(Relaxed);
        for (i, b) in part.blocks().iter().enumerate().filter(|(_, b)| b.start < part.len()) {
            let r = Rect::from_min_max(
                pos2(area.left() + step * b.start as f32, area.top() + 7.0 * c.s),
                pos2(area.left() + step * b.end().min(part.len()) as f32, area.bottom() - 7.0 * c.s),
            )
            .shrink2(vec2(2.0 * c.s, 0.0));
            let sense = if cx.live { Sense::click_and_drag() } else { Sense::hover() };
            let resp = cx.ui.interact(r, Id::unique(("chord block", i)), sense);
            let pointer = resp.interact_pointer_pos().or(resp.hover_pos());
            let at_end = |p: Pos2| p.x > r.right() - (10.0 * c.s).min(r.width() / 3.0);
            if resp.drag_started()
                && let Some(p) = cx.ui.input(|i| i.pointer.press_origin())
            {
                self.remember();
                self.chords.block = Some(i);
                self.chords.grip = Some((p.x, b.start as i32, b.len as i32, at_end(p)));
            }
            if resp.dragged()
                && let (Some((from, start, len, end)), Some(p)) = (self.chords.grip, pointer)
            {
                // To the nearest eighth.
                let by = ((p.x - from) / step / 2.0).round() as i32 * 2;
                let mut song = self.shared.song();
                let line = &mut song.parts[self.part()];
                if end {
                    line.reshape(i, start, (len + by).max(2));
                } else {
                    line.reshape(i, start + by, len);
                }
                if song.parts != self.shared.song().parts {
                    self.shared.set_song(&song);
                }
            }
            if resp.clicked() {
                if self.chords.block == Some(i) {
                    self.chords.block = None;
                } else {
                    self.chords.block = Some(i);
                    self.chords.pad = b.pad as usize;
                }
            }
            if cx.live && resp.is_pointer_button_down_on() && cx.ui.input(|i| i.pointer.primary_pressed()) && place == usize::MAX {
                self.press(b.pad as usize);
            }
            if cx.live && resp.hovered() && pointer.is_some_and(at_end) {
                cx.ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            }

            let now = place != usize::MAX && (b.start as usize * 256..b.end() as usize * 256).contains(&place);
            let marked = self.chords.block == Some(i);
            let color = if now { INK } else { TURQUOISE };
            c.fill(r, 7.0, if cx.live && resp.hovered() && !now { mix(color, INK, 0.2) } else { color });
            if marked || now {
                c.outline(r, 7.0, 3.0, ORANGE);
            }
            let name = song.pads[b.pad as usize % PADS].name(key, minor);
            // A name that is too wide for its block gets smaller letters.
            let room = r.width() / c.s - 14.0;
            let size = (room / (name.chars().count() as f32 * 0.58)).clamp(9.0, 19.0);
            c.text(r.left_top() + vec2(8.0, 19.0) * c.s, Align2::LEFT_CENTER, size, true, DARK_INK, &name);
            let clip = c.p.with_clip_rect(r);
            for n in voices[i].as_slice() {
                let y = r.bottom() - (8.0 + (*n as f32 - 36.0).clamp(0.0, 44.0) / 44.0 * 48.0) * c.s;
                clip.hline(r.left() + 8.0 * c.s..=r.right() - 8.0 * c.s, y, egui::Stroke::new(2.2 * c.s, DARK_INK));
            }
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, marked, format!("{name} in the line")));
        }
        if self.chords.grip.is_some() && !cx.ui.input(|i| i.pointer.primary_down()) {
            self.chords.grip = None;
        }
    }

    fn chord_playing(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        let (x, y) = (EDGE, TOP + 486.0);
        c.section(c.rect(x, y, 754.0, 108.0), INK, "PLAYING", "how each chord is played");
        for (n, (i, name)) in
            [(k::STRUM, "Strum"), (k::SPREAD, "Spread"), (k::LOUDNESS, "Loudness"), (k::HUMAN, "Human"), (k::OCTAVE, "Octave")]
                .iter()
                .enumerate()
        {
            cx.knob(x + 12.0 + n as f32 * 70.0, y + 33.0, CHORDS + i, name, egui::Color32::WHITE);
        }
        c.text(c.pos(x + 376.0, y + 45.0), Align2::LEFT_CENTER, 13.5, false, LABEL, "Lowest note");
        cx.words(c.rect(x + 376.0, y + 61.0, 362.0, 36.0), CHORDS + k::BASS);
        cx.slider_switch(x + 592.0, y + 33.0, CHORDS + k::SMOOTH, CREAM);
        c.text(c.pos(x + 644.0, y + 45.0), Align2::LEFT_CENTER, 14.0, false, INK, "Smooth joins");
    }

    /// Where the chords go, and what the keys do.
    fn chord_way(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        let (x, y, w) = (EDGE + 762.0, TOP + 486.0, INNER - 762.0);
        c.section(c.rect(x, y, w, 108.0), INK, "ROUTE", "where the chords go");
        let arp_on = self.shared.is_on(ARP + arp::ON);
        let on = self.shared.is_on(CHORDS + k::ON);
        let mut left = x + 16.0;
        for (n, (label, width, i, lit, color)) in [
            (if on { "Chords" } else { "Chords off" }, 96.0, Some(CHORDS + k::ON), on, CREAM),
            (if arp_on { "Arp" } else { "Arp off" }, 76.0, Some(ARP + arp::ON), arp_on, TURQUOISE),
            ("Sixide sound", 118.0, None, true, CREAM),
        ]
        .into_iter()
        .enumerate()
        {
            let r = c.rect(left, y + 35.0, width, 30.0);
            if n > 0 {
                let (a, b) = (c.pos(left - 24.0, y + 50.0), c.pos(left - 6.0, y + 50.0));
                c.line(&[a, b], 2.0, SOFT);
                c.line(&[b + vec2(-6.0, -5.0) * c.s, b, b + vec2(-6.0, 5.0) * c.s], 2.0, SOFT);
            }
            let sense = if cx.live && i.is_some() { Sense::click() } else { Sense::hover() };
            let resp = cx.ui.interact(r, Id::unique(("way", n)), sense);
            let fill = if lit { color } else { GROOVE };
            c.fill(r, 6.0, if i.is_some() && cx.live && resp.hovered() { mix(fill, INK, 0.2) } else { fill });
            c.text(r.center(), Align2::CENTER_CENTER, 14.5, true, if lit { DARK_INK } else { INK }, label);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, i.is_some(), lit, label));
            if let Some(i) = i.filter(|_| resp.clicked()) {
                self.shared.set_once(i, if lit { 0.0 } else { 1.0 });
                cx.touch(i);
            }
            left += width + 30.0;
        }
        cx.slider_switch(x + 16.0, y + 74.0, CHORDS + k::KEYS, CREAM);
        c.text(c.pos(x + 68.0, y + 86.0), Align2::LEFT_CENTER, 14.0, false, INK, "Keys play chords, from middle C up");
    }
}
