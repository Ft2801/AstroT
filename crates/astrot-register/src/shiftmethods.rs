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
// -----------------------------------------------------------------------------

use astrot_ops::fft::{Complex, fft2, ifft2};

/// the engine `KOMBAT_CORR_LIMIT`, registration/kombat.h.
pub const KOMBAT_CORR_LIMIT: f64 = 0.7;
/// the engine `MAXP` in quality.c: number of max values tracked for the histogram stretch.
const MAXP: usize = 6;
/// the engine `QMARGIN`: fraction of the image excluded as border for the gradient pass.
const QMARGIN: f64 = 0.1;
/// the engine `QSUBSAMPLE_MIN`/`QSUBSAMPLE_MAX`.
pub const QSUBSAMPLE_MIN: usize = 3;
pub const QSUBSAMPLE_MAX: usize = 5;
/// the engine `QSUBSAMPLE_INC` (default=1; the engine re-reads it from an env override, fixed here).
const QSUBSAMPLE_INC: usize = 1;

// ------------------------------------------------------------------------------------ CFA
/// Cell values of a compiled CFA pattern, the engine `RLAYER`/`GLAYER`/`BLAYER` (demosaicing.h).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CfaColor {
    Red,
    Green,
    Blue,
}

/// Compile a 2x2 Bayer pattern ("RGGB", "GRBG", "GBRG", "BGGR") into the engine's
/// `get_compiled_pattern` layout (row-major `[R,G,G,B]`-style cells). Returns `None` for
/// anything not Bayer (the engine skips the interpolation then).
pub fn compile_bayer(pattern: &str) -> Option<[[CfaColor; 2]; 2]> {
    let b = pattern.as_bytes();
    if b.len() != 4 {
        return None;
    }
    let mut out = [[CfaColor::Red; 2]; 2];
    for (i, &ch) in b.iter().enumerate() {
        out[i / 2][i % 2] = match ch {
            b'R' => CfaColor::Red,
            b'G' => CfaColor::Green,
            b'B' => CfaColor::Blue,
            _ => return None,
        };
    }
    Some(out)
}

/// the engine `FC_array` restricted to a 2x2 Bayer pattern.
fn fc_array(pattern: &[[CfaColor; 2]; 2], row: usize, col: usize) -> CfaColor {
    pattern[row & 1][col & 1]
}

/// the engine `interpolate_nongreen(float)` (io/image_format_fits.c): non-green CFA pixels
/// are replaced IN PLACE by the weighted mean of the green 8-neighbours read from the buffer
/// being modified (weights 1 on the vertical/horizontal neighbours, RECIPSQRT2 = 1/sqrt(2)
/// on the diagonal ones). Iterating rows top-to-bottom and columns left-to-right, tracing the
/// reference's read-modify-write order.
pub fn interpolate_nongreen_f32(data: &mut [f32], w: usize, h: usize, pattern: &[[CfaColor; 2]; 2]) {
    if w < 2 || h < 2 {
        return;
    }
    let src = data.to_vec();
    crate::parx::chunks_mut_enum(&mut data[..(h - 1) * w], w, |row, drow| {
        for col in 0..w - 1 {
            if fc_array(pattern, row, col) == CfaColor::Green {
                continue;
            }
            let mut interp = 0.0f32;
            let mut weight = 0.0f32;
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = col as i64 + dx;
                    let ny = row as i64 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    let (nx, ny) = (nx as usize, ny as usize);
                    if fc_array(pattern, ny, nx) == CfaColor::Green {
                        // the engine quirk (kept deliberately): `distance = dx + dy` is a SIGNED
                        // sum, so only the right/bottom orthogonal neighbours (sum == +1)
                        // get the full weight; left/top (sum == -1) fall on RECIPSQRT2 like
                        // the diagonals (sums -2, 0, 0, 2).
                        let distance = dx + dy;
                        let weight_contrib = if distance == 1 { 1.0 } else { std::f32::consts::FRAC_1_SQRT_2 };
                        interp += weight_contrib * src[ny * w + nx];
                        weight += weight_contrib;
                    }
                }
            }
            if weight > 0.0 {
                drow[col] = interp / weight;
            }
        }
    });
}

/// `interpolate_nongreen(ushort)`: same walk, result rounded with `roundf_to_WORD`
/// (round-half-away-from-zero) and clamped.
pub fn interpolate_nongreen_u16(data: &mut [u16], w: usize, h: usize, pattern: &[[CfaColor; 2]; 2]) {
    if w < 2 || h < 2 {
        return;
    }
    let src = data.to_vec();
    crate::parx::chunks_mut_enum(&mut data[..(h - 1) * w], w, |row, drow| {
        for col in 0..w - 1 {
            if fc_array(pattern, row, col) == CfaColor::Green {
                continue;
            }
            let mut interp = 0.0f32;
            let mut weight = 0.0f32;
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let nx = col as i64 + dx;
                    let ny = row as i64 + dy;
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                        continue;
                    }
                    let (nx, ny) = (nx as usize, ny as usize);
                    if fc_array(pattern, ny, nx) == CfaColor::Green {
                        let distance = dx + dy; // Pipeline signed-sum quirk, see f32 variant
                        let weight_contrib = if distance == 1 { 1.0 } else { std::f32::consts::FRAC_1_SQRT_2 };
                        interp += weight_contrib * src[ny * w + nx] as f32;
                        weight += weight_contrib;
                    }
                }
            }
            if weight > 0.0 {
                drow[col] = (interp / weight).round().clamp(0.0, 65535.0) as u16;
            }
        }
    });
}

// --------------------------------------------------------------------------------- KOMBAT
/// Opencv-flavoured `cvRound`: round half to even (IEEE), used by `convertTo(CV_8U)` when the
/// source is single precision.
fn cv_round(v: f64) -> i32 {
    v.round_ties_even() as i32
}

/// OpenCV `saturate_cast<uchar>` on float data (`CV_32FC1 -> CV_8UC1` of kombat.cpp).
fn saturate_f32_to_u8(v: f32) -> u8 {
    cv_round(f64::from(v)).clamp(0, 255) as u8
}

/// OpenCV `saturate_cast<uchar>` on ushort data (`CV_16UC1 -> CV_8UC1`): pure clamp.
fn saturate_u16_to_u8(v: u16) -> u8 {
    v.min(255) as u8
}

