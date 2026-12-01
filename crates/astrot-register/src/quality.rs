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
// The frame quality estimator comes from PIPP (Francois Meyer) through the
// Pipeline sources of Cyril Richard et al., both GPL-3.0-or-later.
// -----------------------------------------------------------------------------

const MAXP: usize = 6;
const QMARGIN: f64 = 0.1;
const QSUBSAMPLE_MIN: i32 = 3;
const QSUBSAMPLE_INC: i32 = 1;
const QSUBSAMPLE_MAX: i32 = 5;
const THRESHOLD_USHRT: u16 = 10240;
const THRESHOLD_FLOAT: f32 = 0.156863;

/// Subsample of an x_size x y_size region starting at ptr (offset within row `img_wid`), u16.
fn subsample_u16(data: &[u16], ptr: usize, img_wid: usize, x_size: i32, y_size: i32) -> u16 {
    let mut ptr = ptr;
    let mut val = 0i64;
    for _y in 0..y_size {
        for x in 0..x_size as usize {
            val += i64::from(data[ptr + x]);
        }
        ptr += img_wid;
    }
    // round_to_WORD
    (val as f64 / f64::from(x_size * y_size)).round().clamp(0.0, 65535.0) as u16
}

/// Subsample for float: `val / (n)`, no rounding.
fn subsample_f32(data: &[f32], mut ptr: usize, img_wid: usize, x_size: i32, y_size: i32) -> f32 {
    let mut val = 0.0f32;
    for _y in 0..y_size {
        for x in 0..x_size as usize {
            val += data[ptr + x];
        }
        ptr += img_wid;
    }
    val / (x_size * y_size) as f32
}

/// `_smooth_image_16`: 3x3 averaging convolution, does nothing on the edges.
fn smooth_image_u16(buf: &mut [u16], width: usize, height: usize) {
    if width < 3 || height < 3 {
        return;
    }
    let src = buf.to_vec();
    crate::parx::chunks_mut_enum(&mut buf[width..(height - 1) * width], width, |ri, drow| {
        let y = ri + 1;
        let prev = &src[(y - 1) * width..y * width];
        let curr = &src[y * width..(y + 1) * width];
        let next = &src[(y + 1) * width..(y + 2) * width];
        for x in 1..width - 1 {
            let v = u32::from(prev[x - 1])
                + u32::from(prev[x])
                + u32::from(prev[x + 1])
                + u32::from(curr[x - 1])
                + u32::from(curr[x])
                + u32::from(curr[x + 1])
                + u32::from(next[x - 1])
                + u32::from(next[x])
                + u32::from(next[x + 1]);
            drow[x] = (v / 9) as u16;
        }
    });
}

/// `_smooth_image_float`.
fn smooth_image_f32(buf: &mut [f32], width: usize, height: usize) {
    if width < 3 || height < 3 {
        return;
    }
    let src = buf.to_vec();
    let r9 = 1f32 / 9f32;
    crate::parx::chunks_mut_enum(&mut buf[width..(height - 1) * width], width, |ri, drow| {
        let y = ri + 1;
        let prev = &src[(y - 1) * width..y * width];
        let curr = &src[y * width..(y + 1) * width];
        let next = &src[(y + 1) * width..(y + 2) * width];
        for x in 1..width - 1 {
            let v = prev[x - 1]
                + prev[x]
                + prev[x + 1]
                + curr[x - 1]
                + curr[x]
                + curr[x + 1]
                + next[x - 1]
                + next[x]
                + next[x + 1];
            drow[x] = v * r9;
        }
    });
}

/// `Gradient` of the u16 variant.
fn gradient_u16(buf: &[u16], width: usize, height: usize) -> f64 {
    let yborder = ((height as f64 * QMARGIN) as usize) + 1;
    let xborder = ((width as f64 * QMARGIN) as usize) + 1;
    let mut map = vec![0u8; width * height];
    let mut pixels = 0i64;
    for y in yborder..height - yborder {
        let mut o = y * width + xborder;
        for _x in xborder..width - xborder {
            if buf[o] >= THRESHOLD_USHRT {
                map[o - width - 1] = 1;
                map[o - width] = 1;
                map[o - width + 1] = 1;
                map[o - 1] = 1;
                map[o] = 1;
                map[o + 1] = 1;
                map[o + width - 1] = 1;
                map[o + width] = 1;
                map[o + width + 1] = 1;
                pixels += 1;
            }
            o += 1;
        }
    }
    if pixels == 0 {
        return -1.0;
    }
    let mut val = 0.0f64;
    let mut pixels = 0i64;
    for y in yborder..height - yborder {
        let mut o = y * width + xborder;
        for _x in xborder..width - xborder {
            if map[o] != 0 {
                let d1 = f64::from(buf[o]) - f64::from(buf[o + 1]);
                let d2 = f64::from(buf[o]) - f64::from(buf[o + width]);
                val += d1 * d1 + d2 * d2;
                pixels += 1;
            }
            o += 1;
        }
    }
    if pixels == 0 {
        return -1.0;
    }
    val / (pixels as f64) / 10.0
}

