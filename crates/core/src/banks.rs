//! The sounds that come with Sixide.

use std::{path::PathBuf, sync::OnceLock};

use sixide_engine::{
    Model, Param, Sound,
    sound::{PARTS, from_byte},
};

/// How the columns of the files follow each other, after the place and the name.
const COLUMNS: [Param; PARTS.len()] = {
    use Param::*;
    [
        LfoRate, LfoDelay, LfoByHand, Vibrato, Width, WidthBy, Sub, Noise, PulseOn, SawOn, SubOn, Octave, Hpf, Cutoff,
        Resonance, FilterEnv, EnvDown, FilterLfo, FilterKeys, Level, Gate, Attack, Decay, Sustain, Release, ChorusI, ChorusII,
    ]
};

/// Sounds in a bank: A11 to A88 and B11 to B88.
pub const BANK_SIZE: usize = 128;

fn read(text: &str, model: Model) -> Vec<Sound> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|line| {
            let mut parts = line.split(',').skip(1);
            let name = parts.next().unwrap_or_default().to_string();
            let mut values = [0.0; PARTS.len()];
            for (p, v) in COLUMNS.iter().zip(parts) {
                let i = PARTS.iter().position(|q| q == p).unwrap_or_default();
                values[i] = from_byte(*p, v.parse().unwrap_or_default(), model);
            }
            Sound { name, model, values }
        })
        .collect()
}

/// The built-in bank for a model.
pub fn built_in(model: Model) -> &'static [Sound] {
    static B60: OnceLock<Vec<Sound>> = OnceLock::new();
    static B106: OnceLock<Vec<Sound>> = OnceLock::new();
    match model {
        Model::J60 => B60.get_or_init(|| read(include_str!("../../../assets/sounds/60.csv"), model)),
        Model::J106 => B106.get_or_init(|| read(include_str!("../../../assets/sounds/106.csv"), model)),
    }
}

/// A sound's place as the hardware shows it: A11 to B88.
pub fn place(index: usize) -> String {
    format!("{}{}{}", ['A', 'B'][index / 64 % 2], index / 8 % 8 + 1, index % 8 + 1)
}

/// The user's data folder, where settings are kept.
pub fn data_dir() -> PathBuf {
    base_dir().join("Sixide")
}

fn base_dir() -> PathBuf {
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support")
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default()
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home().join(".local/share"))
    }
}
