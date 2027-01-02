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
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

#![allow(clippy::needless_range_loop)]

pub mod auto;
use astrot_par as parx;

use astrot_gsl::Matrix;
use astrot_stats::imstats::quickmedian_f64;
use astrot_stats::robust::{histogram_median_f32, round_to_int, round_to_word};

/// `SAMPLE_SIZE`: side of a sample box (odd).
pub const SAMPLE_SIZE: usize = 25;

/// The channels of an image as the engine holds them (one vector per channel, the engine memory order).
#[derive(Debug, Clone, PartialEq)]
pub enum Planes {
    /// 8 and 16-bit data still held as integers (`DATA_USHORT`).
    Words(Vec<Vec<u16>>),
    /// 32-bit float data (`DATA_FLOAT`).
    Floats(Vec<Vec<f32>>),
}

impl Planes {
    pub fn channels(&self) -> usize {
        match self {
            Planes::Words(p) => p.len(),
            Planes::Floats(p) => p.len(),
        }
    }
}

/// Background model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Model {
    /// Polynomial of degree 1 to 4.
    Polynomial(u8),
    /// Thin-plate RBF with the smoothing parameter in `[0, 1]`.
    Rbf(f64),
}

impl Model {
    /// Name used in the log lines (`polynomial`, `RBF`).
    pub fn log_name(&self) -> &'static str {
        match self {
            Model::Polynomial(_) => "polynomial",
            Model::Rbf(_) => "RBF",
        }
    }
}

/// One background sample (`background_sample`): box centre (upside-down frame) and the box
/// median of every channel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub x: i32,
    pub y: i32,
    pub median: [f64; 3],
}

/// Uniform 32-bit generator for the dithering (xorshift64*).
#[derive(Debug, Clone)]
pub struct Dither {
    state: u64,
}

impl Dither {
    pub fn new(seed: u64) -> Self {
        Dither { state: seed | 1 }
    }

    /// The state after `x`.
    fn step(mut x: u64) -> u64 {
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        x
    }

    /// The generator as each of the next `rows` rows of `w` numbers finds it, itself moved past
    /// them all: the rows can then be drawn in any order. A step only mixes the bits of the state, so
    /// `w` of them at once are the exclusive or of what they make of every bit that is set.
    fn rows(&mut self, w: usize, rows: usize) -> Vec<Dither> {
        let row: [u64; 64] = std::array::from_fn(|bit| (0..w).fold(1u64 << bit, |x, _| Self::step(x)));
        (0..rows)
            .map(|_| {
                let start = self.clone();
                self.state = (0..64).filter(|bit| start.state >> bit & 1 == 1).fold(0, |x, bit| x ^ row[bit]);
                start
            })
            .collect()
    }

    fn next_u32(&mut self) -> u32 {
        let x = Self::step(self.state);
        self.state = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }

    /// `(`random_uint`() & 0xFFFFF) * (1.0f / (1ULL << 36))`.
    fn offset(&mut self) -> f64 {
        f64::from(self.next_u32() & 0xF_FFFF) * f64::from(1.0f32 / (1u64 << 36) as f32)
    }
}

/// `convert_fits_to_luminance`: float luminance of the upside-down image (`0.3333 (r + g + b)`
/// evaluated term by term in float for colour images).
pub fn luminance(p: &Planes, w: usize, h: usize) -> Vec<f32> {
    let n = w * h;
    let mut out = vec![0f32; n];
    let invnorm = (1.0f64 / 65535.0) as f32;
    let px = |c: usize, i: usize| -> f32 {
        match p {
            Planes::Words(v) => f32::from(v[c][i]) * invnorm,
            Planes::Floats(v) => v[c][i],
        }
    };
    let rgb = p.channels() > 1;
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        let in_row = (h - y - 1) * w;
        for x in 0..w {
            let i = in_row + x;
            row_out[x] = if rgb {
                let (r, g, b) = (px(0, i), px(1, i), px(2, i));
                0.3333f32 * r + 0.3333f32 * g + 0.3333f32 * b
            } else {
                px(0, i)
            };
        }
    });
    out
}

