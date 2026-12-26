//! The front panel. Its measures are those of the drawing, `panel.dc.html`.

use std::sync::atomic::Ordering::Relaxed;

use egui::{Align2, Color32, Id, Pos2, Rect, Shape, Stroke, pos2, vec2};
use sixide_core::{
    banks::place,
    engine::{Model, curves, filter},
    own,
    params::{ENV_WAYS, Kind, OCTAVES, VOICES, hpf_name, index as ix, params},
};

use crate::{
    Gui, Overlay, Page,
    theme::*,
    widgets::{Cx, Look, PLAIN, reading},
};

pub const WIDTH: f32 = 1200.0;
pub const HEIGHT: f32 = 890.0;
pub(crate) const EDGE: f32 = 18.0;
pub(crate) const INNER: f32 = WIDTH - 2.0 * EDGE;
/// Where a page begins, below the tabs.
pub(crate) const TOP: f32 = 132.0;
/// The second row of the synth's page, and the sounds.
const LOW: f32 = 474.0;
const BANK: f32 = 734.0;
/// Four rows of eight sounds are shown at a time.
pub(crate) const SHOWN: usize = 32;
pub(crate) const GROUPS: [&str; 4] = ["A 1–4", "A 5–8", "B 1–4", "B 5–8"];

const SMALL: Look = Look { size: 12.5, ..PLAIN };

impl Gui {
    pub(crate) fn panel(&mut self, cx: &mut Cx) {
        cx.c.p.rect_filled(cx.c.p.clip_rect(), 0.0, PANEL);
        self.header(cx);
        self.tabs(cx);
        match self.page {
            Page::Synth => {
                self.dco(cx);
                self.hpf(cx);
                self.vcf(cx);
                self.vca(cx);
                self.chorus(cx);
                self.lfo(cx);
                self.env(cx);
                self.playing(cx);
            }
            Page::Arp => self.arp(cx),
            Page::Chords => self.chords(cx),
        }
        self.bank(cx);
    }

    fn header(&mut self, cx: &mut Cx) {
        let y = 14.0;
        let c = cx.c.clone();
        c.text(c.pos(EDGE, y + 24.0), Align2::LEFT_CENTER, 34.0, true, INK, "Sixide");
        let tagline = Color32::from_rgb(0x9f, 0xd2, 0xcb);
        c.text(c.pos(EDGE, y + 53.0), Align2::LEFT_CENTER, 12.5, false, tagline, "six-voice analogue synth");

        // The red display: group, row and number of the sound.
        c.fill(c.rect(192.0, y, 112.0, 66.0), 5.0, GROOVE);
        for (i, ch) in place(self.shared.slot()).chars().enumerate() {
            c.digit(c.rect(202.0 + i as f32 * 32.0, y + 11.0, 28.0, 44.0), ch);
        }

        // The green one: the sound on top, what is being changed below.
        let lcd = c.rect(316.0, y, 296.0, 66.0);
        c.fill(lcd, 5.0, GROOVE);
        c.fill(lcd.shrink(4.0 * c.s), 2.0, LCD);
        let now = cx.ui.input(|i| i.time);
        c.lcd(c.pos(330.0, y + 19.0), Align2::LEFT_CENTER, 29.0, self.shared.name());
        if self.edited(now) {
            c.lcd(c.pos(601.0, y + 20.0), Align2::RIGHT_CENTER, 20.0, "EDIT");
        }
        let (left, right) = (c.pos(330.0, y + 45.0), c.pos(601.0, y + 45.0));
        if let Some(i) = self.shared.learning() {
            c.lcd(left, Align2::LEFT_CENTER, 22.0, format!("Move a knob: {}", params()[i].name));
        } else if let Some((i, _)) = cx.touched.filter(|(_, t)| now - t < 2.5) {
            // “Arp on” would read “Arp on: On”.
            c.lcd(left, Align2::LEFT_CENTER, 22.0, params()[i].name.trim_end_matches(" on"));
            c.lcd(right, Align2::RIGHT_CENTER, 22.0, reading(&self.shared, i));
        } else {
            let (synth, group) = (self.synth_name(), if self.shared.slot() < 64 { "A" } else { "B" });
            c.lcd(left, Align2::LEFT_CENTER, 22.0, format!("{synth} sounds, group {group}"));
        }

        for (label, x, w, color, size, what) in [
            ("‹", 624.0, 40.0, TURQUOISE, 24.0, 0),
            ("›", 676.0, 40.0, TURQUOISE, 24.0, 1),
            ("Sounds", 728.0, 74.0, TURQUOISE, 15.0, 2),
            ("Save", 814.0, 58.0, ORANGE, 15.0, 3),
            ("Settings", 884.0, 80.0, CREAM, 15.0, 4),
        ] {
            if cx.button(c.rect(x, y + 11.0, w, 44.0), label, color, size).clicked() {
                match what {
                    0 => self.step_sound(-1),
                    1 => self.step_sound(1),
                    2 => self.open_sounds(),
                    3 => self.open_save(),
                    _ => self.overlay = Overlay::Settings,
                }
            }
        }

        // The level, in steps of 3 dB.
        let vu = f32::from_bits(self.shared.meters.vu.load(Relaxed));
        let db = 20.0 * vu.max(1e-5).log10();
        let notes = self.shared.meters.voices.load(Relaxed);
        let (left, right) = (976.0, WIDTH - EDGE);
        c.text(c.pos(left, y + 19.0), Align2::LEFT_CENTER, 13.0, false, SOFT, "Level");
        let text = if notes == 1 { "1 note".into() } else { format!("{notes} notes") };
        c.text(c.pos(right, y + 19.0), Align2::RIGHT_CENTER, 13.0, false, SOFT, text);
        let w = (right - left - 26.0) / 14.0;
        for i in 0..14 {
            let on = db > -39.0 + i as f32 * 3.0;
            // The last one lights at full level, where the volume should go down.
            let color = [TURQUOISE, ORANGE, LED][(i > 9) as usize + (i > 12) as usize];
            let r = c.rect(left + i as f32 * (w + 2.0), y + 33.0, w, 22.0);
            c.fill(r, 1.0, if on { color } else { Color32::from_rgb(0x1a, 0x19, 0x17) });
        }
    }

