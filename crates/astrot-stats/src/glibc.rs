// -----------------------------------------------------------------------------
// This file is part of AstroT, a Professional Astrophotography Processing Suite.
// Copyright (C) 2026 Fabio Tempera (Ft2801)
//
// AstroT is free software: you can redistribute it and/or modify it under the
// terms of the GNU General Public License as published by the Free Software
// Foundation, either version 3 of the License, or (at your option) any later
// version.
//
// AstroT is distributed in the hope that it will be useful, but WITHOUT ANY
// WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
// A PARTICULAR PURPOSE.  See the GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License along with
// AstroT.  If not, see <https://www.gnu.org/licenses/>.
//
// -----------------------------------------------------------------------------
// Prominent Notice of Modification and Original Copyright
// -----------------------------------------------------------------------------
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

const LOGF_TAB: [(u64, u64); 16] = [
    (0x3ff661ec79f8f3be, 0xbfd57bf7808caade),
    (0x3ff571ed4aaf883d, 0xbfd2bef0a7c06ddb),
    (0x3ff49539f0f010b0, 0xbfd01eae7f513a67),
    (0x3ff3c995b0b80385, 0xbfcb31d8a68224e9),
    (0x3ff30d190c8864a5, 0xbfc6574f0ac07758),
    (0x3ff25e227b0b8ea0, 0xbfc1aa2bc79c8100),
    (0x3ff1bb4a4a1a343f, 0xbfba4e76ce8c0e5e),
    (0x3ff12358f08ae5ba, 0xbfb1973c5a611ccc),
    (0x3ff0953f419900a7, 0xbfa252f438e10c1e),
    (0x3ff0000000000000, 0x0000000000000000),
    (0x3fee608cfd9a47ac, 0x3faaa5aa5df25984),
    (0x3feca4b31f026aa0, 0x3fbc5e53aa362eb4),
    (0x3feb2036576afce6, 0x3fc526e57720db08),
    (0x3fe9c2d163a1aa2d, 0x3fcbc2860d224770),
    (0x3fe886e6037841ed, 0x3fd1058bc8a07ee1),
    (0x3fe767dcf5534862, 0x3fd4043057b6ee09),
];
const LOGF_LN2: u64 = 0x3fe62e42fefa39ef;
const LOGF_POLY: [u64; 3] = [0xbfd00ea348b88334, 0x3fd5575b0be00b6a, 0xbfdffffef20a4123];
const POWF_TAB: [(u64, u64); 16] = [
    (0x3ff661ec79f8f3be, 0xbfdefec65b963019),
    (0x3ff571ed4aaf883d, 0xbfdb0b6832d4fca4),
    (0x3ff49539f0f010b0, 0xbfd7418b0a1fb77b),
    (0x3ff3c995b0b80385, 0xbfd39de91a6dcf7b),
    (0x3ff30d190c8864a5, 0xbfd01d9bf3f2b631),
    (0x3ff25e227b0b8ea0, 0xbfc97c1d1b3b7af0),
    (0x3ff1bb4a4a1a343f, 0xbfc2f9e393af3c9f),
    (0x3ff12358f08ae5ba, 0xbfb960cbbf788d5c),
    (0x3ff0953f419900a7, 0xbfaa6f9db6475fce),
    (0x3ff0000000000000, 0x0000000000000000),
    (0x3fee608cfd9a47ac, 0x3fb338ca9f24f53d),
    (0x3feca4b31f026aa0, 0x3fc476a9543891ba),
    (0x3feb2036576afce6, 0x3fce840b4ac4e4d2),
    (0x3fe9c2d163a1aa2d, 0x3fd40645f0c6651c),
    (0x3fe886e6037841ed, 0x3fd88e9c2c1b9ff8),
    (0x3fe767dcf5534862, 0x3fdce0a44eb17bcc),
];
const POWF_POLY: [u64; 5] = [0x3fd27616c9496e0b, 0xbfd71969a075c67a, 0x3fdec70a6ca7badd, 0xbfe7154748bef6c8, 0x3ff71547652ab82b];
const EXP2F_TAB: [u64; 32] = [
    0x3ff0000000000000,
    0x3fefd9b0d3158574,
    0x3fefb5586cf9890f,
    0x3fef9301d0125b51,
    0x3fef72b83c7d517b,
    0x3fef54873168b9aa,
    0x3fef387a6e756238,
    0x3fef1e9df51fdee1,
    0x3fef06fe0a31b715,
    0x3feef1a7373aa9cb,
    0x3feedea64c123422,
    0x3feece086061892d,
    0x3feebfdad5362a27,
    0x3feeb42b569d4f82,
    0x3feeab07dd485429,
    0x3feea47eb03a5585,
    0x3feea09e667f3bcd,
    0x3fee9f75e8ec5f74,
    0x3feea11473eb0187,
    0x3feea589994cce13,
    0x3feeace5422aa0db,
    0x3feeb737b0cdc5e5,
    0x3feec49182a3f090,
    0x3feed503b23e255d,
    0x3feee89f995ad3ad,
    0x3feeff76f2fb5e47,
    0x3fef199bdd85529c,
    0x3fef3720dcef9069,
    0x3fef5818dcfba487,
    0x3fef7c97337b9b5f,
    0x3fefa4afa2a490da,
    0x3fefd0765b6e4540,
];
const EXP2F_POLY: [u64; 3] = [0x3fac6af84b912394, 0x3fcebfce50fac4f3, 0x3fe62e42ff0c52d6];
const EXP2F_SHIFT: u64 = 0x4338000000000000;
const EXP2F_SHIFT_SCALED: u64 = 0x42e8000000000000;
const EXP2F_INVLN2_SCALED: u64 = 0x40471547652b82fe;
const EXP2F_POLY_SCALED: [u64; 3] = [0x3ebc6af84b912394, 0x3f2ebfce50fac4f3, 0x3f962e42ff0c52d6];