/// `convert_fits_to_img`: channel `c` of the upside-down image in double, optionally dithered.
pub fn channel_image(p: &Planes, w: usize, h: usize, c: usize, dither: Option<&mut Dither>) -> Vec<f64> {
    let noise = dither.map(|d| d.rows(w, h));
    let mut out = vec![0f64; w * h];
    crate::parx::chunks_mut_enum(&mut out, w.max(1), |y, row| {
        read_row(p, c, (h - y - 1) * w, row);
        if let Some(noise) = &noise {
            let mut noise = noise[y].clone();
            row.iter_mut().for_each(|v| *v += noise.offset());
        }
    });
    out
}

/// The samples of channel `c` from index `from` on, in `[0, 1]`.
fn read_row(p: &Planes, c: usize, from: usize, row: &mut [f64]) {
    match p {
        Planes::Words(d) => {
            let invnorm = 1.0f64 / 65535.0;
            row.iter_mut().zip(&d[c][from..]).for_each(|(v, &x)| *v = f64::from(x) * invnorm);
        }
        Planes::Floats(d) => row.iter_mut().zip(&d[c][from..]).for_each(|(v, &x)| *v = f64::from(x)),
    }
}

/// `convert_img_to_fits`: the upside-down double image back into channel `c` (float cast, or
/// `round_to_WORD(v * USHRT_MAX)` for integer data).
pub fn store_channel(img: &[f64], p: &mut Planes, w: usize, h: usize, c: usize) {
    match p {
        Planes::Words(d) => {
            crate::parx::chunks_mut_enum(&mut d[c][..w * h], w.max(1), |y, drow| {
                let srow = &img[(h - y - 1) * w..(h - y) * w];
                for x in 0..w {
                    drow[x] = round_to_word(srow[x] * 65535.0);
                }
            });
        }
        Planes::Floats(d) => {
            crate::parx::chunks_mut_enum(&mut d[c][..w * h], w.max(1), |y, drow| {
                let srow = &img[(h - y - 1) * w..(h - y) * w];
                for x in 0..w {
                    drow[x] = srow[x] as f32;
                }
            });
        }
    }
}

/// `get_sample`: the median of the box centred on `(xx, yy)` of the float luminance, `None`
/// when the box crosses the border.
fn get_sample(buf: &[f32], xx: i32, yy: i32, w: usize, h: usize) -> Option<Sample> {
    let radius = (SAMPLE_SIZE / 2) as i32;
    let mut data = Vec::with_capacity(SAMPLE_SIZE * SAMPLE_SIZE);
    for y in yy - radius..=yy + radius {
        for x in xx - radius..=xx + radius {
            if y >= 0 && (y as usize) < h && x >= 0 && (x as usize) < w {
                data.push(f64::from(buf[x as usize + y as usize * w]));
            }
        }
    }
    if data.len() != SAMPLE_SIZE * SAMPLE_SIZE {
        return None;
    }
    let m = quickmedian_f64(&mut data);
    Some(Sample { x: xx, y: yy, median: [m, 0.0, 0.0] })
}

/// `get_sample_median` on channel `c` in double (the box is zero-padded to 625 values).
fn get_sample_median(p: &Planes, c: usize, xx: i32, yy: i32, w: usize, h: usize) -> f64 {
    let radius = (SAMPLE_SIZE / 2) as i32;
    let mut data = vec![0f64; SAMPLE_SIZE * SAMPLE_SIZE];
    let mut n = 0usize;
    for y in yy - radius..=yy + radius {
        for x in xx - radius..=xx + radius {
            if y >= 0 && (y as usize) < h && x >= 0 && (x as usize) < w {
                read_row(p, c, x as usize + (h - 1 - y as usize) * w, &mut data[n..=n]);
                n += 1;
            }
        }
    }
    quickmedian_f64(&mut data)
}

