//! The user's own sounds. They take the place of built-in ones, and one file keeps them all.

use std::{collections::BTreeMap, fs, path::PathBuf};

use serde::{Deserialize, Serialize};
use sixide_engine::{Model, Sound, sound::PARTS};

use crate::{
    Shared,
    banks::{self, BANK_SIZE, built_in, data_dir, place},
    params::{MODELS, index, params},
};

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    sounds: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    /// "60" or "106".
    synth: String,
    /// "A11" to "B88".
    place: String,
    name: String,
    /// By the names of the parameters, so that a later version can add some.
    values: BTreeMap<String, f32>,
}

/// A sound and its place in the bank of its model.
type Placed = (usize, Sound);

pub fn file() -> PathBuf {
    data_dir().join("sounds.json")
}

fn part_ids() -> impl Iterator<Item = &'static str> {
    params()[index::SOUND..index::SOUND + PARTS.len()].iter().map(|p| p.id.as_str())
}

fn read() -> Result<Vec<Placed>, String> {
    let data = match fs::read(file()) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let file: File = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    if file.version > VERSION {
        return Err("it was written by a newer version".into());
    }
    file.sounds
        .into_iter()
        .map(|e| {
            let slot = (0..BANK_SIZE).find(|i| place(*i) == e.place).ok_or(format!("there is no place {}", e.place))?;
            let model = match MODELS.iter().position(|m| *m == e.synth) {
                Some(0) => Model::J60,
                Some(_) => Model::J106,
                None => return Err(format!("there is no synth {}", e.synth)),
            };
            let mut values = [0.0; PARTS.len()];
            for ((v, id), p) in values.iter_mut().zip(part_ids()).zip(&params()[index::SOUND..]) {
                *v = p.snap(e.values.get(id).copied().unwrap_or(p.default));
            }
            Ok((slot, Sound { name: e.name, model, values }))
        })
        .collect()
}

fn write(sounds: &[Placed]) -> Result<(), String> {
    let entries = sounds
        .iter()
        .map(|(slot, s)| Entry {
            synth: MODELS[s.model as usize].into(),
            place: place(*slot),
            name: s.name.clone(),
            values: part_ids().map(String::from).zip(s.values).collect(),
        })
        .collect();
    let data = serde_json::to_vec_pretty(&File { version: VERSION, sounds: entries }).map_err(|e| e.to_string())?;
    // The old file stays whole until the new one is.
    let new = file().with_extension("new");
    fs::create_dir_all(data_dir()).and_then(|()| fs::write(&new, data)).and_then(|()| fs::rename(&new, file())).map_err(|e| e.to_string())
}

/// The built-in banks with the user's sounds in them.
fn fill(shared: &Shared, sounds: &[Placed]) {
    for model in [Model::J60, Model::J106] {
        let mut bank = built_in(model).to_vec();
        for (slot, sound) in sounds.iter().filter(|(_, s)| s.model == model) {
            bank[*slot] = sound.clone();
        }
        shared.set_bank(model, bank);
    }
}

/// Puts the user's sounds in the banks.
pub fn load(shared: &Shared) -> Result<(), String> {
    fill(shared, &read()?);
    Ok(())
}

/// Saves the sound as it stands under a name, in the bank of its model. If the file is there but cannot
/// be read, nothing is written over it.
pub fn save(shared: &Shared, slot: usize, name: &str) -> Result<(), String> {
    let mut sounds = read()?;
    let sound = Sound { name: name.trim().chars().take(24).collect(), ..shared.sound() };
    let (slot, model) = (slot % BANK_SIZE, sound.model);
    sounds.retain(|(i, s)| (*i, s.model) != (slot, model));
    sounds.push((slot, sound));
    sounds.sort_by_key(|(i, s)| (s.model as usize, *i));
    write(&sounds)?;
    fill(shared, &sounds);
    shared.set_name(name);
    shared.set_slot(model, slot);
    Ok(())
}

/// Gives a place its built-in sound again. The sound that plays stays as it is.
pub fn bring_back(shared: &Shared, model: Model, slot: usize) -> Result<(), String> {
    let mut sounds = read()?;
    sounds.retain(|(i, s)| (*i, s.model) != (slot, model));
    write(&sounds)?;
    fill(shared, &sounds);
    Ok(())
}

/// True if the user's own sound is in this place.
pub fn is_own(sound: &Sound, slot: usize) -> bool {
    banks::built_in(sound.model)[slot % BANK_SIZE] != *sound
}