/// glibc `__math_invalidf`: `(x - x) / (x - x)`, the x86 default NaN for a finite `x`.
#[inline]
fn invalidf(x: f32) -> f32 {
    if x.is_nan() { x + x } else { f32::from_bits(0xffc0_0000) }
}

#[inline]
fn d(b: u64) -> f64 {
    f64::from_bits(b)
}

/// glibc 2.36 `logf` (ARM optimized-routines `e_logf.c`). On x86-64 with FMA, glibc selects
/// `__logf_fma`, the same source compiled with `-mfma`: GCC fuses each `a * b + c` whose
/// product has a single additive use, which `mul_add` reproduces exactly.
#[inline]
pub fn logf(x: f32) -> f32 {
    let mut ix = x.to_bits();
    if ix == 0x3f80_0000 {
        return 0.0;
    }
    if ix.wrapping_sub(0x0080_0000) >= 0x7f80_0000 - 0x0080_0000 {
        if ix.wrapping_mul(2) == 0 {
            return f32::NEG_INFINITY;
        }
        if ix == 0x7f80_0000 {
            return x;
        }
        if (ix & 0x8000_0000) != 0 || ix.wrapping_mul(2) >= 0xff00_0000 {
            return invalidf(x);
        }
        ix = (x * f32::from_bits(0x4b00_0000)).to_bits();
        ix = ix.wrapping_sub(23 << 23);
    }
    let tmp = ix.wrapping_sub(0x3f33_0000);
    let i = ((tmp >> (23 - 4)) % 16) as usize;
    let k = (tmp as i32) >> 23;
    let iz = ix.wrapping_sub(tmp & (0x1ff << 23));
    let (invc, logc) = (d(LOGF_TAB[i].0), d(LOGF_TAB[i].1));
    let z = f64::from(f32::from_bits(iz));
    let a = [d(LOGF_POLY[0]), d(LOGF_POLY[1]), d(LOGF_POLY[2])];
    let r = z.mul_add(invc, -1.0);
    let y0 = f64::from(k).mul_add(d(LOGF_LN2), logc);
    let r2 = r * r;
    let y = a[1].mul_add(r, a[2]);
    let y = a[0].mul_add(r2, y);
    let y = y.mul_add(r2, y0 + r);
    y as f32
}