/// `generate_samples(fit, nb_per_line, tolerance, SAMPLE_SIZE)`: the sample grid of the image
/// luminance, filtered by the median and MAD thresholds. Errors carry the engine's messages.
pub fn generate_samples(p: &Planes, w: usize, h: usize, nb_per_line: usize, tolerance: f64) -> Result<Vec<Sample>, &'static str> {
    let image = luminance(p, w, h);
    let mut median = histogram_median_f32(&image) as f32;
    // More than half of the frame can be the empty border of an alignment: the median is then the
    // one of the part that holds data.
    let border = astrot_core::empty_border(w, h, |i| image[i] == 0.0);
    if border.is_some_and(|b| b.iter().filter(|e| **e).count() * 2 >= b.len()) {
        let data: Vec<f32> = image.iter().copied().filter(|v| *v != 0.0).collect();
        median = histogram_median_f32(&data) as f32;
    }
    if median <= 0.0 {
        return Err("removing the gradient on negative images is not supported");
    }
    let size = SAMPLE_SIZE as i32;
    let nx = w as i32;
    let nbl = nb_per_line as i32;
    let boxes_width = nbl * size + 2;
    // The engine's spacing, negative when the boxes overlap on a narrow frame. Only when that grid
    // leaves no box inside the frame is the spacing floored at zero (the boxes then sit side by
    // side), so a frame the engine can sample is sampled exactly as the engine does.
    let siril_spacing = if nbl > 1 { (nx - boxes_width) as f32 / (nbl - 1) as f32 } else { 0.0 };
    let (mut list, mad) = match grid_samples(&image, w, h, nbl, siril_spacing, median)? {
        (l, m) if !l.is_empty() => (l, m),
        _ => grid_samples(&image, w, h, nbl, siril_spacing.max(0.0), median)?,
    };
    let mad0 = histogram_median_f32(&mad);
    let threshold = f64::from(median) + mad0 * tolerance;
    // The engine drops a sample whose median reaches the threshold (`>=`). On a perfectly flat frame
    // every median is the threshold and the engine keeps none; AstroT then keeps the ones that do not
    // exceed it, so a flat frame has a background (zero) instead of an error.
    let kept: Vec<Sample> =
        list.iter().filter(|s| !(s.median[0] <= 0.0 || (tolerance > 0.0 && s.median[0] >= threshold))).cloned().collect();
    list = if kept.is_empty() {
        list.into_iter().filter(|s| !(s.median[0] <= 0.0 || (tolerance > 0.0 && s.median[0] > threshold))).collect()
    } else {
        kept
    };
    if list.is_empty() {
        return Err("none of the samples matched the thresholds");
    }
    Ok(list)
}

/// The boxes of the engine's grid with the given spacing: the samples inside the frame and their
/// distances to the median of the luminance.
fn grid_samples(image: &[f32], w: usize, h: usize, nbl: i32, spacing: f32, median: f32) -> Result<(Vec<Sample>, Vec<f32>), &'static str> {
    let size = SAMPLE_SIZE as i32;
    let ny = h as i32;
    let radius = size / 2;
    // On a frame much narrower than the row of boxes the spacing is below `-size`: each box then
    // starts above the previous one, the column never grows and the engine's count below never ends
    // (`background_extraction.c`). That grid has no box to give, so the caller floors the
    // spacing at zero instead.
    if spacing + size as f32 <= 0.0 {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut nb_per_column = 1i32;
    while nb_per_column * size + round_to_int(f64::from((nb_per_column - 1) as f32 * spacing)) < ny - 2 {
        nb_per_column += 1;
    }
    nb_per_column -= 1;
    if nb_per_column == 0 {
        return Err("image is smaller than the sample size of the background extraction");
    }
    let total_grid_height = nb_per_column * size + (nb_per_column - 1) * round_to_int(f64::from(spacing));
    let available_height = ny - 2;
    let y_offset = (available_height - total_grid_height) / 2 + 1;
    let mut list = Vec::new();
    let mut mad = Vec::new();
    let step = spacing + size as f32;
    for i in 0..nbl {
        for j in 0..nb_per_column {
            let x = round_to_int(f64::from(i as f32 * step)) + radius + 1;
            let y = y_offset + round_to_int(f64::from(j as f32 * step)) + radius;
            if let Some(s) = get_sample(image, x, y, w, h) {
                mad.push((s.median[0] - f64::from(median)).abs() as f32);
                list.push(s);
            }
        }
    }
    Ok((list, mad))
}

/// Samples at explicit positions: the box medians of the luminance around every `(x, y)` where a
/// whole `SAMPLE_SIZE` box fits inside the frame. The median and MAD thresholds of
/// `generate_samples` do not apply, because the caller picked the position by hand; positions
/// outside the frame are skipped and only a fully empty list is an error.
pub fn samples_at_positions(p: &Planes, w: usize, h: usize, positions: &[(i32, i32)]) -> Result<Vec<Sample>, &'static str> {
    let image = luminance(p, w, h);
    let mut list = Vec::with_capacity(positions.len());
    for &(x, y) in positions {
        if let Some(s) = get_sample(&image, x, y, w, h) {
            list.push(s);
        }
    }
    if list.is_empty() {
        return Err("none of the given samples fits inside the image");
    }
    Ok(list)
}

