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
//
// This file reproduces the behaviour of OpenCV 4.12.0 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0:
// Laplacian ksize=1, matchTemplate (CCORR/CCOEFF _NORMED), cvtColor RGB2GRAY,
// Bayer bilinear demosaic, resize INTER_LINEAR/INTER_CUBIC/INTER_AREA on
// CV_32F/CV_16U, meanStdDev, minMaxLoc, moments, threshold, convertScaleAbs.
// Original copyright (C) 2000-2026 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

pub(crate) fn cv_round(v: f64) -> i32 {
    v.round_ties_even() as i32
}

/// `cvFloor(float)`.
pub(crate) fn cv_floor_f32(v: f32) -> i32 {
    let i = v as i32;
    i - i32::from(i as f32 > v)
}

/// RGB->GRAY constants of `color.simd_helpers.hpp`.
const RY15: i32 = 9798; // 0.299 * 32768 + .5
const GY15: i32 = 19235;
const BY15: i32 = 3735;
const GRAY_SHIFT: i32 = 15;

/// `CV_DESCALE(x, n)` = (x + (1<<(n-1))) >> n.
fn cv_descale(x: i64, n: i32) -> i64 {
    let delta = 1_i64 << (n - 1);
    (x + delta) >> n
}

/// `cvtColor(COLOR_RGB2GRAY)` on a CV_16U interleaved RGB image (RGB2Gray<ushort>
/// scalar path: descale of the products summed as unsigned, shift 15).
/// `swap_blue` picks the BGR coefficient order (blueIdx == 0).
pub fn rgb_to_gray_u16(src: &[u16], width: usize, height: usize, swap_blue: bool, dst: &mut [u16]) {
    assert!(src.len() >= width * height * 3 && dst.len() >= width * height);
    let (cb, cg, cr) = if swap_blue { (RY15, GY15, BY15) } else { (BY15, GY15, RY15) };
    crate::parx::each_mut_enum(&mut dst[..width * height], |i, dst_at| {
        let b = i32::from(src[i * 3]);
        let g = i32::from(src[i * 3 + 1]);
        let r = i32::from(src[i * 3 + 2]);
        let acc = (b as i64) * (cb as i64) + (g as i64) * (cg as i64) + (r as i64) * (cr as i64);
        (*dst_at) = cv_descale(acc, GRAY_SHIFT).clamp(0, 65535) as u16;
    });
}

/// The luminance (0.299 R + 0.587 G + 0.114 B) of the bilinear demosaic of a Bayer mosaic,
/// straight from the mosaic in one pass: at every site the two missing colours are the means of
/// the nearest sites of that colour (replicated borders). `pattern` names the colours of the
/// 2 x 2 cell at the origin (`RGGB`, `BGGR`, `GRBG`, `GBRG`). It is the bilinear demosaic followed
/// by `rgb_to_gray`, without the rounding of the intermediate colours: a fast analysis frame.
pub fn bayer_luma_bilinear_u16(src: &[u16], w: usize, h: usize, pattern: &str) -> Option<Vec<u16>> {
    let p = pattern.as_bytes();
    if p.len() != 4 || w < 2 || h < 2 || src.len() < w * h {
        return None;
    }
    let mut dst = vec![0u16; w * h];
    crate::parx::chunks_mut_enum(&mut dst[..], w, |y, row| bayer_luma_row(src, w, h, p, y, row));
    Some(dst)
}

/// The bilinear demosaic of a Bayer mosaic (the colours of [`bayer_luma_bilinear_u16`],
/// unrounded) on the rectangle `[x0, x0 + rw) x [y0, y0 + rh)` of the frame, written as channel
/// rows: row `y` of the rectangle holds its red, green and blue rows one after the other
/// (`out[(y * 3 + c) * rw + x]`). False when the pattern or the sizes do not fit.
#[allow(clippy::too_many_arguments)]
pub fn bayer_bilinear_rows_f32(
    src: &[u16],
    w: usize,
    h: usize,
    pattern: &str,
    x0: usize,
    y0: usize,
    rw: usize,
    rh: usize,
    out: &mut [f32],
) -> bool {
    let p = pattern.as_bytes();
    if p.len() != 4 || w < 2 || h < 2 || src.len() < w * h || x0 + rw > w || y0 + rh > h || out.len() < rw * rh * 3 {
        return false;
    }
    crate::parx::chunks_mut_enum(&mut out[..rw * rh * 3], rw * 3, |y, rows| bayer_rgb_rows(src, w, h, p, x0, y0 + y, rows));
    true
}

/// The bilinear colours of the site `x` of the row `r1` (rows `r0` above and `r2` below).
#[inline(always)]
fn bilinear_site(r0: &[u16], r1: &[u16], r2: &[u16], p: &[u8], y: usize, x: usize, w: usize) -> (f32, f32, f32) {
    let v = |r: &[u16], x: usize| f32::from(r[x]);
    let xm = x.saturating_sub(1);
    let xp = (x + 1).min(w - 1);
    let c = p[(y & 1) * 2 + (x & 1)];
    let centre = v(r1, x);
    let cross = 0.25 * (v(r0, x) + v(r2, x) + v(r1, xm) + v(r1, xp));
    let diag = 0.25 * (v(r0, xm) + v(r0, xp) + v(r2, xm) + v(r2, xp));
    let horiz = 0.5 * (v(r1, xm) + v(r1, xp));
    let vert = 0.5 * (v(r0, x) + v(r2, x));
    match c {
        b'R' => (centre, cross, diag),
        b'B' => (diag, cross, centre),
        // a green site: the colour of its row sits left and right of it
        _ => {
            if p[(y & 1) * 2 + ((x + 1) & 1)] == b'R' {
                (horiz, centre, vert)
            } else {
                (vert, centre, horiz)
            }
        }
    }
}

#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn bayer_rgb_rows(src: &[u16], w: usize, h: usize, p: &[u8], x0: usize, y: usize, rows: &mut [f32]) {
    let ym = y.saturating_sub(1);
    let yp = (y + 1).min(h - 1);
    let (r0, r1, r2) = (&src[ym * w..ym * w + w], &src[y * w..y * w + w], &src[yp * w..yp * w + w]);
    let rw = rows.len() / 3;
    let (red, rest) = rows.split_at_mut(rw);
    let (green, blue) = rest.split_at_mut(rw);
    for x in 0..rw {
        let (r, g, b) = bilinear_site(r0, r1, r2, p, y, x0 + x, w);
        red[x] = r;
        green[x] = g;
        blue[x] = b;
    }
}

#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn bayer_luma_row(src: &[u16], w: usize, h: usize, p: &[u8], y: usize, row: &mut [u16]) {
    let ym = y.saturating_sub(1);
    let yp = (y + 1).min(h - 1);
    let (r0, r1, r2) = (&src[ym * w..ym * w + w], &src[y * w..y * w + w], &src[yp * w..yp * w + w]);
    let luma = |r: f32, g: f32, b: f32| (0.299 * r + 0.587 * g + 0.114 * b + 0.5).clamp(0.0, 65535.0) as u16;
    // the first and last columns replicate their neighbours
    for x in [0, w - 1] {
        let (r, g, b) = bilinear_site(r0, r1, r2, p, y, x, w);
        row[x] = luma(r, g, b);
    }
    // inside the row the colour of a column depends only on its parity: one run of the same
    // formula per parity, with the operations of `bilinear_site` in the same order
    for par in 0..2 {
        let c = p[(y & 1) * 2 + par];
        let red_row = p[(y & 1) * 2 + (1 - par)] == b'R';
        let first = if par == 1 { 1 } else { 2 };
        let v = |r: &[u16], x: usize| f32::from(r[x]);
        let mut x = first;
        while x + 1 < w {
            let centre = v(r1, x);
            let (xm, xp) = (x - 1, x + 1);
            let (r, g, b) = match c {
                b'R' => {
                    (centre, 0.25 * (v(r0, x) + v(r2, x) + v(r1, xm) + v(r1, xp)), 0.25 * (v(r0, xm) + v(r0, xp) + v(r2, xm) + v(r2, xp)))
                }
                b'B' => {
                    (0.25 * (v(r0, xm) + v(r0, xp) + v(r2, xm) + v(r2, xp)), 0.25 * (v(r0, x) + v(r2, x) + v(r1, xm) + v(r1, xp)), centre)
                }
                _ => {
                    let (horiz, vert) = (0.5 * (v(r1, xm) + v(r1, xp)), 0.5 * (v(r0, x) + v(r2, x)));
                    if red_row { (horiz, centre, vert) } else { (vert, centre, horiz) }
                }
            };
            row[x] = luma(r, g, b);
            x += 2;
        }
    }
}