/// glibc 2.36 `expf` (`e_expf.c`, FMA build): the scaled argument `InvLn2N * x` feeds two
/// additions, so GCC fuses it into both.
#[inline]
pub fn expf(x: f32) -> f32 {
    let xd = f64::from(x);
    let abstop = (x.to_bits() >> 20) & 0x7ff;
    if abstop >= (88.0f32.to_bits() >> 20) {
        if x.to_bits() == f32::NEG_INFINITY.to_bits() {
            return 0.0;
        }
        if abstop >= (f32::INFINITY.to_bits() >> 20) {
            return x + x;
        }
        if x > f32::from_bits(0x42b1_7217) {
            return f32::INFINITY;
        }
        if x < f32::from_bits(0xc2cf_f1b4) {
            return 0.0;
        }
    }
    let inv = d(EXP2F_INVLN2_SCALED);
    let shift = d(EXP2F_SHIFT);
    let kd = inv.mul_add(xd, shift);
    let ki = kd.to_bits();
    let kd = kd - shift;
    let r = inv.mul_add(xd, -kd);
    exp2_tail(r, ki, 0, &EXP2F_POLY_SCALED)
}

/// Shared end of `expf` and `powf`: `s * (C0 r^3 + C1 r^2 + C2 r + 1)`.
#[inline]
fn exp2_tail(r: f64, ki: u64, sign_bias: u64, poly: &[u64; 3]) -> f32 {
    let mut t = EXP2F_TAB[(ki % 32) as usize];
    t = t.wrapping_add(ki.wrapping_add(sign_bias) << (52 - 5));
    let s = f64::from_bits(t);
    let c = [d(poly[0]), d(poly[1]), d(poly[2])];
    let z = c[0].mul_add(r, c[1]);
    let r2 = r * r;
    let y = c[2].mul_add(r, 1.0);
    let y = z.mul_add(r2, y);
    (y * s) as f32
}

#[inline]
fn checkint(iy: u32) -> i32 {
    let e = (iy >> 23 & 0xff) as i32;
    if e < 0x7f {
        return 0;
    }
    if e > 0x7f + 23 {
        return 2;
    }
    if iy & ((1u32 << (0x7f + 23 - e)) - 1) != 0 {
        return 0;
    }
    if iy & (1u32 << (0x7f + 23 - e)) != 0 {
        return 1;
    }
    2
}

#[inline]
fn zeroinfnan(ix: u32) -> bool {
    ix.wrapping_mul(2).wrapping_sub(1) >= 2u32.wrapping_mul(0x7f80_0000).wrapping_sub(1)
}

