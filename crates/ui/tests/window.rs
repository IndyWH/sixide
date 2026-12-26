//! Drives the window with a pretend mouse and keyboard.

use std::sync::Arc;

use sixide_core::{Command, Settings, Shared, banks, engine::Model, own, params::{index as ix, params}};
use sixide_ui::{Extras, Gui, HEIGHT, Overlay, Page, WIDTH};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};

struct Window {
    ctx: egui::Context,
    gui: Gui,
    time: f64,
}

impl Window {
    fn new() -> Self {
        // Banks and settings go to a folder of their own, and no file manager is started.
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let dir = std::env::temp_dir().join(format!("sixide-test-{}", std::process::id()));
            // SAFETY: runs once, before any test reads the environment.
            unsafe {
                std::env::set_var("XDG_DATA_HOME", &dir);
                std::env::set_var("HOME", &dir);
                std::env::set_var("APPDATA", &dir);
                std::env::set_var("PATH", "");
            }
        });
        let ctx = egui::Context::default();
        Gui::setup(&ctx);
        let mut w = Self { ctx, gui: Gui::new(Shared::new(), Settings::default(), true), time: 0.0 };
        w.frame(vec![]);
        w
    }

    fn shared(&self) -> Arc<Shared> {
        self.gui.shared.clone()
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.03;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, HEIGHT))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let gui = &mut self.gui;
        // Nothing is drawn, so the pictures egui hands over are not needed.
        self.ctx.run_ui(input, |ui| gui.show(ui, None)).textures_delta.clear();
    }

    fn button(&mut self, at: Pos2, pressed: bool) {
        self.frame(vec![Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }

    fn click(&mut self, x: f32, y: f32) {
        self.drag((x, y), (x, y));
        self.time += 1.0; // two clicks are not a double click
    }

    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        let (a, b) = (pos2(from.0, from.1), pos2(to.0, to.1));
        self.frame(vec![Event::PointerMoved(a)]);
        self.button(a, true);
        if a != b {
            for i in 1..=10 {
                self.frame(vec![Event::PointerMoved(a + (b - a) * i as f32 / 10.0)]);
            }
        }
        self.button(b, false);
        self.frame(vec![]);
    }

    fn key(&mut self, key: Key, pressed: bool) {
        self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }]);
    }
}


fn values(s: &Shared, all: &[usize]) -> Vec<f32> {
    all.iter().map(|i| s.value(*i)).collect()
}

#[test]
fn every_slider_follows_the_mouse() {
    let mut w = Window::new();
    let s = w.shared();
    for (i, x, top, h) in [
        (ix::WIDTH, 64.5, 318.0, 116.0),
        (ix::SUB, 133.5, 318.0, 116.0),
        (ix::NOISE, 202.5, 318.0, 116.0),
        (ix::VIBRATO, 271.5, 318.0, 116.0),
        (ix::CUTOFF, 572.8, 318.0, 116.0),
        (ix::RESONANCE, 642.4, 318.0, 116.0),
        (ix::FILTER_ENV, 712.0, 318.0, 116.0),
        (ix::FILTER_LFO, 781.6, 318.0, 116.0),
        (ix::FILTER_KEYS, 851.2, 318.0, 116.0),
        (ix::LEVEL, 964.0, 323.0, 116.0),
        (ix::LFO_RATE, 170.0, 526.0, 160.0),
        (ix::LFO_DELAY, 220.0, 526.0, 160.0),
        (ix::ATTACK, 536.3, 526.0, 160.0),
        (ix::DECAY, 588.8, 526.0, 160.0),
        (ix::SUSTAIN, 641.3, 526.0, 160.0),
        (ix::RELEASE, 693.8, 526.0, 160.0),
        (ix::BEND_PITCH, 878.0, 526.0, 142.0),
        (ix::BEND_FILTER, 918.0, 526.0, 142.0),
        (ix::BEND_LFO, 958.0, 526.0, 142.0),
    ] {
        // A press brings the cap to the mouse.
        s.set(i, 0.0);
        w.click(x, top + h / 2.0);
        assert!((s.value(i) - 0.5).abs() < 0.01, "{}: {}", params()[i].id, s.value(i));
        // It then stays under the mouse, up to the ends and back.
        let at = |v: f32| (x, top + 8.5 + (1.0 - v) * (h - 17.0));
        w.drag(at(0.5), at(0.8));
        assert!((s.value(i) - 0.8).abs() < 0.01, "{}: {}", params()[i].id, s.value(i));
        w.drag(at(0.8), (x, top - 60.0));
        assert_eq!(s.value(i), 1.0);
        w.drag(at(1.0), (x, top + h + 60.0));
        assert_eq!(s.value(i), 0.0);
    }
    assert!(s.is_edited());
}

