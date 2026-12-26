//! Colours, fonts and drawing helpers.
//!
//! The colours follow the Juno-106: a charcoal panel, section titles on blood red, black sliders with a
//! white line, and cream, orange and turquoise buttons with red lights.

use egui::{
    Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Pos2, Rect, Shape, Stroke,
    StrokeKind, Vec2, pos2, vec2,
};

pub const PANEL: Color32 = Color32::from_rgb(0x2a, 0x2a, 0x28);
pub const PLATE: Color32 = Color32::from_rgb(0x3b, 0x3b, 0x38);
pub const PLATE_EDGE: Color32 = Color32::from_rgb(0x57, 0x56, 0x51);
pub const GROOVE: Color32 = Color32::from_rgb(0x0d, 0x0c, 0x0b);
pub const INK: Color32 = Color32::from_rgb(0xf5, 0xf2, 0xe8);
/// Names of controls.
pub const LABEL: Color32 = Color32::from_rgb(0xef, 0xeb, 0xdf);
pub const SOFT: Color32 = Color32::from_rgb(0xd2, 0xcd, 0xbf);
pub const LINE: Color32 = Color32::from_rgb(0x8c, 0x8a, 0x80);
pub const DARK_INK: Color32 = Color32::from_rgb(0x14, 0x11, 0x0d);

pub const CREAM: Color32 = Color32::from_rgb(0xe4, 0xdc, 0xb4);
pub const ORANGE: Color32 = Color32::from_rgb(0xf0, 0xa4, 0x3c);
pub const TURQUOISE: Color32 = Color32::from_rgb(0x8f, 0xc4, 0xbd);
/// The one that is chosen, among many.
pub const CHOSEN: Color32 = Color32::from_rgb(0xff, 0xfb, 0xe9);
/// Behind section titles.
pub const RED: Color32 = Color32::from_rgb(0xa3, 0x20, 0x1c);
pub const BLUE: Color32 = Color32::from_rgb(0x3b, 0x7a, 0xb0);

/// The lines in the pictures.
pub const TRACE: Color32 = Color32::from_rgb(0xff, 0x5b, 0x47);
pub const BLUE_TRACE: Color32 = Color32::from_rgb(0x6d, 0xb3, 0xea);
pub const MARK: Color32 = Color32::from_rgb(0xe9, 0xe6, 0xda);

pub const LED: Color32 = Color32::from_rgb(0xff, 0x33, 0x24);
pub const LED_OFF: Color32 = Color32::from_rgb(0x4a, 0x15, 0x12);
pub const DIGIT: Color32 = Color32::from_rgb(0xff, 0x4a, 0x3a);
pub const DIGIT_OFF: Color32 = Color32::from_rgb(0x2c, 0x14, 0x16);
pub const LCD: Color32 = Color32::from_rgb(0x9d, 0xb3, 0x84);
pub const LCD_INK: Color32 = Color32::from_rgb(0x1c, 0x27, 0x18);

pub fn install_fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::empty();
    let mut add = |name: &str, data: &'static [u8]| {
        f.font_data.insert(name.into(), FontData::from_static(data).into());
    };
    add("regular", include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleNext-Regular.ttf"));
    add("bold", include_bytes!("../../../assets/fonts/AtkinsonHyperlegibleNext-Bold.ttf"));
    // The flat and the sharp sign, which the typeface does not have.
    add("signs", include_bytes!("../../../assets/fonts/Signs-Regular.ttf"));
    add("bold signs", include_bytes!("../../../assets/fonts/Signs-Bold.ttf"));
    add("display", include_bytes!("../../../assets/fonts/VT323-Regular.ttf"));
    f.families.insert(FontFamily::Proportional, vec!["regular".into(), "signs".into()]);
    f.families.insert(FontFamily::Monospace, vec!["display".into(), "regular".into()]);
    f.families.insert(bold_family(), vec!["bold".into(), "bold signs".into()]);
    ctx.set_fonts(f);
}

fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// A button whose light is off.
pub fn dim(c: Color32) -> Color32 {
    match c {
        CREAM => Color32::from_rgb(0xbd, 0xb5, 0x92),
        ORANGE => Color32::from_rgb(0xcb, 0x8d, 0x3b),
        TURQUOISE => Color32::from_rgb(0x79, 0xaa, 0xa3),
        c => mix(c, GROOVE, 0.2),
    }
}

/// A drawing surface in panel units, whatever the size of the window.
#[derive(Clone)]
pub struct Canvas {
    pub p: Painter,
    pub origin: Pos2,
    pub s: f32,
}