/// Bayer bilinear demosaic of `demosaicing.cpp` for a CV_16U mosaic
/// (`COLOR_BayerBG2BGR` and friends) - the plain (non-AA) path used on
/// `MPP_AVI_BAYER_*` hints and on `COLOR_Bayer*` conversion of the raw SER
/// raster for the analysis frames. Border pixels follow OpenCV: the frame
/// border keeps demosaiced values from the inner loops where computable,
/// with clipped neighbourhoods at the very edge. Output RGB (no blue swap).
///
/// Layout encoding is the CFA pattern at index (0..3) = positions
/// (0,0),(0,1),(1,0),(1,1): e.g. RGGB -> [0,2,2,1] with R=0,G=1,B=2 after the
/// blueIdx mapping below. Value order matches `cv::demosaicing` exactly for
/// the color planes; the last border column/row replicates like OpenCV's
/// `for (; x < width; ++x)` trailing block.
pub fn bayer_to_rgb_u16(src: &[u16], width: usize, height: usize, pattern: [usize; 4], dst: &mut [u16]) {
    // OpenCV Bayer2RGB16U walks rows in a (y-2,y-1,y,y+1,y+2) stair; the closed
    // form below reproduces the same bilinear averages at every inner pixel and
    // the replicated edge behaviour at the border ring.
    assert_eq!(src.len(), width * height);
    assert_eq!(dst.len(), width * height * 3);
    if width < 2 || height < 2 {
        // Degenerate: replicate the single sample to all channels.
        for i in 0..width * height {
            dst[i * 3] = src[i];
            dst[i * 3 + 1] = src[i];
            dst[i * 3 + 2] = src[i];
        }
        return;
    }
    let at = |x: isize, y: isize| -> i32 {
        let xi = x.clamp(0, width as isize - 1) as usize;
        let yi = y.clamp(0, height as isize - 1) as usize;
        i32::from(src[yi * width + xi])
    };
    crate::parx::chunks_mut_enum(dst, width * 3, |yu, drow| {
        let y = yu as isize;
        for x in 0..width as isize {
            // CFA role of this pixel.
            let role = pattern[((y & 1) * 2 + (x & 1)) as usize];
            // r,g,b
            let (r, g, b) = match role {
                // Red site: R = sample, G = x-mean of neighbours, B = diagonal mean.
                0 => {
                    let r = at(x, y);
                    let g = (at(x - 1, y) + at(x + 1, y) + at(x, y - 1) + at(x, y + 1) + 2) / 4;
                    let b = (at(x - 1, y - 1) + at(x + 1, y - 1) + at(x - 1, y + 1) + at(x + 1, y + 1) + 2) / 4;
                    (r, g, b)
                }
                // Blue site: mirrors red.
                2 => {
                    let b = at(x, y);
                    let g = (at(x - 1, y) + at(x + 1, y) + at(x, y - 1) + at(x, y + 1) + 2) / 4;
                    let r = (at(x - 1, y - 1) + at(x + 1, y - 1) + at(x - 1, y + 1) + at(x + 1, y + 1) + 2) / 4;
                    (r, g, b)
                }
                // Green sites: which side the red row/col sits on depends on the
                // neighbouring pattern cells.
                _ => {
                    let g = at(x, y);
                    // pattern[(y&1)*2 + ((x^1)&1)] tells if this G has R or B
                    // horizontally; the vertical neighbour is the other.
                    let horiz = pattern[((y & 1) * 2 + ((x + 1) & 1)) as usize];
                    if horiz == 0 {
                        let r = (at(x - 1, y) + at(x + 1, y) + 1) / 2;
                        let b = (at(x, y - 1) + at(x, y + 1) + 1) / 2;
                        (r, g, b)
                    } else {
                        let b = (at(x - 1, y) + at(x + 1, y) + 1) / 2;
                        let r = (at(x, y - 1) + at(x, y + 1) + 1) / 2;
                        (r, g, b)
                    }
                }
            };
            let d = x as usize * 3;
            drow[d] = r.clamp(0, 65535) as u16;
            drow[d + 1] = g.clamp(0, 65535) as u16;
            drow[d + 2] = b.clamp(0, 65535) as u16;
        }
    });
}

/// `cv::Laplacian(src(CV_16U), dst(CV_32F), ddepth=CV_32F, ksize=1, scale=1, delta=0,
/// borderType=BORDER_DEFAULT)`: the 3x3 kernel {0,1,0,1,-4,1,0,1,0} via filter2D
/// (BORDER_REFLECT_101), accumulated in f32 (the OpenCV 16U->32F path uses float
/// taps in `filter.simd.hpp` bit-exact arithmetic).
pub fn laplacian_1_u16_f32(src: &[u16], width: usize, height: usize, dst: &mut [f32]) {
    assert_eq!(src.len(), width * height);
    assert_eq!(dst.len(), width * height);
    // l + r + u + d - 4c of 16-bit samples is an integer below 2^19: i32 holds it, and so does
    // f32 exactly, so the integer sum is the same value the reference computes in f64. The
    // mirrored border (BORDER_REFLECT_101) concerns the first and last row and column only.
    if width < 3 || height < 3 {
        laplacian_1_u16_f32_reference(src, width, height, dst);
        return;
    }
    crate::parx::chunks_mut_enum(&mut dst[..], width, |y, row_out| {
        if y >= height {
            return;
        }
        let yu = if y > 0 { y - 1 } else { 1 };
        let yd = if y + 1 < height { y + 1 } else { height - 2 };
        let (row, up, down) = (&src[y * width..(y + 1) * width], &src[yu * width..(yu + 1) * width], &src[yd * width..(yd + 1) * width]);
        let px = |x: usize, l: usize, r: usize| -> f32 {
            (i32::from(row[l]) + i32::from(row[r]) + i32::from(up[x]) + i32::from(down[x]) - 4 * i32::from(row[x])) as f32
        };
        row_out[0] = px(0, 1, 1);
        row_out[width - 1] = px(width - 1, width - 2, width - 2);
        laplacian_row_inner(row, up, down, row_out);
    });
}

/// The inside of a row of [`laplacian_1_u16_f32`], compiled for the widest instruction set.
#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn laplacian_row_inner(row: &[u16], up: &[u16], down: &[u16], out: &mut [f32]) {
    let n = row.len();
    for x in 1..n - 1 {
        out[x] = (i32::from(row[x - 1]) + i32::from(row[x + 1]) + i32::from(up[x]) + i32::from(down[x]) - 4 * i32::from(row[x])) as f32;
    }
}

/// The reference form of [`laplacian_1_u16_f32`] (every sample through the border tests, the
/// sum in f64): the small frames, and the test that the fast form matches it.
fn laplacian_1_u16_f32_reference(src: &[u16], width: usize, height: usize, dst: &mut [f32]) {
    // OpenCV processes filter borders separately (RowFilter with BORDER_REFLECT_101
    // and ColumnFilter likewise). Scalar closed form:
    crate::parx::chunks_mut_enum(&mut (dst)[..], width, |y, row_out| {
        if y >= height {
            return;
        }
        for x in 0..width {
            let l = if x > 0 { f64::from(src[y * width + x - 1]) } else { f64::from(src[y * width + usize::from(width > 1)]) };
            let r = if x + 1 < width { f64::from(src[y * width + x + 1]) } else { f64::from(src[y * width + width.saturating_sub(2)]) };
            let u = if y > 0 { f64::from(src[(y - 1) * width + x]) } else { f64::from(src[usize::from(height > 1) * width + x]) };
            let d = if y + 1 < height { f64::from(src[(y + 1) * width + x]) } else { f64::from(src[height.saturating_sub(2) * width + x]) };
            let c = f64::from(src[y * width + x]);
            row_out[x] = (l + r + u + d - 4.0 * c) as f32;
        }
    });
}

/// `convertScaleAbs(src, dst, alpha, 0)`: CV_8U result; absolute value, scaled,
/// cvRound, saturated.
pub fn convert_scale_abs_f32_u8(src: &[f32], dst: &mut [u8], alpha: f32) {
    assert_eq!(src.len(), dst.len());
    let a = f64::from(alpha);
    for (s, d) in src.iter().zip(dst.iter_mut()) {
        let v = (f64::from(*s) * a).abs();
        *d = cv_round(v).clamp(0, 255) as u8;
    }
}

/// `cv::meanStdDev` on CV_8U / CV_16U / CV_32F - sums in double, population stddev.
pub fn mean_std_dev<T: MeanStdSample>(data: &[T]) -> (f64, f64) {
    if data.is_empty() {
        return (0.0, 0.0);
    }
    let n = data.len() as f64;
    let mut sum = 0.0f64;
    let mut sq = 0.0f64;
    for v in data {
        let x = (*v).to_f64();
        sum += x;
        sq += x * x;
    }
    let mean = sum / n;
    let var = (sq - sum * mean) / n;
    (mean, if var > 0.0 { var.sqrt() } else { 0.0 })
}

pub trait MeanStdSample: Copy {
    fn to_f64(self) -> f64;
}
impl MeanStdSample for f32 {
    fn to_f64(self) -> f64 {
        f64::from(self)
    }
}
impl MeanStdSample for u8 {
    fn to_f64(self) -> f64 {
        f64::from(self)
    }
}
impl MeanStdSample for u16 {
    fn to_f64(self) -> f64 {
        f64::from(self)
    }
}
impl MeanStdSample for i32 {
    fn to_f64(self) -> f64 {
        f64::from(self)
    }
}

/// `cv::minMaxLoc` returning (min, max, minIndex, maxIndex) - first-hit tiebreak.
pub fn min_max_loc<T: Copy + PartialOrd + IntoMinMax>(data: &[T]) -> (T, T, usize, usize) {
    let mut mn = data[0];
    let mut mx = data[0];
    let mut imn = 0usize;
    let mut imx = 0usize;
    for (i, &v) in data.iter().enumerate() {
        if v.less_than(mn) {
            mn = v;
            imn = i;
        }
        if v.greater_than(mx) {
            mx = v;
            imx = i;
        }
    }
    (mn, mx, imn, imx)
}

pub trait IntoMinMax: Copy {
    fn less_than(self, o: Self) -> bool;
    fn greater_than(self, o: Self) -> bool;
}
impl IntoMinMax for f32 {
    fn less_than(self, o: Self) -> bool {
        self < o
    }
    fn greater_than(self, o: Self) -> bool {
        self > o
    }
}
impl IntoMinMax for f64 {
    fn less_than(self, o: Self) -> bool {
        self < o
    }
    fn greater_than(self, o: Self) -> bool {
        self > o
    }
}
impl IntoMinMax for u16 {
    fn less_than(self, o: Self) -> bool {
        self < o
    }
    fn greater_than(self, o: Self) -> bool {
        self > o
    }
}
impl IntoMinMax for u8 {
    fn less_than(self, o: Self) -> bool {
        self < o
    }
    fn greater_than(self, o: Self) -> bool {
        self > o
    }
}
impl IntoMinMax for i32 {
    fn less_than(self, o: Self) -> bool {
        self < o
    }
    fn greater_than(self, o: Self) -> bool {
        self > o
    }
}

