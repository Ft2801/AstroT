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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! The optional stages of the `spcc` calibration: a background model removed before the stars
//! are measured, the full 3 x 3 colour matrix fitted in the R/G, B/G ratio space, and the
//! extraction of the chromatic gradient left after the calibration.
//!
//! All of them are off by default, so a `spcc` without these options keeps its result.

use astrot_ops::spcc_gaia::Sample;

/// The background model removed from every channel before the stars are measured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BgMethod {
    /// No model: the flat background of the calibration alone.
    #[default]
    None,
    /// A constant per channel.
    Simple,
    /// A polynomial surface of the given degree (2 or 3).
    Poly(u8),
}

impl BgMethod {
    /// The method named in `-bgmethod=`.
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "none" | "" => Some(Self::None),
            "simple" => Some(Self::Simple),
            "poly2" => Some(Self::Poly(2)),
            "poly3" => Some(Self::Poly(3)),
            _ => None,
        }
    }

    /// The degree of the surface, `None` when the method fits no model.
    fn degree(self) -> Option<u8> {
        match self {
            Self::None => None,
            Self::Simple => Some(0),
            Self::Poly(d) => Some(d),
        }
    }
}

/// The exponents `(i, j)` of the terms `x^i y^j` of a polynomial of the given degree.
fn terms(degree: u8) -> Vec<(i32, i32)> {
    let d = i32::from(degree);
    (0..=d).flat_map(|i| (0..=d - i).map(move |j| (i, j))).collect()
}

/// Solves the square system `a x = b` by Gaussian elimination with partial pivoting.
fn solve_linear(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let pivot = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-12 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        for row in col + 1..n {
            let f = a[row][col] / a[col][col];
            let pivot_row = a[col].clone();
            crate::parx::each_mut_zip(&mut (a[row][col..])[..], &(pivot_row[col..])[..], |dst, src| {
                *dst -= f * src;
            });
            b[row] -= f * b[col];
        }
    }
    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let tail: f64 = (row + 1..n).map(|k| a[row][k] * x[k]).sum();
        x[row] = (b[row] - tail) / a[row][row];
    }
    Some(x)
}

/// One cell of the grid the surfaces are fitted on.
struct Cell {
    x: f64,
    y: f64,
    value: f64,
}

/// The grid cells of a plane: the median of the darker half of every cell, so the stars do not
/// lift the model. Coordinates are normalised to `[-1, 1]`.
fn grid(plane: &[f32], w: usize, h: usize, side: usize) -> Vec<Cell> {
    let (cw, ch) = ((w / side).max(1), (h / side).max(1));
    let mut cells = Vec::new();
    for gy in 0..side.min(h) {
        for gx in 0..side.min(w) {
            let (x0, y0) = (gx * cw, gy * ch);
            let (x1, y1) = (if gx + 1 == side { w } else { x0 + cw }, if gy + 1 == side { h } else { y0 + ch });
            let mut v: Vec<f32> = Vec::with_capacity((x1 - x0) * (y1 - y0));
            for y in y0..y1 {
                v.extend(plane[y * w + x0..y * w + x1].iter().copied().filter(|p| p.is_finite()));
            }
            if v.len() < 4 {
                continue;
            }
            crate::parx::sort_total(&mut v[..]);
            let dark = &v[..(v.len() / 2).max(1)];
            let value = f64::from(dark[dark.len() / 2]);
            let cx = (x0 + x1) as f64 / 2.0;
            let cy = (y0 + y1) as f64 / 2.0;
            cells.push(Cell { x: cx / w as f64 * 2.0 - 1.0, y: cy / h as f64 * 2.0 - 1.0, value });
        }
    }
    cells
}

/// The polynomial surface fitted to the cells, rejecting the cells that stand out of it over three
/// passes. Returns the coefficients in the order of [`terms`].
fn fit_cells(cells: &[Cell], degree: u8) -> Option<Vec<f64>> {
    let t = terms(degree);
    if cells.len() < t.len() + 2 {
        return None;
    }
    let mut keep = vec![true; cells.len()];
    let mut coeff = None;
    for _ in 0..3 {
        let n = t.len();
        let mut ata = vec![vec![0.0; n]; n];
        let mut atb = vec![0.0; n];
        for (cell, _) in cells.iter().zip(&keep).filter(|(_, k)| **k) {
            let basis: Vec<f64> = crate::parx::map_collect(&t[..], |&(i, j)| cell.x.powi(i) * cell.y.powi(j));
            for r in 0..n {
                for c in 0..n {
                    ata[r][c] += basis[r] * basis[c];
                }
                atb[r] += basis[r] * cell.value;
            }
        }
        let c = solve_linear(ata, atb)?;
        let residual: Vec<f64> = crate::parx::map_collect(cells, |cell| cell.value - evaluate(&t, &c, cell.x, cell.y));
        let used: Vec<f64> = residual.iter().zip(&keep).filter(|(_, k)| **k).map(|(r, _)| *r).collect();
        let mean = used.iter().sum::<f64>() / used.len().max(1) as f64;
        let sigma = (used.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / used.len().max(1) as f64).sqrt();
        crate::parx::each_mut_zip(&mut (keep)[..], &(residual)[..], |k, r| {
            *k = (r - mean).abs() <= 2.0 * sigma.max(1e-9);
        });
        coeff = Some(c);
        if keep.iter().filter(|k| **k).count() < t.len() + 2 {
            break;
        }
    }
    coeff
}

