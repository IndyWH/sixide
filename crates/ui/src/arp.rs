//! The arp's page.

use std::sync::atomic::Ordering::Relaxed;

use sixide_core::{
    Command, arp,
    engine::arp::{
        Chord,
        pattern::{CELL, FORMULA_NOTES, FORMULAS, MAX_STEPS, PULSE_NOTES, SHAPES as SHAPE_NAMES, path, pulse_steps},
    },
    params::index::{ARP, arp as a},
};
use egui::{Align2, Id, Pos2, Rect, Sense, pos2, vec2};

use crate::{
    Gui,
    panel::{EDGE, INNER, TOP},
    theme::*,
    widgets::Cx,
};

/// Shown when no key is held: A minor 7.
const EXAMPLE: u128 = 1 << 57 | 1 << 60 | 1 << 64 | 1 << 67;

impl Gui {
    pub(crate) fn arp(&mut self, cx: &mut Cx) {
        self.arp_display(cx);
        self.arp_pulse(cx);
        self.arp_run(cx);
        self.arp_time(cx);
        self.arp_colour(cx);
    }

    /// The chord, the notes it turns into, and the 16 lights of the pulse.
    fn arp_display(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        let (x, y, h) = (EDGE, TOP, 290.0);
        let r = c.rect(x, y, INNER, h);
        c.plate(r);
        c.strip(r, 46.0, RED);
        let white = egui::Color32::WHITE;
        let held = arp::chord(&self.shared);
        let empty = held.notes().is_empty();
        let on = self.shared.is_on(ARP + a::ON);

        let line = y + 23.0;
        if empty {
            let hint = match (on, self.standalone) {
                (false, _) => "The arp is off. Its red light, on the tab, switches it on.",
                (true, true) => "Hold a chord. On the computer keyboard, try A, D and G together.",
                (true, false) => "Hold a chord, and it plays the notes one after the other.",
            };
            c.text(c.pos(x + 18.0, line), Align2::LEFT_CENTER, 15.5, false, white, hint);
        } else {
            let r = c.text(c.pos(x + 18.0, line), Align2::LEFT_CENTER, 14.5, false, white, "You hold");
            let names: Vec<&str> = held.notes().iter().map(|n| NAMES[(n % 12) as usize]).collect();
            let at = r.right_center() + vec2(14.0 * c.s, 0.0);
            let r = c.text(at, Align2::LEFT_CENTER, 20.0, true, white, names.join("  "));
            if self.shared.value(ARP + a::HOLD) > 0.0 {
                let at = r.right_center() + vec2(18.0, -15.0) * c.s;
                if cx.button(Rect::from_min_size(at, vec2(70.0, 30.0) * c.s), "Let go", ORANGE, 14.5).clicked() {
                    self.shared.push(Command::LetGo);
                }
            }
        }
        c.text(c.pos(x + INNER - 470.0, line), Align2::RIGHT_CENTER, 14.5, false, white, "When you let go");
        cx.words(c.rect(x + INNER - 460.0, y + 6.0, 442.0, 34.0), ARP + a::HOLD);

        let area = c.rect(x + 18.0, y + 56.0, INNER - 36.0, 186.0);
        c.fill(area, 5.0, GROOVE);
        let shown = if empty { Chord::from_bits(EXAMPLE) } else { held };
        let pattern = arp::pattern(&self.shared, &shown);
        let steps = pattern.steps();
        let w = area.width() / steps.len() as f32;
        let now = Some(self.shared.meters.arp_step.load(Relaxed)).filter(|s| *s < MAX_STEPS && on);
        let beat = if arp::settings(&self.shared).0.triplets { 3 } else { 4 };
        for i in 0..steps.len() {
            let col = Rect::from_min_size(pos2(area.left() + w * i as f32, area.top()), vec2(w - 1.0 * c.s, area.height()));
            if now == Some(i) {
                c.fill(col, 0.0, PLATE_EDGE);
            } else if i % beat == 0 {
                c.fill(col, 0.0, mix(GROOVE, PLATE, 0.45));
            }
        }
        let hits = || steps.iter().enumerate().flat_map(|(i, s)| [(i, s.pulse, ORANGE), (i, s.run, TURQUOISE)]);
        let notes = || hits().filter_map(|h| h.1).map(|h| h.note as f32).chain(shown.notes().iter().map(|n| *n as f32));
        let (low, high) = (notes().fold(f32::MAX, f32::min), notes().fold(f32::MIN, f32::max));
        let inner = area.shrink2(vec2(0.0, 18.0) * c.s);
        let dim = if empty || !on { 0.45 } else { 1.0 };
        // While a knob of one voice is turned the other voice fades, to show which notes the knob is for.
        let turned = |knobs: std::ops::RangeInclusive<usize>| {
            knobs.into_iter().any(|k| cx.ui.ctx().is_being_dragged(Id::unique(("knob", ARP + k))))
        };
        let (pulse_knob, run_knob) = (turned(a::PULSE_ON..=a::PULSE_OCTAVE), turned(a::RUN_ON..=a::RUN_OCTAVE));
        for (i, hit, voice) in hits() {
            let Some(h) = hit else { continue };
            // Notes that are not in the chord have the colour of the dial that brings them.
            let color = if h.extra { CREAM } else { voice };
            let faded = if voice == ORANGE { run_knob } else { pulse_knob };
            let dim = if faded { dim * 0.3 } else { dim };
            let part = w / h.repeats as f32;
            let y = inner.bottom() - (h.note as f32 - low) / (high - low).max(12.0) * inner.height();
            for r in 0..h.repeats {
                let left = area.left() + w * i as f32 + part * r as f32 + 2.5 * c.s;
                let right = (left + (part * h.len).min(w * 3.0) - 5.0 * c.s).max(left + 3.0 * c.s).min(area.right() - 2.0 * c.s);
                // Loud notes are taller.
                let tall = (3.0 + h.velocity as f32 / 127.0 * 4.0) * c.s;
                let bar = Rect::from_min_max(pos2(left, y - tall), pos2(right, y + tall));
                c.fill(bar, 3.0, if now == Some(i) && !empty && !faded { INK } else { mix(GROOVE, color, dim) });
            }
        }

        // One light for each of the 16 steps of the pulse. A click adds a beat or takes it away.
        let settings = arp::settings(&self.shared).0;
        let lit = pulse_steps(&settings);
        let gap = 5.0;
        let lw = (INNER - 36.0 - gap * (CELL - 1) as f32) / CELL as f32;
        for (i, on) in lit.iter().enumerate() {
            let r = c.rect(x + 18.0 + i as f32 * (lw + gap), y + 251.0, lw, 29.0);
            let sense = if cx.live { Sense::click() } else { Sense::hover() };
            let resp = cx.ui.interact(r, Id::unique(("beat", i)), sense);
            if resp.clicked() {
                self.shared.arp_flips.fetch_xor(1 << i, Relaxed);
                self.shared.rescan.store(true, Relaxed);
            }
            let color = if *on { ORANGE } else { mix(PANEL, PLATE_EDGE, if i % 4 == 0 { 0.8 } else { 0.25 }) };
            c.key(r, color, cx.live && resp.hovered(), resp.is_pointer_button_down_on());
            c.text(r.center(), Align2::CENTER_CENTER, 14.0, true, if *on { DARK_INK } else { SOFT }, i + 1);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, format!("Beat on step {}", i + 1)));
        }
    }

    fn arp_pulse(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        let (x, y) = (EDGE, TOP + 298.0);
        let r = c.rect(x, y, 530.0, 160.0);
        c.plate(r);
        c.strip(r, 32.0, ORANGE);
        cx.slider_switch(x + 14.0, y + 4.0, ARP + a::PULSE_ON, CREAM);
        c.title(c.pos(x + 68.0, y + 2.0), ORANGE, "PULSE", "steady notes that hold the beat");
        c.text(c.pos(x + 14.0, y + 48.0), Align2::LEFT_CENTER, 13.5, false, LABEL, "Which notes");
        for (n, name) in PULSE_NOTES.iter().enumerate() {
            let r = c.rect(x + 14.0 + (n % 2) as f32 * 76.0, y + 62.0 + (n / 2) as f32 * 31.0, 73.0, 28.0);
            c.fill(r, 5.0, GROOVE);
            cx.option(r, ARP + a::PULSE_NOTES, n, name, CREAM);
        }
        for (n, (i, name)) in [
            (a::BEATS, "Beats"),
            (a::TURN, "Turn"),
            (a::PULSE_LENGTH, "Length"),
            (a::PULSE_LOUDNESS, "Loudness"),
            (a::PULSE_OCTAVE, "Octave"),
        ]
        .iter()
        .enumerate()
        {
            cx.knob(x + 176.0 + n as f32 * 70.0, y + 59.0, ARP + i, name, ORANGE);
        }
    }

    fn arp_run(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        let (x, y, w) = (EDGE + 538.0, TOP + 298.0, INNER - 538.0);
        let r = c.rect(x, y, w, 160.0);
        c.plate(r);
        c.strip(r, 32.0, TURQUOISE);
        cx.slider_switch(x + 14.0, y + 4.0, ARP + a::RUN_ON, CREAM);
        let shape = self.shared.value(ARP + a::SHAPE) as usize - 1;
        let about = shape.checked_sub(FORMULAS).map_or("fills the gaps between the beats", |i| FORMULA_NOTES[i]);
        c.title(c.pos(x + 68.0, y + 2.0), TURQUOISE, "RUN", about);
        c.text(c.pos(x + w - 16.0, y + 16.0), Align2::RIGHT_CENTER, 16.0, true, DARK_INK, SHAPE_NAMES[shape]);

        cx.knob(x + 12.0, y + 59.0, ARP + a::SHAPE, "Shape", TURQUOISE);
        // The way the shape goes over six notes.
        let view = c.rect(x + 78.0, y + 46.0, 112.0, 64.0);
        c.fill(view, 5.0, GROOVE);
        let inner = view.shrink2(vec2(9.0, 10.0) * c.s);
        let points: Vec<Pos2> = path(shape, 6, self.shared.value(ARP + a::DICE) as u16)[..16]
            .iter()
            .enumerate()
            .map(|(i, p)| {
                pos2(inner.left() + inner.width() * i as f32 / 15.0, inner.bottom() - inner.height() * *p as f32 / 5.0)
            })
            .collect();
        c.line(&points, 1.8, TURQUOISE);
        points.iter().for_each(|p| {
            c.p.circle_filled(*p, 2.6 * c.s, INK);
        });
        for (n, label) in ["‹", "›"].iter().enumerate() {
            if cx.button(c.rect(x + 78.0 + n as f32 * 58.0, y + 119.0, 54.0, 28.0), label, TURQUOISE, 20.0).clicked() {
                let next = (shape + if n == 0 { SHAPE_NAMES.len() - 1 } else { 1 }) % SHAPE_NAMES.len();
                self.shared.set_once(ARP + a::SHAPE, next as f32 + 1.0);
                cx.touch(ARP + a::SHAPE);
            }
        }
        for (n, (i, name)) in [
            (a::DENSITY, "Density"),
            (a::SHIFT, "Shift"),
            (a::OCTAVES, "Octaves"),
            (a::RUN_LENGTH, "Length"),
            (a::RUN_LOUDNESS, "Loudness"),
            (a::RUN_OCTAVE, "Move"),
        ]
        .iter()
        .enumerate()
        {
            cx.knob(x + 202.0 + n as f32 * 69.0, y + 59.0, ARP + i, name, TURQUOISE);
        }
    }

    fn arp_time(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        let (x, y) = (EDGE, TOP + 466.0);
        c.section(c.rect(x, y, 744.0, 128.0), INK, "TIME", "when the notes come");
        c.text(c.pos(x + 14.0, y + 50.0), Align2::LEFT_CENTER, 13.5, false, LABEL, "Length of a step");
        cx.words(c.rect(x + 14.0, y + 66.0, 326.0, 36.0), ARP + a::RATE);
        c.text(c.pos(x + 356.0, y + 50.0), Align2::LEFT_CENTER, 13.5, false, LABEL, "New chord");
        cx.words(c.rect(x + 356.0, y + 66.0, 150.0, 36.0), ARP + a::START);
        for (n, (i, name)) in [(a::STEPS, "Steps"), (a::SWING, "Swing"), (a::HUMAN, "Human")].iter().enumerate() {
            cx.knob(x + 526.0 + n as f32 * 71.0, y + 42.0, ARP + i, name, egui::Color32::WHITE);
        }
    }

    fn arp_colour(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        let (x, y, w) = (EDGE + 752.0, TOP + 466.0, INNER - 752.0);
        c.section(c.rect(x, y, w, 128.0), INK, "COLOUR", "notes from the scale, repeats and leaps");
        for (n, (i, name)) in [(a::EXTRA, "Extra notes"), (a::REPEATS, "Repeats"), (a::LEAPS, "Leaps")].iter().enumerate() {
            cx.knob(x + 14.0 + n as f32 * 70.0, y + 42.0, ARP + i, name, egui::Color32::WHITE);
        }
        cx.slider_switch(x + 236.0, y + 42.0, ARP + a::ONLY_RUN, CREAM);
        c.text(c.pos(x + 288.0, y + 54.0), Align2::LEFT_CENTER, 14.0, false, INK, "Only in the run");
        if cx.button(c.rect(x + 236.0, y + 78.0, 158.0, 34.0), "Roll again", ORANGE, 15.5).clicked() {
            // Any other number will do; this one visits all 1000 before it comes back.
            let next = (self.shared.value(ARP + a::DICE) as u32 + 377) % 1000;
            self.shared.set_once(ARP + a::DICE, next as f32);
        }
    }
}

const NAMES: [&str; 12] = ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];