/// glibc 2.36 `powf` (`e_powf.c`, FMA build).
#[inline]
pub fn powf(x: f32, y: f32) -> f32 {
    let mut sign_bias = 0u64;
    let mut ix = x.to_bits();
    let iy = y.to_bits();
    if ix.wrapping_sub(0x0080_0000) >= 0x7f80_0000 - 0x0080_0000 || zeroinfnan(iy) {
        if zeroinfnan(iy) {
            if iy.wrapping_mul(2) == 0 {
                return 1.0;
            }
            if ix == 0x3f80_0000 {
                return 1.0;
            }
            if ix.wrapping_mul(2) > 2u32.wrapping_mul(0x7f80_0000) || iy.wrapping_mul(2) > 2u32.wrapping_mul(0x7f80_0000) {
                return x + y;
            }
            if ix.wrapping_mul(2) == 2 * 0x3f80_0000 {
                return 1.0;
            }
            if (ix.wrapping_mul(2) < 2 * 0x3f80_0000) == (iy & 0x8000_0000 == 0) {
                return 0.0;
            }
            return y * y;
        }
        if zeroinfnan(ix) {
            let mut x2 = x * x;
            if ix & 0x8000_0000 != 0 && checkint(iy) == 1 {
                x2 = -x2;
            }
            return if iy & 0x8000_0000 != 0 { 1.0 / x2 } else { x2 };
        }
        if ix & 0x8000_0000 != 0 {
            let yint = checkint(iy);
            if yint == 0 {
                return invalidf(x);
            }
            if yint == 1 {
                sign_bias = 1 << (5 + 11);
            }
            ix &= 0x7fff_ffff;
        }
        if ix < 0x0080_0000 {
            ix = (x * f32::from_bits(0x4b00_0000)).to_bits();
            ix &= 0x7fff_ffff;
            ix = ix.wrapping_sub(23 << 23);
        }
    }
    // log2_inline
    let tmp = ix.wrapping_sub(0x3f33_0000);
    let i = ((tmp >> (23 - 4)) % 16) as usize;
    let top = tmp & 0xff80_0000;
    let iz = ix.wrapping_sub(top);
    let k = (top as i32) >> 23;
    let (invc, logc) = (d(POWF_TAB[i].0), d(POWF_TAB[i].1));
    let z = f64::from(f32::from_bits(iz));
    let a = [d(POWF_POLY[0]), d(POWF_POLY[1]), d(POWF_POLY[2]), d(POWF_POLY[3]), d(POWF_POLY[4])];
    let r = z.mul_add(invc, -1.0);
    let y0 = logc + f64::from(k);
    let r2 = r * r;
    let yy = a[0].mul_add(r, a[1]);
    let p = a[2].mul_add(r, a[3]);
    let r4 = r2 * r2;
    let q = a[4].mul_add(r, y0);
    let q = p.mul_add(r2, q);
    let logx = yy.mul_add(r4, q);
    let ylogx = f64::from(y) * logx;
    if (ylogx.to_bits() >> 47 & 0xffff) >= (126.0f64.to_bits() >> 47) {
        if ylogx > f64::from_bits(0x405f_ffff_ffd1_d571) {
            return if sign_bias != 0 { f32::NEG_INFINITY } else { f32::INFINITY };
        }
        if ylogx <= -150.0 {
            return if sign_bias != 0 { -0.0 } else { 0.0 };
        }
    }
    // exp2_inline
    let shift = d(EXP2F_SHIFT_SCALED);
    let kd = ylogx + shift;
    let ki = kd.to_bits();
    let kd = kd - shift;
    let r = ylogx - kd;
    exp2_tail(r, ki, sign_bias, &EXP2F_POLY)
}

