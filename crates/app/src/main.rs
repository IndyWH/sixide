//! Sixide as a program of its own: window, sound card and MIDI ports.

#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]

mod audio;
mod limiter;
mod midi;

use std::{fs, sync::Arc};

use sixide_core::{Settings, Shared, banks, own};
use sixide_ui::{Extras, Gui, HEIGHT, WIDTH};
use eframe::egui;

/// The sound card and MIDI ports, with their page in the settings.
struct Ports {
    shared: Arc<Shared>,
    audio: audio::Output,
    midi: midi::Ports,
}

impl Extras for Ports {
    fn settings(&mut self, ui: &mut egui::Ui, settings: &mut Settings) -> bool {
        let mut changed = false;
        ui.heading("Sound");
        ui.horizontal(|ui| {
            ui.label("Play through");
            let now = settings.audio_output.clone();
            egui::ComboBox::from_id_salt("output").selected_text(now.as_deref().unwrap_or("The system's choice")).show_ui(
                ui,
                |ui| {
                    changed |= ui.selectable_value(&mut settings.audio_output, None, "The system's choice").clicked();
                    for name in self.audio.names() {
                        changed |= ui
                            .selectable_value(&mut settings.audio_output, Some(name.clone()), name.as_str())
                            .clicked();
                    }
                },
            );
            if ui.button("Look again").clicked() {
                self.audio.refresh();
                self.midi.refresh();
            }
        });
        ui.horizontal(|ui| {
            ui.label("Buffer");
            for size in [64, 128, 256, 512, 1024] {
                let on = settings.buffer_size.unwrap_or(audio::DEFAULT_BUFFER) == size;
                if ui.selectable_label(on, size.to_string()).clicked() {
                    settings.buffer_size = Some(size);
                    changed = true;
                }
            }
            ui.label("samples. Smaller responds faster, larger crackles less.");
        });
        if changed {
            self.audio.open(&self.shared, settings);
        }
        ui.label(self.audio.status());

        ui.add_space(14.0);
        ui.heading("MIDI");
        ui.label("Listen to:");
        if self.midi.inputs().is_empty() {
            ui.label("No MIDI keyboard found. Plug one in and choose Look again.");
        }
        let mut midi_changed = false;
        for name in self.midi.inputs().to_vec() {
            let mut on = settings.listens_to(&name);
            if ui.checkbox(&mut on, &name).changed() {
                let all = self.midi.inputs();
                let mut chosen: Vec<String> = all.iter().filter(|n| settings.listens_to(n)).cloned().collect();
                chosen.retain(|n| *n != name);
                if on {
                    chosen.push(name);
                }
                settings.midi_inputs = Some(chosen);
                midi_changed = true;
            }
        }
        if midi_changed {
            self.midi.open(&self.shared, settings);
        }
        if !self.midi.problem.is_empty() {
            ui.label(&self.midi.problem);
        }

        ui.add_space(14.0);
        ui.heading("Computer keyboard");
        ui.label("A S D F G H J K L play the white keys, W E T Y U O P the black ones.");
        ui.label("Z and X change the octave. C and V change how hard the keys are struck. Escape stops all sound.");
        ui.label("1 and 2 bend the pitch down and up, and 3 pushes the bender, which brings in the LFO.");
        ui.label("The space bar plays the line of chords. The left and right arrows step through the sounds.");
        ui.label(format!(
            "Now: the A key plays C{}, velocity {}.",
            settings.keyboard_octave, settings.keyboard_velocity
        ));
        changed || midi_changed
    }

    fn restart(&mut self, settings: &Settings) {
        self.audio.open(&self.shared, settings);
    }
}

struct App {
    gui: Gui,
    ports: Ports,
    /// A picture to take of the window, for checks without a person: file, page and frames to wait.
    shot: Option<(String, u32)>,
    /// Whether the window was made to fit the screen.
    fitted: bool,
    /// When the session was last written, and what was written.
    saved: (f64, Vec<u8>),
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.fit(&ctx);
        self.ports.audio.recover(&self.ports.shared, &self.gui.settings);
        self.gui.show(ui, Some(&mut self.ports));
        self.keep_session(ctx.input(|i| i.time));
        self.take_shot(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.gui.settings.zoom = self.gui.scale;
        let _ = self.gui.settings.save();
        self.saved.0 = f64::MIN;
        self.keep_session(0.0);
    }
}

