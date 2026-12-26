//! Keeps the sound below the level at which a sound card cuts off its peaks.
//!
//! Many sounds go above it with a few notes, in KR-106 as well. Below it nothing changes: each sample
//! goes out as it came, a thousandth of a second later. Above it the whole sound gets softer for a moment.

/// Just under full level.
const TOP: f32 = 0.97;
/// How far it looks ahead, in samples.
const AHEAD: usize = 48;
/// Seconds to come back most of the way.
const BACK: f32 = 0.15;

pub struct Limiter {
    /// The sound that waits, left and right.
    wait: [[f32; 2]; AHEAD],
    /// How loud each of those samples may be played.
    may: [f32; AHEAD],
    /// The same after the slow way back.
    slow: [f32; AHEAD],
    now: f32,
    /// Samples since it last had anything to do.
    at_rest: usize,
    at: usize,
    back: f32,
}

impl Limiter {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            wait: [[0.0; 2]; AHEAD],
            may: [1.0; AHEAD],
            slow: [1.0; AHEAD],
            now: 1.0,
            at_rest: 2 * AHEAD,
            at: 0,
            back: 1.0 - (-1.0 / (BACK * sample_rate)).exp(),
        }
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let i = self.at;
            let peak = l.abs().max(r.abs());
            self.at_rest = if peak > TOP || self.now < 1.0 { 0 } else { self.at_rest + 1 };
            self.may[i] = if peak > TOP { TOP / peak } else { 1.0 };
            self.wait[i] = [*l, *r];
            let oldest = self.wait[(i + 1) % AHEAD];
            if self.at_rest > 2 * AHEAD {
                (*l, *r) = (oldest[0], oldest[1]);
            } else {
                let lowest = self.may.iter().copied().fold(1.0, f32::min);
                self.now = if lowest < self.now { lowest } else { self.now + (lowest - self.now) * self.back };
                if self.now > 0.9999 && lowest == 1.0 {
                    self.now = 1.0;
                }
                self.slow[i] = self.now;
                // The mean of the last ones comes down in a straight line, and is there when the peak is.
                let gain = self.slow.iter().sum::<f32>() / AHEAD as f32;
                (*l, *r) = (oldest[0] * gain, oldest[1] * gain);
            }
            self.at = (i + 1) % AHEAD;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(x: &[f32]) -> Vec<f32> {
        let (mut left, mut right) = (x.to_vec(), x.iter().map(|x| -0.5 * x).collect::<Vec<_>>());
        let mut limiter = Limiter::new(48000.0);
        for (l, r) in left.chunks_mut(100).zip(right.chunks_mut(100)) {
            limiter.process(l, r);
        }
        assert!(left.iter().zip(&right).all(|(l, r)| (l * -0.5 - r).abs() < 1e-6), "both sides get the same");
        left
    }

    fn wave(loud: impl Fn(usize) -> f32) -> Vec<f32> {
        (0..48000).map(|i| (i as f32 * 0.03).sin() * loud(i)).collect()
    }

    #[test]
    fn a_soft_sound_goes_through_untouched() {
        let x = wave(|_| 0.96);
        let y = run(&x);
        assert!(x[..x.len() - AHEAD + 1] == y[AHEAD - 1..]);
    }

    #[test]
    fn a_loud_one_stays_below_the_top_and_comes_back() {
        // It sets in where the wave goes through nothing, so that the wave itself does not jump.
        let x = wave(|i| if (10053..20000).contains(&i) { 8.0 } else { 0.5 });
        let y = run(&x);
        assert!(y.iter().all(|y| y.abs() <= 0.9701), "{}", y.iter().fold(0f32, |m, y| m.max(y.abs())));
        assert!(y[12000..20000].iter().any(|y| *y > 0.9), "no softer than it has to be");
        let (end, was) = (&y[47000..], &x[47000 - AHEAD + 1..]);
        assert!(end.iter().zip(was).all(|(a, b)| (a - b).abs() < 0.02));
        // No jumps where it sets in.
        assert!(y[9000..11000].windows(2).all(|p| (p[1] - p[0]).abs() < 0.12));
    }
}
