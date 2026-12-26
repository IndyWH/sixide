//! MIDI ports.

use std::sync::Arc;

use midir::{Ignore, MidiInput, MidiInputConnection};
use sixide_core::{Settings, Shared};

#[derive(Default)]
pub struct Ports {
    inputs: Vec<String>,
    open: Vec<MidiInputConnection<()>>,
    pub problem: String,
}

impl Ports {
    pub fn new(shared: &Arc<Shared>, settings: &Settings) -> Self {
        let mut p = Self::default();
        p.refresh();
        p.open(shared, settings);
        p
    }

    pub fn inputs(&self) -> &[String] {
        &self.inputs
    }

    pub fn refresh(&mut self) {
        self.inputs = MidiInput::new("Sixide")
            .map(|m| m.ports().iter().filter_map(|p| m.port_name(p).ok()).filter(|n| !is_ours(n)).collect())
            .unwrap_or_default();
    }

    /// Connects to the chosen ports, or to every one until the user makes a choice.
    pub fn open(&mut self, shared: &Arc<Shared>, settings: &Settings) {
        self.open.clear();
        self.problem.clear();
        for name in self.inputs.iter().filter(|n| settings.listens_to(n)) {
            match connect(name, shared) {
                Ok(c) => self.open.push(c),
                Err(e) => self.problem = format!("{name} could not be opened: {e}"),
            }
        }
    }
}

/// Our own ports, and the system's loopback that every Linux machine has.
fn is_ours(name: &str) -> bool {
    name.starts_with("Sixide") || name.starts_with("Midi Through")
}

fn connect(name: &str, shared: &Arc<Shared>) -> Result<MidiInputConnection<()>, String> {
    let mut input = MidiInput::new("Sixide").map_err(|e| e.to_string())?;
    input.ignore(Ignore::TimeAndActiveSense);
    let port = input.ports().into_iter().find(|p| input.port_name(p).as_deref() == Ok(name)).ok_or("it is not plugged in")?;
    let shared = shared.clone();
    input
        .connect(
            &port,
            "Sixide in",
            move |_, data, _| match *data {
                [0xf0, ..] => shared.sysex(data),
                [a, b, c] => shared.midi([a, b, c]),
                [a, b] => shared.midi([a, b, 0]),
                _ => {}
            },
            (),
        )
        .map_err(|e| e.to_string())
}