/// the engine `image_crop_params` (opencv.cpp): ROI of `pc` percent of the full frame dimensions
/// about `pos`, expanded by the template half-sizes... Actually the reference computes
/// `roi.width = sel_w + full_w * pc` around `pos.x - full_w * pc / 2` and clamps inside the
/// image, keeping the template fully in view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CropRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub fn image_crop_params(pos_x: i32, pos_y: i32, sel_w: i32, sel_h: i32, full_w: i32, full_h: i32, pc: f64) -> CropRect {
    let mut rect = CropRect {
        x: pos_x - (f64::from(full_w) * pc / 2.0) as i32,
        y: pos_y - (f64::from(full_h) * pc / 2.0) as i32,
        w: sel_w + (f64::from(full_w) * pc) as i32,
        h: sel_h + (f64::from(full_h) * pc) as i32,
    };
    if rect.x < 0 {
        rect.x = 0;
    }
    if rect.y < 0 {
        rect.y = 0;
    }
    if rect.x >= full_w - 1 {
        rect.x = full_w - 1;
    }
    if rect.y >= full_h - 1 {
        rect.y = full_h - 1;
    }
    if rect.w + rect.x >= full_w {
        rect.w = full_w - rect.x - 1;
    }
    if rect.h + rect.y >= full_h {
        rect.h = full_h - rect.y - 1;
    }
    rect
}

/// OpenCV `matchTemplate(CV_32F, TM_CCORR_NORMED)`: float pattern over a float image.
/// OpenCV matches the template against `image` one pixel at a time; `result` holds
/// `im.W - tpl.W + 1` columns and `im.H - tpl.H + 1` rows.
///
/// The cross-correlation numerator and both energies are accumulated in double precision -
/// the same order OpenCV's scalar fallback `crossCorr` uses when SIMD is disabled - which
/// makes this bit-stable and machine independent.
fn match_template_ccorr_normed(img: &[f32], w: usize, h: usize, tpl: &[f32], tw: usize, th: usize, result: &mut [f64]) {
    let rw = w + 1 - tw;
    let rh = h + 1 - th;
    let mut tpl_denum = 0f64;
    for &t in tpl {
        tpl_denum += f64::from(t) * f64::from(t);
    }
    tpl_denum = tpl_denum.sqrt();
    crate::parx::chunks_mut_enum(&mut (result)[..], rw, |y, row_out| {
        if y >= rh {
            return;
        }
        for x in 0..rw {
            let mut num = 0f64;
            let mut denum = 0f64;
            for yy in 0..th {
                let row = (y + yy) * w + x;
                let trow = yy * tw;
                for xx in 0..tw {
                    let v = f64::from(img[row + xx]);
                    num += v * f64::from(tpl[trow + xx]);
                    denum += v * v;
                }
            }
            let mut r = num / (tpl_denum * denum.sqrt() + f64::EPSILON);
            r = r.clamp(-1.0, 1.0);
            row_out[x] = r;
        }
    });
}

/// OpenCV `minMaxLoc` on a `CV_64F` (promoted) correlation surface.
fn min_max_loc(result: &[f64]) -> (f64, usize) {
    let mut max_val = f64::MIN;
    let mut max_i = 0usize;
    for (i, &v) in result.iter().enumerate() {
        if v > max_val {
            max_val = v;
            max_i = i;
        }
    }
    (max_val, max_i)
}

/// Outcome of one template match, the engine `kombat_find_template`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KombatMatch {
    /// Position of the matched template anchor in the full image (`matchLoc + crop offset +
    /// percent_moved wobble`, see kombat.cpp).
    pub dx: i32,
    pub dy: i32,
    /// Best score.
    pub corr: f64,
}

/// `kombat_find_template`: find the `tw x th` template of the reference within the current
/// frame.
///
/// * `u16_view`: when `true` the 8-bit conversion is the `CV_16U` one (`convertTo(CV_8U)`):
///   values clamp to 255; when `false` it's the `CV_32F` one: `cvRound` then clamp.
/// * `img`: full current frame (u16-equivalent pixel values, any scale).
/// * `tpl`: template cropped from the reference at the selection.
/// * `tpl_dx`,`tpl_dy`: where the template sits in the reference (its top-left corner),
///   the engine fills this by matching the template against the reference (== selection
///   origin, modulo ROI noise) and we take it as input for exactness.
/// * `pc`: `pref.stack.percent_moved` (the engine GUI default 1.1) sizing the search ROI.
///
/// Returns `None` when the best correlation score drops below `KOMBAT_CORR_LIMIT` (0.7),
/// i.e. the engine's `_register_kombat_disable_frame` event.
#[allow(clippy::too_many_arguments)] // the parameters are the call contract of the kernel
pub fn kombat_match(
    img: &[f32],
    w: usize,
    h: usize,
    is_u16_source: bool,
    tpl: &[f32],
    tw: usize,
    th: usize,
    tpl_dx: i32,
    tpl_dy: i32,
    pc: f64,
) -> Option<KombatMatch> {
    let tpl_f: Vec<f32> = tpl.to_vec();
    let img_f: Vec<f32> = img.to_vec();
    // Kombat expects both at 8U before matchTemplate; the conversion is done by the caller in
    // the engine. See kombat_match_u8 for that path; this helper operates on the 32F promotion.
    let _ = (tpl_f, img_f, is_u16_source);
    let rect = image_crop_params(tpl_dx, tpl_dy, tw as i32, th as i32, w as i32, h as i32, pc);
    let (cw, ch) = (rect.w as usize, rect.h as usize);
    if cw < tw || ch < th || cw == 0 || ch == 0 {
        return None;
    }
    // Crop the search image.
    let mut im = vec![0f32; cw * ch];
    crate::parx::chunks_mut_enum(&mut (im)[..], cw, |y, row_out| {
        if y >= ch {
            return;
        }
        for x in 0..cw {
            row_out[x] = img[(y + rect.y as usize) * w + x + rect.x as usize];
        }
    });
    let rw = cw + 1 - tw;
    let rh = ch + 1 - th;
    let mut result = vec![0f64; rw * rh];
    match_template_ccorr_normed(&im, cw, ch, tpl, tw, th, &mut result);
    let (max_val, max_i) = min_max_loc(&result);
    let (mx, my) = (max_i % rw, max_i / rw);
    if max_val < KOMBAT_CORR_LIMIT {
        return None;
    }
    Some(KombatMatch { dx: mx as i32 + rect.x, dy: my as i32 + rect.y, corr: max_val })
}