/// Normalized cross-correlation `matchTemplate(img, templ, result, TM_CCORR_NORMED)`
/// on CV_32F images: corr = sum(I*T) / sqrt(sum(I^2) * sum(T^2)), accumulated in double
/// (the spatial crossCorr path; OpenCV's DFT path rounds at ~1e-6 rel - allowed
/// tolerance, since it only shifts the argmax at ties of identical patches which
/// exactly-rounding can't resolve anyway).
// compiled for the widest instruction set of the processor (same results on every one)
#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
pub fn match_template_ccorr_normed_f32(img: &[f32], w: usize, h: usize, tpl: &[f32], tw: usize, th: usize) -> Vec<f32> {
    let rw = w + 1 - tw;
    let rh = h + 1 - th;
    // the FFT only pays where the direct sums (vectorised, on every core) would be very long
    if tw * th * rw * rh > 1 << 26 {
        return crate::phasecorr::match_template_ccorr_normed(img, w, h, tpl, tw, th);
    }
    let mut result = vec![0f32; rw * rh];
    let mut tpl_denum = 0f64;
    for &t in tpl {
        tpl_denum += f64::from(t) * f64::from(t);
    }
    tpl_denum = tpl_denum.sqrt();
    if rw * rh > 16 {
        let sw = w + 1;
        let mut sat2 = vec![0f64; sw * (h + 1)];
        for y in 0..h {
            let mut run2 = 0f64;
            let row = &img[y * w..(y + 1) * w];
            for x in 0..w {
                let v = f64::from(row[x]);
                run2 += v * v;
                sat2[(y + 1) * sw + x + 1] = sat2[y * sw + x + 1] + run2;
            }
        }
        let eval = |y: usize, x: usize| -> f32 {
            let mut num = 0f64;
            for yy in 0..th {
                let srow = &img[(y + yy) * w + x..(y + yy) * w + x + tw];
                num += f64::from(dot_lanes(srow, &tpl[yy * tw..(yy + 1) * tw]));
            }
            let isq = (sat2[(y + th) * sw + x + tw] - sat2[y * sw + x + tw] - sat2[(y + th) * sw + x] + sat2[y * sw + x]).max(0.0);
            let r = (num / (tpl_denum * isq.sqrt())) as f32;
            if r.is_finite() { r.clamp(-1.0, 1.0) } else { 0.0 }
        };
        fill_positions(&mut result, rw, tw * th, eval);
        return result;
    }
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
            let mut r = (num / (tpl_denum * denum.sqrt())) as f32;
            if !r.is_finite() {
                r = 0.0;
            }
            row_out[x] = r.clamp(-1.0, 1.0);
        }
    });
    result
}

/// Zero-mean variant `TM_CCOEFF_NORMED`: template and patch are mean-subtracted
/// (means computed on the templ image itself and on the summed-area-table patch
/// as OpenCV does; all in double). Uses 2D FFT when template & search exceed small patch sizes.
#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
pub fn match_template_ccoeff_normed_f32(img: &[f32], w: usize, h: usize, tpl: &[f32], tw: usize, th: usize) -> Vec<f32> {
    let rw = w + 1 - tw;
    let rh = h + 1 - th;
    // the FFT only pays where the direct sums (vectorised, on every core) would be very long
    if tw * th * rw * rh > 1 << 26 {
        return crate::phasecorr::match_template_ccoeff_normed(img, w, h, tpl, tw, th).0;
    }
    let mut result = vec![0f32; rw * rh];
    let n = (tw * th) as f64;

    // Precompute summed-area of img and img^2 (double, inclusive).
    let sw = w + 1;
    let sh = h + 1;
    let mut sat = vec![0f64; sw * sh];
    let mut sat2 = vec![0f64; sw * sh];
    crate::parx::simd(|| {
        for y in 0..h {
            let mut run = 0f64;
            let mut run2 = 0f64;
            for x in 0..w {
                let v = f64::from(img[y * w + x]);
                run += v;
                run2 += v * v;
                let up = sat[y * sw + x + 1];
                let up2 = sat2[y * sw + x + 1];
                sat[(y + 1) * sw + x + 1] = up + run;
                sat2[(y + 1) * sw + x + 1] = up2 + run2;
            }
        }
    });

    let mut tmean = 0f64;
    for &t in tpl {
        tmean += f64::from(t);
    }
    tmean /= n;
    let mut tnorm = 0f64;
    for &t in tpl {
        let d = f64::from(t) - tmean;
        tnorm += d * d;
    }
    tnorm = tnorm.sqrt();

    let eval = |y: usize, x: usize| -> f32 {
        let isum = sat[(y + th) * sw + x + tw] - sat[y * sw + x + tw] - sat[(y + th) * sw + x] + sat[y * sw + x];
        let isq = sat2[(y + th) * sw + x + tw] - sat2[y * sw + x + tw] - sat2[(y + th) * sw + x] + sat2[y * sw + x];
        let imean = isum / n;
        let numerat2 = isq - isum * imean; // sum I^2 - n*mean^2
        let mut cross = 0f64;
        for yy in 0..th {
            let srow = &img[(y + yy) * w + x..(y + yy) * w + x + tw];
            cross += f64::from(dot_lanes(srow, &tpl[yy * tw..(yy + 1) * tw]));
        }
        let num = cross - imean * tmean * n;
        let inorm = if numerat2 > 0.0 { numerat2.sqrt() } else { 0.0 };
        let r = (num / (tnorm * inorm)) as f32;
        if r.is_finite() { r.clamp(-1.0, 1.0) } else { 0.0 }
    };
    fill_positions(&mut result, rw, tw * th, eval);
    result
}

/// The dot product of two rows in eight independent lanes (vectorised; the order of the sums is
/// the lanes', not the sequential one, so the last bits differ from a plain loop).
#[multiversion::multiversion(targets("x86_64+avx2+fma", "x86_64+sse4.1", "aarch64+neon"))]
fn dot_lanes(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    let mut acc = [0f32; 8];
    let ((ca, ra), (cb, rb)) = (a[..n].as_chunks::<8>(), b[..n].as_chunks::<8>());
    for (x, y) in ca.iter().zip(cb) {
        for l in 0..8 {
            acc[l] += x[l] * y[l];
        }
    }
    let mut tail = 0f32;
    for (x, y) in ra.iter().zip(rb) {
        tail += x * y;
    }
    ((acc[0] + acc[4]) + (acc[1] + acc[5])) + ((acc[2] + acc[6]) + (acc[3] + acc[7])) + tail
}

/// Every position of a correlation surface of width `rw`: on all the cores when the work (the
/// positions times the `taps` products of each) is large enough to pay for it, else in place.
fn fill_positions(result: &mut [f32], rw: usize, taps: usize, eval: impl Fn(usize, usize) -> f32 + Sync) {
    use rayon::prelude::*;
    if result.len() * taps >= 1 << 18 && result.len() > 1 {
        result.par_iter_mut().enumerate().for_each(|(i, o)| *o = eval(i / rw, i % rw));
    } else {
        for (i, o) in result.iter_mut().enumerate() {
            *o = eval(i / rw, i % rw);
        }
    }
}