/// `update_median_samples`: the box medians of every channel.
pub fn update_median_samples(samples: &mut [Sample], p: &Planes, w: usize, h: usize) {
    for c in 0..p.channels().min(3) {
        crate::parx::each_task(samples, |s| {
            s.median[c] = get_sample_median(p, c, s.x, s.y, w, h);
        });
    }
}

/// `get_background_mean`: mean of the box medians over all channels.
pub fn background_mean(samples: &[Sample], nch: usize) -> f64 {
    let n = samples.len() as f64;
    let mut mean = 0.0f64;
    for c in 0..nch {
        for s in samples {
            mean += s.median[c];
        }
    }
    mean / n / nch as f64
}

/// Number of coefficients of a polynomial of degree `d` (`NPARAM_POLY1..4`).
fn nb_params(degree: u8) -> usize {
    match degree {
        1 => 3,
        2 => 6,
        3 => 10,
        _ => 15,
    }
}

/// `poly_1` .. `poly_4`, with the engine's term order and grouping.
#[inline(always)]
fn poly(c: &[f64], degree: u8, x: f64, y: f64) -> f64 {
    match degree {
        1 => c[0] + c[1] * x + c[2] * y,
        2 => c[0] + c[1] * x + c[2] * y + c[3] * (x * x) + c[4] * (y * x) + c[5] * (y * y),
        3 => {
            c[0] + c[1] * x
                + c[2] * y
                + (x * x) * c[3]
                + (y * x) * c[4]
                + (y * y) * c[5]
                + (x * x) * x * c[6]
                + (x * x) * y * c[7]
                + x * (y * y) * c[8]
                + (y * y) * y * c[9]
        }
        _ => {
            c[0] + c[1] * x
                + c[2] * y
                + (x * x) * c[3]
                + (x * y) * c[4]
                + (y * y) * c[5]
                + (x * x) * x * c[6]
                + (x * x) * y * c[7]
                + x * (y * y) * c[8]
                + (y * y) * y * c[9]
                + (x * x) * (x * x) * c[10]
                + (x * x) * (x * y) * c[11]
                + (x * x) * (y * y) * c[12]
                + (x * y) * (y * y) * c[13]
                + (y * y) * (y * y) * c[14]
        }
    }
}

/// `computeBackground_Polynom`: least-squares polynomial through the box medians of channel
/// `c`.
fn polynomial_background(samples: &[Sample], c: usize, degree: u8) -> Result<Surface, String> {
    let n = samples.len();
    // A frame whose grid is too small for the requested degree is fitted with the largest surface
    // its samples still determine, down to the constant level of the sky: the samples it can hold
    // are few, not bad, and a constant background is a background.
    let usable = samples.iter().filter(|s| s.median[c] >= 0.0).count();
    let degree = if nb_params(degree) <= usable { degree } else { (1..degree).rev().find(|d| nb_params(*d) <= usable).unwrap_or(0) };
    if degree == 0 {
        let mut sum = 0.0f64;
        for s in samples.iter().filter(|s| s.median[c] >= 0.0) {
            sum += s.median[c];
        }
        if usable == 0 {
            return Err("There are not enough background samples. The background to be extracted cannot be computed.".into());
        }
        let level = sum / usable as f64;
        return Ok(Surface::Level(level));
    }
    let np = nb_params(degree);
    let mut j = Matrix::zeros(n, np);
    let mut yv = vec![0f64; n];
    let mut wv = vec![0f64; n];
    let mut k = 0usize;
    for s in samples {
        let col = f64::from(s.x);
        let row = f64::from(s.y);
        let pixel = s.median[c];
        if pixel < 0.0 {
            continue;
        }
        j.set(k, 0, 1.0);
        j.set(k, 1, col);
        j.set(k, 2, row);
        if degree != 1 {
            j.set(k, 3, col * col);
            j.set(k, 4, col * row);
            j.set(k, 5, row * row);
        }
        if degree == 3 || degree == 4 {
            j.set(k, 6, col * col * col);
            j.set(k, 7, col * col * row);
            j.set(k, 8, col * row * row);
            j.set(k, 9, row * row * row);
        }
        if degree == 4 {
            j.set(k, 10, col * col * col * col);
            j.set(k, 11, col * col * col * row);
            j.set(k, 12, col * col * row * row);
            j.set(k, 13, col * row * row * row);
            j.set(k, 14, row * row * row * row);
        }
        yv[k] = pixel;
        wv[k] = 1.0;
        k += 1;
    }
    let coef = astrot_gsl::multifit::wlinear(&j, &wv, &yv).map_err(|e| format!("GSL multifit error: {e}"))?;
    Ok(Surface::Polynomial(coef, degree))
}