    /// The pages of the panel. The light on a tab is a button: it switches that part on and off.
    fn tabs(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        let y = 90.0;
        for (page, name, switch, x, w) in [
            (Page::Synth, "Synth", None, 18.0, 88.0),
            (Page::Arp, "Arp", Some(ix::ARP + ix::arp::ON), 113.0, 98.0),
            (Page::Chords, "Chords", Some(ix::CHORDS + ix::chords::ON), 218.0, 127.0),
        ] {
            let here = self.page == page;
            // The open tab reaches down to the plate below it.
            let r = c.rect(x, y, w, if here { TOP - y } else { 38.0 });
            let resp = cx.ui.interact(r, Id::unique(("tab", name)), cx.clicks());
            if resp.clicked() {
                self.page = page;
            }
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, here, name));
            let hover = cx.live && resp.hovered();
            if here {
                c.fill_top(r, 5.0, 5.0, TURQUOISE);
            } else {
                c.fill(r, 5.0, if hover { PLATE_EDGE } else { PLATE });
            }
            let ink = if here { DARK_INK } else { INK };
            c.text(c.pos(x + 20.0, y + 19.5), Align2::LEFT_CENTER, 17.0, true, ink, name);
            if let Some(i) = switch {
                let at = c.pos(x + w - 24.0, y + 19.0);
                let on = self.shared.is_on(i);
                let resp = cx.ui.interact(square(at, 32.0 * c.s), Id::unique(("power", name)), cx.clicks());
                if resp.clicked() {
                    self.shared.set_once(i, if on { 0.0 } else { 1.0 });
                    cx.touch(i);
                }
                let is = if name == "Chords" { "are" } else { "is" };
                let label = format!("{name} {is} {}. Click to switch {}.", if on { "on" } else { "off" }, if on { "off" } else { "on" });
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, &label));
                c.p.circle_filled(at, 14.0 * c.s, if cx.live && resp.hovered() { PLATE_EDGE } else { GROOVE });
                if on {
                    c.p.circle_filled(at, 11.0 * c.s, DIGIT.gamma_multiply(0.27));
                }
                c.p.circle_filled(at, 7.0 * c.s, if on { DIGIT } else { LED_OFF });
                resp.on_hover_text(label);
            }
        }

        // Each synth has its own sounds, so this changes the bank below too.
        c.fill(c.rect(732.0, y, 223.0, 38.0), 5.0, GROOVE);
        c.text(c.pos(744.0, y + 19.0), Align2::LEFT_CENTER, 14.0, false, SOFT, "Sounds like the");
        for (model, name, x) in [(Model::J60, "60", 847.0), (Model::J106, "106", 901.0)] {
            let here = self.shared.model() == model;
            let look = Look { color: ORANGE, size: 15.0, tall: false };
            let resp = cx.light(c.rect(x, y + 4.0, 50.0, 30.0), ("model", name), here, name, look);
            if resp.clicked() && !here {
                self.shared.select(model, self.shared.slot_of(model));
            }
            let font = c.font(15.0, false);
            if !here {
                resp.context_menu(|ui| {
                    ui.style_mut().override_font_id = Some(font);
                    if ui.button(format!("Keep this sound and play it on the {name}")).clicked() {
                        self.shared.switch_model(model);
                        ui.close();
                    }
                });
                resp.on_hover_text(format!("The {name} and its 128 sounds. Right-click to take this sound along."));
            }
        }

        // The tempo: the music program's own if it gives one, else ours.
        let r = c.rect(1073.0, y, 109.0, 38.0);
        c.fill(r, 5.0, GROOVE);
        let theirs = self.shared.meters.tempo.load(Relaxed);
        if theirs > 0 {
            c.text(r.left_center() + vec2(10.0, 0.0) * c.s, Align2::LEFT_CENTER, 14.0, false, SOFT, "Tempo");
            let text = format!("{}", theirs as f32 / 100.0);
            c.text(r.right_center() - vec2(10.0, 0.0) * c.s, Align2::RIGHT_CENTER, 15.0, true, SOFT, text);
            cx.ui.interact(r, Id::unique("their tempo"), cx.clicks()).on_hover_text("Your music program sets the tempo.");
        } else {
            cx.number(r, ix::ARP + ix::arp::TEMPO, "Tempo");
            if self.standalone {
                self.play_button(cx, c.rect(962.0, y, 104.0, 38.0));
            }
        }
    }

    fn dco(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        // The open tab stands on its left corner.
        let r = c.rect(18.0, TOP, 392.0, 334.0);
        c.plate(r);
        c.fill_top(c.rect(18.0, TOP, 392.0, 28.0), 0.0, 5.0, RED);
        c.title(c.pos(30.0, TOP), RED, "DCO", "the wave");
        self.wave_picture(&c, c.rect(30.0, 168.0, 368.0, 84.0));

        for (n, (i, name)) in [(ix::PULSE_ON, "Pulse"), (ix::SAW_ON, "Saw"), (ix::SUB_ON, "Sub")].into_iter().enumerate() {
            cx.toggle(c.rect(30.0 + n as f32 * 67.0, 260.0, 62.0, 34.0), i, name, PLAIN);
        }
        for (n, name) in OCTAVES.iter().enumerate() {
            cx.choice(c.rect(250.0 + n as f32 * 51.0, 260.0, 46.0, 34.0), ix::OCTAVE, n, name, PLAIN);
        }
        for (n, (i, name)) in
            [(ix::WIDTH, "Width"), (ix::SUB, "Sub"), (ix::NOISE, "Noise"), (ix::VIBRATO, "Vibrato")].into_iter().enumerate()
        {
            cx.slider(64.5 + n as f32 * 69.0, 318.0, 116.0, i, name);
        }
        c.text(c.pos(306.0, 310.0), Align2::LEFT_CENTER, 12.5, false, LABEL, "Width moves by");
        for (n, name) in ["LFO", "Hand", "Env"].iter().enumerate() {
            cx.choice(c.rect(306.0, 322.0 + n as f32 * 37.0, 92.0, 33.0), ix::WIDTH_BY, n, name, SMALL);
        }
    }

    fn wave_picture(&self, c: &Canvas, r: Rect) {
        c.fill(r, 4.0, GROOVE);
        c.line(&[r.left_center(), r.right_center()], 1.0, Color32::from_rgb(0x45, 0x43, 0x3e));
        let v = |i: usize| self.shared.value(i);
        let on = |i: usize| self.shared.is_on(i);
        let model = self.shared.model();
        // Moved by the LFO or the envelope, the width goes from nothing to the slider: draw it half way.
        let width = if v(ix::WIDTH_BY) == 1.0 { v(ix::WIDTH) } else { v(ix::WIDTH) * 0.5 };
        let duty = 0.5 + 0.45 * width;
        let saw = if on(ix::SAW_ON) { 1.0 } else { 0.0 };
        let pulse = if on(ix::PULSE_ON) { 0.8 } else { 0.0 };
        let sub = if on(ix::SUB_ON) { curves::sub_level(v(ix::SUB), model) } else { 0.0 };
        let noise = curves::noise_level(v(ix::NOISE), model) * 0.6;
        let top = (saw + pulse + sub + noise).max(0.05);
        let points: Vec<Pos2> = (0..=736)
            .map(|k| {
                let x = k as f32 / 736.0;
                let q = (x * 4.0).fract();
                let sign = |high: bool| if high { 1.0 } else { -1.0 };
                let y = saw * (2.0 * q - 1.0)
                    + pulse * sign(q < duty)
                    + sub * sign((x * 2.0).fract() < 0.5)
                    + noise * (x * 9973.0).sin() * (x * 7919.0).cos();
                pos2(r.left() + x * r.width(), r.center().y - y / top * 34.0 * c.s)
            })
            .collect();
        c.line(&points, 2.2, TRACE);
    }

    fn hpf(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        c.section(c.rect(418.0, TOP, 100.0, 334.0), RED, "", "");
        c.title(c.pos(428.0, TOP), RED, "HPF", "low cut");
        let look = Look { tall: true, ..PLAIN };
        for n in 0..4 {
            let r = c.rect(428.0, 168.0 + n as f32 * 74.0, 80.0, 66.0);
            cx.choice(r, ix::HPF, n, hpf_name(n, self.shared.model()), look);
        }
    }

    fn vcf(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        c.section(c.rect(526.0, TOP, 372.0, 334.0), RED, "VCF", "the filter");
        self.filter_picture(&c, c.rect(538.0, 168.0, 348.0, 84.0));
        c.text(c.pos(538.0, 277.0), Align2::LEFT_CENTER, 12.5, false, LABEL, "Envelope pushes it");
        for (n, name) in ENV_WAYS.iter().enumerate() {
            cx.choice(c.rect(651.0 + n as f32 * 69.0, 260.0, 64.0, 34.0), ix::ENV_WAY, n, name, PLAIN);
        }
        for (n, (i, name)) in [
            (ix::CUTOFF, "Cutoff"),
            (ix::RESONANCE, "Resonance"),
            (ix::FILTER_ENV, "Env"),
            (ix::FILTER_LFO, "LFO"),
            (ix::FILTER_KEYS, "Keys"),
        ]
        .into_iter()
        .enumerate()
        {
            cx.slider(572.8 + n as f32 * 69.6, 318.0, 116.0, i, name);
        }
    }

    /// What the filter lets through, from 20 Hz to 20 kHz. The orange shape behind is where the envelope
    /// takes it.
    fn filter_picture(&self, c: &Canvas, r: Rect) {
        c.fill(r, 4.0, GROOVE);
        let v = |i: usize| self.shared.value(i);
        let model = self.shared.model();
        let curve = |cutoff: f32| -> Vec<Pos2> {
            (0..=174)
                .map(|k| {
                    let x = k as f32 / 174.0;
                    let db = filter::response(20.0 * 1000f32.powf(x), cutoff, v(ix::RESONANCE), model);
                    pos2(r.left() + x * r.width(), r.top() + (30.0 - db * 0.95).clamp(3.0, 84.0) * c.s)
                })
                .collect()
        };
        let slider = v(ix::CUTOFF);
        let push = v(ix::FILTER_ENV) * if self.shared.is_on(ix::ENV_WAY) { -1.0 } else { 1.0 };
        let cutoff = curves::cutoff_hz(slider, model);
        if push.abs() > 0.02 {
            // The 60 adds ten octaves at most, the 106 the whole way of the slider.
            let far = match model {
                Model::J60 => (cutoff * (push * 6.931).exp()).min(40000.0),
                Model::J106 => curves::cutoff_hz((slider + push).clamp(0.0, 1.0), model),
            };
            c.fill_under(&curve(far), r.bottom(), ORANGE.gamma_multiply(0.28));
        }
        let points = curve(cutoff);
        c.fill_under(&points, r.bottom(), TRACE.gamma_multiply(0.25));
        // The line stops where it reaches the ground.
        let end = points.iter().position(|p| p.y >= r.bottom() - 0.1).map_or(points.len(), |i| i + 1);
        c.line(&points[..end], 2.2, TRACE);
    }

    fn vca(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        c.section(c.rect(906.0, TOP, 116.0, 334.0), RED, "", "");
        c.title(c.pos(916.0, TOP), RED, "VCA", "loudness");
        for (n, name) in ["Envelope", "On, off"].iter().enumerate() {
            cx.choice(c.rect(916.0, 168.0 + n as f32 * 48.0, 96.0, 40.0), ix::AMP, n, name, PLAIN);
        }
        cx.slider(964.0, 323.0, 116.0, ix::LEVEL, "Level");
    }

    fn chorus(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        c.section(c.rect(1030.0, TOP, 152.0, 334.0), BLUE, "CHORUS", "");
        let r = c.rect(1042.0, 168.0, 128.0, 84.0);
        c.fill(r, 4.0, GROOVE);
        let on = [ix::CHORUS_1, ix::CHORUS_2].map(|i| self.shared.is_on(i));
        // How the left and the right copy drift apart.
        let (deep, waves, apart) = match on {
            [false, false] => (0.0, 1.6, 4.0),
            [true, false] => (15.0, 1.6, 0.0),
            [false, true] => (20.0, 2.6, 0.0),
            [true, true] => (8.0, 6.0, 0.0),
        };
        for (side, color) in [(-1.0, BLUE_TRACE), (1.0, Color32::WHITE)] {
            let points: Vec<Pos2> = (0..=128)
                .map(|k| {
                    let x = k as f32 / 128.0;
                    let tri = 1.0 - 4.0 * ((x * waves).fract() - 0.5).abs();
                    pos2(r.left() + x * r.width(), r.center().y + side * (tri * deep + apart) * c.s)
                })
                .collect();
            c.line(&points, 2.2, color);
        }
        for (n, name) in ["Off", "I", "II"].iter().enumerate() {
            let look = Look { color: if n == 0 { CREAM } else { ORANGE }, size: 18.0, tall: true };
            let lit = if n == 0 { on == [false, false] } else { on[n - 1] };
            let r = c.rect(1042.0, 260.0 + n as f32 * 68.0, 128.0, 60.0);
            let resp = cx.light(r, ("chorus", n), lit, name, look);
            if resp.clicked() {
                // With Shift the other one stays as it is.
                let both = cx.ui.input(|i| i.modifiers.shift) && n > 0;
                for (k, i) in [ix::CHORUS_1, ix::CHORUS_2].into_iter().enumerate() {
                    let want = if both { on[k] ^ (n == k + 1) } else { n == k + 1 };
                    self.shared.set_once(i, want as u8 as f32);
                }
                cx.touch(if n == 2 { ix::CHORUS_2 } else { ix::CHORUS_1 });
            }
            if n > 0 {
                resp.on_hover_text("Hold Shift to press I and II together: a quick, shallow vibrato.");
            }
        }
    }

    fn lfo(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        c.section(c.rect(18.0, LOW, 236.0, 252.0), INK, "LFO", "the wobble");
        let r = c.rect(30.0, LOW + 36.0, 112.0, 96.0);
        c.fill(r, 4.0, GROOVE);
        let waves = 2.0 + self.shared.value(ix::LFO_RATE) * 9.0;
        let wait = self.shared.value(ix::LFO_DELAY) * 0.7;
        let points: Vec<Pos2> = (0..=336)
            .map(|k| {
                let x = k as f32 / 336.0;
                let size = if wait == 0.0 { 1.0 } else { ((x - wait) / 0.12).clamp(0.0, 1.0) };
                let tri = 1.0 - 4.0 * ((x * waves + 0.25).fract() - 0.5).abs();
                pos2(r.left() + x * r.width(), r.center().y - tri * size * 38.0 * c.s)
            })
            .collect();
        c.line(&points, 2.2, Color32::WHITE);
        c.text(c.pos(30.0, LOW + 146.0), Align2::LEFT_CENTER, 12.5, false, LABEL, "It starts");
        let look = Look { size: 13.0, ..PLAIN };
        for (n, name) in ["With a key", "By hand"].iter().enumerate() {
            let r = c.rect(30.0, LOW + 160.0 + n as f32 * 44.0, 112.0, 38.0);
            let resp = cx.choice(r, ix::LFO_START, n, name, look);
            if n == 1 {
                resp.on_hover_text(if self.standalone {
                    "It waits until you push the bender or the mod wheel. On this keyboard, hold 3."
                } else {
                    "It waits until you push the bender or the mod wheel."
                });
            }
        }
        cx.slider(170.0, LOW + 52.0, 160.0, ix::LFO_RATE, "Speed");
        cx.slider(220.0, LOW + 52.0, 160.0, ix::LFO_DELAY, "Delay");
    }

    fn env(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        c.section(c.rect(262.0, LOW, 466.0, 252.0), RED, "ENV", "the envelope");
        let about = if self.shared.is_on(ix::AMP) { "it moves the VCF; the VCA is on or off" } else { "one shape moves both the VCF and the VCA" };
        c.text(c.pos(716.0, LOW + 14.5), Align2::RIGHT_CENTER, 12.5, false, Color32::WHITE, about);

        let r = c.rect(274.0, LOW + 36.0, 232.0, 196.0);
        c.fill(r, 4.0, GROOVE);
        let v = |i: usize| self.shared.value(i);
        let at = |x: f32, y: f32| r.min + vec2(x, y) * c.s;
        let dash = Color32::from_rgb(0x7d, 0x88, 0x96);
        c.p.extend(Shape::dashed_line(&[at(160.0, 8.0), at(160.0, 188.0)], Stroke::new(c.s, dash), 4.0 * c.s, 4.0 * c.s));
        c.text(at(166.0, 16.0), Align2::LEFT_CENTER, 12.0, false, LABEL, "key let go");
        const GROUND: f32 = 184.0;
        let peak = 8.0 + v(ix::ATTACK) * 62.0;
        let rest = (peak + 6.0 + v(ix::DECAY) * 70.0).min(152.0);
        let held = GROUND - v(ix::SUSTAIN) * 160.0;
        let end = 166.0 + v(ix::RELEASE) * 58.0;
        let mut line = vec![at(8.0, GROUND), at(peak, 24.0)];
        // Each fall is quick at first and slow at the end.
        let bend = |line: &mut Vec<Pos2>, from: (f32, f32), to: (f32, f32), early: f32| {
            let mid = (from.0 + (to.0 - from.0) * early, to.1);
            for k in 1..=16 {
                let t = k as f32 / 16.0;
                let q = |a: f32, b: f32, c: f32| (1.0 - t) * (1.0 - t) * a + 2.0 * t * (1.0 - t) * b + t * t * c;
                line.push(at(q(from.0, mid.0, to.0), q(from.1, mid.1, to.1)));
            }
        };
        bend(&mut line, (peak, 24.0), (rest, held), 0.3);
        line.push(at(160.0, held));
        bend(&mut line, (160.0, held), (end, GROUND), 0.25);
        c.fill_under(&line, at(0.0, GROUND).y, ORANGE.gamma_multiply(0.2));
        c.line(&line, 2.4, ORANGE);
        let loud = Some((ix::SUSTAIN, 1.0 / 160.0));
        cx.dot(at(160.0, held), None, loud);
        cx.dot(at(rest, held), Some((ix::DECAY, 1.0 / 70.0)), loud);
        cx.dot(at(peak, 24.0), Some((ix::ATTACK, 1.0 / 62.0)), None);
        cx.dot(at(end, GROUND), Some((ix::RELEASE, 1.0 / 58.0)), None);

        for (n, (i, name)) in
            [(ix::ATTACK, "Attack"), (ix::DECAY, "Decay"), (ix::SUSTAIN, "Sustain"), (ix::RELEASE, "Release")].into_iter().enumerate()
        {
            cx.slider(536.3 + n as f32 * 52.5, LOW + 52.0, 160.0, i, name);
        }
    }

    fn playing(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        c.section(c.rect(736.0, LOW, 446.0, 252.0), INK, "PLAYING", "");
        for (n, (i, name)) in [(ix::VOLUME, "Volume"), (ix::GLIDE, "Glide"), (ix::AGE, "Age")].into_iter().enumerate() {
            cx.knob_beside(748.0, LOW + 36.0 + n as f32 * 73.0, i, name);
        }
        for (n, (i, name)) in [(ix::BEND_PITCH, "DCO"), (ix::BEND_FILTER, "VCF"), (ix::BEND_LFO, "LFO")].into_iter().enumerate() {
            cx.slider(878.0 + n as f32 * 40.0, LOW + 52.0, 142.0, i, name);
        }
        c.line(&[c.pos(858.0, LOW + 223.0), c.pos(978.0, LOW + 223.0)], 1.5, MARK);
        c.text(c.pos(918.0, LOW + 233.0), Align2::CENTER_CENTER, 12.5, false, LABEL, "bender moves");

        let half = Look { size: 13.5, ..PLAIN };
        let few = Look { color: TURQUOISE, size: 14.0, tall: false };
        for (n, (title, i, names, look)) in [
            ("Keys", ix::KEYS, &["Chords", "One note"][..], half),
            ("Notes at once", ix::VOICES, VOICES, few),
            ("Hitting a key harder", ix::VELOCITY, &["Same", "Louder"][..], half),
        ]
        .into_iter()
        .enumerate()
        {
            let y = LOW + 44.0 + n as f32 * 62.0;
            c.text(c.pos(990.0, y), Align2::LEFT_CENTER, 12.5, false, LABEL, title);
            let w = (180.0 - 4.0 * (names.len() - 1) as f32) / names.len() as f32;
            for (k, name) in names.iter().enumerate() {
                cx.choice(c.rect(990.0 + k as f32 * (w + 4.0), y + 14.0, w, 34.0), i, k, name, look);
            }
        }
    }

    /// Four rows of eight sounds, and the buttons for the other rows.
    fn bank(&mut self, cx: &mut Cx) {
        let c = cx.c.clone();
        const H: f32 = 30.75;
        for (n, name) in GROUPS.iter().enumerate() {
            let r = c.rect(EDGE, BANK + n as f32 * (H + 5.0), 78.0, H);
            if cx.light(r, ("group", n), self.group == n, name, PLAIN).clicked() {
                self.group = n;
            }
        }
        let model = self.shared.model();
        let sounds = self.shared.bank(model);
        let slot = self.shared.slot();
        let w = (WIDTH - EDGE - 102.0 - 35.0) / 8.0;
        for (i, sound) in sounds.iter().enumerate().skip(self.group * SHOWN).take(SHOWN) {
            let n = i % SHOWN;
            let r = c.rect(102.0 + (n % 8) as f32 * (w + 5.0), BANK + (n / 8) as f32 * (H + 5.0), w, H);
            if self.sound_key(cx, r, ("sound", i), i, sound, i == slot, &place(i)[1..], 12.5) {
                self.shared.select(model, i);
            }
        }
    }

    /// A button with a sound on it. The user's own ones are cream.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sound_key(
        &self,
        cx: &mut Cx,
        r: Rect,
        key: impl std::hash::Hash + std::fmt::Debug,
        slot: usize,
        sound: &sixide_core::engine::Sound,
        on: bool,
        number: &str,
        size: f32,
    ) -> bool {
        let c = cx.c.clone();
        let resp = cx.ui.interact(r, Id::unique(key), cx.clicks());
        let color = if on { CHOSEN } else if own::is_own(sound, slot) { CREAM } else { TURQUOISE };
        let hover = cx.live && resp.hovered();
        c.fill(r, 4.0, if hover { mix(color, Color32::WHITE, 0.35) } else { color });
        let left = r.left_center() + vec2(7.0 * c.s, 0.0);
        let no = c.text(left, Align2::LEFT_CENTER, size - 1.0, false, DARK_INK, number);
        let at = pos2(no.right() + 6.0 * c.s, r.center().y);
        let room = r.right() - at.x - if on { 20.0 } else { 6.0 } * c.s;
        // A name that is too long gets smaller letters.
        let wide = c.width_of(&sound.name, size, true);
        let size = if wide > room { (size * room / wide).max(8.0) } else { size };
        c.p.with_clip_rect(r.intersect(c.p.clip_rect())).text(at, Align2::LEFT_CENTER, &sound.name, c.font(size, true), DARK_INK);
        if on {
            c.lamp(r.right_center() - vec2(11.0 * c.s, 0.0), true);
        }
        let label = format!("{} {}", place(slot), sound.name);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, &label));
        resp.clicked()
    }

    pub(crate) fn synth_name(&self) -> &'static str {
        let Kind::Choice(names) = params()[ix::MODEL].kind else { return "" };
        names[self.shared.model() as usize]
    }
}

