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
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
// -----------------------------------------------------------------------------

use crate::{CfArray, Error, Rgb, fc, intp, sqr, validate_bayer_cfa};

const TS: isize = 160;
const TSH: isize = TS / 2;
const V1: isize = TS;
const V2: isize = 2 * TS;
const V3: isize = 3 * TS;
const P1: isize = -TS + 1;
const P2: isize = -2 * TS + 2;
const P3: isize = -3 * TS + 3;
const M1: isize = TS + 1;
const M2: isize = 2 * TS + 2;
const M3: isize = 3 * TS + 3;

const EPS: f32 = 1e-5;
const EPSSQ: f32 = 1e-10;
const ARTHRESH: f32 = 0.75;
const GAUSSODD: [f32; 4] = [0.146_597_28, 0.103_592_71, 0.073_203_61, 0.036_554_355];
const NYQTHRESH: f32 = 0.5;
const GAUSSGRAD: [f32; 6] = [
    NYQTHRESH * 0.073_844_12,
    NYQTHRESH * 0.062_075_12,
    NYQTHRESH * 0.052_181_82,
    NYQTHRESH * 0.036_874_194,
    NYQTHRESH * 0.030_997_322,
    NYQTHRESH * 0.018_413_194,
];
const GAUSSEVEN: [f32; 2] = [0.137_194_94, 0.056_402_527];
const GQUINC: [f32; 4] = [0.169_917, 0.108_947, 0.069_855, 0.028_718_2];

// Offsets (in floats) of the work arrays inside the shared buffer (cldf = 2: 32 floats of
// padding between arrays).
const PAD: isize = 32;
const RGBGREEN: isize = 0;
const DELHVSQSUM: isize = RGBGREEN + TS * TS + PAD;
const DIRWTS0: isize = DELHVSQSUM + TS * TS + PAD;
const DIRWTS1: isize = DIRWTS0 + TS * TS + PAD;
const VCD: isize = DIRWTS1 + TS * TS + PAD;
const HCD: isize = VCD + TS * TS + PAD;
const VCDALT: isize = HCD + TS * TS + PAD;
const HCDALT: isize = VCDALT + TS * TS + PAD;
const CDDIFFSQ: isize = HCDALT + TS * TS + PAD;
const HVWT: isize = CDDIFFSQ + TS * TS + 2 * PAD;
const DGRB0: isize = VCDALT;
const DGRB1: isize = VCDALT + TS * TSH;
const DELP: isize = CDDIFFSQ;
const DELM: isize = DELP + TS * TSH + PAD;
const RBINT: isize = DELM;
const DGINTV: isize = HVWT + TS * TSH + PAD;
const DGINTH: isize = DGINTV + TS * TS + PAD;
const DGRB2: isize = DGINTV;
const DGRBSQ1M: isize = DGINTH + TS * TS + PAD;
const DGRBSQ1P: isize = DGRBSQ1M + TS * TSH + PAD;
const CFA: isize = DGRBSQ1P + TS * TSH + PAD;
const PMWT: isize = DELHVSQSUM;
const RBM: isize = VCD;
const RBP: isize = RBM + TS * TSH + PAD;
/// Byte offsets of the Nyquist flag arrays.
const NYQUIST_B: isize = (CFA + TS * TS + PAD) * 4;
const NYQUIST2_B: isize = CDDIFFSQ * 4;
/// `nyqutest` follows the `nyquist` bytes (plus 128 bytes of padding).
const NYQUTEST: isize = (NYQUIST_B + TS * TSH + 128) / 4;
const BUF_WORDS: usize = (NYQUTEST + TS * TSH + 64) as usize;

type V = [f32; 4];
type M = [bool; 4];

#[inline]
fn sp(x: f32) -> V {
    [x; 4]
}
#[inline]
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}
#[inline]
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}
#[inline]
fn mul(a: V, b: V) -> V {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2], a[3] * b[3]]
}
#[inline]
fn div(a: V, b: V) -> V {
    [a[0] / b[0], a[1] / b[1], a[2] / b[2], a[3] / b[3]]
}
#[inline]
fn neg(a: V) -> V {
    [-a[0], -a[1], -a[2], -a[3]]
}
#[inline]
fn vabs(a: V) -> V {
    [a[0].abs(), a[1].abs(), a[2].abs(), a[3].abs()]
}
#[inline]
fn sqrv(a: V) -> V {
    mul(a, a)
}
/// `_mm_min_ps(a, b)`: `a < b ? a : b`.
#[inline]
fn vmin(a: V, b: V) -> V {
    std::array::from_fn(|k| if a[k] < b[k] { a[k] } else { b[k] })
}
/// `_mm_max_ps(a, b)`: `a > b ? a : b`.
#[inline]
fn vmax(a: V, b: V) -> V {
    std::array::from_fn(|k| if a[k] > b[k] { a[k] } else { b[k] })
}
#[inline]
fn lt(a: V, b: V) -> M {
    std::array::from_fn(|k| a[k] < b[k])
}
#[inline]
fn gt(a: V, b: V) -> M {
    std::array::from_fn(|k| a[k] > b[k])
}
#[inline]
fn ge(a: V, b: V) -> M {
    std::array::from_fn(|k| a[k] >= b[k])
}
#[inline]
fn or(a: M, b: M) -> M {
    std::array::from_fn(|k| a[k] || b[k])
}
#[inline]
fn and(a: M, b: M) -> M {
    std::array::from_fn(|k| a[k] && b[k])
}
#[inline]
fn sel(m: M, a: V, b: V) -> V {
    std::array::from_fn(|k| if m[k] { a[k] } else { b[k] })
}
/// `vintpf(a, b, c)`: `a * (b - c) + c`.
#[inline]
fn vintp(a: V, b: V, c: V) -> V {
    add(mul(a, sub(b, c)), c)
}
/// `median(vfloat, vfloat, vfloat)`: `vmaxf(vminf(a, b), vminf(c, vmaxf(a, b)))`.
#[inline]
fn vmedian(a: V, b: V, c: V) -> V {
    vmax(vmin(a, b), vmin(c, vmax(a, b)))
}
#[inline]
fn mul2(a: V) -> V {
    add(a, a)
}
/// SLEEF `xdiv2f`: halve by decrementing the exponent (zero stays zero).
#[inline]
fn xdiv2f(d: f32) -> f32 {
    xdivf(d, 1)
}

/// SLEEF `xdivf(d, n)`: divide by 2^n through the exponent bits (zero stays zero).
#[inline]
fn xdivf(d: f32, n: i32) -> f32 {
    let bits = d.to_bits() as i32;
    if bits & 0x7FFF_FFFF != 0 { f32::from_bits(bits.wrapping_sub(n << 23) as u32) } else { d }
}