#[test]
fn a_double_click_brings_the_saved_value_back() {
    let mut w = Window::new();
    let s = w.shared();
    let saved = s.value(ix::CUTOFF);
    w.click(572.8, 340.0);
    assert_ne!(s.value(ix::CUTOFF), saved);
    for _ in 0..2 {
        w.button(pos2(572.8, 340.0), true);
        w.button(pos2(572.8, 340.0), false);
    }
    assert_eq!(s.value(ix::CUTOFF), saved);
}

#[test]
fn every_button_does_what_it_says() {
    let mut w = Window::new();
    let s = w.shared();
    for (i, x, y) in [(ix::PULSE_ON, 61.0, 277.0), (ix::SAW_ON, 128.0, 277.0), (ix::SUB_ON, 195.0, 277.0)] {
        let before = s.is_on(i);
        w.click(x, y);
        assert_ne!(s.is_on(i), before);
        w.click(x, y);
        assert_eq!(s.is_on(i), before);
    }
    let choices: &[(usize, &[(f32, f32)])] = &[
        (ix::OCTAVE, &[(273.0, 277.0), (324.0, 277.0), (375.0, 277.0)]),
        (ix::WIDTH_BY, &[(352.0, 338.0), (352.0, 375.0), (352.0, 412.0)]),
        (ix::HPF, &[(468.0, 200.0), (468.0, 275.0), (468.0, 349.0), (468.0, 423.0)]),
        (ix::ENV_WAY, &[(683.0, 277.0), (752.0, 277.0)]),
        (ix::AMP, &[(964.0, 188.0), (964.0, 236.0)]),
        (ix::LFO_START, &[(86.0, 653.0), (86.0, 697.0)]),
        (ix::KEYS, &[(1034.0, 549.0), (1126.0, 549.0)]),
        (ix::VOICES, &[(1010.0, 611.0), (1056.0, 611.0), (1102.0, 611.0), (1148.0, 611.0)]),
        (ix::VELOCITY, &[(1034.0, 673.0), (1126.0, 673.0)]),
    ];
    for (i, places) in choices {
        for (n, (x, y)) in places.iter().enumerate().rev() {
            w.click(*x, *y);
            assert_eq!(s.value(*i), n as f32, "{}", params()[*i].id);
        }
    }
    let chorus = |s: &Shared| (s.is_on(ix::CHORUS_1), s.is_on(ix::CHORUS_2));
    for (y, want) in [(358.0, (true, false)), (426.0, (false, true)), (290.0, (false, false))] {
        w.click(1106.0, y);
        assert_eq!(chorus(&s), want);
    }
    // The knobs.
    for (i, y) in [(ix::VOLUME, 540.0), (ix::GLIDE, 613.0), (ix::AGE, 686.0)] {
        let before = s.value(i);
        w.drag((778.0, y), (778.0, y - 40.0));
        assert!(s.value(i) > before + 0.15, "{}", params()[i].id);
    }
}

#[test]
fn the_dots_shape_the_envelope() {
    let mut w = Window::new();
    let s = w.shared();
    for (i, v) in [(ix::ATTACK, 0.5), (ix::DECAY, 0.5), (ix::SUSTAIN, 0.5), (ix::RELEASE, 0.5)] {
        s.set(i, v);
    }
    let all = [ix::ATTACK, ix::DECAY, ix::SUSTAIN, ix::RELEASE];
    // Attack: 8 + 31 across, at the top.
    w.drag((274.0 + 39.0, 534.0), (274.0 + 70.0, 534.0));
    assert!((s.value(ix::ATTACK) - 1.0).abs() < 0.02, "{:?}", values(&s, &all));
    w.drag((274.0 + 160.0, 510.0 + 104.0), (274.0 + 160.0, 510.0 + 64.0));
    assert!((s.value(ix::SUSTAIN) - 0.75).abs() < 0.02, "{:?}", values(&s, &all));
    w.drag((274.0 + 195.0, 694.0), (274.0 + 166.0, 694.0));
    assert!(s.value(ix::RELEASE) < 0.02, "{:?}", values(&s, &all));
}