/// `cv::resize` INTER_LINEAR on CV_32F, single channel, with an explicit output
/// size. Coefficients are computed in float, kept float (OpenCV 32F path), two-tap
/// row then column pass, clamped source rows/columns.
pub fn resize_linear_f32(src: &[f32], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f32> {
    resize_f32_generic(src, sw, sh, dw, dh, false)
}

/// INTER_CUBIC (bicubic, A=-0.75) on CV_32F, 4-tap.
pub fn resize_cubic_f32(src: &[f32], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f32> {
    resize_f32_generic(src, sw, sh, dw, dh, true)
}

/// INTER_AREA on CV_32F for downscale: exact pixel-area averaging (`cv::resize`
/// `INTER_AREA` semantics). Used by `mpp_frame_has_disc` to bin to 256 px on the
/// long side. Each destination pixel is the area-weighted mean of the source
/// pixels its footprint covers.
pub fn resize_area_f32(src: &[f32], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<f32> {
    let mut dst = vec![0f32; dw * dh];
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return dst;
    }
    let scale_x = sw as f64 / dw as f64;
    let scale_y = sh as f64 / dh as f64;
    crate::parx::chunks_mut_enum(&mut dst, dw, |dy, drow| {
        let y_from = dy as f64 * scale_y;
        let y_to = (((dy + 1) as f64) * scale_y).min(sh as f64);
        let sy_lo = y_from.floor() as usize;
        let sy_hi = (y_to.ceil() as usize).min(sh).max(sy_lo + 1);
        for dx in 0..dw {
            let x_from = dx as f64 * scale_x;
            let x_to = (((dx + 1) as f64) * scale_x).min(sw as f64);
            let sx_lo = x_from.floor() as usize;
            let sx_hi = (x_to.ceil() as usize).min(sw).max(sx_lo + 1);
            let mut acc = 0f64;
            let mut area = 0f64;
            for sy in sy_lo..sy_hi {
                let wy = ((sy + 1) as f64).min(y_to) - (sy as f64).max(y_from);
                if wy <= 0.0 {
                    continue;
                }
                for sx in sx_lo..sx_hi {
                    let wx = ((sx + 1) as f64).min(x_to) - (sx as f64).max(x_from);
                    if wx <= 0.0 {
                        continue;
                    }
                    acc += f64::from(src[sy * sw + sx]) * wx * wy;
                    area += wx * wy;
                }
            }
            drow[dx] = if area > 0.0 { (acc / area) as f32 } else { 0.0 };
        }
    });
    dst
}

// OpenCV interpolateCubic: Catmull-Rom spline with A = -0.75 over 4 taps at
// (sx - 1, sx, sx + 1, sx + 2) for fractional offset `x in [0, 1]`.
fn resize_cubic_coeffs(x: f32) -> [f32; 4] {
    const A: f32 = -0.75;
    let c0 = ((A * (x + 1.0) - 5.0 * A) * (x + 1.0) + 8.0 * A) * (x + 1.0) - 4.0 * A;
    let c1 = ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0;
    let c2 = ((A + 2.0) * (1.0 - x) - (A + 3.0)) * (1.0 - x) * (1.0 - x) + 1.0;
    let c3 = 1.0 - c0 - c1 - c2;
    [c0, c1, c2, c3]
}

/// The source samples and weights of every destination position along one axis of
/// `cv::resize` (INTER_LINEAR: 2 taps, INTER_CUBIC: 4), from `ssz` samples to `dsz`.
#[derive(Debug, Clone)]
pub struct ResizeTaps {
    /// The source samples of each destination position (the first `k` are used).
    pub idx: Vec<[usize; 4]>,
    /// The `k` weights of each destination position.
    pub alpha: Vec<f32>,
    /// 2 (linear) or 4 (cubic).
    pub k: usize,
}

impl ResizeTaps {
    pub fn new(ssz: usize, dsz: usize, cubic: bool) -> Self {
        let ksize = if cubic { 4 } else { 2 };
        let scale = ssz as f64 / dsz.max(1) as f64;
        let mut idx = vec![[0usize; 4]; dsz];
        let mut alpha = vec![0f32; dsz * ksize];
        let m = ssz.max(1) as i32;
        for dx in 0..dsz {
            let mut fx = ((dx as f64 + 0.5) * scale - 0.5) as f32;
            let sx = cv_floor_f32(fx);
            fx = (fx - sx as f32).clamp(0.0, 1.0);
            if cubic {
                idx[dx] = [
                    (sx - 1).clamp(0, m - 1) as usize,
                    sx.clamp(0, m - 1) as usize,
                    (sx + 1).clamp(0, m - 1) as usize,
                    (sx + 2).clamp(0, m - 1) as usize,
                ];
                let c = resize_cubic_coeffs(fx);
                alpha[dx * 4..dx * 4 + 4].copy_from_slice(&c);
            } else {
                idx[dx] = [sx.clamp(0, m - 1) as usize, (sx + 1).clamp(0, m - 1) as usize, 0, 0];
                alpha[dx * 2] = 1.0 - fx;
                alpha[dx * 2 + 1] = fx;
            }
        }
        Self { idx, alpha, k: ksize }
    }
}

/// The rectangle `x0..x1` x `y0..y1` of [`resize_linear_f32`] / [`resize_cubic_f32`] (the taps
/// `xt`, `yt` say which) written row by row into `out`, on the calling thread: every sample
/// takes the value the whole resize gives it. `tmp` is a scratch buffer kept between calls.
#[allow(clippy::too_many_arguments)]
pub fn resize_rect_f32(
    src: &[f32],
    sw: usize,
    sh: usize,
    xt: &ResizeTaps,
    yt: &ResizeTaps,
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
    tmp: &mut Vec<f32>,
    out: &mut [f32],
) {
    let rw = x1 - x0;
    tmp.clear();
    tmp.resize(rw * sh, 0.0);
    for y in 0..sh {
        let srow = &src[y * sw..(y + 1) * sw];
        let trow = &mut tmp[y * rw..(y + 1) * rw];
        for (o, dx) in (x0..x1).enumerate() {
            let ix = xt.idx[dx];
            trow[o] = if xt.k == 4 {
                let a = &xt.alpha[dx * 4..dx * 4 + 4];
                srow[ix[0]] * a[0] + srow[ix[1]] * a[1] + srow[ix[2]] * a[2] + srow[ix[3]] * a[3]
            } else {
                let a = &xt.alpha[dx * 2..dx * 2 + 2];
                srow[ix[0]] * a[0] + srow[ix[1]] * a[1]
            };
        }
    }
    for (r, dy) in (y0..y1).enumerate() {
        let iy = yt.idx[dy];
        let drow = &mut out[r * rw..(r + 1) * rw];
        if yt.k == 4 {
            let a = &yt.alpha[dy * 4..dy * 4 + 4];
            let (r0, r1, r2, r3) = (
                &tmp[iy[0] * rw..(iy[0] + 1) * rw],
                &tmp[iy[1] * rw..(iy[1] + 1) * rw],
                &tmp[iy[2] * rw..(iy[2] + 1) * rw],
                &tmp[iy[3] * rw..(iy[3] + 1) * rw],
            );
            for x in 0..rw {
                drow[x] = r0[x] * a[0] + r1[x] * a[1] + r2[x] * a[2] + r3[x] * a[3];
            }
        } else {
            let a = &yt.alpha[dy * 2..dy * 2 + 2];
            let (r0, r1) = (&tmp[iy[0] * rw..(iy[0] + 1) * rw], &tmp[iy[1] * rw..(iy[1] + 1) * rw]);
            for x in 0..rw {
                drow[x] = r0[x] * a[0] + r1[x] * a[1];
            }
        }
    }
}

fn resize_f32_generic(src: &[f32], sw: usize, sh: usize, dw: usize, dh: usize, cubic: bool) -> Vec<f32> {
    let mut dst = vec![0f32; dw * dh];
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return dst;
    }
    let (xt, yt) = (ResizeTaps::new(sw, dw, cubic), ResizeTaps::new(sh, dh, cubic));
    let (xidx, xalpha) = (&xt.idx, &xt.alpha);
    let (yidx, yalpha) = (&yt.idx, &yt.alpha);

    // Separable two-pass: rows first then columns (OpenCV order).
    let mut tmp = vec![0f32; dw * sh];
    crate::parx::chunks_mut_enum(&mut tmp[..], dw, |y, trow| {
        if y >= sh {
            return;
        }
        let srow = &src[y * sw..(y + 1) * sw];
        if cubic {
            for dx in 0..dw {
                let ix = xidx[dx];
                let a = &xalpha[dx * 4..dx * 4 + 4];
                trow[dx] = srow[ix[0]] * a[0] + srow[ix[1]] * a[1] + srow[ix[2]] * a[2] + srow[ix[3]] * a[3];
            }
        } else {
            for dx in 0..dw {
                let ix = xidx[dx];
                let a = &xalpha[dx * 2..dx * 2 + 2];
                trow[dx] = srow[ix[0]] * a[0] + srow[ix[1]] * a[1];
            }
        }
    });
    crate::parx::chunks_mut_enum(&mut dst[..], dw, |dy, drow| {
        if dy >= dh {
            return;
        }
        let iy = yidx[dy];
        if cubic {
            let a = &yalpha[dy * 4..dy * 4 + 4];
            let (r0, r1, r2, r3) = (
                &tmp[iy[0] * dw..(iy[0] + 1) * dw],
                &tmp[iy[1] * dw..(iy[1] + 1) * dw],
                &tmp[iy[2] * dw..(iy[2] + 1) * dw],
                &tmp[iy[3] * dw..(iy[3] + 1) * dw],
            );
            for x in 0..dw {
                drow[x] = r0[x] * a[0] + r1[x] * a[1] + r2[x] * a[2] + r3[x] * a[3];
            }
        } else {
            let a = &yalpha[dy * 2..dy * 2 + 2];
            let (r0, r1) = (&tmp[iy[0] * dw..(iy[0] + 1) * dw], &tmp[iy[1] * dw..(iy[1] + 1) * dw]);
            for x in 0..dw {
                drow[x] = r0[x] * a[0] + r1[x] * a[1];
            }
        }
    });
    dst
}

/// `cv::threshold(src, 0, 255, THRESH_BINARY | THRESH_OTSU)` of 8-bit samples: the level of
/// `getThreshVal_Otsu_8u` (the largest between-class variance over the histogram, the first
/// level on ties) and the binary image, 255 above it.
pub fn threshold_otsu_u8(src: &[u8]) -> (u8, Vec<u8>) {
    let mut hist = [0u64; 256];
    for &v in src {
        hist[v as usize] += 1;
    }
    let scale = 1.0 / src.len().max(1) as f64;
    let mut mu = 0.0f64;
    for (i, &h) in hist.iter().enumerate() {
        mu += i as f64 * h as f64;
    }
    mu *= scale;
    let (mut mu1, mut q1) = (0.0f64, 0.0f64);
    let (mut max_sigma, mut max_val) = (0.0f64, 0usize);
    for (i, &h) in hist.iter().enumerate() {
        let p_i = h as f64 * scale;
        mu1 *= q1;
        q1 += p_i;
        let q2 = 1.0 - q1;
        let eps = f64::from(f32::EPSILON);
        if q1.min(q2) < eps || q1.max(q2) > 1.0 - eps {
            continue;
        }
        mu1 = (mu1 + i as f64 * p_i) / q1;
        let mu2 = (mu - q1 * mu1) / q2;
        let sigma = q1 * q2 * (mu1 - mu2) * (mu1 - mu2);
        if sigma > max_sigma {
            max_sigma = sigma;
            max_val = i;
        }
    }
    let t = max_val as u8;
    (t, src.iter().map(|&v| if v > t { 255 } else { 0 }).collect())
}

/// One component of [`connected_components_stats_8`]: pixel count, bounding box and centroid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Component {
    pub area: usize,
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
    pub cx: f64,
    pub cy: f64,
}