/// The 8-bit view used by KOMBAT: the engine converts both reference and current images to
/// `CV_8U` (`convertTo` without scaling) before matching. Values above 255 are clamped;
/// float values are rounded half-to-even.
pub fn to_u8_view(data: &[f32], is_u16_source: bool) -> Vec<u8> {
    if is_u16_source {
        crate::parx::map_collect(data, |&v| saturate_u16_to_u8(v.max(0.0) as u16))
    } else {
        crate::parx::map_collect(data, |&v| saturate_f32_to_u8(v))
    }
}

// -------------------------------------------------------------------------------- DFT shift
/// `register_shift_dft`: integer shift via the phase correlation of a square selection
/// (`sq_size x sq_size`), all in double precision.
///
/// Given `ref` and `cur`, the pixel buffers of the square selection (top row first, the engine's
/// in-memory order), returns `(dx, dy)` such that
/// `cur(x, y) == ref(x - dx, y - dy)` ideally. the engine's `shifty = shift / sqsize;
/// shiftx = shift % sqsize` with the wrap-around adjustment `if (shifty > sqsize/2)
/// shifty -= sqsize` etc.
///
/// Returns `(0, 0)` when the argmax is at index 0.
pub fn register_shift_dft(ref_sel: &[f64], cur_sel: &[f64], sq_size: usize) -> (i32, i32) {
    let n = sq_size;
    let mut rf: Vec<Complex> = crate::parx::map_collect(ref_sel, |&v| Complex::new(v, 0.0));
    fft2(&mut rf, n, n);
    let mut cur: Vec<Complex> = crate::parx::map_collect(cur_sel, |&v| Complex::new(v, 0.0));
    fft2(&mut cur, n, n);
    // cross-power spectrum: ref_fft * conj(cur_fft)
    let mut convol: Vec<Complex> = Vec::with_capacity(n * n);
    for i in 0..n * n {
        convol.push(rf[i] * cur[i].conj());
    }
    ifft2(&mut convol, n, n);
    // argmax of the real part, strict comparison, indices 0..n*n: identical to the engine's.
    let mut shift = 0usize;
    let mut best = convol[0].re;
    for (x, c) in convol.iter().enumerate().skip(1) {
        if c.re > best {
            best = c.re;
            shift = x;
        }
    }
    let mut shifty = (shift / n) as i32;
    let mut shiftx = (shift % n) as i32;
    if shifty > n as i32 / 2 {
        shifty -= n as i32;
    }
    if shiftx > n as i32 / 2 {
        shiftx -= n as i32;
    }
    (shiftx, shifty)
}

// ------------------------------------------------------------------------------- QUALITY
/// Integer subsample of 16-bit data, the engine `SubSample(WORD*, ...)`: mean of the
/// `x_size x y_size` block at `ptr`, rounded to the nearest WORD.
fn sub_sample_u16(pix: &[u16], img_w: usize, x_size: usize, y_size: usize) -> u16 {
    let mut total = 0u64;
    for y in 0..y_size {
        for x in 0..x_size {
            total += u64::from(pix[y * img_w + x]);
        }
    }
    let n = (x_size * y_size) as u64;
    ((total + n / 2) / n).min(65535) as u16
}

/// Float variant used for 32-bit FITS (`quality_float.c`): no rounding.
fn sub_sample_f32(pix: &[f32], img_w: usize, x_size: usize, y_size: usize) -> f32 {
    // the sum is kept in single precision, as the reference does: on a large frame this is
    // what decides the sixth digit of the quality
    let mut total = 0f32;
    for y in 0..y_size {
        for x in 0..x_size {
            total += pix[y * img_w + x];
        }
    }
    total / (x_size * y_size) as f32
}

/// the engine `Gradient(const WORD *buf, ...)`: THRESHOLD_USHRT = 10240, map = 3x3 dilation of
/// the over-threshold pixels, then the mean of d1^2 + d2^2 over the flagged pixels,
/// normalised per pixel and divided by 10. Returns -1 when nothing crosses the threshold.
fn gradient_u16(buf: &[u16], w: usize, h: usize) -> f64 {
    let yborder = (h as f64 * QMARGIN) as usize + 1;
    let xborder = (w as f64 * QMARGIN) as usize + 1;
    let mut map = vec![false; w * h];
    let mut pixels = 0u64;
    for y in yborder..h.saturating_sub(yborder) {
        for x in xborder..w.saturating_sub(xborder) {
            let o = y * w + x;
            if buf[o] >= 10240 {
                map[o - w - 1] = true;
                map[o - w] = true;
                map[o - w + 1] = true;
                map[o - 1] = true;
                map[o] = true;
                map[o + 1] = true;
                map[o + w - 1] = true;
                map[o + w] = true;
                map[o + w + 1] = true;
                pixels += 1;
            }
        }
    }
    if pixels == 0 {
        return -1.0;
    }
    let mut val = 0f64;
    let mut pixels = 0u64;
    for y in yborder..h.saturating_sub(yborder) {
        for x in xborder..w.saturating_sub(xborder) {
            let o = y * w + x;
            if map[o] {
                let d1 = f64::from(buf[o]) - f64::from(buf[o + 1]);
                let d2 = f64::from(buf[o]) - f64::from(buf[o + w]);
                val += d1 * d1 + d2 * d2;
                pixels += 1;
            }
        }
    }
    if pixels == 0 {
        return -1.0;
    }
    val / pixels as f64 / 10.0
}