/// The shared work buffer, as 32-bit words (floats; the Nyquist flags are bytes inside it).
struct Buf {
    w: Vec<u32>,
}

impl Buf {
    #[inline]
    fn f(&self, i: isize) -> f32 {
        f32::from_bits(self.w[i as usize])
    }
    #[inline]
    fn set(&mut self, i: isize, v: f32) {
        self.w[i as usize] = v.to_bits();
    }
    /// `LVFU` / `LVF`.
    #[inline]
    fn ld(&self, i: isize) -> V {
        [self.f(i), self.f(i + 1), self.f(i + 2), self.f(i + 3)]
    }
    /// `STVFU` / `STVF`.
    #[inline]
    fn st(&mut self, i: isize, v: V) {
        for (k, x) in v.into_iter().enumerate() {
            self.set(i + k as isize, x);
        }
    }
    /// `LC2VFU`: elements 0, 2, 4, 6.
    #[inline]
    fn ld2(&self, i: isize) -> V {
        [self.f(i), self.f(i + 2), self.f(i + 4), self.f(i + 6)]
    }
    /// `STC2VFU`: elements 0, 2, 4, 6 (the odd ones are rewritten unchanged).
    #[inline]
    fn st2(&mut self, i: isize, v: V) {
        for (k, x) in v.into_iter().enumerate() {
            self.set(i + 2 * k as isize, x);
        }
    }
    /// `vaddc2vfu`: `{a0 + a1, a2 + a3, a4 + a5, a6 + a7}`.
    #[inline]
    fn addc2(&self, i: isize) -> V {
        std::array::from_fn(|k| self.f(i + 2 * k as isize) + self.f(i + 2 * k as isize + 1))
    }
    #[inline]
    fn byte(&self, b: isize) -> u8 {
        (self.w[(b >> 2) as usize] >> ((b & 3) * 8)) as u8
    }
    #[inline]
    fn set_byte(&mut self, b: isize, v: u8) {
        let word = &mut self.w[(b >> 2) as usize];
        let shift = (b & 3) * 8;
        *word = (*word & !(0xFF << shift)) | (u32::from(v) << shift);
    }
}