/// `cv::connectedComponentsWithStats(mask, 8)` without the background: the components in the
/// order of the labels of OpenCV, the raster order of the 2x2 block where each one first appears
/// (the block scan of the default 8-connected algorithm). The centroids are the mean of the
/// pixel coordinates in double precision.
pub fn connected_components_stats_8(mask: &[bool], width: usize, height: usize) -> Vec<Component> {
    connected_components_labels_8(mask, width, height).1
}

/// [`connected_components_stats_8`] with the label image of OpenCV: 0 for the background, `k + 1`
/// for the pixels of the `k`-th component returned.
pub fn connected_components_labels_8(mask: &[bool], width: usize, height: usize) -> (Vec<usize>, Vec<Component>) {
    let n = width * height;
    let mut label = vec![usize::MAX; n];
    let mut comps: Vec<(usize, Component, f64, f64)> = Vec::new();
    let mut stack = Vec::new();
    let bw = width.div_ceil(2);
    for start in 0..n {
        if !mask[start] || label[start] != usize::MAX {
            continue;
        }
        let id = comps.len();
        label[start] = id;
        stack.push(start);
        let (mut area, mut sx, mut sy) = (0usize, 0.0f64, 0.0f64);
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
        let mut first_block = usize::MAX;
        while let Some(p) = stack.pop() {
            let (x, y) = (p % width, p / width);
            area += 1;
            sx += x as f64;
            sy += y as f64;
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
            first_block = first_block.min((y / 2) * bw + x / 2);
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                    if nx < 0 || ny < 0 || nx >= width as i64 || ny >= height as i64 {
                        continue;
                    }
                    let q = ny as usize * width + nx as usize;
                    if mask[q] && label[q] == usize::MAX {
                        label[q] = id;
                        stack.push(q);
                    }
                }
            }
        }
        let c = Component { area, left: x0, top: y0, width: x1 + 1 - x0, height: y1 + 1 - y0, cx: 0.0, cy: 0.0 };
        comps.push((first_block, c, sx, sy));
    }
    // The components carry the id of their flood fill; the labels of OpenCV follow the block order.
    let mut order: Vec<usize> = (0..comps.len()).collect();
    order.sort_by_key(|&i| comps[i].0);
    let mut rank = vec![0usize; comps.len()];
    for (r, &i) in order.iter().enumerate() {
        rank[i] = r + 1;
    }
    let labels: Vec<usize> = crate::parx::map_collect(&label, |&l| if l == usize::MAX { 0 } else { rank[l] });
    let out = order
        .into_iter()
        .map(|i| {
            let (_, mut c, sx, sy) = comps[i];
            c.cx = sx / c.area as f64;
            c.cy = sy / c.area as f64;
            c
        })
        .collect();
    (labels, out)
}

/// `cv::circle(img, center, radius, value, FILLED)` of OpenCV (`Circle` of drawing.cpp, LINE_8, no
/// shift): the midpoint rasterisation the reference fills its circles with, clipped to the
/// `w` x `h` mask. It is not the exact disc `dx^2 + dy^2 <= r^2`.
pub fn fill_circle(mask: &mut [u8], w: usize, h: usize, cx: i64, cy: i64, radius: i64, value: u8) {
    let (wi, hi) = (w as i64, h as i64);
    if radius < 0 || mask.len() < w * h {
        return;
    }
    let mut hline = |y: i64, x1: i64, x2: i64| {
        if (0..hi).contains(&y) && x1 <= x2 {
            let (a, b) = (x1.max(0), x2.min(wi - 1));
            if a <= b {
                let row = y as usize * w;
                mask[row + a as usize..=row + b as usize].fill(value);
            }
        }
    };
    let (mut err, mut dx, mut dy, mut plus, mut minus) = (0i64, radius, 0i64, 1i64, (radius << 1) - 1);
    let inside = cx >= radius && cx < wi - radius && cy >= radius && cy < hi - radius;
    while dx >= dy {
        let (y11, y12, y21, y22) = (cy - dy, cy + dy, cy - dx, cy + dx);
        let (mut x11, mut x12, mut x21, mut x22) = (cx - dx, cx + dx, cx - dy, cx + dy);
        if inside {
            hline(y11, x11, x12);
            hline(y12, x11, x12);
            hline(y21, x21, x22);
            hline(y22, x21, x22);
        } else if x11 < wi && x12 >= 0 && y21 < hi && y22 >= 0 {
            x11 = x11.max(0);
            x12 = x12.min(wi - 1);
            if (0..hi).contains(&y11) {
                hline(y11, x11, x12);
            }
            if (0..hi).contains(&y12) {
                hline(y12, x11, x12);
            }
            if x21 < wi && x22 >= 0 {
                x21 = x21.max(0);
                x22 = x22.min(wi - 1);
                if (0..hi).contains(&y21) {
                    hline(y21, x21, x22);
                }
                if (0..hi).contains(&y22) {
                    hline(y22, x21, x22);
                }
            }
        }
        dy += 1;
        err += plus;
        plus += 2;
        let m = i64::from(err <= 0) - 1;
        err -= minus & m;
        dx += m;
        minus -= m & 2;
    }
}

/// Multi-channel variants of [`resize_linear_f32`] / [`resize_cubic_f32`]:
/// channel-interleaved `src` scaled per-channel through the f32 path.
pub fn resize_linear_channels_f32(src: &[f32], sw: usize, sh: usize, channels: usize, dw: usize, dh: usize) -> Vec<f32> {
    if channels == 1 {
        return resize_linear_f32(src, sw, sh, dw, dh);
    }
    let mut planes: Vec<Vec<f32>> = (0..channels).map(|_| Vec::with_capacity(sw * sh)).collect();
    for (i, &v) in src.iter().enumerate() {
        planes[i % channels].push(v);
    }
    let mut dst_planes: Vec<Vec<f32>> = Vec::new();
    for p in &planes {
        dst_planes.push(resize_linear_f32(p, sw, sh, dw, dh));
    }
    let mut dst = vec![0f32; dw * dh * channels];
    for i in 0..dw * dh {
        for c in 0..channels {
            dst[i * channels + c] = dst_planes[c][i];
        }
    }
    dst
}

/// Cubic variant of [`resize_linear_channels_f32`].
pub fn resize_cubic_channels_f32(src: &[f32], sw: usize, sh: usize, channels: usize, dw: usize, dh: usize) -> Vec<f32> {
    if channels == 1 {
        return resize_cubic_f32(src, sw, sh, dw, dh);
    }
    let mut planes: Vec<Vec<f32>> = (0..channels).map(|_| Vec::with_capacity(sw * sh)).collect();
    for (i, &v) in src.iter().enumerate() {
        planes[i % channels].push(v);
    }
    let mut dst_planes: Vec<Vec<f32>> = Vec::new();
    for p in &planes {
        dst_planes.push(resize_cubic_f32(p, sw, sh, dw, dh));
    }
    let mut dst = vec![0f32; dw * dh * channels];
    for i in 0..dw * dh {
        for c in 0..channels {
            dst[i * channels + c] = dst_planes[c][i];
        }
    }
    dst
}

/// `cv::Sobel(CV_32F, dx, dy, ksize=3, scale=1/8)` on a single-channel f32
/// plane, `BORDER_DEFAULT` (REFLECT_101). Returns (gx, gy); the kernels are
/// the separable Sobel 3x3 pair OpenCV generates for scale = 1/8.
pub fn sobel_3x3_xy_32f(src: &[f32], width: usize, height: usize) -> (Vec<f32>, Vec<f32>) {
    let mirror = |p: i64, len: usize| -> usize {
        let li = len as i64;
        // One sample has no neighbour to mirror.
        if li <= 1 {
            return 0;
        }
        let mut q = p;
        while q < 0 || q >= li {
            if q < 0 {
                q = -q;
            } else {
                q = 2 * li - 2 - q;
            }
        }
        q as usize
    };
    let mut gx = vec![0f32; width * height];
    let mut gy = vec![0f32; width * height];
    crate::parx::chunks_mut_enum2(&mut gx[..], &mut gy[..], width, |y, gx_row, gy_row| {
        for (x, (gx_at, gy_at)) in gx_row.iter_mut().zip(gy_row.iter_mut()).enumerate() {
            let mut acc_x = 0f32;
            let mut acc_y = 0f32;
            for j in 0..3usize {
                let yy = mirror(y as i64 + j as i64 - 1, height);
                let kyv = [1.0f32, 2.0, 1.0][j];
                let kdv = [-1.0f32, 0.0, 1.0][j];
                for i in 0..3usize {
                    let xx = mirror(x as i64 + i as i64 - 1, width);
                    let kxv = [1.0f32, 2.0, 1.0][i];
                    let kdv_h = [-1.0f32, 0.0, 1.0][i];
                    let v = src[yy * width + xx];
                    acc_x += v * kdv_h * kyv;
                    acc_y += v * kxv * kdv;
                }
            }
            *gx_at = acc_x * 0.125;
            *gy_at = acc_y * 0.125;
        }
    });
    (gx, gy)
}

// ---------------------------------------------------------------------------
// `cv::cvtColor(src, rgb, COLOR_BayerXX2RGB)` - bilinear demosaicing (16U).
// Scalar port of demosaicing.cpp Bayer2RGB_Invoker: the OpenCV SIMD path only
// covers 8-bit; the u16 path is this scalar code exactly.