/// The background of one channel, over the upside-down frame.
enum Surface {
    Level(f64),
    /// The coefficients and the degree.
    Polynomial(Vec<f64>, u8),
    /// A value for every pixel.
    Pixels(Vec<f64>),
}

impl Surface {
    /// The background along row `y`.
    fn row(&self, y: usize, out: &mut [f64]) {
        #[inline(always)]
        fn fill(out: &mut [f64], value: impl Fn(f64) -> f64) {
            out.iter_mut().enumerate().for_each(|(x, v)| *v = value(x as f64));
        }
        let from = y * out.len();
        let y = y as f64;
        match self {
            Self::Level(level) => out.fill(*level),
            Self::Polynomial(c, 1) => fill(out, |x| poly(c, 1, x, y)),
            Self::Polynomial(c, 2) => fill(out, |x| poly(c, 2, x, y)),
            Self::Polynomial(c, 3) => fill(out, |x| poly(c, 3, x, y)),
            Self::Polynomial(c, _) => fill(out, |x| poly(c, 4, x, y)),
            Self::Pixels(values) => out.copy_from_slice(&values[from..from + out.len()]),
        }
    }
}

/// `computeBackground_RBF`: thin-plate spline through the box medians of every channel on a grid
/// reduced 4 times, which [`rbf_background`] brings to the size of the frame. The channels differ
/// in the medians only, so the distances are worked out once for all of them.
fn rbf_surfaces(samples: &[Sample], channels: usize, w: usize, h: usize, smoothing: f64) -> Result<Vec<Vec<f64>>, String> {
    let n = samples.len();
    let ws = round_to_int((w / 4) as f64);
    let hs = round_to_int((h / 4) as f64);
    if ws <= 0 || hs <= 0 {
        return Err("Insufficient samples".into());
    }
    let (ws, hs) = (ws as usize, hs as usize);
    let x_scaling = hs as f64 / h as f64;
    let y_scaling = ws as f64 / w as f64;
    let list: Vec<[f64; 2]> =
        crate::parx::map_collect(samples, |s| [(f64::from(s.x) * x_scaling).round(), (f64::from(s.y) * y_scaling).round()]);
    // A thin plate spline carries an affine part beside the kernels, with the three orthogonal
    // conditions that keep the weights off the plane: without it the surface can only bend, so a
    // gradient is not in its span and a small sample set is extrapolated into wild values.
    let (c0, cx, cy) = (n, n + 1, n + 2);
    let mut kmat = Matrix::zeros(n + 3, n + 3);
    let mut mean = 0.0f64;
    let kernels: Vec<f64> = crate::parx::collect_range(n * n, |k| {
        let (a, b) = (list[k / n], list[k % n]);
        let (dx, dy) = (a[0] - b[0], a[1] - b[1]);
        let distance = dx * dx + dy * dy;
        if distance <= 1e-5 { 0.0 } else { distance * distance.ln() * 0.5 }
    });
    for i in 0..n {
        let (xi, yi) = (list[i][0], list[i][1]);
        kmat.set(i, c0, 1.0);
        kmat.set(i, cx, xi);
        kmat.set(i, cy, yi);
        kmat.set(c0, i, 1.0);
        kmat.set(cx, i, xi);
        kmat.set(cy, i, yi);
        for jj in 0..n {
            let kernel = kernels[i * n + jj];
            kmat.set(i, jj, kernel);
            mean += kernel / n as f64;
        }
    }
    let smoothing = 1e-4 * 10.0f64.powf((smoothing - 0.5) * 3.0);
    for i in 0..n {
        kmat.set(i, i, smoothing * mean);
    }
    for (r, c) in [(c0, c0), (c0, cx), (c0, cy), (cx, c0), (cx, cx), (cx, cy), (cy, c0), (cy, cx), (cy, cy)] {
        kmat.set(r, c, 0.0);
    }
    let lu = astrot_gsl::lu::decomp(kmat);
    let solve = |c: usize| {
        let medians: Vec<f64> = samples.iter().map(|s| s.median[c]).chain([0.0; 3]).collect();
        astrot_gsl::lu::solve(&lu, &medians).map_err(|e| format!("Error in RBF algorithm: {e}"))
    };
    let coef = (0..channels).map(solve).collect::<Result<Vec<_>, _>>()?;
    // the points of a row are worked out side by side, their terms added in the order of the samples
    const LANES: usize = 8;
    let row_of = |i: usize| {
        let mut row = vec![0f64; channels * ws];
        for first in (0..ws).step_by(LANES) {
            let mut sums = [[0f64; LANES]; 3];
            for (k, [lx, ly]) in list.iter().enumerate() {
                let dy = i as f64 - ly;
                let kernel: [f64; LANES] = std::array::from_fn(|l| {
                    let dx = (first + l) as f64 - lx;
                    let distance = dx * dx + dy * dy;
                    if distance <= 1e-5 { 0.0 } else { distance * astrot_par::weight::ln64(distance.max(1.0)) * 0.5 }
                });
                for (sum, coef) in sums.iter_mut().zip(&coef) {
                    sum.iter_mut().zip(&kernel).for_each(|(s, a)| *s += a * coef[k]);
                }
            }
            for ((row, sum), coef) in row.chunks_exact_mut(ws).zip(&sums).zip(&coef) {
                for (l, (out, sum)) in row[first..].iter_mut().zip(sum).enumerate() {
                    *out = sum + coef[c0] + (first + l) as f64 * coef[cx] + i as f64 * coef[cy];
                }
            }
        }
        row
    };
    let rows = crate::parx::task_range(hs, |i| crate::parx::simd(|| row_of(i)));
    Ok((0..channels).map(|c| rows.iter().flat_map(|r| &r[c * ws..(c + 1) * ws]).copied().collect()).collect())
}

