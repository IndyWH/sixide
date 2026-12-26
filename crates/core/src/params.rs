//! Every parameter: what it is called, how far it goes, and what it changes.

use std::{collections::HashMap, sync::OnceLock};

use sixide_engine::{Model, Param as Set, curves, env, lfo};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Float,
    Int,
    Bool,
    Choice(&'static [&'static str]),
}

/// What a parameter changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Part of the sound: it is stored with it.
    Sound(Set),
    /// Belongs to the player and not to the sound.
    Play(Set),
    Transpose,
    /// Chords or one note.
    Keys,
    /// Notes at once.
    Voices,
    /// Hitting a key harder makes it louder.
    Velocity,
    /// The arp and the chords read all their settings at once.
    Arp,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub id: String,
    pub name: String,
    /// A folder for hosts that show parameters as a tree.
    pub group: String,
    pub kind: Kind,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub target: Target,
}

pub const MODELS: &[&str] = &["60", "106"];
pub const OCTAVES: &[&str] = &["16'", "8'", "4'"];
pub const WIDTH_BY: &[&str] = &["LFO", "Hand", "Env"];
pub const LFO_STARTS: &[&str] = &["With a key", "By hand"];
pub const ENV_WAYS: &[&str] = &["Up", "Down"];
pub const AMPS: &[&str] = &["Envelope", "On, off"];
/// What the low cut's four positions are called on the 106. The 60 has other ones: see [`hpf_name`].
pub const HPF: &[&str] = &["1", "2", "3", "4"];
pub const KEYS: &[&str] = &["Chords", "One note"];
pub const VOICES: &[&str] = &["6", "8", "10", "16"];
pub const ARP_HOLDS: &[&str] = &["Stop", "Keep playing", "Collect notes", "Keys on and off"];
pub const ARP_RATES: &[&str] = &["1/4", "1/8", "1/8T", "1/16", "1/16T", "1/32"];
pub const ARP_STARTS: &[&str] = &["Restart", "In time"];
/// The major key that has the same notes, as letters go.
pub const CHORD_KEYS: &[&str] = &["C", "Db", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
pub const CHORD_PARTS: &[&str] = &["A", "B", "C", "D", "E", "F", "G", "H"];
pub const CHORD_BASS: &[&str] = &["As written", "Add a deep root", "Leave out"];
const ON_OFF: &[&str] = &["Off", "On"];

/// Where each parameter sits in the list.
pub mod index {
    pub const VOLUME: usize = 0;
    pub const AGE: usize = 1;
    pub const GLIDE: usize = 2;
    pub const TUNE: usize = 3;
    pub const TRANSPOSE: usize = 4;
    pub const BEND_PITCH: usize = 5;
    pub const BEND_FILTER: usize = 6;
    pub const BEND_LFO: usize = 7;
    pub const KEYS: usize = 8;
    pub const VOICES: usize = 9;
    pub const VELOCITY: usize = 10;
    /// Before the sound, as the sliders mean different things on the two models.
    pub const MODEL: usize = 11;
    /// The parts of the sound, in the order of the engine's `PARTS`.
    pub const SOUND: usize = 12;
    pub const LFO_RATE: usize = SOUND;
    pub const LFO_DELAY: usize = SOUND + 1;
    pub const VIBRATO: usize = SOUND + 2;
    pub const WIDTH: usize = SOUND + 3;
    pub const SUB: usize = SOUND + 4;
    pub const NOISE: usize = SOUND + 5;
    pub const HPF: usize = SOUND + 6;
    pub const CUTOFF: usize = SOUND + 7;
    pub const RESONANCE: usize = SOUND + 8;
    pub const FILTER_ENV: usize = SOUND + 9;
    pub const FILTER_LFO: usize = SOUND + 10;
    pub const FILTER_KEYS: usize = SOUND + 11;
    pub const LEVEL: usize = SOUND + 12;
    pub const ATTACK: usize = SOUND + 13;
    pub const DECAY: usize = SOUND + 14;
    pub const SUSTAIN: usize = SOUND + 15;
    pub const RELEASE: usize = SOUND + 16;
    pub const PULSE_ON: usize = SOUND + 17;
    pub const SAW_ON: usize = SOUND + 18;
    pub const SUB_ON: usize = SOUND + 19;
    pub const CHORUS_1: usize = SOUND + 20;
    pub const CHORUS_2: usize = SOUND + 21;
    pub const OCTAVE: usize = SOUND + 22;
    pub const LFO_START: usize = SOUND + 23;
    pub const WIDTH_BY: usize = SOUND + 24;
    pub const ENV_WAY: usize = SOUND + 25;
    pub const AMP: usize = SOUND + 26;
    pub const ARP: usize = SOUND + sixide_engine::sound::PARTS.len();
    pub const CHORDS: usize = ARP + arp::SIZE;
    pub const COUNT: usize = CHORDS + chords::SIZE;

    /// The settings of the chord sequencer, counted from `CHORDS`.
    pub mod chords {
        pub const ON: usize = 0;
        pub const PART: usize = 1;
        pub const KEY: usize = 2;
        pub const SMOOTH: usize = 3;
        pub const STRUM: usize = 4;
        pub const SPREAD: usize = 5;
        pub const LOUDNESS: usize = 6;
        pub const HUMAN: usize = 7;
        pub const OCTAVE: usize = 8;
        pub const BASS: usize = 9;
        pub const KEYS: usize = 10;
        pub const SIZE: usize = 11;
    }

    /// The arp's settings, counted from `ARP`.
    pub mod arp {
        pub const ON: usize = 0;
        pub const HOLD: usize = 1;
        pub const TEMPO: usize = 2;
        pub const RATE: usize = 3;
        pub const START: usize = 4;
        pub const STEPS: usize = 5;
        pub const SWING: usize = 6;
        pub const HUMAN: usize = 7;
        pub const PULSE_ON: usize = 8;
        pub const PULSE_NOTES: usize = 9;
        pub const BEATS: usize = 10;
        pub const TURN: usize = 11;
        pub const PULSE_LENGTH: usize = 12;
        pub const PULSE_LOUDNESS: usize = 13;
        pub const PULSE_OCTAVE: usize = 14;
        pub const RUN_ON: usize = 15;
        pub const SHAPE: usize = 16;
        pub const DENSITY: usize = 17;
        pub const SHIFT: usize = 18;
        pub const OCTAVES: usize = 19;
        pub const RUN_LENGTH: usize = 20;
        pub const RUN_LOUDNESS: usize = 21;
        pub const RUN_OCTAVE: usize = 22;
        pub const EXTRA: usize = 23;
        pub const REPEATS: usize = 24;
        pub const LEAPS: usize = 25;
        pub const ONLY_RUN: usize = 26;
        pub const DICE: usize = 27;
        pub const SIZE: usize = 28;
    }
}

fn param(id: &str, name: &str, group: &str, kind: Kind, range: (f32, f32), default: f32, target: Target) -> Param {
    let (min, max) = match kind {
        Kind::Bool => (0.0, 1.0),
        Kind::Choice(c) => (0.0, c.len() as f32 - 1.0),
        _ => range,
    };
    Param { id: id.into(), name: name.into(), group: group.into(), kind, min, max, default, target }
}

fn build() -> Vec<Param> {
    use Kind::*;
    use Target::*;
    use sixide_engine::arp::pattern::{PULSE_NOTES, SHAPES};
    let mut v = Vec::with_capacity(index::COUNT);
    let all = (0.0, 1.0);
    // KR-106 starts at 5. That is too loud for a sound card as soon as a few keys are down.
    v.push(param("volume", "Volume", "Playing", Float, all, 0.43, Play(Set::Volume)));
    v.push(param("age", "Age", "Playing", Float, all, 0.25, Play(Set::Age)));
    v.push(param("glide", "Glide", "Playing", Float, all, 0.0, Play(Set::Glide)));
    v.push(param("tune", "Tune", "Playing", Float, (-1.0, 1.0), 0.0, Play(Set::Tune)));
    v.push(param("transpose", "Transpose", "Playing", Int, (-24.0, 24.0), 0.0, Transpose));
    // Two semitones each way, as most keyboards do.
    v.push(param("bendPitch", "Bender to DCO", "Playing", Float, all, 1.0 / 6.0, Play(Set::BendPitch)));
    v.push(param("bendFilter", "Bender to VCF", "Playing", Float, all, 0.0, Play(Set::BendFilter)));
    v.push(param("bendLfo", "Bender to LFO", "Playing", Float, all, 0.31, Play(Set::BendLfo)));
    v.push(param("keys", "Keys", "Playing", Choice(KEYS), all, 0.0, Keys));
    v.push(param("voices", "Notes at once", "Playing", Choice(VOICES), all, 0.0, Voices));
    v.push(param("velocity", "Hit harder, louder", "Playing", Bool, all, 1.0, Velocity));

    // The synth starts with the first built-in sound, so its values are the defaults.
    let first = &crate::banks::built_in(Model::J106)[0];
    v.push(param("model", "Sounds like the", "Sound", Choice(MODELS), all, 1.0, Sound(Set::Model)));
    let mut sound = |id: &str, name: &str, group: &str, kind: Kind| {
        let i = v.len() - index::SOUND;
        v.push(param(id, name, group, kind, all, first.values[i], Sound(sixide_engine::sound::PARTS[i])));
    };
    sound("lfoRate", "LFO speed", "LFO", Float);
    sound("lfoDelay", "LFO delay", "LFO", Float);
    sound("vibrato", "Vibrato", "DCO", Float);
    sound("width", "Pulse width", "DCO", Float);
    sound("sub", "Sub level", "DCO", Float);
    sound("noise", "Noise level", "DCO", Float);
    sound("hpf", "Low cut", "HPF", Choice(HPF));
    sound("cutoff", "Cutoff", "VCF", Float);
    sound("resonance", "Resonance", "VCF", Float);
    sound("filterEnv", "Filter env", "VCF", Float);
    sound("filterLfo", "Filter LFO", "VCF", Float);
    sound("filterKeys", "Filter keys", "VCF", Float);
    sound("level", "Level", "VCA", Float);
    sound("attack", "Attack", "ENV", Float);
    sound("decay", "Decay", "ENV", Float);
    sound("sustain", "Sustain", "ENV", Float);
    sound("release", "Release", "ENV", Float);
    sound("pulse", "Pulse", "DCO", Bool);
    sound("saw", "Saw", "DCO", Bool);
    sound("subOn", "Sub", "DCO", Bool);
    sound("chorus1", "Chorus I", "Chorus", Bool);
    sound("chorus2", "Chorus II", "Chorus", Bool);
    sound("octave", "Octave", "DCO", Choice(OCTAVES));
    sound("lfoStart", "LFO starts", "LFO", Choice(LFO_STARTS));
    sound("widthBy", "Width moves by", "DCO", Choice(WIDTH_BY));
    sound("envWay", "Envelope pushes the filter", "VCF", Choice(ENV_WAYS));
    sound("amp", "Loudness follows", "VCA", Choice(AMPS));

    let mut arp = |id: &str, name: &str, kind: Kind, min: f32, max: f32, default: f32| {
        v.push(param(&format!("arp{id}"), &format!("Arp {name}"), "Arp", kind, (min, max), default, Arp));
    };
    arp("On", "on", Bool, 0.0, 1.0, 0.0);
    arp("Hold", "after keys", Choice(ARP_HOLDS), 0.0, 0.0, 0.0);
    arp("Tempo", "tempo", Int, 40.0, 240.0, 120.0);
    arp("Rate", "step length", Choice(ARP_RATES), 0.0, 0.0, 3.0);
    arp("Start", "new chord", Choice(ARP_STARTS), 0.0, 0.0, 1.0);
    arp("Steps", "steps", Int, 4.0, 64.0, 16.0);
    arp("Swing", "swing", Int, 50.0, 75.0, 50.0);
    arp("Human", "human", Int, 0.0, 100.0, 10.0);
    arp("PulseOn", "pulse on", Bool, 0.0, 1.0, 1.0);
    arp("PulseNotes", "pulse notes", Choice(PULSE_NOTES), 0.0, 0.0, 0.0);
    arp("Beats", "beats", Int, 0.0, 16.0, 5.0);
    arp("Turn", "turn", Int, 0.0, 15.0, 0.0);
    arp("PulseLength", "pulse length", Int, 10.0, 400.0, 90.0);
    arp("PulseLoudness", "pulse loud", Int, 1.0, 127.0, 104.0);
    arp("PulseOctave", "pulse octave", Int, -2.0, 2.0, 0.0);
    arp("RunOn", "run on", Bool, 0.0, 1.0, 1.0);
    arp("Shape", "shape", Int, 1.0, SHAPES.len() as f32, 7.0);
    arp("Density", "density", Int, 0.0, 100.0, 80.0);
    arp("Shift", "shift", Int, -16.0, 16.0, 0.0);
    arp("Octaves", "octaves", Int, 1.0, 3.0, 2.0);
    arp("RunLength", "run length", Int, 10.0, 400.0, 55.0);
    arp("RunLoudness", "run loud", Int, 1.0, 127.0, 78.0);
    arp("RunOctave", "run octave", Int, -2.0, 2.0, 0.0);
    arp("Extra", "extra notes", Int, 0.0, 100.0, 20.0);
    arp("Repeats", "repeats", Int, 0.0, 100.0, 0.0);
    arp("Leaps", "leaps", Int, 0.0, 100.0, 5.0);
    arp("OnlyRun", "colour run only", Bool, 0.0, 1.0, 1.0);
    arp("Dice", "dice", Int, 0.0, 999.0, 1.0);
    let mut chords = |id: &str, name: &str, kind: Kind, min: f32, max: f32, default: f32| {
        v.push(param(&format!("chords{id}"), &format!("Chords {name}"), "Chords", kind, (min, max), default, Arp));
    };
    chords("On", "on", Bool, 0.0, 1.0, 0.0);
    chords("Part", "part", Choice(CHORD_PARTS), 0.0, 0.0, 0.0);
    chords("Key", "key", Choice(CHORD_KEYS), 0.0, 0.0, 0.0);
    chords("Smooth", "smooth joins", Bool, 0.0, 1.0, 1.0);
    chords("Strum", "strum", Int, 0.0, 100.0, 10.0);
    chords("Spread", "spread", Int, 1.0, 3.0, 1.0);
    chords("Loudness", "loudness", Int, 1.0, 127.0, 90.0);
    chords("Human", "human", Int, 0.0, 100.0, 10.0);
    chords("Octave", "octave", Int, -2.0, 2.0, 0.0);
    chords("Bass", "lowest note", Choice(CHORD_BASS), 0.0, 0.0, 0.0);
    chords("Keys", "keys play them", Bool, 0.0, 1.0, 0.0);
    debug_assert_eq!(v.len(), index::COUNT);
    v
}

pub fn params() -> &'static [Param] {
    static P: OnceLock<Vec<Param>> = OnceLock::new();
    P.get_or_init(build)
}