/// Bayer pattern of the 2x2 top-left tile, named by (row0col0, row0col1 colours
/// of the RG/GB-style reading). Values follow the engine's `bayer_pattern_to_cv_code`
/// (the exact scalar loop of OpenCV demosaicing.cpp Bayer2RGB_Invoker, which
/// the ocv `bayer_to_rgb_u16` helper only approximates at the border ring).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BayerCode {
    /// R G / G B mosaic (the engine BAYER_FILTER_RGGB, cv::COLOR_BayerBG2RGB).
    Rggb,
    /// B G / G R mosaic (cv::COLOR_BayerRG2RGB).
    Bggr,
    /// cv::COLOR_BayerGB2RGB.
    Gbrg,
    /// cv::COLOR_BayerGR2RGB.
    Grbg,
}

impl BayerCode {
    fn params(self) -> (i32, bool) {
        // (blue, start_with_green) as resolved by Bayer2RGB_ for the RGB codes.
        match self {
            BayerCode::Rggb => (1, false),
            BayerCode::Bggr => (-1, false),
            // cvtColor: `blue = -1` for the BG and GB codes, negated for the RGB outputs, and
            // `start_with_green` for GB and GR; GRBG is COLOR_BayerGB2RGB, GBRG COLOR_BayerGR2RGB
            // (checked against cv2 on mosaics of known colours)
            BayerCode::Grbg => (1, true),
            BayerCode::Gbrg => (-1, true),
        }
    }
}

/// `Bayer2RGB_<ushort>` - interleaved u16 RGB out (`w*h*3`).
pub fn mpp_bayer_to_rgb_u16(src: &[u16], w: usize, h: usize, code: BayerCode) -> Vec<u16> {
    assert!(src.len() >= w * h);
    let mut dst = vec![0u16; w * h * 3];
    if w == 0 || h == 0 {
        return dst;
    }
    let (blue0, swg0) = code.params();
    if h <= 2 {
        // First and last rows stay zero; the invoker body never runs.
        return dst;
    }
    let sw = w;
    let sh = h - 2;
    let dcn = 3usize;
    let mut blue = blue0;
    let mut swg = swg0;
    for i in 0..sh {
        // source rows i (above centre), i+1 (centre), i+2 (below)
        // dst row i+1; dst0 anchors at &dst[(i+1)*w*dcn + dcn + 1] - element
        // arithmetic exactly as the C++ pointer math.
        let src_row = i * sw;
        let dst_row0 = (i + 1) * sw * dcn + dcn + 1;
        let swg0_row = swg;
        if sw > 2 {
            // size.width-2 = w-2 interior pixels; loops address by column.
            let inner_w = w - 2; // size.width after subtracting 2
            if swg {
                // first interior pixel (OpenCV writes via dst[-blue], dst[0], dst[blue])
                let b0 = src_row; // bayer = src + i*sw
                let t0 = (u32::from(src[b0 + 1]) + u32::from(src[b0 + sw * 2 + 1]) + 1) >> 1;
                let t1 = (u32::from(src[b0 + sw]) + u32::from(src[b0 + sw + 2]) + 1) >> 1;
                let d0 = dst_row0;
                dst[(d0 as isize - blue as isize) as usize] = t0 as u16;
                dst[d0] = src[b0 + sw + 1];
                dst[(d0 as isize + blue as isize) as usize] = t1 as u16;
                // bayer++, dst += dcn
                let mut bx = 1usize;
                let mut d = d0 + dcn;
                loop {
                    if bx + 2 > inner_w {
                        break;
                    }
                    let b = src_row + bx;
                    let t0 =
                        (u32::from(src[b]) + u32::from(src[b + 2]) + u32::from(src[b + sw * 2]) + u32::from(src[b + sw * 2 + 2]) + 2) >> 2;
                    let t1 =
                        (u32::from(src[b + 1]) + u32::from(src[b + sw]) + u32::from(src[b + sw + 2]) + u32::from(src[b + sw * 2 + 1]) + 2)
                            >> 2;
                    if blue > 0 {
                        dst[d - 1] = t0 as u16;
                        dst[d] = t1 as u16;
                        dst[d + 1] = src[b + sw + 1];
                        let t0 = (u32::from(src[b + 2]) + u32::from(src[b + sw * 2 + 2]) + 1) >> 1;
                        let t1 = (u32::from(src[b + sw + 1]) + u32::from(src[b + sw + 3]) + 1) >> 1;
                        dst[d + 2] = t0 as u16;
                        dst[d + 3] = src[b + sw + 2];
                        dst[d + 4] = t1 as u16;
                    } else {
                        dst[d + 1] = t0 as u16;
                        dst[d] = t1 as u16;
                        dst[d - 1] = src[b + sw + 1];
                        let t0 = (u32::from(src[b + 2]) + u32::from(src[b + sw * 2 + 2]) + 1) >> 1;
                        let t1 = (u32::from(src[b + sw + 1]) + u32::from(src[b + sw + 3]) + 1) >> 1;
                        dst[d + 4] = t0 as u16;
                        dst[d + 3] = src[b + sw + 2];
                        dst[d + 2] = t1 as u16;
                    }
                    bx += 2;
                    d += dcn * 2;
                }
            } else {
                let mut bx = 0usize;
                let mut d = dst_row0;
                loop {
                    if bx + 2 > inner_w {
                        break;
                    }
                    let b = src_row + bx;
                    let t0 =
                        (u32::from(src[b]) + u32::from(src[b + 2]) + u32::from(src[b + sw * 2]) + u32::from(src[b + sw * 2 + 2]) + 2) >> 2;
                    let t1 =
                        (u32::from(src[b + 1]) + u32::from(src[b + sw]) + u32::from(src[b + sw + 2]) + u32::from(src[b + sw * 2 + 1]) + 2)
                            >> 2;
                    if blue > 0 {
                        dst[d - 1] = t0 as u16;
                        dst[d] = t1 as u16;
                        dst[d + 1] = src[b + sw + 1];
                        let t0 = (u32::from(src[b + 2]) + u32::from(src[b + sw * 2 + 2]) + 1) >> 1;
                        let t1 = (u32::from(src[b + sw + 1]) + u32::from(src[b + sw + 3]) + 1) >> 1;
                        dst[d + 2] = t0 as u16;
                        dst[d + 3] = src[b + sw + 2];
                        dst[d + 4] = t1 as u16;
                    } else {
                        dst[d + 1] = t0 as u16;
                        dst[d] = t1 as u16;
                        dst[d - 1] = src[b + sw + 1];
                        let t0 = (u32::from(src[b + 2]) + u32::from(src[b + sw * 2 + 2]) + 1) >> 1;
                        let t1 = (u32::from(src[b + sw + 1]) + u32::from(src[b + sw + 3]) + 1) >> 1;
                        dst[d + 4] = t0 as u16;
                        dst[d + 3] = src[b + sw + 2];
                        dst[d + 2] = t1 as u16;
                    }
                    bx += 2;
                    d += dcn * 2;
                }
            }
        }
        // Reconstruct loop end state for the trailing pixel / edge fill.
        // C++: bayer advances over interior columns 0..inner_w stepping 2 from
        // (swg ? 1 : 0); bx/d are the resume positions, `bayer < bayer_end`
        // is bx < inner_w.
        let inner_w = w as isize - 2;
        if inner_w > 0 {
            let mut bx: usize = if swg0_row { 1 } else { 0 };
            let mut d: usize = dst_row0 + if swg0_row { dcn } else { 0 };
            while (bx as isize) + 2 <= inner_w {
                bx += 2;
                d += dcn * 2;
            }
            if (bx as isize) < inner_w {
                // Trailing pixel block (one pixel left over).
                let b = src_row + bx;
                let t0 = (u32::from(src[b]) + u32::from(src[b + 2]) + u32::from(src[b + sw * 2]) + u32::from(src[b + sw * 2 + 2]) + 2) >> 2;
                let t1 =
                    (u32::from(src[b + 1]) + u32::from(src[b + sw]) + u32::from(src[b + sw + 2]) + u32::from(src[b + sw * 2 + 1]) + 2) >> 2;
                dst[(d as isize - blue as isize) as usize] = t0 as u16;
                dst[d] = t1 as u16;
                dst[(d as isize + blue as isize) as usize] = src[b + sw + 1];
            }
        }
        // Edge fill: column 0 = column 1; last column = column w-2
        // (dst0[-4..-2] = dst0[-1..1]; dst0[w_inner*dcn-1..] = dst0[w_inner*dcn-4..]).
        let row0o = (i + 1) * sw * dcn;
        dst[row0o] = dst[row0o + 3];
        dst[row0o + 1] = dst[row0o + 4];
        dst[row0o + 2] = dst[row0o + 5];
        let lp = row0o + (w - 1) * dcn;
        let dp = row0o + (w - 2) * dcn;
        dst[lp] = dst[dp];
        dst[lp + 1] = dst[dp + 1];
        dst[lp + 2] = dst[dp + 2];
        blue = -blue;
        swg = !swg;
    }
    // First and last rows mirror the neighbouring interior row.
    for x in 0..w * 3 {
        dst[x] = dst[x + w * 3];
        let top = x + (h - 1) * w * 3;
        let below = x + (h - 2) * w * 3;
        dst[top] = dst[below];
    }
    dst
}