#[test]
fn sounds_are_chosen_on_the_panel() {
    let mut w = Window::new();
    let s = w.shared();
    let is = |s: &Shared, m: Model, slot: usize| s.sound() == banks::built_in(m)[slot] && s.slot() == slot;
    // The seventh button is Choir.
    w.click(980.0, 749.0);
    assert!(is(&s, Model::J106, 6) && s.name() == "Choir");
    // The next group, without a new sound until one is clicked.
    w.click(57.0, 785.0);
    assert!(is(&s, Model::J106, 6) && w.gui.group == 1);
    w.click(160.0, 749.0);
    assert!(is(&s, Model::J106, 32));
    // The arrows, also past the end, and the rows follow.
    w.click(644.0, 47.0);
    assert!(is(&s, Model::J106, 31));
    w.frame(vec![]);
    assert_eq!(w.gui.group, 0);
    s.select(Model::J106, 127);
    w.click(696.0, 47.0);
    assert!(is(&s, Model::J106, 0));
    // The other synth, and back to where this one was.
    s.select(Model::J106, 77);
    w.click(872.0, 109.0);
    assert!(is(&s, Model::J60, 0));
    w.click(926.0, 109.0);
    assert!(is(&s, Model::J106, 77));
    w.frame(vec![]);
    assert_eq!(w.gui.group, 2);
    // From the page with all of them.
    w.click(765.0, 47.0);
    assert_eq!(w.gui.overlay, Overlay::Sounds);
    w.click(90.0, 190.0);
    assert!(is(&s, Model::J106, 0));
    w.click(500.0, 127.0);
    w.click(90.0, 190.0);
    assert!(is(&s, Model::J60, 0));
    w.key(Key::Escape, true);
    assert_eq!(w.gui.overlay, Overlay::None);
}

/// For the tests that save sounds, as they share a folder.
static FOLDER: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn a_sound_is_saved_and_the_built_in_one_comes_back() {
    let _turn = FOLDER.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = Window::new();
    let s = w.shared();
    s.set(ix::CUTOFF, 0.9);
    let made = s.sound();
    w.click(843.0, 47.0);
    assert_eq!(w.gui.overlay, Overlay::Save);
    // The second place of the second row, then Save.
    w.click(380.0, 430.0);
    w.click(1006.0, 640.0);
    assert_eq!((s.slot(), s.is_edited()), (9, false));
    let again = Shared::new();
    own::load(&again).unwrap();
    assert_eq!(again.bank(Model::J106)[9], made);
    // The same place holds a sound of one's own now, which can go.
    w.click(250.0, 608.0);
    own::load(&again).unwrap();
    assert_eq!(again.bank(Model::J106)[9], banks::built_in(Model::J106)[9]);
    assert_eq!(s.sound(), made, "what plays stays as it is");
}

/// Everything the keyboard sent since the last time.
fn take(w: &Window) -> Vec<[u8; 3]> {
    let mut v = Vec::new();
    while let Some(c) = w.gui.shared.commands.pop() {
        if let Command::Midi(m) = c {
            v.push(m);
        }
    }
    v
}

#[test]
fn the_computer_keyboard_plays_and_lets_go() {
    let mut w = Window::new();
    take(&w);
    w.key(Key::D, true);
    assert_eq!(take(&w), [[0x90, 64, 100]]);
    w.key(Key::X, true); // an octave up while the note is held
    w.key(Key::D, false);
    assert_eq!(take(&w), [[0x80, 64, 0]]);
    // The bender.
    for (key, down, up) in [
        (Key::Num1, [0xe0, 0, 0], [0xe0, 0, 64]),
        (Key::Num2, [0xe0, 127, 127], [0xe0, 0, 64]),
        (Key::Num3, [0xb0, 1, 127], [0xb0, 1, 0]),
    ] {
        w.key(key, true);
        assert_eq!(take(&w), [down]);
        w.key(key, false);
        assert_eq!(take(&w), [up]);
    }
    w.key(Key::W, true);
    w.key(Key::Num2, true);
    assert_eq!(take(&w), [[0x90, 73, 100], [0xe0, 127, 127]]);
    // Leaving the window lets go of everything.
    w.time += 0.03;
    let gui = &mut w.gui;
    let input = RawInput { focused: false, time: Some(w.time), ..Default::default() };
    w.ctx.run_ui(input, |ui| gui.show(ui, None)).textures_delta.clear();
    assert_eq!(take(&w), [[0xe0, 0, 64], [0x80, 73, 0]]);
}

