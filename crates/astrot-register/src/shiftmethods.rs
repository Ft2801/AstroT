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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

use astrot_ops::fft::{Complex, fft2, ifft2};

/// the engine `KOMBAT_CORR_LIMIT`, registration/kombat.h.
pub const KOMBAT_CORR_LIMIT: f64 = 0.7;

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
/// `cur(x, y) == ref(x - dx, y - dy)` ideally. The engine's `shifty = shift / sqsize;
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

// ----------------------------------------------------------------- KOMBAT engine plumbing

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
}
