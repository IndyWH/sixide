//! What opens on top of the panel: sounds, saving and settings.

use egui::{Align2, Id, Rect, Sense, Ui, vec2};
use sixide_core::{
    banks::{BANK_SIZE, place},
    engine::{Model, Sound},
    own,
    params::index as ix,
};

use crate::{
    Extras, Gui, Overlay,
    panel::{GROUPS, HEIGHT, SHOWN, WIDTH},
    theme::*,
    widgets::{Cx, Look, PLAIN},
};

const MODELS: [(Model, &str); 2] = [(Model::J60, "60"), (Model::J106, "106")];
/// The longest name that fits on the display.
const NAME: usize = 20;

impl Gui {
    pub(crate) fn open_sounds(&mut self) {
        self.browse = self.shared.model();
        self.overlay = Overlay::Sounds;
    }

    pub(crate) fn open_save(&mut self) {
        self.save_name = self.shared.name();
        self.save_slot = self.shared.slot();
        self.save_group = self.save_slot / SHOWN;
        self.overlay = Overlay::Save;
    }

    pub(crate) fn overlay(&mut self, cx: &mut Cx, extras: Option<&mut dyn Extras>) {
        let c = cx.c.clone();
        let full = c.rect(0.0, 0.0, WIDTH, HEIGHT);
        // Swallows clicks meant for the panel; a click outside the box closes it.
        let back = cx.ui.interact(cx.ui.max_rect(), Id::unique("backdrop"), Sense::click());
        c.p.rect_filled(cx.ui.max_rect(), 0.0, GROOVE.gamma_multiply(0.82));
        let (w, h, title) = match self.overlay {
            Overlay::Sounds => (1120.0, 800.0, "SOUNDS"),
            Overlay::Save => (1120.0, 470.0, "SAVE THIS SOUND"),
            Overlay::Settings => (900.0, 640.0, "SETTINGS"),
            Overlay::None => return,
        };
        let r = Rect::from_center_size(full.center(), vec2(w, h) * c.s);
        cx.ui.interact(r, Id::unique("overlay box"), Sense::click());
        c.fill(r.expand(1.5 * c.s), 6.0, LINE);
        c.plate(r);
        let (x, y) = ((WIDTH - w) / 2.0, (HEIGHT - h) / 2.0);
        c.fill_top(c.rect(x, y, w, 52.0), 5.0, 5.0, RED);
        c.text(c.pos(x + 24.0, y + 26.0), Align2::LEFT_CENTER, 22.0, true, egui::Color32::WHITE, title);
        let close = cx.button(c.rect(x + w - 102.0, y + 9.0, 84.0, 34.0), "Close", CREAM, 15.0);
        let escape = cx.ui.input(|i| i.key_pressed(egui::Key::Escape));
        let outside = back.clicked() && cx.ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| !r.contains(p));
        if close.clicked() || escape || outside {
            self.overlay = Overlay::None;
            self.message.clear();
            return;
        }
        match self.overlay {
            Overlay::Sounds => self.sounds(cx, x, y, w),
            Overlay::Save => self.save(cx, x, y, w, h),
            Overlay::Settings => self.settings_page(cx, x, y, w, h, extras),
            Overlay::None => {}
        }
        if !self.message.is_empty() {
            c.text(c.pos(x + 24.0, y + h - 26.0), Align2::LEFT_CENTER, 14.5, false, INK, &self.message);
        }
    }

    /// All 128 sounds of a bank at once.
    fn sounds(&mut self, cx: &mut Cx, x: f32, y: f32, w: f32) {
        let c = cx.c.clone();
        let hint = "Click a sound to load it, then play. Close when you have found one.";
        c.text(c.pos(x + 140.0, y + 27.0), Align2::LEFT_CENTER, 14.5, false, egui::Color32::WHITE, hint);
        let banks = MODELS.map(|(m, _)| self.shared.bank(m));
        let search = self.search.trim().to_lowercase();
        let found = |s: &Sound| s.name.to_lowercase().contains(&search);

        child(cx.ui, &c, c.rect(x + 24.0, y + 66.0, 330.0, 36.0), |ui| {
            ui.horizontal(|ui| {
                ui.label("Find");
                ui.add(egui::TextEdit::singleline(&mut self.search).desired_width(230.0 * c.s).hint_text("part of a name"));
            });
        });
        for (n, (model, name)) in MODELS.into_iter().enumerate() {
            let count = banks[n].iter().filter(|s| found(s)).count();
            let label = if search.is_empty() { format!("The {name}'s sounds") } else { format!("The {name}'s: {count} found") };
            let look = Look { color: ORANGE, size: 14.5, tall: false };
            if cx.light(c.rect(x + 372.0 + n as f32 * 186.0, y + 64.0, 180.0, 36.0), ("browse", n), self.browse == model, &label, look).clicked() {
                self.browse = model;
            }
        }
        c.fill(c.rect(x + 768.0, y + 75.0, 22.0, 14.0), 3.0, CREAM);
        c.text(c.pos(x + 798.0, y + 82.0), Align2::LEFT_CENTER, 14.0, false, SOFT, "Sounds you saved yourself");

        let now = (self.shared.model(), self.shared.slot());
        let (cw, ch) = ((w - 48.0 + 5.0) / 8.0, 41.0);
        let mut load = None;
        for (i, sound) in banks[self.browse as usize].iter().enumerate() {
            let (col, row) = (i % 8, i / 8);
            let gap = if i >= BANK_SIZE / 2 { 10.0 } else { 0.0 };
            let r = c.rect(x + 24.0 + col as f32 * cw, y + 114.0 + gap + row as f32 * ch, cw - 5.0, ch - 5.0);
            let on = (self.browse, i) == now;
            if self.sound_key(cx, r, ("browse", i), i, sound, on, &place(i), 13.5) {
                load = Some(i);
            }
            if !found(sound) {
                c.fill(r, 4.0, PLATE.gamma_multiply(0.75));
            }
        }
        if let Some(i) = load {
            self.shared.select(self.browse, i);
        }
    }

    fn save(&mut self, cx: &mut Cx, x: f32, y: f32, w: f32, h: f32) {
        let c = cx.c.clone();
        let model = self.shared.model();
        let label = |n: &str, text: &str, dy: f32| {
            c.text(c.pos(x + 24.0, y + dy), Align2::LEFT_CENTER, 16.0, true, ORANGE, n);
            c.text(c.pos(x + 46.0, y + dy), Align2::LEFT_CENTER, 16.0, true, INK, text);
        };
        label("1", "Name the sound", 86.0);
        child(cx.ui, &c, c.rect(x + 190.0, y + 70.0, 300.0, 34.0), |ui| {
            ui.add(egui::TextEdit::singleline(&mut self.save_name).char_limit(NAME).desired_width(240.0 * c.s));
        });
        label("2", &format!("Pick a place among the {}'s sounds", self.synth_name()), 130.0);
        for (n, name) in GROUPS.iter().enumerate() {
            let r = c.rect(x + 24.0, y + 154.0 + n as f32 * 45.0, 84.0, 40.0);
            if cx.light(r, ("save group", n), self.save_group == n, name, PLAIN).clicked() {
                self.save_group = n;
                self.save_slot = n * SHOWN + self.save_slot % SHOWN;
            }
        }
        let bank = self.shared.bank(model);
        let cw = (w - 48.0 - 90.0 + 5.0) / 8.0;
        for (i, sound) in bank.iter().enumerate().skip(self.save_group * SHOWN).take(SHOWN) {
            let n = i % SHOWN;
            let r = c.rect(x + 114.0 + (n % 8) as f32 * cw, y + 154.0 + (n / 8) as f32 * 45.0, cw - 5.0, 40.0);
            let on = i == self.save_slot;
            let new = if on { Sound { name: self.save_name.trim().into(), ..sound.clone() } } else { sound.clone() };
            if self.sound_key(cx, r, ("place", i), i, &new, on, &place(i)[1..], 12.5) {
                self.save_slot = i;
            }
        }

        let there = &bank[self.save_slot];
        let own = own::is_own(there, self.save_slot);
        let what = if own { "your sound" } else { "the built-in sound" };
        let text = format!("{} now holds {what} “{}”. Yours takes its place.", place(self.save_slot), there.name);
        c.text(c.pos(x + 24.0, y + 360.0), Align2::LEFT_CENTER, 14.5, false, SOFT, text);
        if own {
            let back = cx.button(c.rect(x + 24.0, y + 380.0, 250.0, 36.0), "Bring the built-in sound back", TURQUOISE, 14.5);
            if back.clicked() {
                self.message = match own::bring_back(&self.shared, model, self.save_slot) {
                    Ok(()) => format!("{} is the built-in sound again.", place(self.save_slot)),
                    Err(e) => format!("That did not work: {e}"),
                };
            }
        } else {
            let text = "You can bring a built-in sound back at any time.";
            c.text(c.pos(x + 24.0, y + 384.0), Align2::LEFT_CENTER, 14.5, false, SOFT, text);
        }
        if cx.button(c.rect(x + w - 164.0, y + h - 60.0, 140.0, 40.0), "Save", ORANGE, 17.0).clicked() {
            let name = if self.save_name.trim().is_empty() { "No name" } else { self.save_name.trim() }.to_string();
            self.message = match own::save(&self.shared, self.save_slot, &name) {
                Ok(()) => format!("Saved “{name}” as {}.", place(self.save_slot)),
                Err(e) => format!("Nothing was saved. Your file of sounds could not be used: {e}"),
            };
        }
    }

    fn settings_page(&mut self, cx: &mut Cx, x: f32, y: f32, w: f32, h: f32, mut extras: Option<&mut dyn Extras>) {
        let c = cx.c.clone();
        let mut tabs = vec!["Playing", "Sound and size"];
        if extras.is_some() {
            tabs.push("Audio and MIDI");
        }
        tabs.push("About");
        for (i, name) in tabs.iter().enumerate() {
            let r = c.rect(x + 24.0 + i as f32 * 158.0, y + 68.0, 150.0, 34.0);
            if cx.light(r, ("settings", i), self.tab == *name, name, Look { size: 14.5, ..PLAIN }).clicked() {
                self.tab = name;
                self.message.clear();
            }
        }
        let (x, y) = (x + 24.0, y + 126.0);
        let area = c.rect(x, y, w - 48.0, h - 170.0);
        let head = |text: &str, dy: f32| {
            c.text(c.pos(x, y + dy), Align2::LEFT_CENTER, 17.0, true, INK, text);
        };
        let note = |text: &str, dx: f32, dy: f32| {
            c.text(c.pos(x + dx, y + dy), Align2::LEFT_CENTER, 14.5, false, SOFT, text);
        };
        match self.tab {
            "Playing" => {
                head("Pitch", 12.0);
                cx.knob(x + 6.0, y + 34.0, ix::TUNE, "Tune", egui::Color32::WHITE);
                note("In hundredths of a semitone, to play along with other instruments.", 90.0, 70.0);
                cx.knob(x + 6.0, y + 124.0, ix::TRANSPOSE, "Transpose", egui::Color32::WHITE);
                note("In semitones, up to two octaves each way.", 90.0, 160.0);
                head("Any control", 236.0);
                note("Drag it, or turn the mouse wheel over it. With Shift it moves slowly.", 0.0, 264.0);
                note("A double click brings back the value that was saved with the sound.", 0.0, 290.0);
                note("Right-click it to type a number, or to tie it to a knob of your MIDI keyboard.", 0.0, 316.0);
            }
            "Sound and size" => {
                let mut settings = self.settings.clone();
                head("Quality of the filter", 12.0);
                for (n, (times, label)) in [(1, "Light"), (2, "Normal"), (4, "Finest")].into_iter().enumerate() {
                    let r = c.rect(x + n as f32 * 128.0, y + 34.0, 120.0, 36.0);
                    if cx.light(r, ("quality", n), settings.oversample == times, label, PLAIN).clicked() {
                        settings.oversample = times;
                    }
                }
                note("Normal is what KR-106 uses. Finest takes a little more work from the computer.", 0.0, 90.0);
                head("How the waves are made", 138.0);
                for (n, (tables, label)) in [(false, "Worked out"), (true, "From tables")].into_iter().enumerate() {
                    let r = c.rect(x + n as f32 * 148.0, y + 160.0, 140.0, 36.0);
                    if cx.light(r, ("waves", n), settings.wave_tables == tables, label, PLAIN).clicked() {
                        settings.wave_tables = tables;
                    }
                }
                note("The two ways of KR-106. Worked out is its usual one.", 0.0, 216.0);
                if settings != self.settings {
                    self.settings = settings;
                    self.keep_settings();
                    // The synth reads these when it starts.
                    if let Some(e) = &mut extras {
                        e.restart(&self.settings);
                    }
                }
                head("Size of the window", 264.0);
                note("Pick a size, or drag a corner of the window. Everything grows with it.", 0.0, 290.0);
                for (n, percent) in [60, 75, 100, 125, 150, 200].into_iter().enumerate() {
                    let r = c.rect(x + n as f32 * 92.0, y + 312.0, 84.0, 36.0);
                    if cx.button(r, &format!("{percent}%"), TURQUOISE, 15.0).clicked() {
                        let size = vec2(WIDTH, HEIGHT) * percent as f32 / 100.0;
                        cx.ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                    }
                }
            }
            "Audio and MIDI" => {
                if let Some(e) = extras {
                    let settings = &mut self.settings;
                    let mut changed = false;
                    child(cx.ui, &c, area, |ui| {
                        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| changed = e.settings(ui, settings));
                    });
                    if changed {
                        self.keep_settings();
                    }
                }
            }
            _ => {
                child(cx.ui, &c, area, |ui| {
                    ui.heading(format!("Sixide {}", env!("CARGO_PKG_VERSION")));
                    ui.label("Ultramaster KR-106, rewritten in Rust, with the Arp and Chords of Dexide.");
                    ui.label("Free software under the GNU General Public License, version 3.");
                    ui.add_space(10.0 * c.s);
                    ui.label("Ultramaster KR-106 is by Karl LaRocca and David Mansfield. Its circuits, measurements and curves are the heart of this program.");
                    ui.label("Gordon Pearce took apart the 106's own program, on which the envelope, LFO and filter follow.");
                    ui.label("The half-band filters are those of Laurent de Soras' HIIR library.");
                    ui.label("The typefaces are Atkinson Hyperlegible Next, by the Braille Institute, and VT323, by Peter Hull.");
                    ui.add_space(10.0 * c.s);
                    ui.label("Roland and Juno are names of Roland Corporation, which has no part in this program.");
                });
            }
        }
    }

    pub(crate) fn keep_settings(&mut self) {
        self.settings.apply(&self.shared);
        if let Err(e) = self.settings.save() {
            self.message = format!("The settings could not be saved: {e}");
        }
    }
}

