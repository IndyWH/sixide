//! Every built-in sound against KR-106, by its loudness. `tests/reference` compares every sample, but it
//! needs KR-106 itself.
//!
//! The levels were measured on Linux. The maths functions of Windows and macOS round the last bit of some
//! answers in another way. Most sounds do not care. In a few the filter howls by itself and starts from
//! almost nothing, and there one last bit changes how the howl and the notes meet. On Linux those sounds
//! change just as much when a setting moves by a ten-millionth.

use sixide_core::{
    banks::{BANK_SIZE, built_in},
    engine::{Model, NoHost, Synth},
};

#[test]
fn every_sound_is_as_loud_as_in_kr106() {
    let lines = include_str!("../../../tests/reference/levels.txt").lines().filter(|l| !l.starts_with('#'));
    let (mut count, mut loose) = (0, Vec::new());
    for line in lines {
        let numbers: Vec<f64> = line.split(' ').map(|x| x.parse().unwrap()).collect();
        let n = numbers[0] as usize;
        let model = if n < BANK_SIZE { Model::J60 } else { Model::J106 };
        let sound = &built_in(model)[n % BANK_SIZE];
        let mut s = Synth::new(48000.0, 2);
        sound.apply(&mut s);
        [48, 67].iter().for_each(|n| s.note_on(*n, 127));
        let mut worst = 0f64;
        for part in 0..4 {
            if part == 3 {
                [48, 67].iter().for_each(|n| s.note_off(*n));
            }
            let mut sum = [0f64; 2];
            let (mut left, mut right) = ([0f32; 64], [0f32; 64]);
            for _ in 0..100 {
                s.process(&mut left, &mut right, &[], &mut NoHost);
                for (sum, side) in sum.iter_mut().zip([&left, &right]) {
                    *sum += side.iter().map(|x| (*x as f64).powi(2)).sum::<f64>();
                }
            }
            for (side, sum) in sum.iter().enumerate() {
                let (level, want) = ((sum / 6400.0).sqrt(), numbers[1 + part * 2 + side]);
                let off = (level / want - 1.0).abs();
                let most = if cfg!(target_os = "linux") { 0.001 } else { 0.25 };
                assert!(off < most, "{} part {part}: {level} is not {want}", sound.name);
                worst = worst.max(off);
            }
        }
        if worst >= 0.001 {
            loose.push(&sound.name);
        }
        count += 1;
    }
    assert_eq!(count, 256);
    assert!(loose.len() <= 10, "too many sounds differ: {loose:?}");
}