impl App {
    /// Makes the window smaller, once, if it is too tall for the screen.
    fn fit(&mut self, ctx: &egui::Context) {
        /// Room for a menu bar, a title bar and a dock or taskbar.
        const AROUND: f32 = 100.0;
        if self.fitted {
            return;
        }
        let Some(screen) = ctx.input(|i| i.viewport().monitor_size).filter(|s| s.y > 300.0) else { return };
        self.fitted = true;
        let zoom = ((screen.y - AROUND) / HEIGHT).min(screen.x / WIDTH);
        if zoom < self.gui.settings.zoom {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(WIDTH, HEIGHT) * zoom.max(0.5)));
        }
    }

    /// Writes the session every few seconds if it changed, so that a crash or a power cut costs little.
    fn keep_session(&mut self, now: f64) {
        if now - self.saved.0 < 5.0 {
            return;
        }
        self.saved.0 = now;
        let state = self.gui.shared.save_state();
        if state != self.saved.1 {
            let file = session_file();
            let tmp = file.with_extension("tmp");
            let _ = fs::create_dir_all(banks::data_dir());
            if fs::write(&tmp, &state).and_then(|()| fs::rename(&tmp, &file)).is_ok() {
                self.saved.1 = state;
            }
        }
    }

    fn take_shot(&mut self, ctx: &egui::Context) {
        let Some((path, wait)) = &mut self.shot else { return };
        ctx.request_repaint();
        if *wait > 0 {
            *wait -= 1;
            return;
        }
        let path = std::mem::take(path);
        self.shot = None;
        let window = ctx.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |image| {
            let mut data = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            data.extend(image.pixels.iter().flat_map(|p| [p.r(), p.g(), p.b()]));
            let _ = fs::write(path, data);
            window.send_viewport_cmd(egui::ViewportCommand::Close);
        })));
    }
}

/// The sound and settings of the last time, which the next start picks up.
fn session_file() -> std::path::PathBuf {
    banks::data_dir().join("session.json")
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("Sixide {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    // --shot FILE [PAGE] draws the window once, saves it as a .ppm picture and quits.
    let shot = args.iter().position(|a| a == "--shot").and_then(|i| args.get(i + 1).cloned().map(|f| (f, args.get(i + 2).cloned())));

    let settings = Settings::load();
    let shared = Shared::new();
    let trouble = own::load(&shared).err();
    if let Ok(data) = fs::read(session_file()) {
        let _ = shared.load_state(&data);
    }
    let zoom = settings.zoom.clamp(0.4, 4.0);
    let size = [WIDTH * zoom, HEIGHT * zoom];
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Sixide")
            .with_app_id("sixide")
            .with_icon(egui::IconData {
                rgba: include_bytes!("../../../assets/icon/sixide-64.rgba").to_vec(),
                width: 64,
                height: 64,
            })
            .with_inner_size(size)
            .with_min_inner_size([WIDTH * 0.5, HEIGHT * 0.5]),
        ..Default::default()
    };
    eframe::run_native(
        "Sixide",
        options,
        Box::new(move |cc| {
            Gui::setup(&cc.egui_ctx);
            let audio = audio::Output::new(&shared, &settings, &cc.egui_ctx);
            let midi = midi::Ports::new(&shared, &settings);
            let mut gui = Gui::new(shared.clone(), settings, true);
            if let Some(e) = trouble {
                gui.tell(format!("Your own sounds could not be read, so only the built-in ones are here: {e}"));
            }
            let shot = shot.map(|(file, page)| {
                gui.open(page.as_deref().unwrap_or(""));
                (file, 25)
            });
            Ok(Box::new(App { gui, ports: Ports { shared, audio, midi }, fitted: shot.is_some(), shot, saved: Default::default() }))
        }),
    )
}