/// Ordinary egui content inside the panel, in the panel's sizes and colours.
pub(crate) fn child(ui: &mut Ui, c: &Canvas, r: Rect, add: impl FnOnce(&mut Ui)) {
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)));
    style(&mut ui, c.s);
    add(&mut ui);
}

pub fn style(ui: &mut Ui, s: f32) {
    use egui::TextStyle::*;
    let st = ui.style_mut();
    for (style, size) in [(Small, 13.0), (Body, 15.5), (Button, 15.5), (Heading, 20.0), (Monospace, 15.5)] {
        st.text_styles.insert(style, egui::FontId::proportional(size * s));
    }
    st.spacing.item_spacing = vec2(9.0, 6.0) * s;
    st.spacing.button_padding = vec2(10.0, 5.0) * s;
    st.spacing.interact_size = vec2(40.0, 28.0) * s;
    st.spacing.combo_width = 260.0 * s;
    st.spacing.icon_width = 18.0 * s;
}

pub fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(INK);
    v.panel_fill = PANEL;
    v.window_fill = PLATE;
    v.extreme_bg_color = GROOVE;
    v.window_stroke = egui::Stroke::new(1.0, LINE);
    v.selection.bg_fill = mix(GROOVE, TURQUOISE, 0.5);
    v.selection.stroke = egui::Stroke::new(1.0, INK);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.weak_bg_fill = PLATE_EDGE;
        w.bg_fill = PLATE_EDGE;
    }
    v.widgets.hovered.weak_bg_fill = mix(PLATE_EDGE, INK, 0.15);
    v
}