#[test]
fn the_synth_starts_again_for_a_new_quality() {
    struct Times(Vec<(u8, bool)>);
    impl Extras for Times {
        fn settings(&mut self, _: &mut egui::Ui, _: &mut Settings) -> bool {
            false
        }
        fn restart(&mut self, s: &Settings) {
            self.0.push((s.oversample, s.wave_tables));
        }
    }
    let _turn = FOLDER.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = Window::new();
    let mut times = Times(vec![]);
    w.gui.open("Sound and size");
    w.frame(vec![]);
    for (x, y) in [(490.0, 303.0), (400.0, 429.0)] {
        for pressed in [true, false] {
            w.time += 0.03;
            let events = vec![Event::PointerMoved(pos2(x, y)), Event::PointerButton { pos: pos2(x, y), button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }];
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, HEIGHT))), time: Some(w.time), events, ..Default::default() };
            let gui = &mut w.gui;
            w.ctx.run_ui(input, |ui| gui.show(ui, Some(&mut times))).textures_delta.clear();
        }
    }
    assert_eq!(times.0, [(4, false), (4, true)]);
}

#[test]
fn the_arp_has_a_tab_and_its_light_is_a_switch() {
    use ix::{ARP, arp};
    let mut w = Window::new();
    let s = w.shared();
    let on = |s: &Shared| s.is_on(ARP + arp::ON);
    // The light switches the arp and leaves the page where it is.
    w.click(187.0, 109.0);
    assert!(on(&s) && w.gui.page == Page::Synth);
    w.click(135.0, 109.0);
    assert!(on(&s) && w.gui.page == Page::Arp);
    w.click(187.0, 109.0);
    assert!(!on(&s) && w.gui.page == Page::Arp);

    // The third light of the pulse.
    w.click(212.0, 397.0);
    assert_eq!(s.arp_flips.load(std::sync::atomic::Ordering::Relaxed), 0b100);
    // The next shape, and round from the last to the first.
    w.click(719.0, 563.0);
    assert_eq!(s.value(ARP + arp::SHAPE), 8.0);
    s.set(ARP + arp::SHAPE, 48.0);
    w.click(719.0, 563.0);
    assert_eq!(s.value(ARP + arp::SHAPE), 1.0);
    // Density follows the mouse.
    w.drag((787.0, 512.0), (787.0, 552.0));
    assert!(s.value(ARP + arp::DENSITY) < 70.0);
    let dice = s.value(ARP + arp::DICE);
    w.click(1085.0, 693.0);
    assert_ne!(s.value(ARP + arp::DICE), dice);
    w.click(60.0, 109.0);
    assert_eq!(w.gui.page, Page::Synth);
}

/// Clicks, drags and types everywhere, on every page. Nothing may panic.
#[test]
fn a_monkey_at_the_controls() {
    let _turn = FOLDER.lock().unwrap_or_else(|e| e.into_inner());
    let mut w = Window::new();
    let mut seed = 7u64;
    let mut r = |n: u32| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as u32 % n
    };
    let pages = ["", "arp", "arp", "chords", "chord sets", "synth", "synth", "synth", "sounds", "save", "Playing", "Sound and size", "About"];
    for i in 0..2500 {
        if i % 25 == 0 {
            w.gui.open("");
            w.gui.open(pages[r(pages.len() as u32) as usize]);
        }
        let at = |r: &mut dyn FnMut(u32) -> u32| (r(WIDTH as u32) as f32, r(HEIGHT as u32) as f32);
        match r(8) {
            0..=3 => {
                let (x, y) = at(&mut r);
                w.click(x, y);
            }
            4 | 5 => {
                let (a, b) = (at(&mut r), at(&mut r));
                w.drag(a, b);
            }
            6 => {
                let (x, y) = at(&mut r);
                let (delta, unit) = (vec2(0.0, r(200) as f32 - 100.0), egui::MouseWheelUnit::Point);
                w.frame(vec![Event::PointerMoved(pos2(x, y))]);
                w.frame(vec![Event::MouseWheel { unit, delta, modifiers: Modifiers::NONE, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel }]);
            }
            _ => {
                let key = [Key::A, Key::Num3, Key::ArrowLeft, Key::ArrowRight, Key::Escape, Key::Z][r(6) as usize];
                w.key(key, true);
                w.frame(vec![Event::Text("ö9 -".into())]);
                w.key(key, false);
            }
        }
    }
    // The state it leaves behind can be saved and read again.
    let s = w.shared();
    Shared::new().load_state(&s.save_state()).unwrap();
}