/// The background of a channel from its reduced surface, upscaled bilinearly (`cvResizeArray`).
fn rbf_background(surface: &[f64], w: usize, h: usize) -> Vec<f64> {
    astrot_cv::resize::resize_linear_f64(surface, w / 4, h / 4, w, h)
}

/// `remove_gradient` with `BACKGROUND_CORRECTION_SUBTRACT` on channel `c`: in double, a row at a time,
/// what [`channel_image`] and [`store_channel`] do with the whole of it.
fn subtract(p: &mut Planes, w: usize, h: usize, c: usize, bg: &Surface, mean: f64, dither: Option<&mut Dither>) {
    if w == 0 {
        return;
    }
    let noise = dither.map(|d| d.rows(w, h));
    // The rows of the background and of the noise run from the last one of the plane.
    let corrected = |from: usize, level: &dyn Fn(&mut [f64]), row: &mut [f64]| {
        let y = h - 1 - from;
        level(row);
        if let Some(noise) = &noise {
            let mut noise = noise[y].clone();
            row[..w].iter_mut().for_each(|v| *v += noise.offset());
        }
        let (v, b) = row.split_at_mut(w);
        bg.row(y, b);
        v.iter_mut().zip(&*b).for_each(|(v, &b)| *v = *v - b + mean);
    };
    let buffer = || vec![0f64; 2 * w];
    match p {
        Planes::Words(d) => crate::parx::chunks_exact_mut_enum_init(&mut d[c][..w * h], w, buffer, |y, out, row| {
            let invnorm = 1.0f64 / 65535.0;
            corrected(y, &|v| v.iter_mut().zip(&*out).for_each(|(v, &x)| *v = f64::from(x) * invnorm), row);
            out.iter_mut().zip(&*row).for_each(|(o, &v)| *o = round_to_word(v * 65535.0));
        }),
        Planes::Floats(d) => crate::parx::chunks_exact_mut_enum_init(&mut d[c][..w * h], w, buffer, |y, out, row| {
            corrected(y, &|v| v.iter_mut().zip(&*out).for_each(|(v, &x)| *v = f64::from(x)), row);
            out.iter_mut().zip(&*row).for_each(|(o, &v)| *o = v as f32);
        }),
    }
}