/// `Gradient` of the float variant.
fn gradient_f32(buf: &[f32], width: usize, height: usize) -> f64 {
    let yborder = ((height as f64 * QMARGIN) as usize) + 1;
    let xborder = ((width as f64 * QMARGIN) as usize) + 1;
    let mut map = vec![0u8; width * height];
    let mut pixels = 0i64;
    for y in yborder..height - yborder {
        let mut o = y * width + xborder;
        for _x in xborder..width - xborder {
            if buf[o] >= THRESHOLD_FLOAT {
                map[o - width - 1] = 1;
                map[o - width] = 1;
                map[o - width + 1] = 1;
                map[o - 1] = 1;
                map[o] = 1;
                map[o + 1] = 1;
                map[o + width - 1] = 1;
                map[o + width] = 1;
                map[o + width + 1] = 1;
                pixels += 1;
            }
            o += 1;
        }
    }
    if pixels == 0 {
        return -1.0;
    }
    let mut val = 0.0f64;
    let mut pixels = 0i64;
    for y in yborder..height - yborder {
        let mut o = y * width + xborder;
        for _x in xborder..width - xborder {
            if map[o] != 0 {
                let d1 = f64::from(buf[o]) - f64::from(buf[o + 1]);
                let d2 = f64::from(buf[o]) - f64::from(buf[o + width]);
                val += d1 * d1 + d2 * d2;
                pixels += 1;
            }
            o += 1;
        }
    }
    if pixels == 0 {
        return -1.0;
    }
    val / (pixels as f64) / 10.0
}

/// `QualityEstimate` for a u16 plane (one layer of one frame, histogram-stretched variant).
pub fn estimate_u16(data: &[u16], width: usize, height: usize) -> f64 {
    let (region_w, region_h) = (width as i32 - 1, height as i32 - 1);
    let mut dval = 0.0f64;
    let mut subsample = QSUBSAMPLE_MIN;
    while subsample <= QSUBSAMPLE_MAX {
        let x_samples = region_w / subsample;
        let y_samples = region_h / subsample;
        if x_samples < 2 || y_samples < 2 {
            break;
        }
        let (xs, ys) = (x_samples as usize, y_samples as usize);
        let mut buf = vec![0u16; xs * ys];
        let mut maxp = [0u16; MAXP];
        let y_last = (y_samples as i32 - 1) * subsample;
        // First row - ignore histo-stretch
        let mut y = 0i32;
        let mut n = 0usize;
        let mut ptr = (y as usize) * width;
        for _x in 0..xs {
            buf[n] = subsample_u16(data, ptr, width, subsample, subsample);
            n += 1;
            ptr += subsample as usize;
        }
        // Rows 1 .. y_last-1 with histo-stretch bookkeeping
        y += subsample;
        while y < y_last {
            let mut ptr = (y as usize) * width;
            for _x in 0..xs {
                let v = subsample_u16(data, ptr, width, subsample, subsample);
                if v > maxp[2] && v < 65530 {
                    let slot = if v > maxp[0] {
                        0
                    } else if v > maxp[1] {
                        1
                    } else {
                        2
                    };
                    let mut j = MAXP - 1;
                    while j > slot {
                        maxp[j] = maxp[j - 1];
                        j -= 1;
                    }
                    maxp[j] = v;
                }
                buf[n] = v;
                n += 1;
                ptr += subsample as usize;
            }
            y += subsample;
        }
        // Last row, ignore histo-stretch
        let mut ptr = (y as usize) * width;
        for _x in 0..xs {
            buf[n] = subsample_u16(data, ptr, width, subsample, subsample);
            n += 1;
            ptr += subsample as usize;
        }
        // Average the bottom half brightest pixels to get the real max, to reduce noise effects
        let j = MAXP / 2;
        let mut max = 0u32;
        for i in j..MAXP {
            max += u32::from(maxp[i]);
        }
        max /= (MAXP - j) as u32;
        // Stretch histogram
        if max > 0 {
            let mult = 60000.0 / f64::from(max);
            crate::parx::each_mut_enum(&mut buf[..n], |i, buf_at| {
                let v = f64::from((*buf_at)) * mult;
                (*buf_at) = if v > 65535.0 { 65535 } else { v as u16 };
            });
        }
        smooth_image_u16(&mut buf, xs, ys);
        let q = gradient_u16(&buf, xs, ys);
        dval += q * (f64::from(QSUBSAMPLE_MIN * QSUBSAMPLE_MIN) / f64::from(subsample * subsample));
        loop {
            subsample += QSUBSAMPLE_INC;
            if !(width as i32 / subsample == x_samples && height as i32 / subsample == y_samples) {
                break;
            }
        }
    }
    dval.sqrt()
}