/// Looks a parameter up by its id.
pub fn find(id: &str) -> Option<usize> {
    static M: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
    M.get_or_init(|| params().iter().enumerate().map(|(i, p)| (p.id.as_str(), i)).collect()).get(id).copied()
}

/// The place of an engine setting in the list.
pub fn place_of(set: Set) -> Option<usize> {
    params().iter().position(|p| matches!(p.target, Target::Sound(s) | Target::Play(s) if s == set))
}

/// How many voices a choice of `VOICES` stands for.
pub fn voice_count(choice: f32) -> usize {
    [6, 8, 10, 16][(choice as usize).min(3)]
}

/// What a position of the low cut does.
pub fn hpf_name(position: usize, model: Model) -> &'static str {
    match model {
        Model::J60 => ["Off", "122 Hz", "269 Hz", "571 Hz"][position.min(3)],
        Model::J106 => ["More bass", "Off", "236 Hz", "754 Hz"][position.min(3)],
    }
}

/// What a slider's position comes to: Hz, seconds or decibels. `None` if its own number says it best.
pub fn meaning(set: Set, v: f32, model: Model) -> Option<String> {
    let hz = |x: f32| if x >= 1000.0 { format!("{:.1} kHz", x / 1000.0) } else if x >= 100.0 { format!("{x:.0} Hz") } else { format!("{x:.1} Hz") };
    let time = |ms: f32| if ms >= 1000.0 { format!("{:.1} s", ms / 1000.0) } else { format!("{ms:.0} ms") };
    let semis = |s: f32| if s < 0.05 { "Off".to_string() } else { format!("{s:.1} semitones") };
    Some(match set {
        Set::LfoRate => format!("{:.2} Hz", lfo::hz(v, model)),
        Set::LfoDelay => time(lfo::delay_ms(v)),
        Set::Vibrato => semis(curves::vibrato(v, model)),
        Set::Cutoff => hz(curves::cutoff_hz(v, model)),
        Set::FilterLfo => semis(curves::filter_lfo(v, model)),
        Set::Level => format!("{:+.1} dB", 20.0 * v - 10.0),
        Set::Attack => time(env::attack_ms(v, model)),
        Set::Decay | Set::Release => time(env::fall_ms(v, model)),
        Set::BendPitch => semis(12.0 * v),
        Set::Glide => match curves::glide_speed(v) {
            0.0 => "Off".into(),
            speed => format!("{} an octave", time(12000.0 / speed)),
        },
        _ => return None,
    })
}