/// Name of channel `c` in the log (`channel_number_to_name`, or `monochrome`).
pub fn channel_name(c: usize, nch: usize) -> &'static str {
    if nch <= 1 {
        return "monochrome";
    }
    match c {
        0 => "red",
        1 => "green",
        _ => "blue",
    }
}

/// Fits the model on every channel and subtracts it (`remove_gradient_from_image` when
/// `log_channels`, `background_image_hook` otherwise), given the samples. `messages` receives
/// the per-channel log lines of the single-image command.
#[allow(clippy::too_many_arguments)]
pub fn apply(
    p: &mut Planes,
    w: usize,
    h: usize,
    samples: &[Sample],
    model: Model,
    mut dither: Option<&mut Dither>,
    log_channels: bool,
    messages: &mut Vec<String>,
) -> Result<(), String> {
    let nch = p.channels();
    let empty = empty_pixels(p, w, h);
    let mean = background_mean(samples, nch);
    let surfaces = match model {
        Model::Rbf(s) => rbf_surfaces(samples, nch.min(3), w, h, s)?,
        Model::Polynomial(_) => Vec::new(),
    };
    let backgrounds = crate::parx::task_range(nch, |c| match model {
        Model::Polynomial(d) => polynomial_background(samples, c, d),
        Model::Rbf(_) => Ok(Surface::Pixels(rbf_background(&surfaces[c], w, h))),
    });
    for (c, bg) in backgrounds.into_iter().enumerate() {
        let bg = bg?;
        if log_channels {
            messages.push(format!("Background extraction from {} channel.", channel_name(c, nch)));
        }
        subtract(p, w, h, c, &bg, mean, dither.as_deref_mut());
    }
    // the border of an alignment is not sky: it stays empty
    if let Some(empty) = empty {
        match p {
            Planes::Words(d) => d.iter_mut().for_each(|c| blank(c, &empty)),
            Planes::Floats(d) => d.iter_mut().for_each(|c| blank(c, &empty)),
        }
    }
    Ok(())
}

/// The empty border of the planes, in their own order.
fn empty_pixels(p: &Planes, w: usize, h: usize) -> Option<Vec<bool>> {
    astrot_core::empty_border(w, h, |i| match p {
        Planes::Words(d) => d.iter().all(|c| c[i] == 0),
        Planes::Floats(d) => d.iter().all(|c| c[i] == 0.0),
    })
}

fn blank<T: Default>(plane: &mut [T], empty: &[bool]) {
    plane.iter_mut().zip(empty).filter(|(_, e)| **e).for_each(|(v, _)| *v = T::default());
}

