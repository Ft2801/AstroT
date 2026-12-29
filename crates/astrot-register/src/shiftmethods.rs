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

/// OpenCV `matchTemplate(CV_32F, TM_CCORR_NORMED)` of a pattern over an image, both of 8 bits: a row
/// of `im.W - tpl.W + 1` places for each of the `im.H - tpl.H + 1` rows.
///
/// The correlation and the energies are sums of whole numbers, exact in double precision whatever the
/// order: they are those of OpenCV's scalar `crossCorr`, the same on every machine.
fn match_template_ccorr_normed(img: &[u8], w: usize, h: usize, tpl: &[u8], tw: usize, th: usize) -> Vec<f64> {
    /// Up to this many samples the pattern is laid on each place in turn.
    const FEW: usize = 200;
    let (rw, rh) = (w + 1 - tw, h + 1 - th);
    let mut result = vec![0f64; rw * rh];
    let energy = |v: &u8| u64::from(*v) * u64::from(*v);
    let tpl_denum = (tpl.iter().map(energy).sum::<u64>() as f64).sqrt();
    let score = |num: f64, energy: u64| (num / (tpl_denum * (energy as f64).sqrt() + f64::EPSILON)).clamp(-1.0, 1.0);
    if tw * th <= FEW {
        crate::parx::chunks_mut_enum(&mut result[..], rw, |y, row_out| {
            for (x, out) in row_out.iter_mut().enumerate() {
                let (mut num, mut denum) = (0u64, 0u64);
                for (yy, line) in tpl.chunks_exact(tw).enumerate() {
                    let row = &img[(y + yy) * w + x..][..tw];
                    num += row.iter().zip(line).map(|(v, t)| u64::from(*v) * u64::from(*t)).sum::<u64>();
                    denum += row.iter().map(energy).sum::<u64>();
                }
                *out = score(num as f64, denum);
            }
        });
        return result;
    }
    // Larger ones are correlated through their spectra, a square of the image at a time and two squares
    // in each transform, one in each part of the complex samples. The sums are whole: rounding gives
    // them back exactly.
    let n = (2 * tw.max(th)).next_power_of_two().max(256);
    let mut pattern = vec![Complex::new(0.0, 0.0); n * n];
    for (row, line) in pattern.chunks_exact_mut(n).zip(tpl.chunks_exact(tw)) {
        row.iter_mut().zip(line).for_each(|(c, v)| c.re = f64::from(*v));
    }
    fft2(&mut pattern, n, n);
    let (sx, sy) = (n + 1 - tw, n + 1 - th);
    let squares: Vec<(usize, usize)> = (0..rh).step_by(sy).flat_map(|y| (0..rw).step_by(sx).map(move |x| (x, y))).collect();
    let mut data = vec![Complex::new(0.0, 0.0); n * n];
    let mut sums = vec![0u64; (n + 1) * (n + 1)];
    // The part of the image a row of a square lies on.
    let line = |(x0, y0): (usize, usize), y: usize| if y0 + y < h { &img[(y0 + y) * w + x0..][..n.min(w - x0)] } else { &[] };
    for pair in squares.chunks(2) {
        crate::parx::chunks_mut_enum(&mut data[..], n, |y, row| {
            row.fill(Complex::new(0.0, 0.0));
            row.iter_mut().zip(line(pair[0], y)).for_each(|(c, v)| c.re = f64::from(*v));
            if let Some(second) = pair.get(1) {
                row.iter_mut().zip(line(*second, y)).for_each(|(c, v)| c.im = f64::from(*v));
            }
        });
        fft2(&mut data, n, n);
        crate::parx::each_mut_zip(&mut data[..], &pattern[..], |c, t| *c = *c * t.conj());
        ifft2(&mut data, n, n);
        for (k, &(x0, y0)) in pair.iter().enumerate() {
            // The energy of the image above and before each sample of the square.
            for y in 0..n {
                let (above, below) = sums.split_at_mut((y + 1) * (n + 1));
                let above = &above[y * (n + 1)..];
                let from = line((x0, y0), y);
                let mut sum = 0u64;
                for x in 0..n {
                    sum += from.get(x).map_or(0, energy);
                    below[x + 1] = above[x + 1] + sum;
                }
            }
            let (data, sums) = (&data[..], &sums[..]);
            let (high, wide) = (sy.min(rh - y0), sx.min(rw - x0));
            crate::parx::chunks_mut_enum(&mut result[y0 * rw..(y0 + high) * rw], rw, |y, row| {
                let (top, bottom) = (&sums[y * (n + 1)..][..n + 1], &sums[(y + th) * (n + 1)..][..n + 1]);
                for (x, out) in row[x0..x0 + wide].iter_mut().enumerate() {
                    let c = data[y * n + x];
                    let num = if k == 0 { c.re } else { c.im };
                    *out = score(num.round().max(0.0) + 0.0, bottom[x + tw] + top[x] - top[x + tw] - bottom[x]);
                }
            });
        }
    }
    result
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
    let mut im = vec![0u8; cw * ch];
    crate::parx::chunks_mut_enum(&mut (im)[..], cw, |y, row_out| {
        if y >= ch {
            return;
        }
        let src = (y + off_y) * w + off_x;
        row_out.copy_from_slice(&img_u8[src..src + cw]);
    });
    let rw = cw + 1 - tw;
    let result = match_template_ccorr_normed(&im, cw, ch, tpl_u8, tw, th);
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
    /// The search through the spectra gives, bit for bit, the scores of the pattern laid on every place.
    #[test]
    fn the_scores_of_a_pattern_are_those_of_the_plain_sums() {
        let (w, h) = (531, 397);
        let mut seed = 11u32;
        let mut img: Vec<u8> = (0..w * h)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 24) as u8
            })
            .collect();
        img[..w * 90].fill(255);
        img[w * 100..w * 180].fill(0);
        for (tw, th) in [(7, 9), (15, 14), (64, 40), (33, 130), (531, 3), (300, 397), (531, 397)] {
            let tpl: Vec<u8> = (0..th).flat_map(|y| img[(h - th + y) * w + (w - tw) / 2..][..tw].to_vec()).collect();
            let got = match_template_ccorr_normed(&img, w, h, &tpl, tw, th);
            let (rw, rh) = (w + 1 - tw, h + 1 - th);
            assert_eq!(got.len(), rw * rh);
            let of = |v: u8| f64::from(v);
            let norm = tpl.iter().map(|t| of(*t) * of(*t)).sum::<f64>().sqrt();
            for (i, got) in got.iter().enumerate().step_by((rw * rh / 300).max(1)) {
                let (mut num, mut energy) = (0.0f64, 0.0f64);
                for (k, t) in tpl.iter().enumerate() {
                    let v = of(img[(i / rw + k / tw) * w + i % rw + k % tw]);
                    num += v * of(*t);
                    energy += v * v;
                }
                let want = (num / (norm * energy.sqrt() + f64::EPSILON)).clamp(-1.0, 1.0);
                assert_eq!(got.to_bits(), want.to_bits(), "{tw}x{th} {i}: {got} {want}");
            }
        }
    }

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