impl Param {
    /// The nearest value the parameter can take.
    pub fn snap(&self, value: f32) -> f32 {
        if value.is_nan() {
            return self.default;
        }
        let v = value.clamp(self.min, self.max);
        // Adding zero turns -0 into 0, which would show its sign.
        (if self.kind == Kind::Float { v } else { v.round() }) + 0.0
    }

    pub fn normalize(&self, value: f32) -> f32 {
        (value - self.min) / (self.max - self.min)
    }

    pub fn denormalize(&self, n: f32) -> f32 {
        self.snap(self.min + n.clamp(0.0, 1.0) * (self.max - self.min))
    }

    pub fn is_stepped(&self) -> bool {
        self.kind != Kind::Float
    }

    pub fn show(&self, value: f32) -> String {
        match (self.kind, self.target) {
            (Kind::Choice(c), _) => c[(value.max(0.0) as usize).min(c.len() - 1)].to_string(),
            (Kind::Bool, _) => ON_OFF[(value > 0.5) as usize].to_string(),
            (_, Target::Play(Set::Tune)) => match (value * 100.0).round() {
                0.0 => "0 cent".into(),
                v => format!("{v:+} cent"),
            },
            // The hardware's sliders are marked 0 to 10.
            (Kind::Float, _) => format!("{:.1}", value * 10.0),
            _ if self.min < 0.0 && value > 0.0 => format!("{value:+.0}"),
            _ => format!("{value:.0}"),
        }
    }

    /// Reads back what `show` writes, or a plain number.
    pub fn read(&self, text: &str) -> Option<f32> {
        let t = text.trim();
        match self.kind {
            Kind::Choice(c) => c.iter().position(|x| x.eq_ignore_ascii_case(t)).map(|i| i as f32),
            Kind::Bool => match t.to_ascii_lowercase().as_str() {
                "on" | "1" => Some(1.0),
                "off" | "0" => Some(0.0),
                _ => None,
            },
            Kind::Float => {
                let scale = if self.target == Target::Play(Set::Tune) { 100.0 } else { 10.0 };
                t.split_whitespace().next()?.parse::<f32>().ok().map(|v| self.snap(v / scale))
            }
            Kind::Int => t.parse::<f32>().ok().map(|v| self.snap(v)).or_else(|| {
                (self.min as i32..=self.max as i32).find(|v| self.show(*v as f32).eq_ignore_ascii_case(t)).map(|v| v as f32)
            }),
        }
    }
}