/// glibc 2.36 `log1pf` (fdlibm `s_log1pf.c`).
#[allow(clippy::many_single_char_names)]
#[inline]
pub fn log1pf(x: f32) -> f32 {
    const LN2_HI: f32 = f32::from_bits(0x3f31_7180);
    const LN2_LO: f32 = f32::from_bits(0x3717_f7d1);
    const TWO25: f32 = f32::from_bits(0x4c00_0000);
    const LP1: f32 = f32::from_bits(0x3f2a_aaab);
    const LP2: f32 = f32::from_bits(0x3ecc_cccd);
    const LP3: f32 = f32::from_bits(0x3e92_4925);
    const LP4: f32 = f32::from_bits(0x3e63_8e29);
    const LP5: f32 = f32::from_bits(0x3e3a_3325);
    const LP6: f32 = f32::from_bits(0x3e1c_d04f);
    const LP7: f32 = f32::from_bits(0x3e17_8897);
    let hx = x.to_bits() as i32;
    let ax = hx & 0x7fff_ffff;
    let mut k = 1i32;
    let mut f = 0.0f32;
    let mut hu = 0i32;
    let mut c = 0.0f32;
    if hx < 0x3ed4_13d7 {
        if ax >= 0x3f80_0000 {
            return if x == -1.0 { f32::NEG_INFINITY } else { f32::NAN };
        }
        if ax < 0x3100_0000 {
            if ax < 0x2480_0000 {
                return x;
            }
            return x - x * x * 0.5;
        }
        if hx > 0 || hx <= 0xbe95_f61fu32 as i32 {
            k = 0;
            f = x;
            hu = 1;
        }
    } else if hx >= 0x7f80_0000 {
        return x + x;
    }
    if k != 0 {
        let u;
        if hx < 0x5a00_0000 {
            let uu = 1.0f32 + x;
            hu = uu.to_bits() as i32;
            k = (hu >> 23) - 127;
            c = if k > 0 { 1.0 - (uu - x) } else { x - (uu - 1.0) };
            c /= uu;
        } else {
            hu = x.to_bits() as i32;
            k = (hu >> 23) - 127;
            c = 0.0;
        }
        hu &= 0x007f_ffff;
        if hu < 0x0035_04f7 {
            u = f32::from_bits((hu | 0x3f80_0000) as u32);
        } else {
            k += 1;
            u = f32::from_bits((hu | 0x3f00_0000) as u32);
            hu = (0x0080_0000 - hu) >> 2;
        }
        f = u - 1.0;
    }
    let hfsq = 0.5f32 * f * f;
    let kf = k as f32;
    if hu == 0 {
        if f == 0.0 {
            if k == 0 {
                return 0.0;
            }
            c += kf * LN2_LO;
            return kf * LN2_HI + c;
        }
        let r = hfsq * (1.0f32 - 0.666_666_7f32 * f);
        if k == 0 {
            return f - r;
        }
        return kf * LN2_HI - ((r - (kf * LN2_LO + c)) - f);
    }
    let s = f / (2.0f32 + f);
    let z = s * s;
    let r = z * (LP1 + z * (LP2 + z * (LP3 + z * (LP4 + z * (LP5 + z * (LP6 + z * LP7))))));
    if k == 0 {
        return f - (hfsq - s * (hfsq + r));
    }
    let _ = TWO25;
    kf * LN2_HI - ((hfsq - (s * (hfsq + r) + (kf * LN2_LO + c))) - f)
}

/// glibc 2.36 `asinhf` (fdlibm `s_asinhf.c`).
#[inline]
pub fn asinhf(x: f32) -> f32 {
    const LN2: f32 = f32::from_bits(0x3f31_7218);
    let hx = x.to_bits() as i32;
    let ix = hx & 0x7fff_ffff;
    if ix < 0x3800_0000 {
        return x;
    }
    let w = if ix > 0x4700_0000 {
        if ix >= 0x7f80_0000 {
            return x + x;
        }
        logf(x.abs()) + LN2
    } else {
        let xa = x.abs();
        if ix > 0x4000_0000 {
            logf(2.0f32 * xa + 1.0f32 / ((xa * xa + 1.0f32).sqrt() + xa))
        } else {
            let t = xa * xa;
            log1pf(xa + t / (1.0f32 + (1.0f32 + t).sqrt()))
        }
    };
    w.copysign(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_values() {
        assert_eq!(log1pf(0.0), 0.0);
        assert_eq!(log1pf(-1.0), f32::NEG_INFINITY);
        assert!(log1pf(-2.0).is_nan());
        assert_eq!(asinhf(0.0), 0.0);
        assert_eq!(asinhf(-1e-20), -1e-20);
        assert!((asinhf(1.0) - 0.881_373_6).abs() < 1e-6);
        assert!((log1pf(1.0) - std::f32::consts::LN_2).abs() < 1e-7);
    }
}