/// `cv::cvtColor(COLOR_RGB2YCrCb)` of an interleaved `CV_32F` RGB image, as the AVX2 build
/// computes it: blocks of eight pixels with fused multiply-adds, the rest of the row with the
/// scalar formula.
pub fn rgb_to_ycrcb_f32(src: &[f32], width: usize, height: usize) -> Vec<f32> {
    use crate::fops::fma;
    let (c0, c1, c2, c3, c4, delta) = (0.299f32, 0.587f32, 0.114f32, 0.713f32, 0.564f32, 0.5f32);
    let mut out = vec![0f32; src.len()];
    let vec_end = width - width % 8;
    crate::parx::simd(|| {
        for y in 0..height {
            for x in 0..width {
                let i = (y * width + x) * 3;
                let (r, g, b) = (src[i], src[i + 1], src[i + 2]);
                let (yy, cr, cb) = if x < vec_end {
                    let yy = fma(r, c0, fma(g, c1, b * c2));
                    (yy, fma(r - yy, c3, delta), fma(b - yy, c4, delta))
                } else {
                    let yy = r * c0 + g * c1 + b * c2;
                    (yy, (r - yy) * c3 + delta, (b - yy) * c4 + delta)
                };
                out[i] = yy;
                out[i + 1] = cr;
                out[i + 2] = cb;
            }
        }
    });
    out
}

/// `cv::cvtColor(COLOR_YCrCb2RGB)` of an interleaved `CV_32F` image (the inverse of
/// [`rgb_to_ycrcb_f32`], with the same split between the vector blocks and the scalar tail).
pub fn ycrcb_to_rgb_f32(src: &[f32], width: usize, height: usize) -> Vec<f32> {
    use crate::fops::fma;
    let (c0, c1, c2, c3, delta) = (1.403f32, -0.714f32, -0.344f32, 1.773f32, 0.5f32);
    let mut out = vec![0f32; src.len()];
    let vec_end = width - width % 8;
    crate::parx::simd(|| {
        for y in 0..height {
            for x in 0..width {
                let i = (y * width + x) * 3;
                let (yy, cr, cb) = (src[i], src[i + 1] - delta, src[i + 2] - delta);
                let (r, g, b) = if x < vec_end {
                    (fma(cr, c0, yy), fma(cr, c1, fma(cb, c2, yy)), fma(cb, c3, yy))
                } else {
                    (yy + cr * c0, yy + cb * c2 + cr * c1, yy + cb * c3)
                };
                out[i] = r;
                out[i + 1] = g;
                out[i + 2] = b;
            }
        }
    });
    out
}

/// `cv::cvtColor(COLOR_RGB2HSV)` of an interleaved `CV_32F` RGB image (hue 0 .. 360) as the AVX2
/// build of OpenCV 4.11 computes it: in the blocks of eight pixels the hue of each sector is one
/// fused multiply-add (the red sector adds the 360 of a negative hue in it), the scalar tail
/// multiplies, adds and wraps.
pub fn rgb_to_hsv_f32(src: &[f32], width: usize, height: usize) -> Vec<f32> {
    use crate::fops::fma;
    let mut out = vec![0f32; src.len()];
    let vec_end = width - width % 8;
    crate::parx::simd(|| {
        for y in 0..height {
            for x in 0..width {
                let i = (y * width + x) * 3;
                let (r, g, b) = (src[i], src[i + 1], src[i + 2]);
                let v = r.max(g).max(b);
                let vmin = r.min(g).min(b);
                let diff = v - vmin;
                let s = diff / (v.abs() + f32::EPSILON);
                let d = 60.0 / (diff + f32::EPSILON);
                let h = if x < vec_end {
                    if v == r {
                        let gb = g - b;
                        fma(gb, d, if gb < 0.0 { 360.0 } else { 0.0 })
                    } else if v == g {
                        fma(b - r, d, 120.0)
                    } else {
                        fma(r - g, d, 240.0)
                    }
                } else {
                    let h = if v == r {
                        (g - b) * d
                    } else if v == g {
                        (b - r) * d + 120.0
                    } else {
                        (r - g) * d + 240.0
                    };
                    if h < 0.0 { h + 360.0 } else { h }
                };
                out[i] = h;
                out[i + 1] = s;
                out[i + 2] = v;
            }
        }
    });
    out
}

/// `cv::cvtColor(COLOR_HSV2RGB)` of an interleaved `CV_32F` HSV image (hue 0 .. 360).
pub fn hsv_to_rgb_f32(src: &[f32]) -> Vec<f32> {
    const SECTORS: [[usize; 3]; 6] = [[1, 3, 0], [1, 0, 2], [3, 0, 1], [0, 2, 1], [0, 1, 3], [2, 1, 0]];
    let hscale = (6.0f64 / 360.0) as f32;
    let mut out = vec![0f32; src.len()];
    for (o, px) in out.as_chunks_mut::<3>().0.iter_mut().zip(src.as_chunks::<3>().0.iter()) {
        let (h, s, v) = (px[0], px[1], px[2]);
        if s == 0.0 {
            o.copy_from_slice(&[v, v, v]);
            continue;
        }
        let mut h = (h * hscale) % 6.0;
        let mut sector = h.floor() as i32;
        h -= sector as f32;
        if !(0..6).contains(&sector) {
            sector = 0;
            h = 0.0;
        }
        let tab = [v, v * (1.0 - s), v * (1.0 - s * h), v * (1.0 - s * (1.0 - h))];
        let k = SECTORS[sector as usize];
        // the table gives b, g, r
        o[0] = tab[k[2]];
        o[1] = tab[k[1]];
        o[2] = tab[k[0]];
    }
    out
}