fn evaluate(t: &[(i32, i32)], c: &[f64], x: f64, y: f64) -> f64 {
    t.iter().zip(c).map(|(&(i, j), k)| k * x.powi(i) * y.powi(j)).sum()
}

/// The surface model of a plane, `None` when the fit is not possible.
fn surface(plane: &[f32], w: usize, h: usize, degree: u8) -> Option<Vec<f32>> {
    let side = 16usize.min(w).min(h);
    let cells = grid(plane, w, h, side);
    let coeff = fit_cells(&cells, degree)?;
    let t = terms(degree);
    let mut out = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut (out)[..], w, |y, row_out| {
        if y >= h {
            return;
        }
        let ny = (y as f64 + 0.5) / h as f64 * 2.0 - 1.0;
        for x in 0..w {
            let nx = (x as f64 + 0.5) / w as f64 * 2.0 - 1.0;
            row_out[x] = evaluate(&t, &coeff, nx, ny) as f32;
        }
    });
    Some(out)
}

/// Removes the background model from the three planes, keeping the level of each channel: only
/// the variation of the model across the frame is taken away. Returns whether a model was
/// removed on every channel.
pub fn remove_background(planes: &mut [&mut [f32]; 3], w: usize, h: usize, method: BgMethod) -> bool {
    let Some(degree) = method.degree() else {
        return false;
    };
    let mut models = Vec::with_capacity(3);
    for p in planes.iter() {
        match surface(p, w, h, degree) {
            Some(m) => models.push(m),
            None => return false,
        }
    }
    for (p, m) in planes.iter_mut().zip(&models) {
        let level = m.iter().map(|v| f64::from(*v)).sum::<f64>() / m.len().max(1) as f64;
        crate::parx::each_mut_zip(p, m, |v, s| {
            *v -= *s - level as f32;
        });
    }
    true
}

/// The matrix that maps the image to the catalogue in the R/G, B/G ratio space, with the green row
/// fixed: `R' = a R + b G + c B` and `B' = d R + e G + f B`, rows scaled to the white reference.
/// The fit is a least squares of the star ratios with two passes of 2.5 sigma clipping.
pub fn fit_matrix(samples: &[Sample], wrg: f64, wbg: f64) -> Option<[[f64; 3]; 3]> {
    if samples.len() < 6 {
        return None;
    }
    // catalogue ratio = p0 * img_rg + p1 * img_bg + p2
    let fit = |pick: fn(&Sample) -> f64| -> Option<[f64; 3]> {
        let mut keep = vec![true; samples.len()];
        let mut best = None;
        for _ in 0..3 {
            let mut ata = vec![vec![0.0; 3]; 3];
            let mut atb = vec![0.0; 3];
            for s in samples.iter().zip(&keep).filter(|(_, k)| **k).map(|(s, _)| s) {
                let row = [s.img_rg, s.img_bg, 1.0];
                for r in 0..3 {
                    for c in 0..3 {
                        ata[r][c] += row[r] * row[c];
                    }
                    atb[r] += row[r] * pick(s);
                }
            }
            let p = solve_linear(ata, atb)?;
            let res: Vec<f64> = crate::parx::map_collect(samples, |s| pick(s) - (p[0] * s.img_rg + p[1] * s.img_bg + p[2]));
            let used: Vec<f64> = res.iter().zip(&keep).filter(|(_, k)| **k).map(|(r, _)| *r).collect();
            let sigma = (used.iter().map(|r| r * r).sum::<f64>() / used.len().max(1) as f64).sqrt();
            crate::parx::each_mut_zip(&mut (keep)[..], &(res)[..], |k, r| {
                *k = r.abs() <= 2.5 * sigma.max(1e-9);
            });
            best = Some([p[0], p[1], p[2]]);
            if keep.iter().filter(|k| **k).count() < 6 {
                break;
            }
        }
        best
    };
    let r = fit(|s| s.cat_rg)?;
    let b = fit(|s| s.cat_bg)?;
    // R' / G = r0 R/G + r1 B/G + r2  ->  R' = r0 R + r1 B + r2 G; the white reference then
    // brings the neutral object to equal channels.
    let (kr, kb) = (1.0 / wrg, 1.0 / wbg);
    let m = [[kr * r[0], kr * r[2], kr * r[1]], [0.0, 1.0, 0.0], [kb * b[0], kb * b[2], kb * b[1]]];
    // The red row keeps the order (R, G, B): the coefficients above are (R, G, B) already.
    m.iter().flatten().all(|v| v.is_finite()).then_some(m)
}