/// `rescale_sample_list_for_cfa`: the samples of a full CFA image moved to half coordinates of
/// a sub-channel (clamped inside it) and re-measured on its luminance.
pub fn rescale_samples_for_cfa(samples: &[Sample], sub: &Planes, w: usize, h: usize) -> Vec<Sample> {
    let image = luminance(sub, w, h);
    let radius = (SAMPLE_SIZE / 2) as i32;
    let (nx, ny) = (w as i32, h as i32);
    samples
        .iter()
        .filter_map(|s| {
            let x = (nx - 1 - radius).min(radius.max(round_to_int(f64::from(s.x as f32 / 2.0))));
            let y = (ny - 1 - radius).min(radius.max(round_to_int(f64::from(s.y as f32 / 2.0))));
            get_sample(&image, x, y, w, h)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: usize, h: usize) -> Vec<f32> {
        (0..w * h).map(|i| 0.1 + 0.0004 * (i % w) as f32 + 0.0002 * (i / w) as f32).collect()
    }

    /// A frame more than half empty after an alignment: the gradient of the rest goes, the border
    /// stays empty.
    #[test]
    fn the_empty_border_is_not_measured() {
        let (w, h) = (400, 300);
        let sky = gradient(w, h);
        let mut p = Planes::Floats(vec![sky.iter().enumerate().map(|(i, v)| if i % w < 220 { 0.0 } else { *v }).collect()]);
        let samples = generate_samples(&p, w, h, 10, 2.0).unwrap_or_default();
        assert_eq!(apply(&mut p, w, h, &samples, Model::Polynomial(1), None, false, &mut Vec::new()), Ok(()));
        let d = if let Planes::Floats(d) = &p { d.clone() } else { vec![Vec::new()] };
        assert_eq!(d[0].len(), w * h);
        let (mut low, mut high) = (f32::MAX, 0.0f32);
        for (i, v) in d[0].iter().enumerate() {
            if i % w < 220 {
                assert_eq!(*v, 0.0);
            } else {
                (low, high) = (low.min(*v), high.max(*v));
            }
        }
        assert!(low > 0.1 && high - low < 0.004, "{low} .. {high}");
    }

    /// The numbers of the dithering are those of a single run over the pixels, in their order.
    #[test]
    fn the_rows_of_the_dithering_follow_each_other() {
        let (w, h) = (37, 11);
        let (mut serial, mut by_rows) = (Dither::new(77), Dither::new(77));
        for mut row in by_rows.rows(w, h) {
            for _ in 0..w {
                assert_eq!(row.next_u32(), serial.next_u32());
            }
        }
        assert_eq!(by_rows.state, serial.state);
    }

    #[test]
    fn a_narrow_tall_frame_does_not_hang_the_sample_grid() {
        // 3 x 40 with the default 20 boxes per line: the spacing of the reference is below
        // `-SAMPLE_SIZE`, where its row count never ends. The call has to return.
        let (w, h) = (3, 40);
        let p = Planes::Floats(vec![gradient(w, h)]);
        let _ = generate_samples(&p, w, h, 20, 1.0);
    }

    #[test]
    fn linear_gradient_is_removed_by_a_degree_one_model() {
        let (w, h) = (320, 240);
        let mut p = Planes::Floats(vec![gradient(w, h)]);
        let samples = generate_samples(&p, w, h, 10, 1.0).unwrap_or_default();
        assert!(samples.len() > 20);
        let mut msgs = Vec::new();
        assert!(apply(&mut p, w, h, &samples, Model::Polynomial(1), None, true, &mut msgs).is_ok());
        let Planes::Floats(out) = &p else { return };
        let (lo, hi) = out[0].iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        assert!(hi - lo < 1e-4, "residual range {}", hi - lo);
        assert_eq!(msgs, vec!["Background extraction from monochrome channel.".to_string()]);
    }

    #[test]
    fn explicit_positions_are_measured_where_the_caller_asks() {
        let (w, h) = (200, 160);
        let p = Planes::Floats(vec![gradient(w, h)]);
        // A whole sample box fits only away from the border.
        let asked = [(100, 80), (2, 2), (60, 120), (20, 20), (180, 140)];
        let samples = samples_at_positions(&p, w, h, &asked).unwrap_or_default();
        assert_eq!(samples.len(), 4, "the box at 2,2 does not fit inside the frame");
        assert_eq!((samples[0].x, samples[0].y), (100, 80));
        assert_eq!((samples[1].x, samples[1].y), (60, 120));
        // The boxes are measured on the luminance, whose rows run top down: the ramp of the
        // fixture is `0.1 + 0.0004 x + 0.0002 (h - 1 - y)` in those coordinates, and the median
        // of a symmetric box is the value at its centre.
        let expect = |x: f64, y: f64| 0.1 + 0.0004 * x + 0.0002 * (h as f64 - 1.0 - y);
        assert!((samples[0].median[0] - expect(100.0, 80.0)).abs() < 1e-5, "{}", samples[0].median[0]);
        assert!((samples[1].median[0] - expect(60.0, 120.0)).abs() < 1e-5, "{}", samples[1].median[0]);
        // The medians of the asked boxes flatten the gradient through the polynomial model.
        let mut q = p.clone();
        let mut msgs = Vec::new();
        assert!(apply(&mut q, w, h, &samples, Model::Polynomial(1), None, false, &mut msgs).is_ok());
        // Nothing inside the frame: an error rather than an empty model.
        assert_eq!(samples_at_positions(&p, w, h, &[(1, 1)]).err(), Some("none of the given samples fits inside the image"));
    }

    #[test]
    fn rbf_flattens_a_smooth_gradient() {
        let (w, h) = (200, 160);
        let mut p = Planes::Floats(vec![gradient(w, h)]);
        let samples = generate_samples(&p, w, h, 8, 1.0).unwrap_or_default();
        let mut msgs = Vec::new();
        assert!(apply(&mut p, w, h, &samples, Model::Rbf(0.5), None, false, &mut msgs).is_ok());
        let Planes::Floats(out) = &p else { return };
        let (lo, hi) = out[0][w * 20..w * 140].iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        assert!(hi - lo < 0.01, "residual range {}", hi - lo);
    }
}