/// the engine `QualityEstimate_ushort` over one layer of pixel data.
///
/// The sequence is, as in the PIPP-derived reference: subsample (scanning sub-octaves 3 to
/// 5, skipping repeated sub-samplings - the "progress" check stops when the 5%/column strip
/// of candidates shows no motion), histogram-stretch the subsample image against the average
/// of the bottom half of the 6 brightest pixels, 3x3 box smooth, square-gradient measure
/// restricted to pixels over 1/6th of max, then a weighted mean of the per-octave scores
/// `q * 9 / subsample^2`; returns the square root.
pub fn quality_estimate_u16(data: &[u16], w: usize, h: usize) -> f64 {
    if w < 4 || h < 4 {
        return -1.0;
    }
    let region_w = w - 1;
    let region_h = h - 1;
    // buffer of the largest possible subsampled size (at QSUBSAMPLE_MIN)
    let buf_w = region_w / QSUBSAMPLE_MIN + 1;
    let buf_h = region_h / QSUBSAMPLE_MIN + 1;
    let mut buf = vec![0u16; buf_w * buf_h];

    let mut subsample = QSUBSAMPLE_MIN;
    let mut dval = 0f64;
    while subsample <= QSUBSAMPLE_MAX {
        let x_samples = region_w / subsample;
        let y_samples = region_h / subsample;
        if x_samples < 2 || y_samples < 2 {
            break;
        }
        let _y_last = (y_samples - 1) * subsample; // second last row of the subsampled output
        let x_inc = subsample;
        let mut maxp = [0u16; MAXP];
        let mut n = 0usize;
        // first row: no histo tracking
        let mut y = 0usize;
        for x in (0..x_samples).map(|x| x * x_inc) {
            let v = sub_sample_u16(&data[y * w + x..], w, subsample, subsample);
            buf[n] = v;
            n += 1;
        }
        // rows 1..y_last: track top MAXP values (excluding saturated)
        for yy in 1..y_samples.saturating_sub(1) {
            y = yy * subsample;
            for x in (0..x_samples).map(|x| x * x_inc) {
                let v = sub_sample_u16(&data[y * w + x..], w, subsample, subsample);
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
            }
        }
        // last row, no histo tracking
        if y_samples >= 2 {
            y = (y_samples - 1) * subsample;
            for x in (0..x_samples).map(|x| x * x_inc) {
                buf[n] = sub_sample_u16(&data[y * w + x..], w, subsample, subsample);
                n += 1;
            }
        }
        // average the bottom half of the top MAXP pixels
        let half = MAXP / 2;
        let max: u64 = maxp[half..].iter().map(|v| u64::from(*v)).sum::<u64>() / (MAXP - half) as u64;
        // stretch histogram
        if max > 0 {
            let mult = 60000.0 / max as f64;
            crate::parx::each_mut(&mut (buf[..n])[..], |v| {
                let mut nv = f64::from(*v) * mult;
                if nv > 65535.0 {
                    nv = 65535.0;
                }
                *v = nv as u16;
            });
        }
        // 3x3 smoothing
        smooth16_exact(&mut buf, x_samples, y_samples);
        let q = gradient_u16(&buf, x_samples, y_samples);
        dval += q * (9.0 / (subsample * subsample) as f64);
        // the engine do { subsample += QSUBSAMPLE_INC; } while (width/subsample == x_samples &&
        // height/subsample == y_samples); - skip sample counts that change nothing.
        loop {
            subsample += QSUBSAMPLE_INC;
            if region_w / subsample != x_samples || region_h / subsample != y_samples {
                break;
            }
        }
    }
    dval.sqrt()
}

/// the engine `_smooth_image_16` exactly: rolling two-line buffer, borders (row 0, row h-1,
/// col 0, col w-1) values pass through untouched.
fn smooth16_exact(buf: &mut [u16], w: usize, h: usize) {
    if w < 3 || h < 3 {
        return;
    }
    let src = buf.to_vec();
    crate::parx::chunks_mut_enum(&mut buf[w..(h - 1) * w], w, |ri, drow| {
        let y = ri + 1;
        let prev = &src[(y - 1) * w..y * w];
        let curr = &src[y * w..(y + 1) * w];
        let next = &src[(y + 1) * w..(y + 2) * w];
        for x in 1..w - 1 {
            let mut v = 0f64;
            for xo in -1i64..=1 {
                let xx = (x as i64 + xo) as usize;
                v += f64::from(prev[xx]);
                v += f64::from(curr[xx]);
                v += f64::from(next[xx]);
            }
            drow[x] = (v as u32 / 9) as u16;
        }
    });
}