#[test]
fn the_chords_can_be_chosen_edited_and_undone() {
    use sixide_core::{
        AudioCore,
        params::index::{ARP, CHORDS, arp, chords},
    };
    use std::sync::atomic::Ordering::Relaxed;
    let mut w = Window::new();
    let s = w.shared();
    let mut core = AudioCore::new(s.clone(), 48000.0);
    let play = |core: &mut AudioCore| core.process([&mut [0f32; 480], &mut [0f32; 480]], &[]);
    let line = |s: &sixide_core::Shared| -> Vec<String> {
        let (song, key) = (s.song(), s.value(CHORDS + chords::KEY) as u8);
        let part = s.value(CHORDS + chords::PART) as usize;
        song.parts[part].blocks().iter().map(|b| song.pads[b.pad as usize].name(key, song.minor)).collect()
    };
    w.click(255.0, 109.0);
    assert!(w.gui.page == Page::Chords && !s.is_on(CHORDS + chords::ON));
    w.click(321.0, 109.0);
    assert!(s.is_on(CHORDS + chords::ON), "the light on the tab is a switch");
    assert_eq!(line(&s), ["C", "G", "Am", "F"]);

    // The list of sets.
    w.click(146.0, 189.0);
    w.click(505.0, 391.0);
    assert_eq!(line(&s), ["D", "Bm", "Em", "A"]);
    assert_eq!((s.value(CHORDS + chords::KEY), s.value(ARP + arp::TEMPO)), (2.0, 107.0));
    w.click(241.0, 237.0);
    assert_eq!(line(&s), ["E♭", "Cm", "Fm", "B♭"], "a key higher");

    // A pad sounds while the mouse is down, and only then. The line is full, so it stays.
    w.frame(vec![Event::PointerMoved(pos2(550.0, 240.0))]);
    w.button(pos2(550.0, 240.0), true);
    (0..10).for_each(|_| play(&mut core));
    assert_eq!(s.meters.chord_pad.load(Relaxed), 2);
    w.button(pos2(550.0, 240.0), false);
    w.frame(vec![]);
    play(&mut core);
    assert_eq!(s.meters.chord_pad.load(Relaxed), u8::MAX);
    assert_eq!(line(&s).len(), 4);

    // A chord of the line is marked, changed, shortened, moved and taken away.
    w.click(460.0, 570.0);
    w.click(660.0, 240.0);
    assert_eq!(line(&s), ["E♭", "B♭", "Fm", "B♭"]);
    w.click(645.0, 459.0);
    let block = |s: &sixide_core::Shared, i: usize| s.song().parts[0].blocks()[i];
    assert_eq!((block(&s, 1).start, block(&s, 1).len), (32, 8));
    w.drag((350.0, 580.0), (421.0, 580.0));
    assert_eq!((block(&s, 1).start, block(&s, 1).len), (40, 8), "two beats later");
    w.drag((456.0, 580.0), (491.0, 580.0));
    assert_eq!((block(&s, 1).start, block(&s, 1).len), (40, 12), "a beat longer");
    w.click(1021.0, 459.0);
    assert_eq!(line(&s), ["E♭", "Fm", "B♭"]);
    for _ in 0..5 {
        w.click(1098.0, 459.0);
    }
    assert_eq!(line(&s), ["E♭", "Cm", "Fm", "B♭"], "back, step by step");
    w.click(1098.0, 459.0);
    assert_eq!((line(&s).join(" "), s.value(ARP + arp::TEMPO)), ("C G Am F".into(), 120.0));

    // An empty part fills up from the pads.
    w.click(187.0, 459.0);
    for x in [328.0, 660.0, 550.0] {
        w.click(x, 240.0);
    }
    assert_eq!(line(&s), ["C", "F", "Em"]);

    // A chord from the keys.
    s.midi([0x90, 62, 90]);
    s.midi([0x90, 66, 90]);
    s.midi([0x90, 69, 90]);
    play(&mut core);
    w.click(204.0, 371.0);
    assert_eq!(line(&s), ["C", "F", "D"]);

    // Space plays and stops.
    for (space, on) in [(true, true), (false, true), (true, false), (false, false)] {
        w.key(Key::Space, space);
        assert_eq!(s.playing.load(Relaxed), on);
    }
    w.click(1005.0, 110.0);
    assert!(s.playing.load(Relaxed));
    play(&mut core);
    w.frame(vec![]);
    w.click(1005.0, 110.0);
    assert!(!s.playing.load(Relaxed));
}