/// Demosaic `raw` with AMaZE. `input_scale` and `output_scale` map the data to [0, 1] and back
/// (the engine: 65535 for 16-bit data, 1 for float data normalised to [0, 1]); `border` < 4 adds a
/// 3 pixel border pass (the engine passes 4).
pub fn amaze_demosaic(
    width: usize,
    height: usize,
    raw: &[f32],
    cfarray: &CfArray,
    init_gain: f64,
    border: i32,
    input_scale: f32,
    output_scale: f32,
) -> Result<Rgb, Error> {
    if !validate_bayer_cfa(3, cfarray) {
        return Err(Error::WrongCfa);
    }
    if raw.len() != width * height {
        return Err(Error::Size);
    }
    let (w, h) = (width as isize, height as isize);
    let (winx, winy, raw_width, raw_height) = (0isize, 0isize, w, h);
    let clip_pt = (1.0 / init_gain) as f32;
    let clip_pt8 = (0.8 / init_gain) as f32;
    let rawf = |row: isize, col: isize| -> f32 {
        let k = row * raw_width + col;
        if k >= 0 { raw.get(k as usize).copied().unwrap_or(0.0) } else { 0.0 }
    };
    // (ey, ex): offset of the R subarray.
    let (ey, ex): (isize, isize) = if fc(cfarray, 0, 0) == 1 {
        if fc(cfarray, 0, 1) == 0 { (0, 1) } else { (1, 0) }
    } else if fc(cfarray, 0, 0) == 0 {
        (0, 0)
    } else {
        (1, 1)
    };
    let mut out = Rgb::new(width, height);
    let mut b = Buf { w: vec![0u32; BUF_WORDS] };
    let epsv = sp(EPS);
    let epssqv = sp(EPSSQ);
    let onev = sp(1.0);
    let zd5v = sp(0.5);
    let arthreshv = sp(ARTHRESH);
    let clip_ptv = sp(clip_pt);
    let clip_pt8v = sp(clip_pt8);
    let cin = sp(input_scale);
    let fcb = |r: isize, c: isize| fc(cfarray, r, c);

    let mut top = winy - 16;
    while top < winy + h {
        let mut left = winx - 16;
        while left < winx + w {
            for k in 0..(TS - 6) * TSH {
                b.set_byte(NYQUIST_B + 3 * TSH + k, 0);
            }
            let bottom = (top + TS).min(winy + h + 16);
            let right = (left + TS).min(winx + w + 16);
            let rr1 = bottom - top;
            let cc1 = right - left;
            let rrmin = if top < 0 { 16 } else { 0 };
            let ccmin = if left < 0 { 16 } else { 0 };
            let rrmax = if bottom > raw_height { winy + h - top } else { rr1 };
            let ccmax = if right > raw_width { winx + w - left } else { cc1 };

            // Tile initialisation (SSE2 loads of four raw samples; the border rows run in
            // whole groups of four columns).
            let store_init = |b: &mut Buf, indx1: isize, v: V| {
                b.st(CFA + indx1, v);
                b.st(RGBGREEN + indx1, v);
            };
            if rrmin > 0 {
                for rr in 0..16 {
                    let row = 32 - rr + top;
                    let mut cc = ccmin;
                    while cc < ccmax {
                        let v: V = std::array::from_fn(|k| rawf(row, cc + left + k as isize));
                        store_init(&mut b, rr * TS + cc, div(v, cin));
                        cc += 4;
                    }
                }
            }
            for rr in rrmin..rrmax {
                let row = rr + top;
                let mut cc = ccmin;
                while cc < ccmax - 3 {
                    let v: V = std::array::from_fn(|k| rawf(row, cc + left + k as isize));
                    store_init(&mut b, rr * TS + cc, div(v, cin));
                    cc += 4;
                }
                while cc < ccmax {
                    let t = rawf(row, cc + left) / input_scale;
                    b.set(CFA + rr * TS + cc, t);
                    b.set(RGBGREEN + rr * TS + cc, t);
                    cc += 1;
                }
            }
            if rrmax < rr1 {
                for rr in 0..16 {
                    let mut cc = ccmin;
                    while cc < ccmax {
                        let v: V = std::array::from_fn(|k| rawf(winy + h - rr - 2, left + cc + k as isize));
                        store_init(&mut b, (rrmax + rr) * TS + cc, div(v, cin));
                        cc += 4;
                    }
                }
            }
            let put = |b: &mut Buf, i: isize, v: f32| {
                b.set(CFA + i, v);
                b.set(RGBGREEN + i, v);
            };
            if ccmin > 0 {
                for rr in rrmin..rrmax {
                    let row = rr + top;
                    for cc in 0..16 {
                        put(&mut b, rr * TS + cc, rawf(row, 32 - cc + left) / input_scale);
                    }
                }
            }
            if ccmax < cc1 {
                for rr in rrmin..rrmax {
                    for cc in 0..16 {
                        put(&mut b, rr * TS + ccmax + cc, rawf(top + rr, winx + w - cc - 2) / input_scale);
                    }
                }
            }
            if rrmin > 0 && ccmin > 0 {
                for rr in 0..16 {
                    for cc in 0..16 {
                        put(&mut b, rr * TS + cc, rawf(winy + 32 - rr, winx + 32 - cc) / input_scale);
                    }
                }
            }
            if rrmax < rr1 && ccmax < cc1 {
                for rr in 0..16 {
                    for cc in 0..16 {
                        put(&mut b, (rrmax + rr) * TS + ccmax + cc, rawf(winy + h - rr - 2, winx + w - cc - 2) / input_scale);
                    }
                }
            }
            if rrmin > 0 && ccmax < cc1 {
                for rr in 0..16 {
                    for cc in 0..16 {
                        put(&mut b, rr * TS + ccmax + cc, rawf(winy + 32 - rr, winx + w - cc - 2) / input_scale);
                    }
                }
            }
            if rrmax < rr1 && ccmin > 0 {
                for rr in 0..16 {
                    for cc in 0..16 {
                        put(&mut b, (rrmax + rr) * TS + cc, rawf(winy + h - rr - 2, winx + 32 - cc) / input_scale);
                    }
                }
            }

            // Horizontal and vertical gradients (whole rows, groups of four).
            for rr in 2..rr1 - 2 {
                let mut indx = rr * TS;
                while indx < rr * TS + cc1 {
                    let c = |o: isize| b.ld(CFA + indx + o);
                    let delhv = vabs(sub(c(1), c(-1)));
                    let delvv = vabs(sub(c(V1), c(-V1)));
                    let d1 = add(add(add(epsv, vabs(sub(c(2), c(0)))), vabs(sub(c(0), c(-2)))), delhv);
                    let d0 = add(add(add(epsv, vabs(sub(c(V2), c(0)))), vabs(sub(c(0), c(-V2)))), delvv);
                    let dsq = add(sqrv(delhv), sqrv(delvv));
                    b.st(DIRWTS1 + indx, d1);
                    b.st(DIRWTS0 + indx, d0);
                    b.st(DELHVSQSUM + indx, dsq);
                    indx += 4;
                }
            }

            // Vertical and horizontal colour differences.
            let mut sgnv: V = if fcb(4, 4) & 1 == 0 { [-1.0, 1.0, -1.0, 1.0] } else { [1.0, -1.0, 1.0, -1.0] };
            for rr in 4..rr1 - 4 {
                sgnv = neg(sgnv);
                let mut indx = rr * TS + 4;
                while indx < rr * TS + cc1 - 7 {
                    let c = |o: isize| b.ld(CFA + indx + o);
                    let d0 = |o: isize| b.ld(DIRWTS0 + indx + o);
                    let d1 = |o: isize| b.ld(DIRWTS1 + indx + o);
                    let cfav = c(0);
                    let ratio =
                        |cn: V, dn: V, cn2: V, dd: V| div(mul(cn, add(dn, dd)), add(mul(dn, add(epsv, cfav)), mul(dd, add(epsv, cn2))));
                    let cruv = ratio(c(-V1), d0(-V2), c(-V2), d0(0));
                    let crdv = ratio(c(V1), d0(V2), c(V2), d0(0));
                    let crlv = ratio(c(-1), d1(-2), c(-2), d1(0));
                    let crrv = ratio(c(1), d1(2), c(2), d1(0));
                    let ha = |cn: V, cn2: V| add(cn, mul(zd5v, sub(cfav, cn2)));
                    let guhav = ha(c(-V1), c(-V2));
                    let gdhav = ha(c(V1), c(V2));
                    let glhav = ha(c(-1), c(-2));
                    let grhav = ha(c(1), c(2));
                    let ar = |cr: V, hav: V| sel(lt(vabs(sub(onev, cr)), arthreshv), mul(cfav, cr), hav);
                    let mut guarv = ar(cruv, guhav);
                    let mut gdarv = ar(crdv, gdhav);
                    let mut glarv = ar(crlv, glhav);
                    let mut grarv = ar(crrv, grhav);
                    let hwtv = div(d1(-1), add(d1(-1), d1(1)));
                    let vwtv = div(d0(-V1), add(d0(V1), d0(-V1)));
                    let ginthhav = vintp(hwtv, grhav, glhav);
                    let gintvhav = vintp(vwtv, gdhav, guhav);
                    let hcdaltv = mul(sgnv, sub(ginthhav, cfav));
                    let vcdaltv = mul(sgnv, sub(gintvhav, cfav));
                    let clipmask = or(or(gt(cfav, clip_pt8v), gt(gintvhav, clip_pt8v)), gt(ginthhav, clip_pt8v));
                    guarv = sel(clipmask, guhav, guarv);
                    gdarv = sel(clipmask, gdhav, gdarv);
                    glarv = sel(clipmask, glhav, glarv);
                    grarv = sel(clipmask, grhav, grarv);
                    let vcdv = sel(clipmask, vcdaltv, mul(sgnv, sub(vintp(vwtv, gdarv, guarv), cfav)));
                    let hcdv = sel(clipmask, hcdaltv, mul(sgnv, sub(vintp(hwtv, grarv, glarv), cfav)));
                    let dgv = vmin(sqrv(sub(guhav, gdhav)), sqrv(sub(guarv, gdarv)));
                    let dgh = vmin(sqrv(sub(glhav, grhav)), sqrv(sub(glarv, grarv)));
                    b.st(HCDALT + indx, hcdaltv);
                    b.st(VCDALT + indx, vcdaltv);
                    b.st(VCD + indx, vcdv);
                    b.st(HCD + indx, hcdv);
                    b.st(DGINTV + indx, dgv);
                    b.st(DGINTH + indx, dgh);
                    indx += 4;
                }
            }

            // Smallest variance and saturation bounds (in place, four at a time).
            sgnv = if fcb(4, 4) & 1 == 0 { [-1.0, 1.0, -1.0, 1.0] } else { [1.0, -1.0, 1.0, -1.0] };
            let mut sgn3v = add(add(sgnv, sgnv), sgnv);
            for rr in 4..rr1 - 4 {
                let nsgnv = sgnv;
                sgnv = neg(sgnv);
                sgn3v = neg(sgn3v);
                let mut indx = rr * TS + 4;
                while indx < rr * TS + cc1 - 4 {
                    let cfav = b.ld(CFA + indx);
                    let var3 = |base: isize, s: isize| {
                        let x = b.ld(base + indx);
                        let a = b.ld(base + indx - s);
                        let c = b.ld(base + indx + s);
                        (x, add(add(sqrv(sub(a, x)), sqrv(sub(a, c))), sqrv(sub(x, c))))
                    };
                    let (mut hcdv, hcdvarv) = var3(HCD, 2);
                    let (hcdaltv, hcdaltvarv) = var3(HCDALT, 2);
                    let (mut vcdv, vcdvarv) = var3(VCD, V2);
                    let (vcdaltv, vcdaltvarv) = var3(VCDALT, V2);
                    hcdv = sel(lt(hcdaltvarv, hcdvarv), hcdaltv, hcdv);
                    vcdv = sel(lt(vcdaltvarv, vcdvarv), vcdaltv, vcdv);

                    let bound = |cd: V, nb_lo: V, nb_hi: V| -> V {
                        let gint = add(mul(sgnv, cd), cfav);
                        let temp2v = mul(sgn3v, cd);
                        let wt = add(onev, div(temp2v, add(add(epsv, gint), cfav)));
                        let mask = gt(mul(nsgnv, cd), sp(0.0));
                        let old = cd;
                        let tempv = mul(nsgnv, sub(cfav, vmedian(gint, nb_lo, nb_hi)));
                        let mut r = sel(lt(temp2v, neg(add(cfav, gint))), tempv, vintp(wt, cd, tempv));
                        r = sel(mask, r, old);
                        sel(gt(gint, clip_ptv), tempv, r)
                    };
                    let hcd_new = bound(hcdv, b.ld(CFA + indx - 1), b.ld(CFA + indx + 1));
                    b.st(HCD + indx, hcd_new);
                    let vcd_new = bound(vcdv, b.ld(CFA + indx - V1), b.ld(CFA + indx + V1));
                    b.st(VCD + indx, vcd_new);
                    b.st(CDDIFFSQ + indx, sqrv(sub(vcd_new, hcd_new)));
                    indx += 4;
                }
            }

            // Adaptive weights for the G interpolation (sites, four per group).
            for rr in 6..rr1 - 6 {
                let mut indx = rr * TS + 6 + (fcb(rr, 2) & 1) as isize;
                while indx < rr * TS + cc1 - 6 {
                    let l2 = |base: isize, o: isize| b.ld2(base + indx + o);
                    let tempv = l2(VCD, 0);
                    let uavev = add(add(add(tempv, l2(VCD, -V1)), l2(VCD, -V2)), l2(VCD, -V3));
                    let davev = add(add(add(tempv, l2(VCD, V1)), l2(VCD, V2)), l2(VCD, V3));
                    let var4 = |t: V, ave: V, a: V, bb: V, c: V| {
                        add(add(add(sqrv(sub(t, ave)), sqrv(sub(a, ave))), sqrv(sub(bb, ave))), sqrv(sub(c, ave)))
                    };
                    let dvu = var4(tempv, uavev, l2(VCD, -V1), l2(VCD, -V2), l2(VCD, -V3));
                    let dvd = var4(tempv, davev, l2(VCD, V1), l2(VCD, V2), l2(VCD, V3));
                    let hwtv = {
                        let a = l2(DIRWTS1, -1);
                        div(a, add(a, l2(DIRWTS1, 1)))
                    };
                    let vwtv = {
                        let a = l2(DIRWTS0, -V1);
                        div(a, add(a, l2(DIRWTS0, V1)))
                    };
                    let th = l2(HCD, 0);
                    let lavev = add(add(th, b.addc2(HCD + indx - 3)), l2(HCD, -1));
                    let ravev = add(add(th, b.addc2(HCD + indx + 1)), l2(HCD, 3));
                    let dhl = var4(th, lavev, l2(HCD, -1), l2(HCD, -2), l2(HCD, -3));
                    let dhr = var4(th, ravev, l2(HCD, 1), l2(HCD, 2), l2(HCD, 3));
                    let vcdvarv = add(epssqv, vintp(vwtv, dvd, dvu));
                    let hcdvarv = add(epssqv, vintp(hwtv, dhr, dhl));
                    let dvu1 = add(l2(DGINTV, -V1), l2(DGINTV, -V2));
                    let dvd1 = add(l2(DGINTV, V1), l2(DGINTV, V2));
                    let dhl1 = b.addc2(DGINTH + indx - 2);
                    let dhr1 = b.addc2(DGINTH + indx + 1);
                    let vcdvar1v = add(add(epssqv, l2(DGINTV, 0)), vintp(vwtv, dvd1, dvu1));
                    let hcdvar1v = add(add(epssqv, l2(DGINTH, 0)), vintp(hwtv, dhr1, dhl1));
                    let varwtv = div(hcdvarv, add(vcdvarv, hcdvarv));
                    let diffwtv = div(hcdvar1v, add(vcdvar1v, hcdvar1v));
                    let decmask =
                        and(gt(mul(sub(zd5v, varwtv), sub(zd5v, diffwtv)), sp(0.0)), lt(vabs(sub(zd5v, diffwtv)), vabs(sub(zd5v, varwtv))));
                    b.st(HVWT + (indx >> 1), sel(decmask, varwtv, diffwtv));
                    indx += 8;
                }
            }

            // Nyquist texture test values.
            for rr in 6..rr1 - 6 {
                let mut cc = 6 + (fcb(rr, 2) & 1) as isize;
                let mut indx = rr * TS + cc;
                while cc < cc1 - 7 {
                    let cd = |o: isize| b.ld2(CDDIFFSQ + indx + o);
                    let dh = |o: isize| b.ld2(DELHVSQSUM + indx + o);
                    let g = |x: f32| sp(x);
                    let a = add(
                        add(
                            add(mul(g(GAUSSODD[0]), cd(0)), mul(g(GAUSSODD[1]), add(add(add(cd(-M1), cd(P1)), cd(-P1)), cd(M1)))),
                            mul(g(GAUSSODD[2]), add(add(add(cd(-V2), cd(-2)), cd(2)), cd(V2))),
                        ),
                        mul(g(GAUSSODD[3]), add(add(add(cd(-M2), cd(P2)), cd(-P2)), cd(M2))),
                    );
                    let s8 = add(
                        add(
                            add(add(add(add(add(dh(-V2 - 1), dh(-V2 + 1)), dh(-TS - 2)), dh(-TS + 2)), dh(TS - 2)), dh(TS + 2)),
                            dh(V2 - 1),
                        ),
                        dh(V2 + 1),
                    );
                    let bb = add(
                        add(
                            add(
                                add(
                                    add(mul(g(GAUSSGRAD[0]), dh(0)), mul(g(GAUSSGRAD[1]), add(add(add(dh(-V1), dh(-1)), dh(1)), dh(V1)))),
                                    mul(g(GAUSSGRAD[2]), add(add(add(dh(-M1), dh(P1)), dh(-P1)), dh(M1))),
                                ),
                                mul(g(GAUSSGRAD[3]), add(add(add(dh(-V2), dh(-2)), dh(2)), dh(V2))),
                            ),
                            mul(g(GAUSSGRAD[4]), s8),
                        ),
                        mul(g(GAUSSGRAD[5]), add(add(add(dh(-M2), dh(P2)), dh(-P2)), dh(M2))),
                    );
                    b.st(NYQUTEST + (indx >> 1), sub(a, bb));
                    cc += 8;
                    indx += 8;
                }
                while cc < cc1 - 6 {
                    let cd = |o: isize| b.f(CDDIFFSQ + indx + o);
                    let dh = |o: isize| b.f(DELHVSQSUM + indx + o);
                    let a = GAUSSODD[0] * cd(0)
                        + GAUSSODD[1] * (cd(-M1) + cd(P1) + cd(-P1) + cd(M1))
                        + GAUSSODD[2] * (cd(-V2) + cd(-2) + cd(2) + cd(V2))
                        + GAUSSODD[3] * (cd(-M2) + cd(P2) + cd(-P2) + cd(M2));
                    let bb = GAUSSGRAD[0] * dh(0)
                        + GAUSSGRAD[1] * (dh(-V1) + dh(1) + dh(-1) + dh(V1))
                        + GAUSSGRAD[2] * (dh(-M1) + dh(P1) + dh(-P1) + dh(M1))
                        + GAUSSGRAD[3] * (dh(-V2) + dh(-2) + dh(2) + dh(V2))
                        + GAUSSGRAD[4]
                            * (dh(-V2 - 1) + dh(-V2 + 1) + dh(-TS - 2) + dh(-TS + 2) + dh(TS - 2) + dh(TS + 2) + dh(V2 - 1) + dh(V2 + 1))
                        + GAUSSGRAD[5] * (dh(-M2) + dh(P2) + dh(-P2) + dh(M2));
                    b.set(NYQUTEST + (indx >> 1), a - bb);
                    cc += 2;
                    indx += 2;
                }
            }

            // Nyquist test.
            let (mut nystartrow, mut nyendrow, mut nystartcol, mut nyendcol) = (0isize, 0isize, TS + 1, 0isize);
            for rr in 6..rr1 - 6 {
                let mut cc = 6 + (fcb(rr, 2) & 1) as isize;
                let mut indx = rr * TS + cc;
                while cc < cc1 - 6 {
                    if b.f(NYQUTEST + (indx >> 1)) > 0.0 {
                        b.set_byte(NYQUIST_B + (indx >> 1), 1);
                        if nystartrow == 0 {
                            nystartrow = rr;
                        }
                        nyendrow = rr;
                        if nystartcol > cc {
                            nystartcol = cc;
                        }
                        if nyendcol < cc {
                            nyendcol = cc;
                        }
                    }
                    cc += 2;
                    indx += 2;
                }
            }
            let do_nyquist = nystartrow != nyendrow && nystartcol != nyendcol;
            if do_nyquist {
                nyendrow += 1;
                nyendcol += 1;
                nystartcol -= nystartcol & 1;
                nystartrow = nystartrow.max(8);
                nyendrow = nyendrow.min(rr1 - 8);
                nystartcol = nystartcol.max(8);
                nyendcol = nyendcol.min(cc1 - 8);
                for k in 0..(TS - 8) * TSH {
                    b.set_byte(NYQUIST2_B + 4 * TSH + k, 0);
                }
                for rr in nystartrow..nyendrow {
                    let mut indx = rr * TS;
                    while indx < rr * TS + cc1 {
                        let nb = |o: isize, k: isize| b.byte(NYQUIST_B + ((indx + o) >> 1) + k) as i8;
                        let mut vals = [0u8; 16];
                        crate::parx::each_mut_enum(&mut (vals)[..], |k, val| {
                            let k = k as isize;
                            let t1 = nb(-V2, k).saturating_add(nb(-M1, k));
                            let t2 = nb(P1, k).saturating_add(nb(-2, k));
                            let t3 = nb(2, k).saturating_add(nb(-P1, k));
                            let v0 = nb(0, k);
                            let t4 = nb(M1, k).saturating_add(nb(V2, k));
                            let s = t1.saturating_add(t3).saturating_add(t2.saturating_add(t4));
                            let mut v = if s > 4 { 1 } else { v0 };
                            if s < 4 {
                                v = 0;
                            }
                            *val = v as u8;
                        });
                        for (k, val) in vals.into_iter().enumerate() {
                            b.set_byte(NYQUIST2_B + (indx >> 1) + k as isize, val);
                        }
                        indx += 32;
                    }
                }
                // Area interpolation in Nyquist texture areas.
                for rr in nystartrow..nyendrow {
                    let mut indx = rr * TS + nystartcol + (fcb(rr, 2) & 1) as isize;
                    while indx < rr * TS + nyendcol {
                        if b.byte(NYQUIST2_B + (indx >> 1)) != 0 {
                            let (mut sumcfa, mut sumh, mut sumv, mut sumsqh, mut sumsqv, mut areawt) = (0f32, 0f32, 0f32, 0f32, 0f32, 0f32);
                            let mut i = -6;
                            while i < 7 {
                                let mut indx1 = indx + i * TS - 6;
                                let mut j = -6;
                                while j < 7 {
                                    if b.byte(NYQUIST2_B + (indx1 >> 1)) != 0 {
                                        let c = |o: isize| b.f(CFA + indx1 + o);
                                        let cfatemp = c(0);
                                        sumcfa += cfatemp;
                                        sumh += c(-1) + c(1);
                                        sumv += c(-V1) + c(V1);
                                        sumsqh += sqr(cfatemp - c(-1)) + sqr(cfatemp - c(1));
                                        sumsqv += sqr(cfatemp - c(-V1)) + sqr(cfatemp - c(V1));
                                        areawt += 1.0;
                                    }
                                    j += 2;
                                    indx1 += 2;
                                }
                                i += 2;
                            }
                            sumh = sumcfa - xdiv2f(sumh);
                            sumv = sumcfa - xdiv2f(sumv);
                            areawt = xdiv2f(areawt);
                            let hcdvar = EPSSQ + (areawt * sumsqh - sumh * sumh).abs();
                            let vcdvar = EPSSQ + (areawt * sumsqv - sumv * sumv).abs();
                            b.set(HVWT + (indx >> 1), hcdvar / (vcdvar + hcdvar));
                        }
                        indx += 2;
                    }
                }
            }

            // Populate G at the R/B sites (scalar, in place).
            for rr in 8..rr1 - 8 {
                let mut indx = rr * TS + 8 + (fcb(rr, 2) & 1) as isize;
                while indx < rr * TS + cc1 - 8 {
                    let hv = |o: isize| b.f(HVWT + ((indx + o) >> 1));
                    let hvwtalt = xdivf(hv(-M1) + hv(P1) + hv(-P1) + hv(M1), 2);
                    let cur = hv(0);
                    let nv = if (0.5 - cur).abs() < (0.5 - hvwtalt).abs() { hvwtalt } else { cur };
                    b.set(HVWT + (indx >> 1), nv);
                    let d = intp(nv, b.f(VCD + indx), b.f(HCD + indx));
                    b.set(DGRB0 + (indx >> 1), d);
                    let g = b.f(CFA + indx) + d;
                    b.set(RGBGREEN + indx, g);
                    let ny = b.byte(NYQUIST2_B + (indx >> 1)) != 0;
                    let gr = |o: isize| b.f(RGBGREEN + indx + o);
                    let hval = if ny { sqr(g - xdiv2f(gr(-1) + gr(1))) } else { 0.0 };
                    let vval = if ny { sqr(g - xdiv2f(gr(-V1) + gr(V1))) } else { 0.0 };
                    b.set(DGRB2 + 2 * (indx >> 1), hval);
                    b.set(DGRB2 + 2 * (indx >> 1) + 1, vval);
                    indx += 2;
                }
            }

            // Refine the Nyquist areas with the G curvatures.
            if do_nyquist {
                for rr in nystartrow..nyendrow {
                    let mut indx = rr * TS + nystartcol + (fcb(rr, 2) & 1) as isize;
                    while indx < rr * TS + nyendcol {
                        if b.byte(NYQUIST2_B + (indx >> 1)) != 0 {
                            let d2 = |o: isize, k: isize| b.f(DGRB2 + 2 * ((indx + o) >> 1) + k);
                            let gvar = |k: isize| {
                                EPSSQ
                                    + (GQUINC[0] * d2(0, k)
                                        + GQUINC[1] * (d2(-M1, k) + d2(P1, k) + d2(-P1, k) + d2(M1, k))
                                        + GQUINC[2] * (d2(-V2, k) + d2(-2, k) + d2(2, k) + d2(V2, k))
                                        + GQUINC[3] * (d2(-M2, k) + d2(P2, k) + d2(-P2, k) + d2(M2, k)))
                            };
                            let gvarh = gvar(0);
                            let gvarv = gvar(1);
                            let d = (b.f(HCD + indx) * gvarv + b.f(VCD + indx) * gvarh) / (gvarv + gvarh);
                            b.set(DGRB0 + (indx >> 1), d);
                            let g = b.f(CFA + indx) + d;
                            b.set(RGBGREEN + indx, g);
                        }
                        indx += 2;
                    }
                }
            }

            // Diagonal gradients and colour difference squares.
            for rr in 6..rr1 - 6 {
                let mut indx = rr * TS + 6;
                let even = fcb(rr, 2) & 1 == 0;
                while indx < rr * TS + cc1 - 6 {
                    let c = |o: isize| b.ld2(CFA + indx + o);
                    let (sq1p, sq1m, dp, dm) = if even {
                        let t = c(1);
                        let sq1p = add(sqrv(sub(t, c(1 - P1))), sqrv(sub(t, c(1 + P1))));
                        let dp = vabs(sub(c(P1), c(-P1)));
                        let dm = vabs(sub(c(M1), c(-M1)));
                        let sq1m = add(sqrv(sub(t, c(1 - M1))), sqrv(sub(t, c(1 + M1))));
                        (sq1p, sq1m, dp, dm)
                    } else {
                        let t = c(0);
                        let sq1p = add(sqrv(sub(t, c(-P1))), sqrv(sub(t, c(P1))));
                        let dp = vabs(sub(c(1 + P1), c(1 - P1)));
                        let dm = vabs(sub(c(1 + M1), c(1 - M1)));
                        let sq1m = add(sqrv(sub(t, c(-M1))), sqrv(sub(t, c(M1))));
                        (sq1p, sq1m, dp, dm)
                    };
                    b.st(DELP + (indx >> 1), dp);
                    b.st(DELM + (indx >> 1), dm);
                    b.st(DGRBSQ1M + (indx >> 1), sq1m);
                    b.st(DGRBSQ1P + (indx >> 1), sq1p);
                    indx += 8;
                }
            }

            // Diagonal interpolation correction.
            let ge0 = sp(GAUSSEVEN[0]);
            let ge1 = sp(GAUSSEVEN[1]);
            for rr in 8..rr1 - 8 {
                let mut indx = rr * TS + 8 + (fcb(rr, 2) & 1) as isize;
                let mut indx1 = indx >> 1;
                while indx < rr * TS + cc1 - 8 {
                    let c = |o: isize| b.ld2(CFA + indx + o);
                    let cfav = c(0);
                    let diag = |o1: isize, o2: isize| {
                        let t1 = c(o1);
                        let t2 = c(o2);
                        let r = div(mul2(t1), add(add(epsv, cfav), t2));
                        sel(lt(vabs(sub(onev, r)), arthreshv), mul(cfav, r), add(t1, mul(zd5v, sub(cfav, t2))))
                    };
                    let bound = |rb: V, o1: isize| {
                        let t1 = vmedian(rb, c(-o1), c(o1));
                        let wt = div(mul2(sub(cfav, rb)), add(add(epsv, rb), cfav));
                        let mut t2 = vintp(wt, rb, t1);
                        t2 = sel(lt(add(rb, rb), cfav), t1, t2);
                        t2 = sel(lt(rb, cfav), t2, rb);
                        sel(gt(t2, clip_ptv), vmedian(t2, c(-o1), c(o1)), t2)
                    };
                    let rbsev = diag(M1, M2);
                    let rbnwv = diag(-M1, -M2);
                    let t1m = add(epsv, b.ld(DELM + indx1));
                    let wtsev = add(add(t1m, b.ld(DELM + ((indx + M1) >> 1))), b.ld(DELM + ((indx + M2) >> 1)));
                    let wtnwv = add(add(t1m, b.ld(DELM + ((indx - M1) >> 1))), b.ld(DELM + ((indx - M2) >> 1)));
                    let rbmv = div(add(mul(wtsev, rbnwv), mul(wtnwv, rbsev)), add(wtsev, wtnwv));
                    let rbm_out = bound(rbmv, M1);
                    let rbnev = diag(P1, P2);
                    let rbswv = diag(-P1, -P2);
                    let t1p = add(epsv, b.ld(DELP + indx1));
                    let wtnev = add(add(t1p, b.ld(DELP + ((indx + P1) >> 1))), b.ld(DELP + ((indx + P2) >> 1)));
                    let wtswv = add(add(t1p, b.ld(DELP + ((indx - P1) >> 1))), b.ld(DELP + ((indx - P2) >> 1)));
                    let rbpv = div(add(mul(wtnev, rbswv), mul(wtswv, rbnev)), add(wtnev, wtswv));
                    let rbp_out = bound(rbpv, P1);
                    let gsum = |base: isize| {
                        let d = |o: isize| b.ld(base + ((indx + o) >> 1));
                        add(
                            mul(ge0, add(add(add(d(-V1), d(-1)), d(1)), d(V1))),
                            mul(
                                ge1,
                                add(
                                    add(
                                        add(add(add(add(add(d(-V2 - 1), d(-V2 + 1)), d(-2 - V1)), d(2 - V1)), d(-2 + V1)), d(2 + V1)),
                                        d(V2 - 1),
                                    ),
                                    d(V2 + 1),
                                ),
                            ),
                        )
                    };
                    let rbvarmv = add(epssqv, gsum(DGRBSQ1M));
                    let pm = div(rbvarmv, add(add(epssqv, gsum(DGRBSQ1P)), rbvarmv));
                    b.st(RBM + indx1, rbm_out);
                    b.st(RBP + indx1, rbp_out);
                    b.st(PMWT + indx1, pm);
                    indx += 8;
                    indx1 += 4;
                }
            }

            // R+B interpolation (pmwt refined from the diagonal neighbours, in place).
            let zd25v = sp(0.25);
            for rr in 10..rr1 - 10 {
                let mut indx = rr * TS + 10 + (fcb(rr, 2) & 1) as isize;
                let mut indx1 = indx >> 1;
                while indx < rr * TS + cc1 - 10 {
                    let p = |o: isize| b.ld(PMWT + ((indx + o) >> 1));
                    let alt = mul(zd25v, add(add(add(p(-M1), p(P1)), p(-P1)), p(M1)));
                    let mut tempv = b.ld(PMWT + indx1);
                    tempv = sel(lt(vabs(sub(zd5v, tempv)), vabs(sub(zd5v, alt))), alt, tempv);
                    let rbint = mul(zd5v, add(b.ld2(CFA + indx), vintp(tempv, b.ld(RBP + indx1), b.ld(RBM + indx1))));
                    b.st(PMWT + indx1, tempv);
                    b.st(RBINT + indx1, rbint);
                    indx += 8;
                    indx1 += 4;
                }
            }

            // G refined from R+B where the diagonal discrimination is stronger.
            for rr in 12..rr1 - 12 {
                let mut indx = rr * TS + 12 + (fcb(rr, 2) & 1) as isize;
                let mut indx1 = indx >> 1;
                while indx < rr * TS + cc1 - 12 {
                    let copymask = ge(vabs(sub(zd5v, b.ld(PMWT + indx1))), vabs(sub(zd5v, b.ld(HVWT + indx1))));
                    if copymask.iter().any(|&m| m) {
                        let c = |o: isize| b.ld2(CFA + indx + o);
                        let ri = |o: isize| b.ld(RBINT + indx1 + o);
                        let rbintv = ri(0);
                        let dir = |o_c: isize, o_r: isize| {
                            let cr = div(mul2(c(o_c)), add(add(epsv, rbintv), ri(o_r)));
                            let g = mul(rbintv, cr);
                            let g2 = add(c(o_c), mul(zd5v, sub(rbintv, ri(o_r))));
                            sel(lt(vabs(sub(onev, cr)), arthreshv), g, g2)
                        };
                        let bound = |gint: V, o: isize| {
                            let g1 = vmedian(gint, c(-o), c(o));
                            let wt = div(mul2(sub(rbintv, gint)), add(add(epsv, gint), rbintv));
                            let g2 = vintp(wt, gint, g1);
                            let g1 = sel(lt(mul2(gint), rbintv), g1, g2);
                            let gint = sel(lt(gint, rbintv), g1, gint);
                            sel(gt(gint, clip_ptv), vmedian(gint, c(-o), c(o)), gint)
                        };
                        let guv = dir(-V1, -V1);
                        let gdv = dir(V1, V1);
                        let d0 = |o: isize| b.ld2(DIRWTS0 + indx + o);
                        let gintvv = div(add(mul(d0(-V1), gdv), mul(d0(V1), guv)), add(d0(V1), d0(-V1)));
                        let gintvv = bound(gintvv, V1);
                        let glv = dir(-1, -1);
                        let grv = dir(1, 1);
                        let d1 = |o: isize| b.ld2(DIRWTS1 + indx + o);
                        let ginthv = div(add(mul(d1(-1), grv), mul(d1(1), glv)), add(d1(-1), d1(1)));
                        let ginthv = bound(ginthv, 1);
                        let greenv = sel(copymask, vintp(b.ld(HVWT + indx1), gintvv, ginthv), b.ld2(RGBGREEN + indx));
                        let dg = sel(copymask, sub(greenv, c(0)), b.ld(DGRB0 + indx1));
                        b.st2(RGBGREEN + indx, greenv);
                        b.st(DGRB0 + indx1, dg);
                    }
                    indx += 8;
                    indx1 += 4;
                }
            }

            // Split G-B (B coset) from G-R.
            let mut rr = 13 - ey;
            while rr < rr1 - 12 {
                let mut indx1 = (rr * TS + 13 - ex) >> 1;
                while indx1 < (rr * TS + cc1 - 12) >> 1 {
                    let v = b.f(DGRB0 + indx1);
                    b.set(DGRB1 + indx1, v);
                    b.set(DGRB0 + indx1, 0.0);
                    indx1 += 1;
                }
                rr += 2;
            }

            // Chrominance interpolation (R at B, B at R).
            let c1325 = sp(1.325);
            let c0175 = sp(0.175);
            let c0075 = sp(0.075);
            for rr in 14..rr1 - 14 {
                let mut cc = 14 + (fcb(rr, 2) & 1) as isize;
                let mut indx = rr * TS + cc;
                let base = if 1 - fcb(rr, cc) / 2 == 0 { DGRB0 } else { DGRB1 };
                while cc < cc1 - 14 {
                    let d = |o: isize| b.ld(base + ((indx + o) >> 1));
                    let tempv = add(epsv, vabs(sub(d(-M1), d(M1))));
                    let temp2v = add(epsv, vabs(sub(d(P1), d(-P1))));
                    let wtnwv = div(onev, add(add(tempv, vabs(sub(d(-M1), d(-M3)))), vabs(sub(d(M1), d(-M3)))));
                    let wtnev = div(onev, add(add(temp2v, vabs(sub(d(P1), d(P3)))), vabs(sub(d(-P1), d(P3)))));
                    let wtswv = div(onev, add(add(temp2v, vabs(sub(d(-P1), d(M3)))), vabs(sub(d(P1), d(-P3)))));
                    let wtsev = div(onev, add(add(tempv, vabs(sub(d(M1), d(-P3)))), vabs(sub(d(-M1), d(M3)))));
                    // (-m1, -m3, -m1-2, -m1-v2), (+p1, +p3, +p1+2, +p1+v2), (-p1, -p3, -p1-2,
                    // -p1-v2), (+m1, +m3, +m1+2, +m1+v2), as in the C++.
                    let t_nw = sub(sub(mul(c1325, d(-M1)), mul(c0175, d(-M3))), mul(c0075, add(d(-M1 - 2), d(-M1 - V2))));
                    let t_ne = sub(sub(mul(c1325, d(P1)), mul(c0175, d(P3))), mul(c0075, add(d(P1 + 2), d(P1 + V2))));
                    let t_sw = sub(sub(mul(c1325, d(-P1)), mul(c0175, d(-P3))), mul(c0075, add(d(-P1 - 2), d(-P1 - V2))));
                    let t_se = sub(sub(mul(c1325, d(M1)), mul(c0175, d(M3))), mul(c0075, add(d(M1 + 2), d(M1 + V2))));
                    let num = add(add(add(mul(wtnwv, t_nw), mul(wtnev, t_ne)), mul(wtswv, t_sw)), mul(wtsev, t_se));
                    let den = add(add(add(wtnwv, wtnev), wtswv), wtsev);
                    b.st(base + (indx >> 1), div(num, den));
                    cc += 8;
                    indx += 8;
                }
            }

            // Output: red and blue (SSE2 groups of four with the alternating select mask, then
            // the scalar tail), green.
            let coutscalev = sp(output_scale);
            let twov = sp(2.0);
            // _mm_set_epi32(~0, 0, ~0, 0) is lanes [0, ~0, 0, ~0].
            let (mut selmask, mut offset): (M, isize) =
                if fcb(16, 2) & 1 == 1 { ([false, true, false, true], 1) } else { ([true, false, true, false], 0) };
            let dup = |v: V| -> V { [v[0], v[0], v[1], v[1]] };
            for rr in 16..rr1 - 16 {
                let row = rr + top;
                let mut col = left + 16;
                let mut indx = rr * TS + 16;
                offset = 1 - offset;
                selmask = [!selmask[0], !selmask[1], !selmask[2], !selmask[3]];
                while indx < rr * TS + cc1 - 18 - (cc1 & 1) {
                    let hv = |o: isize| dup(b.ld(HVWT + ((indx + o) >> 1)));
                    let greenv = b.ld(RGBGREEN + indx);
                    let temp00v = hv(-V1);
                    let temp01v = hv(V1);
                    let tempv = div(onev, add(sub(sub(add(temp00v, twov), hv(1 + offset)), hv(-1 + offset)), temp01v));
                    let chroma = |base: isize| {
                        let dg = |o: isize| dup(b.ld(base + ((indx + o) >> 1)));
                        let v1 = sub(
                            greenv,
                            mul(
                                add(
                                    add(
                                        add(mul(temp00v, dg(-V1)), mul(sub(onev, hv(1 + offset)), dg(1 + offset))),
                                        mul(sub(onev, hv(-1 + offset)), dg(-1 + offset)),
                                    ),
                                    mul(temp01v, dg(V1)),
                                ),
                                tempv,
                            ),
                        );
                        let v2 = sub(greenv, dg(0));
                        mul(coutscalev, sel(selmask, v1, v2))
                    };
                    let redv = chroma(DGRB0);
                    let bluev = chroma(DGRB1);
                    for k in 0..4 {
                        let o = row * w + col + k as isize;
                        if o >= 0 && o < w * h {
                            out.red[o as usize] = redv[k];
                            out.blue[o as usize] = bluev[k];
                        }
                    }
                    indx += 4;
                    col += 4;
                }
                let hs = |i: isize| b.f(HVWT + (i >> 1));
                let interp = |b: &Buf, i: isize, base: isize| -> f32 {
                    let temp = 1.0 / (hs(i - V1) + 2.0 - hs(i + 1) - hs(i - 1) + hs(i + V1));
                    let d = |o: isize| b.f(base + ((i + o) >> 1));
                    output_scale
                        * (b.f(RGBGREEN + i)
                            - (hs(i - V1) * d(-V1) + (1.0 - hs(i + 1)) * d(1) + (1.0 - hs(i - 1)) * d(-1) + hs(i + V1) * d(V1)) * temp)
                };
                let direct = |b: &Buf, i: isize, base: isize| -> f32 { output_scale * (b.f(RGBGREEN + i) - b.f(base + (i >> 1))) };
                // `red[row][col]` through the row pointers: in a tile narrower than 33 columns the
                // odd-width tail can start past the last column and lands on the next row, and
                // past the last row of the red plane on the first row of the green plane (the engine
                // allocates red, green and blue as one buffer); past the blue plane it is lost.
                let mut write = |row: isize, col: isize, r: f32, bl: f32| {
                    let (o, n) = (row * w + col, w * h);
                    if o >= 0 && o < n {
                        out.red[o as usize] = r;
                        out.blue[o as usize] = bl;
                    } else if o >= n && o < 2 * n {
                        out.green[(o - n) as usize] = r;
                    }
                };
                if offset == 0 {
                    while indx < rr * TS + cc1 - 16 - (cc1 & 1) {
                        write(row, col, interp(&b, indx, DGRB0), interp(&b, indx, DGRB1));
                        indx += 1;
                        col += 1;
                        write(row, col, direct(&b, indx, DGRB0), direct(&b, indx, DGRB1));
                        indx += 1;
                        col += 1;
                    }
                    if cc1 & 1 != 0 {
                        write(row, col, interp(&b, indx, DGRB0), interp(&b, indx, DGRB1));
                    }
                } else {
                    while indx < rr * TS + cc1 - 16 - (cc1 & 1) {
                        write(row, col, direct(&b, indx, DGRB0), direct(&b, indx, DGRB1));
                        indx += 1;
                        col += 1;
                        write(row, col, interp(&b, indx, DGRB0), interp(&b, indx, DGRB1));
                        indx += 1;
                        col += 1;
                    }
                    if cc1 & 1 != 0 {
                        write(row, col, direct(&b, indx, DGRB0), direct(&b, indx, DGRB1));
                    }
                }
            }
            for rr in 16..rr1 - 16 {
                let row = rr + top;
                for cc in 16..cc1 - 16 {
                    let col = cc + left;
                    if row >= 0 && row < h && col >= 0 && col < w {
                        out.green[(row * w + col) as usize] = b.f(RGBGREEN + rr * TS + cc) * output_scale;
                    }
                }
            }
            left += TS - 32;
        }
        top += TS - 32;
    }
    if border < 4 {
        crate::border::bayerborder_demosaic(width, height, 3, raw, &mut out, cfarray)?;
    }
    Ok(out)
}
