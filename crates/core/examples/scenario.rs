//! Plays a scenario file and writes the raw samples, for comparison with the original KR-106.
//! The file format is described in `tests/reference/README.md`.

use sixide_core::{
    banks,
    denormals::NoDenormals,
    engine::{Event, Keys, Model, NoHost, Param, SawTables, Synth},
};
use std::sync::Arc;

fn param(name: &str) -> Param {
    use Param::*;
    match name {
        "bend_dco" => BendPitch,
        "bend_vcf" => BendFilter,
        "bend_lfo" => BendLfo,
        "lfo_rate" => LfoRate,
        "lfo_delay" => LfoDelay,
        "lfo_mode" => LfoByHand,
        "vibrato" => Vibrato,
        "width" => Width,
        "width_mode" => WidthBy,
        "sub" => Sub,
        "noise" => Noise,
        "hpf" => Hpf,
        "cutoff" => Cutoff,
        "resonance" => Resonance,
        "vcf_env" => FilterEnv,
        "vcf_lfo" => FilterLfo,
        "vcf_keys" => FilterKeys,
        "env_down" => EnvDown,
        "level" => Level,
        "gate" => Gate,
        "attack" => Attack,
        "decay" => Decay,
        "sustain" => Sustain,
        "release" => Release,
        "pulse_on" => PulseOn,
        "saw_on" => SawOn,
        "sub_on" => SubOn,
        "chorus1" => ChorusI,
        "chorus2" => ChorusII,
        "octave" => Octave,
        "bender" => Bender,
        "tune" => Tune,
        "glide" => Glide,
        "model" => Param::Model,
        _ => panic!("no {name}"),
    }
}

/// The values KR-106's plugin starts with, in the order in which it sets them.
const START: &[(&str, f32)] = &[
    ("bend_dco", 0.0), ("bend_vcf", 0.0), ("lfo_rate", 0.24), ("lfo_delay", 0.0), ("vibrato", 0.0), ("width", 0.5),
    ("sub", 1.0), ("noise", 0.0), ("hpf", 1.0), ("cutoff", 1.0), ("resonance", 0.0), ("vcf_env", 0.0), ("vcf_lfo", 0.0),
    ("vcf_keys", 0.0), ("level", 0.5), ("attack", 0.25), ("decay", 0.25), ("sustain", 0.9), ("release", 0.25),
    ("pulse_on", 1.0), ("saw_on", 1.0), ("sub_on", 1.0), ("chorus1", 1.0), ("chorus2", 0.0), ("octave", 1.0),
    ("lfo_mode", 0.0), ("width_mode", 1.0), ("env_down", 0.0), ("gate", 1.0), ("bender", 0.0), ("tune", 0.0),
    ("glide", 0.0), ("bend_lfo", 0.0), ("model", 1.0),
];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&args[1]).unwrap();
    let mut out: Vec<u8> = Vec::new();
    let (mut rate, mut block) = (48000.0, 64usize);
    let mut synth = Synth::new(rate, 2);
    let mut spent = std::time::Duration::ZERO;
    let mut _guard = None;
    let num = |s: &str| s.parse::<f32>().unwrap();
    for line in text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        match w[..] {
            ["rate", r] => rate = num(r),
            ["block", b] => block = b.parse().unwrap(),
            ["ftz"] => _guard = Some(NoDenormals::new()),
            ["start", ref rest @ ..] => {
                synth = Synth::new(rate, rest.first().map_or(2, |o| o.parse().unwrap()));
                for (p, v) in START {
                    synth.set(param(p), *v);
                }
                synth.settle();
                if rest.get(1) == Some(&"0") {
                    synth.set_tables(Some(Arc::new(SawTables::new(rate))));
                }
            }
            ["set", "hold", v] => synth.set_hold(num(v) > 0.5),
            ["set", "keys", v] => synth.set_keys([Keys::OneNote, Keys::Chords, Keys::ChordsFirst][num(v) as usize]),
            ["set", p, v] => synth.set(param(p), num(v)),
            ["sound", n] => {
                let n: usize = n.parse().unwrap();
                let model = if n < banks::BANK_SIZE { Model::J60 } else { Model::J106 };
                banks::built_in(model)[n % banks::BANK_SIZE].apply(&mut synth);
            }
            ["voices", n] => synth.set_voices(n.parse().unwrap()),
            ["velocity", n] => synth.velocity = n == "1",
            ["retrigger", n] => synth.retrigger = n == "1",
            ["age", v] => synth.set(Param::Age, num(v)),
            ["volume", v] => synth.set(Param::Volume, num(v)),
            ["transpose", n] => synth.set_transpose(n.parse().unwrap()),
            ["wheel", v] => synth.set_lever(num(v) > 0.0),
            ["on", n, v] => synth.note_on(n.parse().unwrap(), v.parse().unwrap()),
            ["off", n] => synth.note_off(n.parse().unwrap()),
            ["panic"] => synth.all_notes_off(),
            ["run", n] => {
                let (mut l, mut r) = (vec![0f32; block], vec![0f32; block]);
                for _ in 0..n.parse::<usize>().unwrap() {
                    let t = std::time::Instant::now();
                    synth.process(&mut l, &mut r, &[] as &[Event], &mut NoHost);
                    spent += t.elapsed();
                    out.extend(l.iter().zip(&r).flat_map(|(l, r)| [l.to_le_bytes(), r.to_le_bytes()]).flatten());
                }
            }
            _ => {}
        }
    }
    std::fs::write(&args[2], out).unwrap();
    eprintln!("seconds {}", spent.as_secs_f64());
}
