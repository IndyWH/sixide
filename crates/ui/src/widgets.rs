//! Controls for one parameter: sliders, knobs, buttons with a light and draggable dots.

use egui::{Align2, Color32, CursorIcon, Id, PointerButton::Primary, Pos2, Rect, Response, Sense, Ui, Vec2, pos2, vec2};
use sixide_core::{
    Shared,
    params::{Kind, Target, hpf_name, index as ix, meaning, params},
};

use crate::theme::*;

/// What every control needs: the window, the synth, and the parameter last touched.
pub struct Cx<'a> {
    pub ui: &'a mut Ui,
    pub c: Canvas,
    pub shared: &'a Shared,
    pub touched: &'a mut Option<(usize, f64)>,
    /// False while something is open on top of the panel.
    pub live: bool,
}

/// How a button with a light looks.
#[derive(Clone, Copy)]
pub struct Look {
    pub color: Color32,
    pub size: f32,
    /// The light is above the word and not beside it.
    pub tall: bool,
}

pub const PLAIN: Look = Look { color: CREAM, size: 14.0, tall: false };

/// The height of a slider's cap.
const CAP: f32 = 17.0;

/// What the display says of a parameter: its number, and what that comes to.
pub fn reading(shared: &Shared, i: usize) -> String {
    let (p, v) = (&params()[i], shared.value(i));
    if i == ix::HPF {
        return hpf_name(v as usize, shared.model()).into();
    }
    let more = match p.target {
        Target::Sound(set) | Target::Play(set) => meaning(set, v, shared.model()),
        _ => None,
    };
    match more {
        Some(m) => format!("{}  {m}", p.show(v)),
        None => p.show(v),
    }
}

