//! The tangent, worked out for eight voices at once.
//!
//! The steps are those of `tanf` in FreeBSD's and older versions of GNU's C library, so the answers are
//! the same to the last bit. That code carries this notice:
//!
//! > Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
//! > Developed at SunPro, a Sun Microsystems, Inc. business.
//! > Permission to use, copy, modify, and distribute this software is freely granted, provided that this
//! > notice is preserved.

use crate::{LANES, Lanes};

/// Tangents of angles from 0 to a little above a quarter of pi (0.7854), where the steps for larger
/// angles would begin.
#[inline(always)]
pub fn tan(x: &Lanes) -> Lanes {
    const QUARTER: f32 = 7.8539812565e-01;
    const QUARTER_REST: f32 = 3.7748947079e-08;
    const T: [f32; 13] = [
        3.3333334327e-01, 1.3333334029e-01, 5.3968254477e-02, 2.1869488060e-02, 8.8632395491e-03, 3.5920790397e-03,
        1.4562094584e-03, 5.8804126456e-04, 2.4646313977e-04, 7.8179444245e-05, 7.1407252108e-05, -1.8558637748e-05,
        2.5907305826e-05,
    ];
    // From here on the answer comes from the angle that is left to a quarter of pi.
    const TURN: f32 = f32::from_bits(0x3f2c_a140);
    let mut out = [0.0; LANES];
    for i in 0..LANES {
        let far = x[i] >= TURN;
        let x = if far { (QUARTER - x[i]) + QUARTER_REST } else { x[i] };
        let z = x * x;
        let w = z * z;
        let r = T[1] + w * (T[3] + w * (T[5] + w * (T[7] + w * (T[9] + w * T[11]))));
        let v = z * (T[2] + w * (T[4] + w * (T[6] + w * (T[8] + w * (T[10] + w * T[12])))));
        let s = z * x;
        let r = z * (s * (r + v)) + T[0] * s;
        let w = x + r;
        out[i] = if far { 1.0 - 2.0 * (x - (w * w / (w + 1.0) - r)) } else { w };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The library of this computer may round the last bit in another way.
    #[test]
    fn tangents_are_right() {
        for n in 0..200_000 {
            let x = n as f32 * (0.785398 / 200_000.0);
            let [y, ..] = tan(&[x; LANES]);
            let exact = (x as f64).tan();
            assert!((y as f64 - exact).abs() <= exact * 1.2e-7, "tan {x} is {exact}, not {y}");
        }
    }
}