/// `QualityEstimate` for a f32 plane (no histogram stretch in the engine's float variant).
pub fn estimate_f32(data: &[f32], width: usize, height: usize) -> f64 {
    let (region_w, region_h) = (width as i32 - 1, height as i32 - 1);
    let mut dval = 0.0f64;
    let mut subsample = QSUBSAMPLE_MIN;
    while subsample <= QSUBSAMPLE_MAX {
        let x_samples = region_w / subsample;
        let y_samples = region_h / subsample;
        if x_samples < 2 || y_samples < 2 {
            break;
        }
        let (xs, ys) = (x_samples as usize, y_samples as usize);
        let mut buf = vec![0f32; xs * ys];
        let y_last = (y_samples as i32 - 1) * subsample;
        let mut y = 0i32;
        let mut n = 0usize;
        let mut ptr = (y as usize) * width;
        for _x in 0..xs {
            buf[n] = subsample_f32(data, ptr, width, subsample, subsample);
            n += 1;
            ptr += subsample as usize;
        }
        y += subsample;
        while y < y_last {
            let mut ptr = (y as usize) * width;
            for _x in 0..xs {
                buf[n] = subsample_f32(data, ptr, width, subsample, subsample);
                n += 1;
                ptr += subsample as usize;
            }
            y += subsample;
        }
        let mut ptr = (y as usize) * width;
        for _x in 0..xs {
            buf[n] = subsample_f32(data, ptr, width, subsample, subsample);
            n += 1;
            ptr += subsample as usize;
        }
        smooth_image_f32(&mut buf, xs, ys);
        let q = gradient_f32(&buf, xs, ys);
        dval += q * (f64::from(QSUBSAMPLE_MIN * QSUBSAMPLE_MIN) / f64::from(subsample * subsample));
        loop {
            subsample += QSUBSAMPLE_INC;
            if !(width as i32 / subsample == x_samples && height as i32 / subsample == y_samples) {
                break;
            }
        }
    }
    dval.sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_image_has_negative_quality() {
        // No pixel above threshold -> gradient -1 per octave
        let data = vec![100u16; 40 * 40];
        let q = estimate_u16(&data, 40, 40);
        // dval = sum over octaves of -1 * 9/s^2 = -1*(9/9+9/16+9/25) = -(1+0.5625+0.36) -> sqrt of negative is NaN in f64
        // the engine would store sqrt of the negative as NaN too; keep behaviour: q.is_nan() equivalent
        assert!(q.is_nan() || q <= 0.0);
    }

    /// Planetary-style textured surface blurred by a gaussian of sigma `sig` (the sharpness
    /// axis the PIPP metric ranks). Same texture, same brightness: only the blur differs.
    fn blurred_texture(w: usize, h: usize, sig: f64) -> Vec<f64> {
        let mut d: Vec<f64> = (0..w * h)
            .map(|i| 100.0 + 54.0 * (i as u64).wrapping_mul(0x9E3779B97F4A7C15).wrapping_shr(40) as f64 / 16777216.0)
            .collect();
        if sig > 0.0 {
            let r = (3.0 * sig).ceil() as i64;
            let k: Vec<f64> = (-r..=r).map(|i| (-(i * i) as f64 / (2.0 * sig * sig)).exp()).collect();
            let ks: f64 = k.iter().sum();
            let mut tmp = vec![0.0f64; w * h];
            for y in 0..h as i64 {
                for x in 0..w as i64 {
                    let (mut acc, mut wsum) = (0.0, 0.0);
                    for (ki, &kv) in k.iter().enumerate() {
                        let xx = x + ki as i64 - r;
                        if xx >= 0 && xx < w as i64 {
                            acc += kv * d[y as usize * w + xx as usize];
                            wsum += kv;
                        }
                    }
                    tmp[y as usize * w + x as usize] = acc / wsum;
                }
            }
            for y in 0..h as i64 {
                for x in 0..w as i64 {
                    let (mut acc, mut wsum) = (0.0, 0.0);
                    for (ki, &kv) in k.iter().enumerate() {
                        let yy = y + ki as i64 - r;
                        if yy >= 0 && yy < h as i64 {
                            acc += kv * tmp[yy as usize * w + x as usize];
                            wsum += kv;
                        }
                    }
                    d[y as usize * w + x as usize] = acc / wsum;
                }
            }
            let _ = ks;
        }
        d
    }

    #[test]
    fn sharp_beats_blurry() {
        let (w, h) = (120usize, 120usize);
        // brighten the texture so the stretched subsampled plane crosses the 10240 threshold
        let mk = |sig: f64| -> Vec<u16> {
            blurred_texture(w, h, sig).iter().map(|&v| (v * 80.0) as u16).collect()
        };
        let (q0, q2, q5) = (estimate_u16(&mk(0.0), w, h), estimate_u16(&mk(2.0), w, h), estimate_u16(&mk(5.0), w, h));
        assert!(q0 >= q2 && q2 >= q5, "blur must monotonically drop quality: {q0} {q2} {q5}");
        assert!(q0 > 0.0);
    }

    #[test]
    fn float_variant_matches_scale() {
        let (w, h) = (120usize, 120usize);
        let u16d: Vec<u16> = blurred_texture(w, h, 1.0).iter().map(|&v| (v * 80.0) as u16).collect();
        // the float plane sits in [0..1]; lift the texture so its mean clears the 0.156863 threshold
        let f32d: Vec<f32> = blurred_texture(w, h, 1.0).iter().map(|&v| (v * 0.0022) as f32).collect();
        let qu = estimate_u16(&u16d, w, h);
        let qf = estimate_f32(&f32d, w, h);
        assert!(qu.is_finite() && qu > 0.0, "u16 quality {qu}");
        // float: threshold 0.156863 of the [0..1] plane matches ~10278 ADU
        assert!(qf.is_finite() && qf > 0.0, "f32 quality {qf}");
    }
}
    #[test]
    fn golden_u16_reference_values() {
        // Generated by executing the engine's algos/quality.c (verbatim gcc port, gcc -O2,
        // same synthetic inputs). If a future change to estimate_u16 breaks one of these,
        // it is a REGRESSION, not a behaviour choice.
        let flat = vec![40000u16; 64 * 64];
        assert_eq!(estimate_u16(&flat, 64, 64), 0.0);
        let star64 = {
            let mut d = vec![500u16; 64 * 64];
            for y in 0..64usize { for x in 0..64usize {
                let dx = x as f64 - 31.5; let dy = y as f64 - 31.5;
                let v = 500.0 + 20000.0 * (-(dx * dx + dy * dy) / (2.0 * 1.4 * 1.4)).exp();
                d[y * 64 + x] = v.clamp(0.0, 65535.0) as u16;
            }}
            d
        };
        assert!((estimate_u16(&star64, 64, 64) - 1369.485593556791).abs() < 1e-6);
        let mk = |sig: f64, amp: f64| {
            let mut d = vec![200u16; 96 * 96];
            for y in 0..96usize { for x in 0..96usize {
                let dx = x as f64 - 47.5; let dy = y as f64 - 47.5;
                let v = 200.0 + amp * (-(dx * dx + dy * dy) / (2.0 * sig * sig)).exp();
                d[y * 96 + x] = v.clamp(0.0, 65535.0) as u16;
            }}
            d
        };
        assert!((estimate_u16(&mk(0.7, 30000.0), 96, 96) - 552.5795032650065).abs() < 1e-6);
        assert!((estimate_u16(&mk(6.0, 30000.0), 96, 96) - 5374.801464635614).abs() < 1e-6);
    }

    #[test]
    fn golden_f32_reference_values() {
        // Generated by executing the engine's algos/quality_float.c (gcc -O2 mirror).
        let flat = vec![0.6f32; 64 * 64];
        assert_eq!(estimate_f32(&flat, 64, 64), 0.0);
        let mk = |w: usize, h: usize, sig: f64, amp: f64, bg: f64| {
            let mut d = vec![0f32; w * h];
            for y in 0..h { for x in 0..w {
                let dx = x as f64 - (w as f64 - 1.0) / 2.0;
                let dy = y as f64 - (h as f64 - 1.0) / 2.0;
                d[y * w + x] = (bg + amp * (-(dx * dx + dy * dy) / (2.0 * sig * sig)).exp()) as f32;
            }}
            d
        };
        assert!((estimate_f32(&mk(64, 64, 8.0, 60000.0, 500.0), 64, 64) - 0.060023455401463).abs() < 1e-9);
        assert!((estimate_f32(&mk(96, 96, 6.0, 30000.0, 200.0), 96, 96) - 0.038353325138117).abs() < 1e-9);
    }