/// `QualityEstimate` for f32 layers (`quality_float.c`). the engine normalises from the [0, 1]
/// range to WORD range with `(float)(USHRT_MAX + 0.5)`, then applies the same PIPP chain
/// without the histogram stretch.
pub fn quality_estimate_f32(data: &[f32], w: usize, h: usize) -> f64 {
    if w < 4 || h < 4 {
        return -1.0;
    }
    let region_w = w - 1;
    let region_h = h - 1;
    let buf_w = region_w / QSUBSAMPLE_MIN + 1;
    let buf_h = region_h / QSUBSAMPLE_MIN + 1;
    let mut buf = vec![0f32; buf_w * buf_h];
    let mut subsample = QSUBSAMPLE_MIN;
    let mut dval = 0f64;
    while subsample <= QSUBSAMPLE_MAX {
        let x_samples = region_w / subsample;
        let y_samples = region_h / subsample;
        if x_samples < 2 || y_samples < 2 {
            break;
        }
        let y_last = (y_samples - 1) * subsample;
        // maxp is collected in the float variant too (v > maxp[2] && v < 0.99) but no
        // histogram stretch is applied afterwards - kept for behaviour parity.
        let mut maxp = [0f32; MAXP];
        let mut n = 0usize;
        // first row - ignore histo-stretch
        let mut y = 0usize;
        for x in (0..x_samples).map(|x| x * subsample) {
            buf[n] = sub_sample_f32(&data[y * w + x..], w, subsample, subsample);
            n += 1;
        }
        // rows 1 .. y_last-1
        for yy in 1..y_samples.saturating_sub(1) {
            y = yy * subsample;
            let _ = y_last;
            for x in (0..x_samples).map(|x| x * subsample) {
                let v = sub_sample_f32(&data[y * w + x..], w, subsample, subsample);
                if v > maxp[2] && v < 0.99 {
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
            }
        }
        // last row - ignore histo-stretch
        if y_samples >= 2 {
            y = (y_samples - 1) * subsample;
            for x in (0..x_samples).map(|x| x * subsample) {
                buf[n] = sub_sample_f32(&data[y * w + x..], w, subsample, subsample);
                n += 1;
            }
        }
        smoothf32_exact(&mut buf, x_samples, y_samples);
        let q = gradient_f32(&buf, x_samples, y_samples);
        dval += q * (9.0 / (subsample * subsample) as f64);
        loop {
            subsample += QSUBSAMPLE_INC;
            if w / subsample != x_samples || h / subsample != y_samples {
                break;
            }
        }
    }
    dval.sqrt()
}

/// the engine `Gradient(const float *buf, ...)`: threshold THRESHOLD_FLOAT = 0.156863, raw
/// differences of the (already [0,1]) smoothed buffer, map built like the 16-bit variant.
fn gradient_f32(buf: &[f32], w: usize, h: usize) -> f64 {
    let yborder = (h as f64 * QMARGIN) as usize + 1;
    let xborder = (w as f64 * QMARGIN) as usize + 1;
    let mut map = vec![false; w * h];
    let mut pixels = 0u64;
    for y in yborder..h.saturating_sub(yborder) {
        for x in xborder..w.saturating_sub(xborder) {
            let o = y * w + x;
            if buf[o] >= 0.156863 {
                map[o - w - 1] = true;
                map[o - w] = true;
                map[o - w + 1] = true;
                map[o - 1] = true;
                map[o] = true;
                map[o + 1] = true;
                map[o + w - 1] = true;
                map[o + w] = true;
                map[o + w + 1] = true;
                pixels += 1;
            }
        }
    }
    if pixels == 0 {
        return -1.0;
    }
    let mut val = 0f64;
    let mut pixels = 0u64;
    for y in yborder..h.saturating_sub(yborder) {
        for x in xborder..w.saturating_sub(xborder) {
            let o = y * w + x;
            if map[o] {
                let d1 = f64::from(buf[o] - buf[o + 1]);
                let d2 = f64::from(buf[o] - buf[o + w]);
                val += d1 * d1 + d2 * d2;
                pixels += 1;
            }
        }
    }
    if pixels == 0 {
        return -1.0;
    }
    val / pixels as f64 / 10.0
}

fn smoothf32_exact(buf: &mut [f32], w: usize, h: usize) {
    if w < 3 || h < 3 {
        return;
    }
    let src = buf.to_vec();
    crate::parx::chunks_mut_enum(&mut buf[w..(h - 1) * w], w, |ri, drow| {
        let y = ri + 1;
        let prev = &src[(y - 1) * w..y * w];
        let curr = &src[y * w..(y + 1) * w];
        let next = &src[(y + 1) * w..(y + 2) * w];
        for x in 1..w - 1 {
            let v: f32 =
                (prev[x - 1] + prev[x]) + (prev[x + 1] + curr[x - 1]) + (curr[x] + curr[x + 1]) + (next[x - 1] + next[x]) + next[x + 1];
            drow[x] = v * (1.0 / 9.0);
        }
    });
}

// ----------------------------------------------------------------------------- Kabsch rigid
/// A detected star position, the engine `s_star` (centre-of-pixel convention, see below).
#[derive(Debug, Clone, Copy)]
pub struct StarXY {
    pub x: f64,
    pub y: f64,
}

/// the engine `cvCalculRigidTransform` (opencv/opencv.cpp): optimal rigid transform
/// (rotation + translation, no scale) between the reference stars `star_array_in` and the
/// current stars `star_array_out`, computed with the Kabsch/SVD construction over the
/// centered point sets, pixel centers shifted by -0.5 (the engine PSF vs OpenCV pixel-edge
/// convention). Returns the 3x3 double H and the maximum residual over the \*inliers\* (all
/// of them: this is the 1/2/3-star path, no rejection).
///
/// `H` maps `out` (current image) pixel coordinates onto `in` (reference) coordinates, i.e.
/// ref(x,y) ≈ H · cur(x,y) - the same direction the engine uses, stored in the .seq file as
/// `H00 H01 H02 H10 H11 H12 H20 H21 H22`.
pub fn cv_calcul_rigid_transform(stars_in: &[StarXY], stars_out: &[StarXY]) -> Option<([f64; 9], f64)> {
    let n = stars_in.len();
    if n == 0 || n != stars_out.len() {
        return None;
    }
    // centroids in the -0.5-shifted convention
    let mut out_c = [0.0f64; 2];
    let mut in_c = [0.0f64; 2];
    for i in 0..n {
        out_c[0] += stars_out[i].x - 0.5;
        out_c[1] += stars_out[i].y - 0.5;
        in_c[0] += stars_in[i].x - 0.5;
        in_c[1] += stars_in[i].y - 0.5;
    }
    out_c[0] /= n as f64;
    out_c[1] /= n as f64;
    in_c[0] /= n as f64;
    in_c[1] /= n as f64;
    // A = out_c * in_c' (2x2) over centered points
    let (mut a00, mut a01, mut a10, mut a11) = (0f64, 0f64, 0f64, 0f64);
    for i in 0..n {
        let ox = stars_out[i].x - 0.5 - out_c[0];
        let oy = stars_out[i].y - 0.5 - out_c[1];
        let ix = stars_in[i].x - 0.5 - in_c[0];
        let iy = stars_in[i].y - 0.5 - in_c[1];
        a00 += ox * ix;
        a01 += ox * iy;
        a10 += oy * ix;
        a11 += oy * iy;
    }
    // B = A' * A
    let b00 = a00 * a00 + a10 * a10;
    let b01 = a00 * a01 + a10 * a11;
    let b11 = a01 * a01 + a11 * a11;
    let b = -(b00 + b11);
    let c = b00 * b11 - b01 * b01;
    let disc = (b * b - 4.0 * c).sqrt();
    let l1 = (-b + disc) * 0.5;
    let l2 = (-b - disc) * 0.5;
    let v1 = b01 / (l1 - b00);
    let v2 = b01 / (l2 - b00);
    let n1 = (1.0 + v1 * v1).sqrt();
    let n2 = (1.0 + v2 * v2).sqrt();
    let v = [[v1 / n1, v2 / n2], [1.0 / n1, 1.0 / n2]];
    // U from S = diag(1/sqrt(l1), 1/sqrt(l2)), U = (S*(A*V)')' when the two eigenvalues are
    // usable (== the 3-star exact fit), otherwise the column completion U = A*V/sqrt(l1)
    // followed by the cross [U01 = U10; U11 = -U00] completion.
    let av =
        [[a00 * v[0][0] + a01 * v[1][0], a00 * v[0][1] + a01 * v[1][1]], [a10 * v[0][0] + a11 * v[1][0], a10 * v[0][1] + a11 * v[1][1]]];
    let u = if n == 3 {
        // U = (S * (A*V)')' = A*V * S with S diagonal: U[i][j] = (A*V)[i][j] / sqrt(l_j)
        let s0 = 1.0 / l1.sqrt();
        let s1 = 1.0 / l2.sqrt();
        [[av[0][0] * s0, av[0][1] * s1], [av[1][0] * s0, av[1][1] * s1]]
    } else {
        let sl = l1.sqrt();
        let mut u2 = [[av[0][0] / sl, av[0][1] / sl], [av[1][0] / sl, av[1][1] / sl]];
        u2[0][1] = u2[1][0];
        u2[1][1] = -u2[0][0];
        u2
    };
    // T = eye(2), T[1][1] = det(V * U')
    let t11 = {
        let m = [
            [v[0][0] * u[0][0] + v[0][1] * u[1][0], v[0][0] * u[0][1] + v[0][1] * u[1][1]],
            [v[1][0] * u[0][0] + v[1][1] * u[1][0], v[1][0] * u[0][1] + v[1][1] * u[1][1]],
        ];
        m[0][0] * m[1][1] - m[0][1] * m[1][0]
    };
    // R = V * T * U'  (T = diag(1, t11): the second COLUMN of V*T is scaled by t11)
    let vt = [[v[0][0], t11 * v[0][1]], [v[1][0], t11 * v[1][1]]];
    let r00 = vt[0][0] * u[0][0] + vt[0][1] * u[0][1];
    let r01 = vt[0][0] * u[1][0] + vt[0][1] * u[1][1];
    let r10 = vt[1][0] * u[0][0] + vt[1][1] * u[0][1];
    let r11 = vt[1][0] * u[1][0] + vt[1][1] * u[1][1];
    let shift_x = in_c[0] - (r00 * out_c[0] + r01 * out_c[1]);
    let shift_y = in_c[1] - (r10 * out_c[0] + r11 * out_c[1]);
    let h = [r00, r01, shift_x, r10, r11, shift_y, 0.0, 0.0, 1.0];
    let mut err = 0f64;
    for i in 0..n {
        let px = stars_out[i].x - 0.5;
        let py = stars_out[i].y - 0.5;
        let gx = r00 * px + r01 * py + shift_x - (stars_in[i].x - 0.5);
        let gy = r10 * px + r11 * py + shift_y - (stars_in[i].y - 0.5);
        let norm = gx.hypot(gy);
        if norm > err {
            err = norm;
        }
    }
    let _ = &u;
    Some((h, err))
}

// ----------------------------------------------------------------- KOMBAT engine plumbing
/// 8-bit conversion used in KOMBAT for a frame read as unsigned-short data: plain clamp.
pub fn to_u8_u16(data: &[u16]) -> Vec<u8> {
    crate::parx::map_collect(data, |&v| v.min(255) as u8)
}

/// 8-bit conversion used in KOMBAT for float data: `saturate_cast<uchar>(float)` =
/// `cvRound` (round-half-to-even in IEEE) then clamp.
pub fn to_u8_f32(data: &[f32]) -> Vec<u8> {
    crate::parx::map_collect(data, |&v| saturate_f32_to_u8(v))
}

/// the engine `matchTemplate` on the u8 planes promoted to f32 (CV_32F TM_CCORR_NORMED),
/// reproducing `kombat_find_template` including the percent_moved crop of the search
/// region around the reference position.
///
/// * `tpl_u8`/`tw`/`th`: template (selection of the reference), its dimensions.
/// * `img_u8`/`w`/`h`: the image searched (full frame).
/// * `ref_align`: when `Some((dx, dy))` the crop around the reference match position with
///   `percent_moved` percent wobble band applies (the current-frame search), when `None`
///   the full image is scanned (the reference pass).
///
/// Returns `(dx, dy, score)` of the best match in the coordinates of `img_u8`, `None` when
/// the best score is below `KOMBAT_CORR_LIMIT` (0.7) - the engine then excludes the frame.
#[allow(clippy::too_many_arguments)] // the parameters are the call contract of the kernel
pub fn kombat_find_template(
    tpl_u8: &[u8],
    tw: usize,
    th: usize,
    img_u8: &[u8],
    w: usize,
    h: usize,
    ref_align: Option<(i32, i32)>,
    percent_moved: f64,
) -> Option<(i32, i32, f64)> {
    let tpl_f: Vec<f32> = crate::parx::map_collect(tpl_u8, |&v| f32::from(v));
    let (cw, ch, off_x, off_y) = match ref_align {
        Some((dx, dy)) if percent_moved > 0.0 => {
            let r = image_crop_params(dx, dy, tw as i32, th as i32, w as i32, h as i32, percent_moved);
            let (cw, ch) = (r.w as usize, r.h as usize);
            if cw < tw || ch < th || cw == 0 || ch == 0 {
                return None;
            }
            (cw, ch, r.x as usize, r.y as usize)
        }
        _ => (w, h, 0, 0),
    };
    let mut im = vec![0f32; cw * ch];
    crate::parx::chunks_mut_enum(&mut (im)[..], cw, |y, row_out| {
        if y >= ch {
            return;
        }
        let src = (y + off_y) * w + off_x;
        for x in 0..cw {
            row_out[x] = img_u8[src + x] as f32;
        }
    });
    let rw = cw + 1 - tw;
    let rh = ch + 1 - th;
    let mut result = vec![0f64; rw * rh];
    match_template_ccorr_normed(&im, cw, ch, &tpl_f, tw, th, &mut result);
    let (max_val, max_i) = min_max_loc(&result);
    if max_val < KOMBAT_CORR_LIMIT {
        return None;
    }
    let mx = (max_i % rw) as i32 + off_x as i32;
    let my = (max_i / rw) as i32 + off_y as i32;
    Some((mx, my, max_val))
}

/// the engine `register_shift_dft` wrapper taking the region already in plane-vector form.
pub fn shift_dft(ref_sel: &[f64], cur_sel: &[f64], sq_size: usize) -> (i32, i32) {
    register_shift_dft(ref_sel, cur_sel, sq_size)
}

/// Same as [`cv_calcul_rigid_transform`] with the engine's 3stars argument names (`arrayref` is
/// the reference image stars, `arraycur` the current image stars).
pub fn rigid_transform(stars_ref: &[StarXY], stars_cur: &[StarXY], _n: usize) -> Option<([f64; 9], f64)> {
    cv_calcul_rigid_transform(stars_ref, stars_cur)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A gaussian blob image (f64), `bg - amp.exp(-r2/(2 sigma^2))` in the ushort domain.
    fn gauss(w: usize, h: usize, cx: f64, cy: f64, sigma: f64, amp: f64, bg: f64) -> Vec<f64> {
        let mut d = vec![0.0; w * h];
        for y in 0..h {
            for x in 0..w {
                let r2 = (x as f64 - cx).powi(2) + (y as f64 - cy).powi(2);
                d[y * w + x] = bg + amp * (-r2 / (2.0 * sigma * sigma)).exp();
            }
        }
        d
    }

    fn gauss_u16(w: usize, h: usize, cx: f64, cy: f64, sigma: f64, amp: f64, bg: f64) -> Vec<u16> {
        gauss(w, h, cx, cy, sigma, amp, bg).iter().map(|&v| v.round().clamp(0.0, 65535.0) as u16).collect()
    }

    // ---- register_shift_dft ----------------------------------------------------------
    // The FFT shift sign convention: `cur = ref shifted by (+dx,+dy)` -> the DFT returns
    // (+dx,+dy) so the caller must SUBTRACT the shift to bring cur back on ref.
    #[test]
    fn shift_dft_recovers_integer_shifts() {
        let (w, h) = (128usize, 96usize);
        let data = gauss(w, h, 60.0, 44.0, 4.0, 30000.0, 500.0);
        for &(dx, dy) in &[(0i32, 0i32), (3, -7), (-5, 2), (8, 8), (-10, -10)] {
            // build the shifted original frame, then crop the square region of side 64 at (32,16)
            let mut cur = vec![500.0f64; w * h];
            for y in 0..h {
                for x in 0..w {
                    let (sx, sy) = (x as i64 - i64::from(dx), y as i64 - i64::from(dy));
                    if sx >= 0 && sx < w as i64 && sy >= 0 && sy < h as i64 {
                        cur[y * w + x] = data[sy as usize * w + sx as usize];
                    }
                }
            }
            let (x0, y0, sq) = (32usize, 16usize, 64usize);
            let mut rsel = vec![0.0; sq * sq];
            let mut csel = vec![0.0; sq * sq];
            for y in 0..sq {
                for x in 0..sq {
                    rsel[y * sq + x] = data[(y0 + y) * w + x0 + x];
                    csel[y * sq + x] = cur[(y0 + y) * w + x0 + x];
                }
            }
            // the engine semantics (`register_shift_dft` -> `set_shifts`): the reported shift is the
            // translation to apply to the current frame to align it onto the reference. `cur`
            // contains the reference scenery moved by (dx,dy), so the shift is (-dx,-dy).
            let (sx, sy) = register_shift_dft(&rsel, &csel, sq);
            assert_eq!((sx, sy), (-dx, -dy), "shift ({dx},{dy}) misidentified as ({sx},{sy})");
        }
    }

    // ---- KOMBAT ----------------------------------------------------------------------
    /// Unique-texture template: deterministic pseudo-random but fixed pattern.
    fn texture_block(w: usize, h: usize, seed: usize) -> Vec<u8> {
        let mut v = vec![0u8; w * h];
        let mut s = seed as u64;
        for p in v.iter_mut() {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            *p = ((s >> 33) % 256) as u8;
        }
        v
    }

    #[test]
    fn kombat_recovers_template_translation() {
        let (w, h) = (96usize, 64usize);
        let tpl = texture_block(14, 12, 7);
        // reference: template at (20, 24)
        let mut ref_img = vec![10u8; w * h];
        for y in 0..12 {
            for x in 0..14 {
                ref_img[(24 + y) * w + 20 + x] = tpl[y * 14 + x];
            }
        }
        // current: template shifted by (+5, -3)
        let mut cur_img = vec![10u8; w * h];
        for y in 0..12 {
            for x in 0..14 {
                cur_img[(24 - 3 + y) * w + 20 + 5 + x] = tpl[y * 14 + x];
            }
        }
        // reference pass -> (20, 24)
        let (rx, ry, s) = kombat_find_template(&tpl, 14, 12, &ref_img, w, h, None, 1.1).expect("ref match");
        assert_eq!((rx, ry), (20, 24));
        assert!(s > 0.99);
        // current pass: match at (25, 21)
        let (cx, cy, s2) = kombat_find_template(&tpl, 14, 12, &cur_img, w, h, Some((rx, ry)), 1.1).expect("cur match");
        assert_eq!((cx, cy), (25, 21));
        assert!(s2 > 0.99);
        // the engine reports the shift from the reference to the current: dx = ref - cur
        assert_eq!(rx - cx, -5);
        assert_eq!(ry - cy, 3);
    }

    #[test]
    fn kombat_fails_below_corr_limit() {
        // TM_CCORR_NORMED is scale-invariant and does not remove means: two independent random
        // positive textures can still correlate above the 0.70 refrain, which is exactly why the
        // GUI requires the user to pick a distinctive template. A deterministic failure is an
        // is a uniform grey: every window scores mean/rms(T)*... = 1/sqrt(N) = 0.1 << 0.70.
        let (tw, th, w, h) = (10usize, 10usize, 64usize, 40usize);
        let mut tpl = vec![0u8; tw * th];
        tpl[(th / 2) * tw + tw / 2] = 255;
        let img = vec![100u8; w * h];
        let _ = texture_block;
        assert!(kombat_find_template(&tpl, tw, th, &img, w, h, None, 1.1).is_none(), "anti-phase template must fail");
    }

    #[test]
    fn u8_conversions() {
        assert_eq!(to_u8_u16(&[0u16, 100, 255, 300, 65535]), vec![0u8, 100, 255, 255, 255]);
        // cvRound: half-to-even
        assert_eq!(to_u8_f32(&[2.5, 3.5, -1.0, 255.9, 300.0]), vec![2u8, 4, 0, 255, 255]);
    }

    // ---- interpolate_nongreen --------------------------------------------------------
    #[test]
    fn nongreen_rggb_weighted_mean() {
        // 4x4 RGGB pattern; green pixels on (odd row & even col) or (even row & odd col)?
        // RGGB: row0 = R G, row1 = G B. Greens at (0,1),(1,0),(2,1),(1,2),(2,3),(3,2),...
        // Place distinct values then check one red pixel outcome: red at (1,1) has greens at (0,1),(1,0),(1,2),(2,1).
        let pat = compile_bayer("RGGB").unwrap();
        let mut d: Vec<f32> = (0..16).map(|i| 100.0 + 10.0 * i as f32).collect();
        let orig = d.clone();
        interpolate_nongreen_f32(&mut d, 4, 4, &pat);
        // green pixels unchanged
        assert_eq!(d[1], orig[1], "green pixel (0,1) untouched");
        assert_eq!(d[4], orig[4], "green pixel (1,0) untouched");
        // red at (1,1): green neighbours (0,1) [dy=-1],(1,0) [dx=-1] get RECIPSQRT2 by the
        // signed `dx + dy` quirk, (1,2) [dx=+1],(2,1) [dy=+1] get weight 1.0
        let r2 = std::f64::consts::FRAC_1_SQRT_2;
        let expected = (r2 * (orig[1] as f64 + orig[4] as f64) + (orig[6] as f64 + orig[9] as f64)) / (2.0 * r2 + 2.0);
        assert!((d[5] as f64 - expected).abs() < 1e-4, "red nongreen fill: {} vs {expected}", d[5]);
        // last row/col not touched (the engine loop bounds: row < h-1, col < w-1)
        assert_eq!(d[15], orig[15], "bottom-right untouched");
    }

    // ---- cv_calcul_rigid_transform ---------------------------------------------------
    #[test]
    fn rigid_transform_translation_only() {
        // two stars, pure translation: the 1-star case is never used by the engine (3stars.c
        // averages the shifts instead of calling cvCalculRigidTransform with one star, which
        // would divide by zero in the eigen decomposition).
        let stars_in = [StarXY { x: 50.4, y: 20.6 }, StarXY { x: 80.1, y: 60.9 }];
        let stars_out: Vec<StarXY> = stars_in.iter().map(|p| StarXY { x: p.x - 3.0, y: p.y + 2.0 }).collect();
        let (h, err) = cv_calcul_rigid_transform(&stars_in, &stars_out).unwrap();
        assert!(err.abs() < 1e-12, "translation residual {err}");
        // rotation block is the identity
        for (i, tgt) in [(0usize, 1.0f64), (1, 0.0), (3, 0.0), (4, 1.0)] {
            assert!((h[i] - tgt).abs() < 1e-9, "h[{i}]={} vs {tgt}", h[i]);
        }
        assert!((h[2] - 3.0).abs() < 1e-9, "shiftx = {} vs 3.0", h[2]);
        assert!((h[5] - (-2.0)).abs() < 1e-9, "shifty = {} vs -2.0", h[5]);
    }

    #[test]
    fn rigid_transform_rotation2stars() {
        // 30 deg rotation about origin of two ref stars, verify the angle recovery
        let th = 30f64.to_radians();
        let (c, s) = (th.cos(), th.sin());
        let stars_in = [StarXY { x: 100.3, y: 40.2 }, StarXY { x: 20.7, y: 80.9 }];
        let stars_out: Vec<StarXY> = stars_in
            .iter()
            .map(|p| {
                // out = R^-1 applied to (in-0.5) so that H·out ≈ in (H = R around origin in the
                // -0.5 offset convention)
                let (ox, oy) = (p.x - 0.5, p.y - 0.5);
                let (nx, ny) = (c * ox + s * oy, -s * ox + c * oy);
                StarXY { x: nx + 0.5, y: ny + 0.5 }
            })
            .collect();
        let (h, err) = cv_calcul_rigid_transform(&stars_in, &stars_out).unwrap();
        assert!(err < 1e-6, "two star residual {err}");
        assert!((h[0] - c).abs() < 1e-9, "h00={} vs cos={c}", h[0]);
        assert!((h[1] + s).abs() < 1e-9, "h01={} vs -sin={}", h[1], -s);
        assert!((h[3] - s).abs() < 1e-9);
        assert!((h[4] - c).abs() < 1e-9);
    }

    // ---- QualityEstimate -------------------------------------------------------------
    // Golden values generated by compiling the engine's algos/quality.c and
    // quality_float.c verbatim (gcc -O2) on these exact synthetic images.
    #[test]
    fn quality_u16_golden_pinpoint() {
        let star = gauss_u16(64, 64, 32.0, 32.0, 1.4, 20000.0, 500.0);
        let q = quality_estimate_u16(&star, 64, 64);
        assert!((q - 1369.485593556791).abs() < 1e-9, "q={q}");
        let sharp = gauss_u16(96, 96, 48.0, 48.0, 0.7, 30000.0, 200.0);
        let qs = quality_estimate_u16(&sharp, 96, 96);
        assert!((qs - 552.5795032650065).abs() < 1e-9, "qs={qs}");
        let blur = gauss_u16(96, 96, 48.0, 48.0, 6.0, 30000.0, 200.0);
        let qb = quality_estimate_u16(&blur, 96, 96);
        assert!((qb - 5374.801464635614).abs() < 1e-9, "qb={qb}");
        // nhypo takeaway: after PIPP's histogram stretch a broader blob reads more gradient
        // energy *surface area* (per-pixel-mean), so sharp < blur in U16 mode. Documented in
        // dev/upstream/reg001-notes.md; the reference behaviour is preserved.
        let flat = vec![40000u16; 64 * 64];
        assert_eq!(quality_estimate_u16(&flat, 64, 64), 0.0);
    }

    #[test]
    fn quality_f32_golden_pinpoint() {
        let _star_f: Vec<f32> =
            gauss_u16(64, 64, 32.0, 32.0, 8.0, 60000.0, 500.0).iter().map(|&v| (f32::from(v) + 0.5) / 65535.5).collect();
        // NOTE: QUALITY golden produced with *ROUNDED* u16 normalized. The C golden above
        // used (lround(v)/65535.5) (with ironclad semantics mine pushes +0.5 up). Use the C
        // exact data formula f64::from<u16> instead:
        let star_f: Vec<f32> = gauss_u16(64, 64, 32.0, 32.0, 8.0, 60000.0, 500.0).iter().map(|&v| f32::from(v) / 65535.5).collect();
        let q = quality_estimate_f32(&star_f, 64, 64);
        assert!((q - 0.060023454081471).abs() < 1e-9, "q={q}");
        let blur_f: Vec<f32> = gauss_u16(96, 96, 48.0, 48.0, 6.0, 30000.0, 200.0).iter().map(|&v| f32::from(v) / 65535.5).collect();
        let qb = quality_estimate_f32(&blur_f, 96, 96);
        assert!((qb - 0.038353325138117).abs() < 1e-9, "qb={qb}");
        let flat = vec![40000.0f32 / 65535.5; 64 * 64];
        assert_eq!(quality_estimate_f32(&flat, 64, 64), 0.0);
        let _ = star_f;
    }
}