impl Canvas {
    pub fn pos(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.s
    }

    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.pos(x, y), vec2(w, h) * self.s)
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Color32) {
        self.p.rect_filled(r, self.radius(radius), c);
    }

    fn radius(&self, r: f32) -> CornerRadius {
        CornerRadius::same(self.corner(r))
    }

    fn corner(&self, r: f32) -> u8 {
        (r * self.s).round().min(255.0) as u8
    }

    /// A box with only its upper corners round.
    pub fn fill_top(&self, r: Rect, left: f32, right: f32, c: Color32) {
        self.p.rect_filled(r, CornerRadius { nw: self.corner(left), ne: self.corner(right), sw: 0, se: 0 }, c);
    }

    pub fn outline(&self, r: Rect, radius: f32, width: f32, c: Color32) {
        self.p.rect_stroke(r, self.radius(radius), Stroke::new(width * self.s, c), StrokeKind::Inside);
    }

    pub fn font(&self, size: f32, bold: bool) -> FontId {
        FontId::new(size * self.s, if bold { bold_family() } else { FontFamily::Proportional })
    }

    pub fn text(&self, at: Pos2, align: Align2, size: f32, bold: bool, c: Color32, text: impl ToString) -> Rect {
        self.p.text(at, align, text, self.font(size, bold), c)
    }

    /// How wide a text is, in points of the screen.
    pub fn width_of(&self, text: &str, size: f32, bold: bool) -> f32 {
        self.p.layout_no_wrap(text.into(), self.font(size, bold), INK).size().x
    }

    pub fn line(&self, points: &[Pos2], width: f32, c: Color32) {
        self.p.add(Shape::line(points.to_vec(), Stroke::new(width * self.s, c)));
    }

    /// Fills the space between a line that runs to the right and a level below it.
    pub fn fill_under(&self, points: &[Pos2], bottom: f32, c: Color32) {
        let mut mesh = egui::Mesh::default();
        for p in points {
            let n = mesh.vertices.len() as u32;
            mesh.colored_vertex(*p, c);
            mesh.colored_vertex(pos2(p.x, bottom), c);
            if n > 0 {
                mesh.add_triangle(n - 2, n - 1, n);
                mesh.add_triangle(n - 1, n, n + 1);
            }
        }
        self.p.add(mesh);
    }

    /// A plate that groups controls.
    pub fn plate(&self, r: Rect) {
        self.fill(r, 5.0, PLATE);
    }

    /// A plate with its title on a strip of colour, and a few words that say what it is.
    pub fn section(&self, r: Rect, color: Color32, title: &str, about: &str) {
        self.plate(r);
        self.strip(r, 28.0, color);
        self.title(r.left_top() + vec2(12.0, 0.0) * self.s, color, title, about);
    }

    /// Colours the upper end of a plate. A tall strip has room for controls.
    pub fn strip(&self, r: Rect, tall: f32, color: Color32) {
        self.fill_top(Rect::from_min_size(r.min, vec2(r.width(), tall * self.s)), 5.0, 5.0, color);
    }

    /// The words on a strip. `at` is where they begin on its upper edge.
    pub fn title(&self, at: Pos2, color: Color32, title: &str, about: &str) {
        let ink = Self::ink_on(color);
        let r = self.text(at + vec2(0.0, 14.0) * self.s, Align2::LEFT_CENTER, 17.0, true, ink, title);
        self.text(r.right_center() + vec2(7.0, 0.5) * self.s, Align2::LEFT_CENTER, 12.5, false, ink, about);
    }

    /// Black or white, whichever is easier to read on a strip.
    pub fn ink_on(color: Color32) -> Color32 {
        if color == RED || color == BLUE { Color32::WHITE } else { DARK_INK }
    }

    /// A flat button with a thin dark edge.
    pub fn key(&self, r: Rect, c: Color32, hover: bool, down: bool) {
        let c = if down { mix(c, GROOVE, 0.2) } else if hover { mix(c, Color32::WHITE, 0.35) } else { c };
        self.fill(r.expand(1.5 * self.s), 5.0, GROOVE);
        self.fill(r, 4.0, c);
    }

    /// A small red light.
    pub fn lamp(&self, at: Pos2, on: bool) {
        let r = 4.5 * self.s;
        if on {
            self.p.circle_filled(at, r + 3.0 * self.s, LED.gamma_multiply(0.27));
        }
        self.p.circle_filled(at, r, if on { LED } else { LED_OFF });
    }

    /// One character of the red display, in seven segments. `r` is 28 by 44.
    pub fn digit(&self, r: Rect, c: char) {
        const LINES: [[[f32; 2]; 2]; 7] = [
            [[8.0, 4.0], [22.0, 4.0]],
            [[24.0, 7.0], [23.0, 19.0]],
            [[22.0, 25.0], [21.0, 37.0]],
            [[5.0, 40.0], [19.0, 40.0]],
            [[4.0, 25.0], [3.0, 37.0]],
            [[6.0, 7.0], [5.0, 19.0]],
            [[7.0, 22.0], [20.0, 22.0]],
        ];
        let lit: u8 = match c {
            'A' => 0x77,
            'B' | '8' => 0x7f,
            '1' => 0x06,
            '2' => 0x5b,
            '3' => 0x4f,
            '4' => 0x66,
            '5' => 0x6d,
            '6' => 0x7d,
            '7' => 0x07,
            _ => 0,
        };
        // The dark ones first, so that they do not cover the ends of the bright ones.
        for on in [false, true] {
            for (_, line) in LINES.iter().enumerate().filter(|(i, _)| (lit >> i & 1 != 0) == on) {
                let [a, b] = line.map(|[x, y]| r.min + vec2(x, y) * self.s);
                let width = 4.4 * self.s;
                let color = if on { DIGIT } else { DIGIT_OFF };
                if on {
                    self.p.line_segment([a, b], Stroke::new(width * 2.0, DIGIT.gamma_multiply(0.13)));
                }
                self.p.line_segment([a, b], Stroke::new(width, color));
                self.p.circle_filled(a, width / 2.0, color);
                self.p.circle_filled(b, width / 2.0, color);
            }
        }
    }

    /// Writes on the green display.
    pub fn lcd(&self, at: Pos2, align: Align2, size: f32, text: impl ToString) {
        self.p.text(at, align, text, FontId::monospace(size * self.s), LCD_INK);
    }
}

/// A square around a point.
pub fn square(at: Pos2, side: f32) -> Rect {
    Rect::from_center_size(at, Vec2::splat(side))
}
