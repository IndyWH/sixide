//! What each slider position means: levels, depths, speeds and cutoffs.

use crate::{Model, env::TICK_RATE, tables::CUTOFF_HZ};

/// Straight lines between eleven measured points.
fn between(t: f32, table: &[f32; 11]) -> f32 {
    let at = t * 10.0;
    let i = (at as i32).min(9) as usize;
    table[i] + (at - i as f32) * (table[i + 1] - table[i])
}

/// A level that stays at nothing for the first part of the slider, as the transistors do.
fn soft_start(t: f32, scale: f32, knee: f32, start: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let d = t - start;
    scale * ((d * d + knee * knee).sqrt() + d) * 0.5
}

pub fn sub_level(t: f32, model: Model) -> f32 {
    match model {
        Model::J60 => between(
            t,
            &[0.00285, 0.00285, 0.02512, 0.05820, 0.09661, 0.15139, 0.20654, 0.44158, 0.66834, 0.88106, 1.0],
        ),
        Model::J106 => between(
            t,
            &[0.00154, 0.01251, 0.10875, 0.22125, 0.33576, 0.45206, 0.55750, 0.67178, 0.78447, 0.91132, 1.0],
        ),
    }
}

pub fn noise_level(t: f32, model: Model) -> f32 {
    match model {
        Model::J60 => soft_start(t, 1.1260, 0.0227, 0.1120),
        Model::J106 => soft_start(t, 1.0632, 0.0146, 0.0594),
    }
}

/// How far the LFO moves the pitch, in semitones each way.
pub fn vibrato(t: f32, model: Model) -> f32 {
    match model {
        Model::J60 => between(t, &[0.0, 0.041, 0.132, 0.198, 0.289, 0.405, 0.487, 0.940, 1.440, 2.053, 2.526]),
        Model::J106 => {
            let t = t / (1.0 + 5.0 * t - 5.0 * t * t);
            let i = t * 127.0;
            let c = if i < 3.0 {
                return 0.0;
            } else if i < 64.0 {
                i - 2.0
            } else if i < 96.0 {
                62.0 + 2.0 * (i - 64.0)
            } else {
                f32::min(255.0, 128.0 + 4.0 * (i - 96.0))
            };
            (c / 255.0) * 4.0
        }
    }
}

/// The slider position that gives a stored vibrato byte. The 106 stores what it measures after the
/// slider's own curve.
pub fn vibrato_slider(stored: f32) -> f32 {
    if stored <= 0.0 {
        return 0.0;
    }
    if stored >= 1.0 {
        return 1.0;
    }
    let a = 5.0 * stored;
    let b = 1.0 - 5.0 * stored;
    let c = -stored;
    (-b + (b * b - 4.0 * a * c).sqrt()) / (2.0 * a)
}

/// How far the LFO moves the filter, in semitones each way.
pub fn filter_lfo(t: f32, model: Model) -> f32 {
    match model {
        Model::J60 => t.powf(1.2) * 36.0,
        Model::J106 => t * 42.0,
    }
}

/// The 60's cutoff in Hz.
pub fn cutoff_60(slider: f32) -> f32 {
    const START: f32 = 20000.0;
    const RANGE: f32 = 20000.0;
    let hz = 28.0 * (7.262 * slider).exp();
    if hz > START { START + RANGE * ((hz - START) / RANGE).tanh() } else { hz }
}

/// The 106's cutoff in Hz for the 14-bit number its processor works out, on a voice whose two filter
/// trimmers are off by a little.
#[inline]
pub fn cutoff_106(cv: u16, offset: f32, width: f32) -> f32 {
    let v = (cv as f32 * width + offset + 0.5) as i32;
    CUTOFF_HZ[(v.clamp(0, 16383) >> 2) as usize]
}

/// The cutoff a slider gives by itself.
pub fn cutoff_hz(slider: f32, model: Model) -> f32 {
    match model {
        Model::J60 => cutoff_60(slider),
        Model::J106 => cutoff_106((slider * 0x3f80 as f32) as u16, 0.0, 1.0),
    }
}

/// How fast the pitch glides, in semitones a second. 0 is at once.
pub fn glide_speed(t: f32) -> f32 {
    if t == 0.0 {
        return 0.0;
    }
    let i = t * 127.0;
    let c = if i <= 25.0 {
        255.0 - 8.0 * (i - 1.0)
    } else if i <= 47.0 {
        63.0 - 2.0 * (i - 25.0)
    } else {
        (18.0 * 0.9625f32.powf(i - 48.0)).round()
    };
    c * TICK_RATE / 256.0
}

/// The level slider: -10 to +10 dB.
pub fn level_gain(slider: f32) -> f32 {
    10f32.powf((-10.0 + 20.0 * slider) / 20.0)
}