/// `cv::cvtColor(COLOR_RGB2GRAY)` of an interleaved `CV_32F` RGB image as OpenCV 4.11 computes
/// it: `fma(b, 0.114, fma(r, 0.299, g * 0.587))` for every pixel.
pub fn rgb_to_gray_f32_411(src: &[f32]) -> Vec<f32> {
    use crate::fops::fma;
    src.as_chunks::<3>().0.iter().map(|p| fma(p[2], 0.114, fma(p[0], 0.299, p[1] * 0.587))).collect()
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_strip_of_one_pixel_has_a_gradient() {
        for (w, h) in [(1usize, 5usize), (5, 1), (1, 1)] {
            let src: Vec<f32> = (0..w * h).map(|i| i as f32).collect();
            let (gx, gy) = sobel_3x3_xy_32f(&src, w, h);
            assert_eq!((gx.len(), gy.len()), (w * h, w * h));
            assert!(w > 1 || gx.iter().all(|v| *v == 0.0));
        }
    }

    #[test]
    fn the_filled_circle_is_the_one_of_opencv() {
        // cv2.circle(np.zeros((9, 9)), (4, 4), 3, 1, -1)
        let mut m = vec![0u8; 81];
        super::fill_circle(&mut m, 9, 9, 4, 4, 3, 1);
        let rows: Vec<String> = m.chunks(9).map(|r| r.iter().map(|v| if *v == 1 { '#' } else { '.' }).collect()).collect();
        assert_eq!(
            rows,
            [".........", "....#....", "..#####..", "..#####..", ".#######.", "..#####..", "..#####..", "....#....", "........."]
        );
        // Clipped at a corner, and a zero radius is one pixel.
        let mut c = vec![0u8; 16];
        super::fill_circle(&mut c, 4, 4, 0, 0, 2, 1);
        assert_eq!(c.iter().filter(|v| **v == 1).count(), 6);
        let mut z = vec![0u8; 9];
        super::fill_circle(&mut z, 3, 3, 1, 1, 0, 1);
        assert_eq!(z, [0, 0, 0, 0, 1, 0, 0, 0, 0]);
    }

    use super::BayerCode;
    use super::mpp_bayer_to_rgb_u16;

    #[test]
    fn every_bayer_code_gives_back_the_colours_of_a_flat_scene() {
        let (w, h) = (8usize, 8usize);
        let (r, g, b) = (1000u16, 2000u16, 3000u16);
        for (pat, code) in [("RGGB", BayerCode::Rggb), ("BGGR", BayerCode::Bggr), ("GRBG", BayerCode::Grbg), ("GBRG", BayerCode::Gbrg)] {
            let p = pat.as_bytes();
            let src: Vec<u16> = (0..w * h)
                .map(|i| match p[((i / w) & 1) * 2 + ((i % w) & 1)] {
                    b'R' => r,
                    b'B' => b,
                    _ => g,
                })
                .collect();
            let rgb = mpp_bayer_to_rgb_u16(&src, w, h, code);
            let at = (3 * w + 3) * 3;
            assert_eq!((rgb[at], rgb[at + 1], rgb[at + 2]), (r, g, b), "{pat}");
        }
    }

    #[test]
    fn the_luma_by_columns_is_the_luma_site_by_site() {
        for (w, h) in [(37usize, 29usize), (2, 2), (3, 5), (64, 48)] {
            let src: Vec<u16> = (0..w * h).map(|i| ((i * 2_654_435_761usize) % 60000) as u16).collect();
            for pat in ["RGGB", "BGGR", "GRBG", "GBRG"] {
                let p = pat.as_bytes();
                let got = super::bayer_luma_bilinear_u16(&src, w, h, pat).unwrap_or_default();
                for y in 0..h {
                    let (ym, yp) = (y.saturating_sub(1), (y + 1).min(h - 1));
                    let (r0, r1, r2) = (&src[ym * w..ym * w + w], &src[y * w..y * w + w], &src[yp * w..yp * w + w]);
                    for x in 0..w {
                        let (r, g, b) = super::bilinear_site(r0, r1, r2, p, y, x, w);
                        let want = (0.299 * r + 0.587 * g + 0.114 * b + 0.5).clamp(0.0, 65535.0) as u16;
                        assert_eq!(got[y * w + x], want, "{pat} {w}x{h} ({x}, {y})");
                    }
                }
            }
        }
    }

    #[test]
    fn the_luma_of_the_mosaic_is_the_luma_of_the_bilinear_demosaic() {
        let (w, h) = (37usize, 29usize);
        let src: Vec<u16> = (0..w * h).map(|i| ((i * 2_654_435_761usize) % 60000) as u16).collect();
        for (pat, code) in [("RGGB", BayerCode::Rggb), ("BGGR", BayerCode::Bggr), ("GRBG", BayerCode::Grbg), ("GBRG", BayerCode::Gbrg)] {
            let rgb = mpp_bayer_to_rgb_u16(&src, w, h, code);
            let mut want = vec![0u16; w * h];
            super::rgb_to_gray_u16(&rgb, w, h, true, &mut want);
            let got = super::bayer_luma_bilinear_u16(&src, w, h, pat).unwrap();
            let mut bad = 0;
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    let (a, b) = (i32::from(want[y * w + x]), i32::from(got[y * w + x]));
                    if (a - b).abs() > 2 {
                        bad += 1;
                    }
                }
            }
            assert_eq!(bad, 0, "{pat}");
        }
    }

    #[test]
    fn the_bilinear_colours_of_the_mosaic_are_the_bilinear_demosaic() {
        let (w, h) = (37usize, 29usize);
        let src: Vec<u16> = (0..w * h).map(|i| ((i * 2_654_435_761usize) % 60000) as u16).collect();
        // the whole frame and a rectangle inside it
        for (x0, y0, rw, rh) in [(0usize, 0usize, w, h), (5, 3, 20, 17)] {
            for (pat, code) in [("RGGB", BayerCode::Rggb), ("BGGR", BayerCode::Bggr), ("GRBG", BayerCode::Grbg), ("GBRG", BayerCode::Gbrg)]
            {
                let want = mpp_bayer_to_rgb_u16(&src, w, h, code);
                let mut got = vec![0f32; rw * rh * 3];
                assert!(super::bayer_bilinear_rows_f32(&src, w, h, pat, x0, y0, rw, rh, &mut got));
                for y in 0..rh {
                    for x in 0..rw {
                        let (fx, fy) = (x0 + x, y0 + y);
                        if fx == 0 || fy == 0 || fx == w - 1 || fy == h - 1 {
                            continue;
                        }
                        for c in 0..3 {
                            let v = f32::from(want[(fy * w + fx) * 3 + c]);
                            assert!((v - got[(y * 3 + c) * rw + x]).abs() <= 1.0, "{pat} {fx} {fy} {c}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_rectangle_of_the_resize_is_the_resize_bit_for_bit() {
        let (sw, sh, dw, dh) = (23usize, 17usize, 1013usize, 746usize);
        let src: Vec<f32> = (0..sw * sh).map(|i| ((i * 2_654_435_761usize) % 1000) as f32 * 0.0137 - 4.0).collect();
        for cubic in [false, true] {
            let full = if cubic { super::resize_cubic_f32(&src, sw, sh, dw, dh) } else { super::resize_linear_f32(&src, sw, sh, dw, dh) };
            let (xt, yt) = (super::ResizeTaps::new(sw, dw, cubic), super::ResizeTaps::new(sh, dh, cubic));
            let mut tmp = Vec::new();
            for &(x0, x1, y0, y1) in &[(0, dw, 0, dh), (17, 402, 333, 745), (900, 1013, 0, 5)] {
                let mut out = vec![0f32; (x1 - x0) * (y1 - y0)];
                super::resize_rect_f32(&src, sw, sh, &xt, &yt, x0, x1, y0, y1, &mut tmp, &mut out);
                for y in y0..y1 {
                    for x in x0..x1 {
                        assert_eq!(out[(y - y0) * (x1 - x0) + x - x0].to_bits(), full[y * dw + x].to_bits(), "cubic {cubic} ({x}, {y})");
                    }
                }
            }
        }
    }

    #[test]
    fn the_16_bit_laplacian_matches_its_reference_bit_for_bit() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 48) as u16
        };
        for (w, h) in [(1, 1), (2, 5), (3, 3), (4, 7), (64, 33), (513, 129)] {
            let src: Vec<u16> = (0..w * h).map(|_| next()).collect();
            let (mut a, mut b) = (vec![0f32; w * h], vec![0f32; w * h]);
            super::laplacian_1_u16_f32(&src, w, h, &mut a);
            super::laplacian_1_u16_f32_reference(&src, w, h, &mut b);
            assert_eq!(a.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), b.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), "{w}x{h}");
        }
    }

    #[test]
    fn mpp_bayer_constant_fields_are_exact() {
        // Mosaic 8x8: R=1000, G=2000, B=3000 (site-valued, RGGB pattern:
        // row parity 0 -> R,G ; parity 1 -> G,B).
        let w = 8;
        let h = 8;
        let mut src = vec![0u16; w * h];
        for y in 0..h {
            for x in 0..w {
                src[y * w + x] = match (y & 1, x & 1) {
                    (0, 0) => 1000, // R
                    (1, 1) => 3000, // B
                    _ => 2000,      // G
                };
            }
        }
        let rgb = mpp_bayer_to_rgb_u16(&src, w, h, BayerCode::Rggb);
        // Interior pixel (3,3) is a blue site in RGGB at odd/odd.
        let i3 = (3 * w + 3) * 3;
        assert_eq!(rgb[i3], 1000); // R from the diagonal average of R sites
        assert_eq!(rgb[i3 + 1], 2000); // G cross average
        assert_eq!(rgb[i3 + 2], 3000); // B sample
        // (4,4) is a red site.
        let i4 = (4 * w + 4) * 3;
        assert_eq!(rgb[i4..i4 + 3], [1000, 2000, 3000]);
        // Border replication: row 0 == row 1, column-0 pixel == column-1 pixel.
        assert_eq!(rgb[0..w * 3], rgb[w * 3..2 * w * 3]);
        assert_eq!(rgb[w * 3], rgb[w * 3 + 3]);
    }

    #[test]
    fn mpp_bayer_gradient_matches_hand_computed() {
        // Gradient x*4 + y*32 (all under 65535 for 16x16), RGGB.
        let w = 16;
        let h = 16;
        let src: Vec<u16> = (0..h * w).map(|i| ((i % w) * 4 + (i / w) * 32) as u16).collect();
        let rgb = mpp_bayer_to_rgb_u16(&src, w, h, BayerCode::Rggb);
        // At an even/even red site the bilinear averages along the gradient:
        // R=(x left+right)/2 -> exact on linear ramp; G cross -> exact; B diag -> exact.
        let (x, y) = (4usize, 4usize);
        let s = x * 4 + y * 32;
        let i = (y * w + x) * 3;
        assert_eq!(rgb[i], s as u16);
        assert_eq!(rgb[i + 1], s as u16);
        assert_eq!(rgb[i + 2], s as u16);
    }

    use super::*;

    #[test]
    fn rgb_to_gray_u16_exact() {
        // Pure green, no swap: Y = descale(G*19235, 15) = round(65535*19235/32768 + 0.5)
        let src = [0u16, 65535, 0];
        let mut dst = [0u16];
        rgb_to_gray_u16(&src, 1, 1, false, &mut dst);
        // (65535*19235 + 16384) >> 15 = 38466
        assert_eq!(dst[0], ((65535i64 * 19235 + 16384) >> 15) as u16);

        // Saturating white: (65535*32768 + 16384)>>15 = 65535 (sum of coeffs == 32768).
        let src = [65535u16; 3];
        let mut dst = [0u16];
        rgb_to_gray_u16(&src, 1, 1, false, &mut dst);
        assert_eq!(dst[0], 65535);
    }

    #[test]
    fn laplacian_interior() {
        // Ramp: 2nd derivative zero -> Laplacian zero except at edges/kinks.
        let w = 8;
        let h = 8;
        let mut src = vec![0u16; w * h];
        for y in 0..h {
            for x in 0..w {
                src[y * w + x] = (x as u16) * 100;
            }
        }
        let mut dst = vec![0f32; w * h];
        laplacian_1_u16_f32(&src, w, h, &mut dst);
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                assert_eq!(dst[y * w + x], 0.0);
            }
        }
    }

    #[test]
    fn ccoeff_constant_patches_zero() {
        let img = vec![1.0f32; 16 * 16];
        let tpl = vec![1.0f32; 8 * 8];
        let out = match_template_ccoeff_normed_f32(&img, 16, 16, &tpl, 8, 8);
        assert!(out.iter().all(|&v| v.abs() < 1e-12));
    }

    #[test]
    fn resize_area_half_mean() {
        // 4x4 constant -> any window equals the constant.
        let src = vec![3.0f32; 16];
        let out = resize_area_f32(&src, 4, 4, 2, 2);
        assert!(out.iter().all(|&v| v == 3.0));
    }

    #[test]
    fn resize_cubic_preserves_constant_and_matches_opencv_bicubic() {
        let src: Vec<f32> = (0..64).map(|i| 1.5 + 0.25 * (i % 8) as f32 + 0.5 * (i / 8) as f32).collect();
        let out = resize_cubic_f32(&src, 8, 8, 32, 32);
        let c = resize_cubic_f32(&vec![2.25f32; 64], 8, 8, 32, 32);
        assert!(c.iter().all(|&v| (v - 2.25).abs() < 1e-5));
        // OpenCV INTER_CUBIC (A = -0.75): exact value at midpoint (fx = 0.5, e.g. x=0,4,8.. doesn't hit 0.5,
        // wait: (x+0.5)*0.25 - 0.5 == 1.5 at x=7.5; adjacent pixels stay monotonic within ramp bounds).
        assert!((out[6 * 32 + 6] - 2.374_511_7).abs() < 1e-4, "{}", out[6 * 32 + 6]);
        for y in 6..26 {
            for x in 6..26 {
                assert!(out[y * 32 + x] >= 1.5 && out[y * 32 + x] <= 7.5);
            }
        }
    }
}
