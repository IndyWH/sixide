//! Doubles and halves the sample rate, with the half-band filters of Laurent de Soras' HIIR library.

const COEFS: [f32; 12] = [
    0.036681502163648017, 0.13654762463195794, 0.27463175937945444, 0.42313861743656711, 0.56109869787919531,
    0.67754004997416184, 0.76974183386322703, 0.83988962484963892, 0.89226081800387902, 0.9315419599631839,
    0.96209454837808417, 0.98781637073289585,
];

#[derive(Clone, Copy, Debug, Default)]
struct Chain {
    x: [f32; 12],
    y: [f32; 12],
}

impl Chain {
    #[inline]
    fn run(&mut self, mut a: f32, mut b: f32) -> (f32, f32) {
        for i in (0..12).step_by(2) {
            let t0 = (a - self.y[i]) * COEFS[i] + self.x[i];
            let t1 = (b - self.y[i + 1]) * COEFS[i + 1] + self.x[i + 1];
            self.x[i] = a;
            self.x[i + 1] = b;
            self.y[i] = t0;
            self.y[i + 1] = t1;
            a = t0;
            b = t1;
        }
        (a, b)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Up(Chain);

impl Up {
    #[inline]
    pub fn next(&mut self, x: f32) -> [f32; 2] {
        let (a, b) = self.0.run(x, x);
        [a, b]
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Down(Chain);

impl Down {
    #[inline]
    pub fn next(&mut self, x: [f32; 2]) -> f32 {
        let (a, b) = self.0.run(x[1], x[0]);
        0.5 * (a + b)
    }
}