impl Cx<'_> {
    pub fn sense(&self) -> Sense {
        if self.live { Sense::click_and_drag() } else { Sense::hover() }
    }

    pub fn clicks(&self) -> Sense {
        if self.live { Sense::click() } else { Sense::hover() }
    }

    pub fn touch(&mut self, i: usize) {
        *self.touched = Some((i, self.ui.input(|i| i.time)));
    }

    /// A button with a light, for anything. Says whether it was clicked.
    pub fn light(&mut self, r: Rect, key: impl std::hash::Hash + std::fmt::Debug, on: bool, label: &str, look: Look) -> Response {
        let resp = self.ui.interact(r, Id::unique(("light", key)), self.clicks());
        self.draw_light(r, on, self.live && resp.hovered(), label, look);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
        resp
    }

    fn draw_light(&self, r: Rect, on: bool, hover: bool, label: &str, look: Look) {
        let c = &self.c;
        let color = if on { look.color } else { dim(look.color) };
        c.fill(r, 4.0, if hover { mix(color, Color32::WHITE, 0.25) } else { color });
        if look.tall {
            c.lamp(r.center() - vec2(0.0, 11.5) * c.s, on);
            c.text(r.center() + vec2(0.0, 7.5) * c.s, Align2::CENTER_CENTER, look.size, true, DARK_INK, label);
            return;
        }
        let words = c.width_of(label, look.size, true);
        let (lamp, gap) = (9.0 * c.s, 5.0 * c.s);
        let left = r.center().x - (words + lamp + gap) / 2.0;
        c.lamp(pos2(left + lamp / 2.0, r.center().y), on);
        c.text(pos2(left + lamp + gap, r.center().y), Align2::LEFT_CENTER, look.size, true, DARK_INK, label);
    }

    /// A small choice that belongs to no parameter.
    pub fn pick(&mut self, r: Rect, key: impl std::hash::Hash + std::fmt::Debug, on: bool, label: &str, size: f32) -> bool {
        let resp = self.ui.interact(r, Id::unique(("pick", key)), self.clicks());
        self.cell(r, on, self.live && resp.hovered(), label, size, CREAM);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
        resp.clicked()
    }

    /// One word of a row, on the dark.
    fn cell(&self, r: Rect, on: bool, hover: bool, label: &str, size: f32, color: Color32) {
        if on || hover {
            self.c.fill(r.shrink(2.0 * self.c.s), 4.0, if on { color } else { PLATE_EDGE });
        }
        self.c.text(r.center(), Align2::CENTER_CENTER, size, true, if on { DARK_INK } else { INK }, label);
    }

    /// A flat button with a word on it.
    pub fn button(&mut self, r: Rect, label: &str, color: Color32, size: f32) -> Response {
        let resp = self.ui.interact(r, Id::unique(("button", label, r.min.x as i32, r.min.y as i32)), self.clicks());
        self.c.key(r, color, self.live && resp.hovered(), resp.is_pointer_button_down_on());
        self.c.text(r.center(), Align2::CENTER_CENTER, size, true, DARK_INK, label);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        resp
    }

    /// Makes a parameter follow the mouse. `along` turns movement in panel units into steps. With `stay`
    /// it waits at the end of its range until the mouse comes back, as a slider's cap does.
    fn drag(&mut self, resp: &Response, i: usize, stay: bool, along: impl Fn(Vec2) -> f32) {
        let id = resp.id.with(("drag", i));
        let mut moved = resp.drag_delta();
        if resp.drag_started_by(Primary) {
            self.shared.begin(i);
            self.ui.data_mut(|d| d.insert_temp(id, self.shared.value(i)));
            // The mouse has gone a little way before it counts as a drag.
            if let (Some(from), Some(to)) = self.ui.input(|i| (i.pointer.press_origin(), i.pointer.interact_pos())) {
                moved = to - from;
            }
        }
        if resp.dragged_by(Primary) {
            let fine = self.ui.input(|i| i.modifiers.shift);
            let step = along(moved / self.c.s) * if fine { 0.1 } else { 1.0 };
            let v = self.ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(self.shared.value(i));
            let p = &params()[i];
            let v = v + step;
            let inside = v.clamp(p.min, p.max);
            self.ui.data_mut(|d| d.insert_temp(id, if stay { v } else { inside }));
            self.shared.set(i, inside);
            self.touch(i);
        }
        if resp.drag_stopped_by(Primary) {
            self.shared.end(i);
        }
    }

    /// Mouse wheel, double click and the right-click menu, which all controls share.
    fn common(&mut self, resp: &Response, i: usize) {
        let p = &params()[i];
        if !self.live {
            return;
        }
        if resp.hovered() {
            self.touch(i);
            let (scroll, fine) = self.ui.input(|i| (i.smooth_scroll_delta.y, i.modifiers.shift));
            if scroll != 0.0 {
                let id = resp.id.with("wheel");
                let step = if p.is_stepped() { 12.0 } else { 1.2 };
                let sum = self.ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0) + scroll / step;
                let whole = if p.is_stepped() { sum.trunc() } else { sum };
                self.ui.data_mut(|d| d.insert_temp(id, sum - whole));
                let unit = if p.is_stepped() { 1.0 } else { 0.003 * if fine { 0.1 } else { 1.0 } };
                if whole != 0.0 {
                    self.shared.set_once(i, self.shared.value(i) + whole * unit);
                }
            }
        }
        if resp.double_clicked() {
            self.shared.set_once(i, self.shared.saved_value(i));
        }
        let shared = self.shared;
        let font = self.c.font(15.0, false);
        resp.context_menu(|ui| {
            ui.style_mut().override_font_id = Some(font);
            ui.set_min_width(230.0 * self.c.s);
            ui.label(format!("{}: {}", p.name, reading(shared, i)));
            if !matches!(p.kind, Kind::Bool | Kind::Choice(_)) {
                ui.horizontal(|ui| {
                    ui.label("Type a value:");
                    let id = ui.scope_id().with("typed");
                    let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
                    let edit = ui.add(egui::TextEdit::singleline(&mut text).desired_width(70.0 * self.c.s));
                    if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        if let Some(v) = p.read(&text) {
                            shared.set_once(i, v);
                        }
                        text.clear();
                        ui.close();
                    }
                    ui.data_mut(|d| d.insert_temp(id, text));
                });
            }
            if ui.button("Back to the saved value").clicked() {
                shared.set_once(i, shared.saved_value(i));
                ui.close();
            }
            ui.separator();
            match shared.mapped_cc(i) {
                Some(cc) => {
                    if ui.button(format!("Let go of MIDI controller {cc}")).clicked() {
                        shared.map_cc(cc, None);
                        ui.close();
                    }
                }
                None => {
                    if ui.button("Learn a MIDI controller").clicked() {
                        shared.learn(Some(i));
                        ui.close();
                    }
                }
            }
        });
    }

    /// A switch has the same menu, but a double click on it is two clicks and not a reset.
    fn common_menu_only(&mut self, resp: &Response, i: usize) {
        if !resp.double_clicked() {
            self.common(resp, i);
        }
    }

    /// Steps per panel unit, so that small ranges do not feel twitchy.
    fn speed(&self, i: usize) -> f32 {
        let p = &params()[i];
        let range = p.max - p.min;
        if p.is_stepped() { (range / 160.0).clamp(1.0 / 14.0, 1.0 / 1.4) } else { range / 200.0 }
    }

    /// A slider as on the hardware: black, with a white line on its cap. The name stands above it and the
    /// value below. `x` is its middle and `y` its upper end.
    pub fn slider(&mut self, x: f32, y: f32, h: f32, i: usize, name: &str) {
        let c = self.c.clone();
        let r = c.rect(x - 19.0, y, 38.0, h);
        let mut resp = self.ui.interact(r, Id::unique(("slider", i)), self.sense());
        let p = &params()[i];
        let way = h - CAP;
        let cap_at = |v: f32| y + CAP / 2.0 + (1.0 - p.normalize(v)) * way;

        // A press beside the cap brings it there; from then on it follows the mouse.
        let pressed = self.ui.input(|i| i.pointer.primary_pressed());
        if self.live && pressed && resp.is_pointer_button_down_on()
            && let Some(at) = resp.interact_pointer_pos()
        {
            let at = (at.y - c.origin.y) / c.s;
            if (at - cap_at(self.shared.value(i))).abs() > CAP / 2.0 + 1.0 {
                self.shared.set_once(i, p.denormalize(1.0 - (at - y - CAP / 2.0) / way));
                self.touch(i);
            }
        }
        self.drag(&resp, i, true, |d| -d.y * (p.max - p.min) / way);
        self.common(&resp, i);

        for k in 0..=10 {
            let mark = c.rect(x - 19.0, y + CAP / 2.0 - 0.75 + way * k as f32 / 10.0, 38.0, 1.5);
            c.fill(mark, 0.0, MARK);
        }
        c.fill(c.rect(x - 7.0, y, 14.0, h), 2.0, PLATE);
        c.fill(c.rect(x - 3.0, y, 6.0, h), 1.0, Color32::from_gray(5));

        let v = self.shared.value(i);
        let hot = self.live && (resp.hovered() || resp.dragged());
        let top = cap_at(v) - CAP / 2.0;
        c.fill(c.rect(x - 15.0, top + 2.0, 30.0, CAP + 1.0), 2.0, Color32::from_black_alpha(110));
        c.fill(c.rect(x - 15.0, top, 30.0, CAP), 2.0, Color32::BLACK);
        c.fill(c.rect(x - 14.0, top + 1.0, 28.0, CAP - 2.0), 1.0, if hot { PLATE_EDGE } else { Color32::from_gray(0x1b) });
        c.fill(c.rect(x - 14.0, top + 1.0, 28.0, 2.0), 1.0, Color32::from_gray(if hot { 0x80 } else { 0x4a }));
        c.fill(c.rect(x - 14.0, top + 7.5, 28.0, 2.0), 0.0, Color32::WHITE);

        c.text(c.pos(x, y - 8.0), Align2::CENTER_CENTER, 12.5, false, LABEL, name);
        c.text(c.pos(x, y + h + 8.5), Align2::CENTER_CENTER, 13.5, true, Color32::WHITE, p.show(v));
        if matches!(i, ix::BEND_PITCH | ix::BEND_FILTER | ix::BEND_LFO) {
            let how = if i == ix::BEND_LFO { "The bender pushed away, or the mod wheel. On this keyboard, hold 3." } else { "The bender to the left and right, or the pitch wheel. On this keyboard, hold 1 or 2." };
            resp = resp.on_hover_text(how);
        }
        self.describe(&resp, i);
    }

    /// The round knob of the hardware, with a white pointer and marks around it. It turns round `centre`.
    fn draw_knob(&self, centre: Pos2, size: f32, i: usize, hot: bool, hand: Color32) {
        let c = &self.c;
        let p = &params()[i];
        let at = |turn: f32, far: f32| {
            let t = (turn * 1.5 - 1.25) * std::f32::consts::PI;
            centre + vec2(t.cos(), t.sin()) * far * size * c.s
        };
        for k in 0..=10 {
            c.line(&[at(k as f32 / 10.0, 23.0), at(k as f32 / 10.0, 27.0)], 1.5, MARK);
        }
        c.p.circle_filled(centre, 20.0 * size * c.s, PLATE_EDGE);
        c.p.circle_filled(centre, 19.0 * size * c.s, Color32::from_gray(0x0b));
        c.p.circle_filled(centre, 14.0 * size * c.s, if hot { PLATE_EDGE } else { Color32::from_gray(0x26) });
        let n = p.normalize(self.shared.value(i));
        let (a, b) = (at(n, 7.0), at(n, 18.0));
        c.line(&[a, b], 3.0, hand);
        c.p.circle_filled(a, 1.5 * c.s, hand);
        c.p.circle_filled(b, 1.5 * c.s, hand);
    }

    /// A knob with its name and value beside it. `x, y` is the top left of a box 98 wide and 60 high.
    pub fn knob_beside(&mut self, x: f32, y: f32, i: usize, name: &str) {
        let r = self.c.rect(x, y, 98.0, 60.0);
        let resp = self.turn(r, i);
        let hot = self.live && (resp.hovered() || resp.dragged());
        self.draw_knob(self.c.pos(x + 27.0, y + 30.0), 1.0, i, hot, Color32::WHITE);
        self.c.text(self.c.pos(x + 59.0, y + 22.0), Align2::LEFT_CENTER, 12.5, false, LABEL, name);
        let v = params()[i].show(self.shared.value(i));
        self.c.text(self.c.pos(x + 59.0, y + 38.0), Align2::LEFT_CENTER, 13.5, true, Color32::WHITE, v);
        self.describe(&resp, i);
    }

    /// A knob with its name and value below it. `x, y` is the top left of a box 58 wide and 74 high.
    pub fn knob(&mut self, x: f32, y: f32, i: usize, name: &str, hand: Color32) {
        let r = self.c.rect(x, y, 58.0, 74.0);
        let resp = self.turn(r, i);
        let hot = self.live && (resp.hovered() || resp.dragged());
        self.draw_knob(self.c.pos(x + 29.0, y + 22.0), 0.8, i, hot, hand);
        self.c.text(self.c.pos(x + 29.0, y + 51.0), Align2::CENTER_CENTER, 12.5, false, LABEL, name);
        let v = params()[i].show(self.shared.value(i));
        self.c.text(self.c.pos(x + 29.0, y + 66.5), Align2::CENTER_CENTER, 13.5, true, Color32::WHITE, v);
        self.describe(&resp, i);
    }

    fn turn(&mut self, r: Rect, i: usize) -> Response {
        let resp = self.ui.interact(r, Id::unique(("knob", i)), self.sense());
        let speed = self.speed(i);
        self.drag(&resp, i, false, |d| (d.x - d.y) * speed);
        self.common(&resp, i);
        resp
    }

    /// For screen readers.
    fn describe(&self, resp: &Response, i: usize) {
        let p = &params()[i];
        let v = self.shared.value(i);
        resp.widget_info(|| egui::WidgetInfo::slider(true, v as f64, &p.name));
        if resp.hovered() && self.live {
            self.ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
        }
    }

    /// A name and a number side by side; drag up or down.
    pub fn number(&mut self, r: Rect, i: usize, name: &str) {
        let resp = self.ui.interact(r, Id::unique(("number", i)), self.sense());
        let speed = self.speed(i);
        self.drag(&resp, i, false, |d| (d.x - d.y) * speed);
        self.common(&resp, i);
        if self.live && (resp.hovered() || resp.dragged()) {
            self.c.fill(r, 5.0, PLATE_EDGE);
        }
        let pad = 10.0 * self.c.s;
        self.c.text(r.left_center() + vec2(pad, 0.0), Align2::LEFT_CENTER, 14.0, false, SOFT, name);
        let v = params()[i].show(self.shared.value(i));
        self.c.text(r.right_center() - vec2(pad, 0.0), Align2::RIGHT_CENTER, 17.0, true, INK, v);
        self.describe(&resp, i);
    }

    /// An on/off parameter as a button with a light.
    pub fn toggle(&mut self, r: Rect, i: usize, name: &str, look: Look) {
        let resp = self.ui.interact(r, Id::unique(("toggle", i)), self.sense());
        self.common_menu_only(&resp, i);
        let on = self.shared.is_on(i);
        if resp.clicked() {
            self.shared.set_once(i, if on { 0.0 } else { 1.0 });
            self.touch(i);
        }
        self.draw_light(r, on, self.live && resp.hovered(), name, look);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, name));
    }

    /// One of the values of a parameter, as a button with a light.
    pub fn choice(&mut self, r: Rect, i: usize, n: usize, name: &str, look: Look) -> Response {
        let resp = self.ui.interact(r, Id::unique(("choice", i, n)), self.clicks());
        self.common_menu_only(&resp, i);
        if resp.clicked() {
            self.shared.set_once(i, n as f32);
            self.touch(i);
        }
        let on = self.shared.value(i) as usize == n;
        self.draw_light(r, on, self.live && resp.hovered(), name, look);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
        resp
    }

    /// A row of choices with words on them. Each gets room for its own word.
    pub fn words(&mut self, r: Rect, i: usize) {
        let Kind::Choice(names) = params()[i].kind else { return };
        let long: f32 = names.iter().map(|n| n.chars().count() as f32 + 2.4).sum();
        self.c.fill(r, 5.0, GROOVE);
        let mut x = r.left();
        for (n, name) in names.iter().enumerate() {
            let w = r.width() * (name.chars().count() as f32 + 2.4) / long;
            let cell = Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height()));
            x += w;
            self.option(cell, i, n, name, CREAM);
        }
    }

    /// One of the values of a choice, as a word on the dark.
    pub fn option(&mut self, cell: Rect, i: usize, n: usize, name: &str, color: Color32) {
        let resp = self.ui.interact(cell, Id::unique(("choice", i, n)), self.clicks());
        let hover = self.live && resp.hovered();
        if hover {
            self.touch(i);
        }
        if resp.clicked() {
            self.shared.set_once(i, n as f32);
        }
        let on = self.shared.value(i) as usize == n;
        self.cell(cell, on, hover, name, 14.0, color);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
    }

    /// A sliding switch, 44 by 24.
    pub fn slider_switch(&mut self, x: f32, y: f32, i: usize, color: Color32) {
        let r = self.c.rect(x, y, 44.0, 24.0);
        let resp = self.ui.interact(r.expand(4.0 * self.c.s), Id::unique(("slide", i)), self.sense());
        self.common_menu_only(&resp, i);
        let on = self.shared.is_on(i);
        if resp.clicked() {
            self.shared.set_once(i, if on { 0.0 } else { 1.0 });
            self.touch(i);
        }
        self.c.fill(r, 12.0, GROOVE);
        self.c.fill(r.shrink(2.0 * self.c.s), 10.0, if on { color } else { PLATE });
        let side = vec2(12.0 * self.c.s, 0.0);
        let at = if on { r.right_center() - side } else { r.left_center() + side };
        if on {
            self.c.p.circle_filled(at, 7.5 * self.c.s, DARK_INK);
            self.c.p.circle_filled(at, 4.0 * self.c.s, LED);
        } else {
            self.c.p.circle_filled(at, 7.5 * self.c.s, LINE);
        }
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, &params()[i].name));
    }

    /// A dot in a picture that changes one parameter sideways and another up and down. The numbers are
    /// steps per panel unit.
    pub fn dot(&mut self, at: Pos2, x: Option<(usize, f32)>, y: Option<(usize, f32)>) {
        let key = x.or(y).map_or(0, |a| a.0);
        let r = square(at, 22.0 * self.c.s);
        let resp = self.ui.interact(r, Id::unique(("dot", key)), self.sense());
        if let Some((i, k)) = x {
            self.drag(&resp, i, true, |d| d.x * k);
        }
        if let Some((i, k)) = y {
            self.drag(&resp, i, true, |d| -d.y * k);
        }
        let hot = self.live && (resp.hovered() || resp.dragged());
        if hot {
            self.ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        self.c.p.circle_filled(at, if hot { 7.0 } else { 5.0 } * self.c.s, Color32::WHITE);
    }
}