/// Applies the matrix to the three planes, the background `bg` of each channel kept in place.
pub fn apply_matrix(planes: &mut [&mut [f32]; 3], m: &[[f64; 3]; 3], bg: [f64; 3]) {
    let n = planes[0].len();
    for i in 0..n {
        let v = [f64::from(planes[0][i]) - bg[0], f64::from(planes[1][i]) - bg[1], f64::from(planes[2][i]) - bg[2]];
        for ((plane, row), offset) in planes.iter_mut().zip(m).zip(bg) {
            plane[i] = (row[0] * v[0] + row[1] * v[1] + row[2] * v[2] + offset) as f32;
        }
    }
}

/// Removes the chromatic gradient: the smooth variation of the R/G and B/G ratios across the
/// frame, fitted as a surface of the given degree and taken out of the red and blue channels.
pub fn remove_chromatic_gradient(planes: &mut [&mut [f32]; 3], w: usize, h: usize, degree: u8) -> bool {
    let green: Vec<f32> = planes[1].to_vec();
    let mut models = Vec::new();
    for c in [0usize, 2] {
        let ratio: Vec<f32> = planes[c].iter().zip(&green).map(|(x, g)| if *g > 1e-6 { x / g } else { f32::NAN }).collect();
        match surface(&ratio, w, h, degree.max(1)) {
            Some(m) => models.push((c, m)),
            None => return false,
        }
    }
    for (c, m) in models {
        let level = m.iter().map(|v| f64::from(*v)).sum::<f64>() / m.len().max(1) as f64;
        for ((v, g), s) in planes[c].iter_mut().zip(&green).zip(&m) {
            *v -= *g * (*s - level as f32);
        }
    }
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_tilted_background_is_taken_out_and_the_level_is_kept() {
        let (w, h) = (96usize, 96usize);
        let make = |level: f32, slope: f32| -> Vec<f32> { (0..w * h).map(|i| level + slope * (i % w) as f32 / w as f32).collect() };
        let (mut a, mut b, mut c) = (make(0.2, 0.1), make(0.3, 0.05), make(0.25, 0.2));
        let mut planes: [&mut [f32]; 3] = [&mut a, &mut b, &mut c];
        assert!(remove_background(&mut planes, w, h, BgMethod::Poly(2)));
        for p in planes.iter() {
            let (first, last) = (p[0], p[w - 1]);
            assert!((first - last).abs() < 1e-3, "the tilt is gone: {first} {last}");
        }
        assert!((a[0] - 0.25).abs() < 0.02, "the mean level stays: {}", a[0]);
    }

    #[test]
    fn the_matrix_fit_recovers_a_known_mixing() {
        // image ratios are the catalogue ones mixed: img_rg = 0.5 cat_rg + 0.2 cat_bg + 0.1.
        let mut samples = Vec::new();
        for i in 0..40 {
            let rg = 0.6 + 0.03 * f64::from(i % 8);
            let bg = 0.5 + 0.04 * f64::from(i / 8);
            samples.push(Sample { cat_rg: rg, cat_bg: bg, img_rg: 0.5 * rg + 0.2 * bg + 0.1, img_bg: 0.1 * rg + 0.7 * bg + 0.05 });
        }
        let m = fit_matrix(&samples, 1.0, 1.0).unwrap();
        // applying the matrix to the image ratios gives back the catalogue ones.
        let s = samples[17];
        let (r, g, b) = (s.img_rg, 1.0, s.img_bg);
        let out_r = m[0][0] * r + m[0][1] * g + m[0][2] * b;
        let out_b = m[2][0] * r + m[2][1] * g + m[2][2] * b;
        assert!((out_r - s.cat_rg).abs() < 1e-6, "{out_r} vs {}", s.cat_rg);
        assert!((out_b - s.cat_bg).abs() < 1e-6, "{out_b} vs {}", s.cat_bg);
    }

    #[test]
    fn the_chromatic_gradient_of_the_red_channel_is_removed() {
        let (w, h) = (96usize, 96usize);
        let mut g = vec![0.4f32; w * h];
        let mut r: Vec<f32> = (0..w * h).map(|i| 0.4 * (1.0 + 0.2 * (i % w) as f32 / w as f32)).collect();
        let mut b = vec![0.4f32; w * h];
        let mut planes: [&mut [f32]; 3] = [&mut r, &mut g, &mut b];
        assert!(remove_chromatic_gradient(&mut planes, w, h, 2));
        assert!((planes[0][0] - planes[0][w - 1]).abs() < 2e-3);
    }
}
