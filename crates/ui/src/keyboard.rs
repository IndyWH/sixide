//! Playing notes on the computer's keyboard.
//!
//! The home row is the white keys and the row above it the black ones, as in Logic's Musical Typing. Z
//! and X change the octave, C and V how hard the keys are hit. 1, 2 and 3 are the bender: left, right
//! and pushed.

use egui::Key;
use sixide_core::Shared;

const KEYS: [Key; 18] = [
    Key::A, Key::W, Key::S, Key::E, Key::D, Key::F, Key::T, Key::G, Key::Y, Key::H, Key::U, Key::J, Key::K, Key::O,
    Key::L, Key::P, Key::Semicolon, Key::Quote,
];

#[derive(Default)]
pub struct Keyboard {
    /// The note each key is holding, so that a change of octave cannot leave one hanging.
    held: [Option<u8>; KEYS.len()],
    /// -1, 0 or 1, and whether it is pushed.
    bender: (i32, bool),
}

impl Keyboard {
    /// `octave` is that of the A key; 3 is middle C. Returns true if octave or velocity changed.
    pub fn update(&mut self, ctx: &egui::Context, shared: &Shared, octave: &mut i32, velocity: &mut u8, free: bool) -> bool {
        let before = (*octave, *velocity);
        ctx.input(|i| {
            let active = free && i.focused && !i.modifiers.ctrl && !i.modifiers.command && !i.modifiers.alt;
            if active {
                if i.key_pressed(Key::Z) {
                    *octave = (*octave - 1).max(-2);
                }
                if i.key_pressed(Key::X) {
                    *octave = (*octave + 1).min(7);
                }
                if i.key_pressed(Key::C) {
                    *velocity = velocity.saturating_sub(10).max(7);
                }
                if i.key_pressed(Key::V) {
                    *velocity = (*velocity + 10).min(127);
                }
            }
            let down = |key| active && i.key_down(key);
            let bender = (down(Key::Num2) as i32 - down(Key::Num1) as i32, down(Key::Num3));
            if bender.0 != self.bender.0 {
                let [low, high] = [[0, 0], [0, 64], [127, 127]][(bender.0 + 1) as usize];
                shared.midi([0xe0, low, high]);
            }
            if bender.1 != self.bender.1 {
                shared.midi([0xb0, 1, if bender.1 { 127 } else { 0 }]);
            }
            self.bender = bender;
            for (n, key) in KEYS.iter().enumerate() {
                match (down(*key), self.held[n]) {
                    (true, None) => {
                        let note = (*octave + 2) * 12 + n as i32;
                        if let Ok(note @ 0..=127) = u8::try_from(note) {
                            shared.midi([0x90, note, *velocity]);
                            self.held[n] = Some(note);
                        }
                    }
                    (false, Some(note)) => {
                        shared.midi([0x80, note, 0]);
                        self.held[n] = None;
                    }
                    _ => {}
                }
            }
        });
        before != (*octave, *velocity)
    }
}
