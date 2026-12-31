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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! Narrowband Extraction (`nbextract.py` of the reference suite): the two emission lines a colour
//! frame taken through a dual band filter is a mixture of.
//!
//! - The mixing matrix (what each of the three channels sees of each line) is fitted on the stars
//!   of the frame that have a Gaia XP spectrum (`_calibrate_mixing_matrix`, `fit_mixing_matrix`):
//!   the spectrum integrated over the two passbands against the fluxes of an aperture. The spectra
//!   are the ones of the Gaia Local Library, where the ones of the field are downloaded when missing.
//! - The extraction (`_extract_channels`) takes the floor of every channel away, solves the system
//!   pixel by pixel, brings the result and the raw channel of the line to the median of the
//!   source, blends them by the weights Q and puts the floor back.
//! - Where the matrix cannot be fitted the stellar colour mixing stands in (`_run_wb_fallback`).
//!
//! The two lines are written as two mono files; the image is left as it is.

use astrot_core::{CardValue, Error, Image, Result};
use astrot_register::sep;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

const USAGE: &str = "nbextract [-preset=ha_oiii|sii_oiii|sii_hb|custom] [-line1=name] [-line2=name] [-center1=nm] [-center2=nm] \
[-bw1=nm] [-bw2=nm] [-maxstars=300] [-sigma=5] [-matrix=r1,r2,g1,g2,b1,b2] [-q1=0..1] [-q2=0..1] [-nomatch] [-fallback] \
[-calibrate] [-nocheck] [-out=prefix]";

/// The key, the names of the two lines, their centres and bandwidths in nm.
type Preset = (&'static str, [&'static str; 2], [f64; 2], [f64; 2]);

/// `FILTER_PRESETS`, `LINE_CENTERS_NM` and `DEFAULT_BW_NM`: the key, the names of the two lines,
/// their centres and their bandwidths.
const PRESETS: [Preset; 4] = [
    ("ha_oiii", ["Ha", "OIII"], [656.28, 500.70], [7.0, 6.5]),
    ("sii_oiii", ["SII", "OIII"], [671.64, 500.70], [7.0, 6.5]),
    ("sii_hb", ["SII", "Hb"], [671.64, 486.13], [7.0, 6.5]),
    ("custom", ["Line1", "Line2"], [656.28, 500.70], [7.0, 6.5]),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct NbParams {
    preset: String,
    line1: String,
    line2: String,
    center1: Option<f64>,
    center2: Option<f64>,
    bw1: Option<f64>,
    bw2: Option<f64>,
    maxstars: f64,
    sigma: f64,
    /// The six sensitivities, or nothing to fit them.
    matrix: String,
    q1: Option<f64>,
    q2: Option<f64>,
    /// "Match output median to source".
    #[serde(rename = "match")]
    match_median: bool,
    fallback: bool,
    /// Fit the matrix and stop there.
    calibrate: bool,
    /// Fit the matrix even when the plate solution does not fit the stars.
    nocheck: bool,
    out: String,
}

impl Default for NbParams {
    fn default() -> Self {
        Self {
            preset: "ha_oiii".into(),
            line1: String::new(),
            line2: String::new(),
            center1: None,
            center2: None,
            bw1: None,
            bw2: None,
            maxstars: 300.0,
            sigma: 5.0,
            matrix: String::new(),
            q1: None,
            q2: None,
            match_median: true,
            fallback: false,
            calibrate: false,
            nocheck: false,
            out: String::new(),
        }
    }
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p = NbParams::default();
    for a in args {
        let Some((key, value)) = a.strip_prefix('-').map(|s| s.split_once('=').unwrap_or((s, ""))) else {
            return Err(words::usage_err(USAGE));
        };
        match key {
            "preset" => p.preset = value.to_ascii_lowercase(),
            "line1" => p.line1 = value.to_string(),
            "line2" => p.line2 = value.to_string(),
            "center1" => p.center1 = Some(words::num(value, "center1")?),
            "center2" => p.center2 = Some(words::num(value, "center2")?),
            "bw1" => p.bw1 = Some(words::num(value, "bw1")?),
            "bw2" => p.bw2 = Some(words::num(value, "bw2")?),
            "maxstars" => p.maxstars = words::num(value, "maxstars")?,
            "sigma" => p.sigma = words::num(value, "sigma")?,
            "matrix" => p.matrix = value.to_string(),
            "q1" => p.q1 = Some(words::num(value, "q1")?),
            "q2" => p.q2 = Some(words::num(value, "q2")?),
            "nomatch" if value.is_empty() => p.match_median = false,
            "fallback" if value.is_empty() => p.fallback = true,
            "calibrate" if value.is_empty() => p.calibrate = true,
            "nocheck" if value.is_empty() => p.nocheck = true,
            "out" => p.out = value.to_string(),
            _ => return Err(Error::param("nbextract", format!("Unknown parameter {a}, aborting."))),
        }
    }
    check(&p)?;
    ser(&p)
}

fn check(p: &NbParams) -> Result<()> {
    if !PRESETS.iter().any(|f| f.0 == p.preset) {
        return Err(Error::param("preset", "the filter is ha_oiii, sii_oiii, sii_hb or custom"));
    }
    let range = |key: &'static str, v: Option<f64>, lo: f64, hi: f64| match v {
        Some(v) if !(lo..=hi).contains(&v) => Err(Error::param(key, format!("{key} runs from {lo} to {hi}"))),
        _ => Ok(()),
    };
    range("center1", p.center1, 400.0, 800.0)?;
    range("center2", p.center2, 400.0, 800.0)?;
    range("bw1", p.bw1, 1.0, 30.0)?;
    range("bw2", p.bw2, 1.0, 30.0)?;
    range("q1", p.q1, 0.0, 1.0)?;
    range("q2", p.q2, 0.0, 1.0)?;
    range("maxstars", Some(p.maxstars), 6.0, 2000.0)?;
    range("sigma", Some(p.sigma), 0.5, 1000.0)?;
    if !p.matrix.trim().is_empty() {
        read_matrix(&p.matrix)?;
    }
    Ok(())
}

fn read_matrix(text: &str) -> Result<Matrix> {
    let v: Vec<f64> = text
        .split([',', ';', ' '])
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().parse::<f64>().map_err(|_| Error::param("nbextract", format!("{s} is not a number"))))
        .collect::<Result<_>>()?;
    match v[..] {
        [a, b, c, d, e, f] => Ok(Matrix([[a, b], [c, d], [e, f]])),
        _ => Err(Error::param("nbextract", "the mixing matrix holds six numbers, two for each of the three channels")),
    }
}

/// The names, the centres and the bandwidths of the two lines.
struct Lines {
    names: [String; 2],
    center: [f64; 2],
    bw: [f64; 2],
}

fn lines(p: &NbParams) -> Lines {
    let f = PRESETS.iter().find(|f| f.0 == p.preset).unwrap_or(&PRESETS[0]);
    let custom = f.0 == "custom";
    let name = |given: &str, k: usize| {
        let g = given.trim();
        if custom && !g.is_empty() { g.to_string() } else { f.1[k].to_string() }
    };
    Lines {
        names: [name(&p.line1, 0), name(&p.line2, 1)],
        center: [p.center1.unwrap_or(f.2[0]), p.center2.unwrap_or(f.2[1])],
        bw: [p.bw1.unwrap_or(f.3[0]), p.bw2.unwrap_or(f.3[1])],
    }
}

// ---- the matrix -------------------------------------------------------------------------

/// The sensitivities: one pair per channel, the first line and the second one.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Matrix([[f64; 2]; 3]);

impl Matrix {
    /// The thin SVD by one sided Jacobi rotations: the two left vectors, the singular values
    /// (the greater first) and the right vectors.
    fn svd(&self) -> ([[f64; 3]; 2], [f64; 2], [[f64; 2]; 2]) {
        let mut u = [[0.0; 3]; 2];
        for (i, row) in self.0.iter().enumerate() {
            u[0][i] = row[0];
            u[1][i] = row[1];
        }
        let mut v = [[1.0, 0.0], [0.0, 1.0]];
        let dot = |a: &[f64; 3], b: &[f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        for _ in 0..60 {
            let (a, b, c) = (dot(&u[0], &u[0]), dot(&u[1], &u[1]), dot(&u[0], &u[1]));
            if c == 0.0 || c.abs() <= 1e-17 * (a * b).sqrt() {
                break;
            }
            let z = (b - a) / (2.0 * c);
            let t = z.signum() / (z.abs() + (1.0 + z * z).sqrt());
            let cs = 1.0 / (1.0 + t * t).sqrt();
            let sn = cs * t;
            for k in 0..3 {
                let (x, y) = (u[0][k], u[1][k]);
                u[0][k] = cs * x - sn * y;
                u[1][k] = sn * x + cs * y;
            }
            for k in 0..2 {
                let (x, y) = (v[0][k], v[1][k]);
                v[0][k] = cs * x - sn * y;
                v[1][k] = sn * x + cs * y;
            }
        }
        let mut s = [dot(&u[0], &u[0]).sqrt(), dot(&u[1], &u[1]).sqrt()];
        if s[1] > s[0] {
            s.swap(0, 1);
            u.swap(0, 1);
            v.swap(0, 1);
        }
        for (vec, s) in u.iter_mut().zip(s) {
            if s > 0.0 {
                for x in vec {
                    *x /= s;
                }
            }
        }
        (u, s, v)
    }

    /// `np.linalg.cond`.
    fn condition(&self) -> f64 {
        let (_, s, _) = self.svd();
        if s[1] > 0.0 { s[0] / s[1] } else { f64::INFINITY }
    }

    /// `np.linalg.pinv`: singular values under `1e-15` of the greatest are left out.
    fn pinv(&self) -> [[f64; 3]; 2] {
        let (u, s, v) = self.svd();
        let mut p = [[0.0; 3]; 2];
        for k in 0..2 {
            if s[k] <= 1e-15 * s[0] {
                continue;
            }
            for (i, row) in p.iter_mut().enumerate() {
                for (j, x) in row.iter_mut().enumerate() {
                    *x += v[k][i] / s[k] * u[k][j];
                }
            }
        }
        p
    }

    /// `np.argmax` of a column.
    fn dominant(&self, line: usize) -> usize {
        let mut best = 0;
        for i in 1..3 {
            if self.0[i][line] > self.0[best][line] {
                best = i;
            }
        }
        best
    }

    /// `raw_prior_from_matrix`: the channel of a line, and the second one when the two are within
    /// five percentage points and are averaged.
    fn prior(&self, line: usize) -> (usize, Option<usize>) {
        let col = [self.0[0][line], self.0[1][line], self.0[2][line]];
        let total = col[0] + col[1] + col[2];
        if total <= 0.0 {
            return (self.dominant(line), None);
        }
        let pct = col.map(|v| 100.0 * v / total);
        let mut order = [0usize, 1, 2];
        order.sort_by(|i, j| pct[*i].total_cmp(&pct[*j]));
        let (best, second) = (order[2], order[1]);
        (best, (pct[best] - pct[second] <= 5.0).then_some(second))
    }
}

/// `auto_q_per_channel`, rounded as the spin boxes of the window hold it.
fn auto_q(m: &Matrix) -> [f64; 2] {
    let (_, s, _) = m.svd();
    let k = m.condition();
    let q_global = (1.0 / (1.0 + 0.1 * k)).clamp(0.2, 0.9);
    let ratio = if s[0] > 0.0 { s[1] / s[0] } else { 0.0 };
    let q2_svd = (q_global * ratio).clamp(0.2, 0.9);
    let dom = m.dominant(1);
    let others: Vec<f64> = (0..3).filter(|i| *i != dom).map(|i| m.0[i][1]).collect();
    let sum = others[0].abs() + others[1].abs();
    let similarity = if sum > 1e-10 { 1.0 - (others[0] - others[1]).abs() / sum } else { 1.0 };
    let q2 = (q2_svd * (1.0 - similarity * similarity * 0.8)).clamp(0.2, 0.9);
    [q_global, q2].map(|q| (q * 100.0).round() / 100.0)
}

/// `condition_number_warning`.
fn condition_warning(k: f64) -> Option<String> {
    if k >= 100.0 {
        Some(format!(
            "Condition number is {k:.1}: channel separation is too poor for a reliable extraction (noise amplified {:.0} times); the stellar flux color mixing fallback will give better results.",
            k * k
        ))
    } else if k >= 25.0 {
        Some(format!("Condition number is {k:.1}: moderate channel overlap, the weights Q have been set conservatively."))
    } else {
        None
    }
}

// ---- the calibration --------------------------------------------------------------------

/// A calibration star: the integrals of its spectrum over the two passbands and its fluxes.
#[derive(Debug, Clone, Copy, Serialize)]
struct Record {
    x: f64,
    y: f64,
    s: [f64; 2],
    rgb: [f64; 3],
}

/// `np.trapezoid`.
fn trapz(wl: &[f64], fl: &[f64]) -> f64 {
    wl.windows(2).zip(fl.windows(2)).map(|(x, y)| (x[1] - x[0]) * (y[1] + y[0]) / 2.0).sum()
}

/// `np.interp` at one point inside or outside the samples.
fn interp(x: f64, xs: &[f64], ys: &[f64], outside: Option<f64>) -> f64 {
    let (Some(first), Some(last)) = (xs.first(), xs.last()) else { return 0.0 };
    if x < *first {
        return outside.unwrap_or(ys[0]);
    }
    if x > *last {
        return outside.unwrap_or(ys[ys.len() - 1]);
    }
    let j = xs.partition_point(|v| *v <= x).saturating_sub(1);
    if j + 1 >= xs.len() || xs[j] == x {
        return ys[j];
    }
    let slope = (ys[j + 1] - ys[j]) / (xs[j + 1] - xs[j]);
    slope * (x - xs[j]) + ys[j]
}

/// `integrate_sed_over_window`.
fn integrate_window(wl: &[f64], fl: &[f64], center: f64, bw: f64) -> f64 {
    let (lo, hi) = (center - bw * 0.5, center + bw * 0.5);
    let inside: Vec<usize> = (0..wl.len()).filter(|i| wl[*i] >= lo && wl[*i] <= hi).collect();
    let (Some(&a), Some(&b)) = (inside.first(), inside.last()) else {
        return interp(center, wl, fl, Some(0.0)) * bw;
    };
    let (mut x, mut y) = (wl[a..=b].to_vec(), fl[a..=b].to_vec());
    if x[0] > lo {
        x.insert(0, lo);
        y.insert(0, interp(lo, wl, fl, None));
    }
    if x[x.len() - 1] < hi {
        x.push(hi);
        y.push(interp(hi, wl, fl, None));
    }
    trapz(&x, &y)
}

fn median(v: &[f64]) -> f64 {
    let mut t = v.to_vec();
    let n = t.len();
    let Some((lo, hi)) = crate::parx::mid_pair_total64(&mut t[..]) else { return f64::NAN };
    if n % 2 == 1 { hi } else { (lo + hi) / 2.0 }
}

/// `scipy.optimize.nnls` of two columns: the least squares solution, or the one of the column
/// left when the other is pushed to zero.
fn nnls2(x: &[[f64; 2]], y: &[f64]) -> [f64; 2] {
    let (mut a, mut b, mut c, mut p, mut q) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (r, v) in x.iter().zip(y) {
        a += r[0] * r[0];
        b += r[0] * r[1];
        c += r[1] * r[1];
        p += r[0] * v;
        q += r[1] * v;
    }
    let det = a * c - b * b;
    if det > 1e-14 * a * c {
        // the normal equations, then one step of refinement on the residual
        let solve = |p: f64, q: f64| [(c * p - b * q) / det, (a * q - b * p) / det];
        let mut s = solve(p, q);
        let (mut rp, mut rq) = (0.0, 0.0);
        for (r, v) in x.iter().zip(y) {
            let e = v - r[0].mul_add(s[0], r[1] * s[1]);
            rp += r[0] * e;
            rq += r[1] * e;
        }
        let d = solve(rp, rq);
        s = [s[0] + d[0], s[1] + d[1]];
        if s[0] >= 0.0 && s[1] >= 0.0 {
            return s;
        }
    }
    let one = if a > 0.0 { (p / a).max(0.0) } else { 0.0 };
    let two = if c > 0.0 { (q / c).max(0.0) } else { 0.0 };
    let residual = |s: [f64; 2]| x.iter().zip(y).map(|(r, v)| (v - r[0] * s[0] - r[1] * s[1]).powi(2)).sum::<f64>();
    if residual([one, 0.0]) <= residual([0.0, two]) { [one, 0.0] } else { [0.0, two] }
}

/// `fit_mixing_matrix`: the matrix and how many stars the sigma clipping left.
fn fit_matrix(stars: &[Record]) -> Option<(Matrix, usize)> {
    if stars.is_empty() {
        return None;
    }
    let scale = |v: Vec<f64>| {
        let m = if v.iter().any(|x| *x > 0.0) { median(&v) } else { 1.0 };
        if m <= 0.0 { 1.0 } else { m }
    };
    let ss = [0, 1].map(|k| scale(stars.iter().map(|s| s.s[k]).collect()));
    let cs = [0, 1, 2].map(|k| scale(stars.iter().map(|s| s.rgb[k]).collect()));
    let x: Vec<[f64; 2]> = stars.iter().map(|s| [s.s[0] / ss[0], s.s[1] / ss[1]]).collect();
    let y: Vec<[f64; 3]> = stars.iter().map(|s| [s.rgb[0] / cs[0], s.rgb[1] / cs[1], s.rgb[2] / cs[2]]).collect();
    let mut keep = vec![true; stars.len()];
    let mut a = [[0.0; 2]; 3];
    for _ in 0..3 {
        let kept: Vec<usize> = (0..stars.len()).filter(|i| keep[*i]).collect();
        let xk: Vec<[f64; 2]> = kept.iter().map(|i| x[*i]).collect();
        for (c, row) in a.iter_mut().enumerate() {
            let yk: Vec<f64> = kept.iter().map(|i| y[*i][c]).collect();
            *row = nnls2(&xk, &yk);
        }
        let res: Vec<f64> = x
            .iter()
            .zip(&y)
            .map(|(x, y)| {
                let mut sum = 0.0;
                for c in 0..3 {
                    let p = x[0] * a[c][0] + x[1] * a[c][1];
                    sum += if p > 0.0 { (y[c] - p).abs() / p } else { 0.0 };
                }
                sum / 3.0
            })
            .collect();
        let of_kept: Vec<f64> = kept.iter().map(|i| res[*i]).collect();
        let med = median(&of_kept);
        let mad = median(&of_kept.iter().map(|v| (v - med).abs()).collect::<Vec<_>>()) * 1.4826;
        if mad <= 0.0 {
            break;
        }
        let new: Vec<bool> = (0..stars.len()).map(|i| keep[i] && res[i] < med + 3.0 * mad).collect();
        let left = new.iter().filter(|k| **k).count();
        if left == kept.len() || left < 6 {
            break;
        }
        keep = new;
    }
    let mut m = [[0.0; 2]; 3];
    for (c, row) in m.iter_mut().enumerate() {
        for (k, v) in row.iter_mut().enumerate() {
            *v = a[c][k] * cs[c] / ss[k];
        }
    }
    let m = Matrix(m);
    if m.0.iter().flatten().any(|v| !v.is_finite()) || m.condition() > 1e8 {
        return None;
    }
    Some((m, keep.iter().filter(|k| **k).count()))
}

/// What the calibration found.
struct Calibration {
    matrix: Matrix,
    used: usize,
    stars: usize,
    matched: usize,
    records: Vec<Record>,
}

/// The planes of the image, rows top down.
fn planes_top_down(img: &Image) -> Vec<Vec<f32>> {
    let (w, h) = (img.width(), img.height());
    let flip = !img.meta.display_top_down;
    img.planes()
        .map(|p| {
            if flip {
                let mut out = vec![0.0f32; w * h];
                crate::parx::chunks_mut_enum(&mut out[..], w, |y, row| {
                    row.copy_from_slice(&p[(h - 1 - y) * w..(h - y) * w]);
                });
                out
            } else {
                p.to_vec()
            }
        })
        .collect()
}

/// The spectra of the field: the ones of the library, or downloaded when it holds too few. An
/// image that is not plate solved has none, and the calibration says so.
fn field_spectra(e: &Engine, img: &Image) -> Result<Vec<astrot_ops::spcc_gaia::XpStar>> {
    let Some(wcs) = astrot_core::wcs::Wcs::from_meta(&img.meta) else { return Ok(Vec::new()) };
    let (w, h) = (img.width() as f64, img.height() as f64);
    let inside = |s: &&astrot_ops::spcc_gaia::XpStar| {
        wcs.world_to_pixel(s.ra, s.dec).is_some_and(|[x, y]| (1.0..=w).contains(&x) && (1.0..=h).contains(&y))
    };
    let table = super::spectral::load_xp_table();
    if table.iter().filter(inside).count() >= 6 {
        return Ok(table);
    }
    super::gaia_library::download_field_spectra(e, img)?;
    Ok(super::spectral::load_xp_table())
}

/// `_calibrate_mixing_matrix`: the stars of the frame with an XP spectrum, their photometry and
/// the matrix. The error tells why there is none.
fn calibrate(img: &Image, p: &NbParams, l: &Lines, table: &[astrot_ops::spcc_gaia::XpStar]) -> Result<Calibration> {
    let fail = |m: String| Error::param("nbextract", m);
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta)
        .ok_or_else(|| fail("the mixing matrix is fitted on the stars of the image: it must be plate solved".into()))?;
    let (w, h) = (img.width(), img.height());
    let bottom_up = !img.meta.display_top_down;
    // `_make_working_base_for_sep` and the mask of the borders
    let raw = planes_top_down(img);
    let invalid: Vec<bool> =
        crate::parx::collect_range(w * h, |i| !raw.iter().all(|c| c[i].is_finite()) || raw.iter().all(|c| c[i] == 0.0));
    let base: Vec<Vec<f32>> = raw.iter().map(|c| crate::parx::map_collect(&c[..], |v| v.clamp(0.0, 1.0))).collect();
    let gray: Vec<f32> = crate::parx::collect_range(w * h, |i| {
        if invalid[i] {
            return 0.0;
        }
        (base[0][i] + base[1][i] + base[2][i]) / 3.0
    });
    let any_invalid = invalid.iter().any(|v| *v);
    let mask: Option<Vec<f32>> = any_invalid.then(|| invalid.iter().map(|v| f32::from(u8::from(*v))).collect());
    let bkg = sep::Background::new(&gray, w, h, mask.as_deref(), sep::BackgroundOptions::default());
    let back = bkg.back();
    let sub: Vec<f32> = crate::parx::collect_range(w * h, |i| if invalid[i] { 0.0 } else { gray[i] - back[i] });
    sep::extract::reset_rand();
    let noise = sep::Noise::StdDev(f64::from(bkg.globalrms));
    let sources = sep::extract(&sub, w, h, p.sigma as f32, noise, &sep::ExtractOptions::default())
        .map_err(|err| fail(format!("the detection of the stars failed: {err:?}")))?;
    let radii: Vec<f64> = crate::parx::tasks(&sources[..], |s| {
        sep::flux_radius(&gray, w, h, s.x, s.y, f64::from(2.0f32 * s.a), 0.5, Some(f64::from(s.flux)), 5).0
    });
    let sources: Vec<sep::Source> = sources.into_iter().zip(&radii).filter(|(_, r)| **r > 0.2 && **r <= 10.0).map(|(s, _)| s).collect();
    if sources.is_empty() {
        return Err(fail("no star was detected on the image".into()));
    }
    // the stars with a spectrum that fall on a detection
    let mut candidates: Vec<(usize, &astrot_ops::spcc_gaia::XpStar)> = Vec::new();
    let mut in_field = 0usize;
    let mut places: Vec<[f64; 2]> = Vec::new();
    // two regions of the library that overlap hold the same star twice
    let mut known = std::collections::HashSet::new();
    for star in table {
        if !known.insert((star.ra.to_bits(), star.dec.to_bits())) {
            continue;
        }
        let Some([px, py]) = wcs.world_to_pixel(star.ra, star.dec) else { continue };
        // FITS pixels count from one, the detections from zero
        let (px, py) = (px - 1.0, if bottom_up { h as f64 - py } else { py - 1.0 });
        if !(0.0..w as f64).contains(&px) || !(0.0..h as f64).contains(&py) {
            continue;
        }
        in_field += 1;
        places.push([px, py]);
        let (mut j, mut best) = (0usize, f64::INFINITY);
        for (i, s) in sources.iter().enumerate() {
            let d = (s.x - px) * (s.x - px) + (s.y - py) * (s.y - py);
            if d < best {
                best = d;
                j = i;
            }
        }
        if best < 9.0 {
            candidates.push((j, star));
        }
    }
    if in_field == 0 {
        return Err(fail("there is no Gaia XP spectrum in the field of the image".into()));
    }
    if !p.nocheck {
        let seen: Vec<[f64; 2]> = sources.iter().map(|s| [s.x, s.y]).collect();
        let (radius, offset) = super::wcs_check::distances(&wcs);
        super::wcs_check::refuse("nbextract", &super::wcs_check::compare(&seen, &places, radius, offset))?;
    }
    let matched = candidates.len();
    if matched == 0 {
        return Err(fail("no star with a Gaia XP spectrum was detected: lower the star detection sigma".into()));
    }
    candidates.sort_by(|a, b| sources[b.0].flux.total_cmp(&sources[a.0].flux));
    candidates.truncate(p.maxstars.round() as usize);
    let wl: Vec<f64> = (0..343).map(|i| 336.0 + 2.0 * f64::from(i)).collect();
    let records: Vec<Record> = crate::parx::tasks(&candidates[..], |(j, star)| {
        let s = &sources[*j];
        let r = (2.0 * f64::from(s.a)).clamp(2.0, 10.0);
        // an aperture over the border is left out
        let rr = r.ceil() as i64 + 1;
        let (x0, x1) = ((s.x as i64 - rr).max(0), (s.x as i64 + rr + 1).min(w as i64));
        let (y0, y1) = ((s.y as i64 - rr).max(0), (s.y as i64 + rr + 1).min(h as i64));
        if x1 <= x0 || y1 <= y0 || (y0..y1).any(|y| (x0..x1).any(|x| invalid[y as usize * w + x as usize])) {
            return None;
        }
        let mut rgb = [0.0; 3];
        for (v, plane) in rgb.iter_mut().zip(&base) {
            let (sum, flag) = sep::sum_circle(plane, w, h, s.x, s.y, r, 5);
            if flag != 0 || !sum.is_finite() || sum <= 0.0 {
                return None;
            }
            *v = sum;
        }
        let total = trapz(&wl, &star.xp);
        if star.xp.len() != wl.len() || total <= 0.0 {
            return None;
        }
        let fl: Vec<f64> = star.xp.iter().map(|v| v / total).collect();
        let si = [0, 1].map(|k| integrate_window(&wl, &fl, l.center[k], l.bw[k]));
        (si[0] > 0.0 && si[1] > 0.0).then_some(Record { x: s.x, y: s.y, s: si, rgb })
    })
    .into_iter()
    .flatten()
    .collect();
    if records.len() < 6 {
        return Err(fail(format!("Only {} Gaia XP calibration stars found (6 are needed)", records.len())));
    }
    let stars = records.len();
    let (matrix, used) =
        fit_matrix(&records).ok_or_else(|| fail("the mixing matrix could not be fitted (G and B alike, or stars too alike)".into()))?;
    Ok(Calibration { matrix, used, stars, matched, records })
}

// ---- the extraction ---------------------------------------------------------------------

/// `np.nanmedian` of single precision samples.
fn nanmedian(v: &[f32]) -> f32 {
    let t = crate::parx::gather(v, |_, x| (!x.is_nan()).then_some(*x));
    astrot_cv::fops::np_median(&t)
}

/// `match_median_linear`: one gain brings the median (the mean of the positive pixels when the
/// median is zero) to the target.
fn match_median(a: &mut [f32], target: f64) {
    if !target.is_finite() || target <= 0.0 || !crate::parx::any(a, |v| v.is_finite()) {
        return;
    }
    let mut med = f64::from(nanmedian(a));
    if !med.is_finite() || med <= 0.0 {
        let pos = crate::parx::gather(a, |_, v| (v.is_finite() && *v > 0.0).then_some(*v));
        med = if pos.is_empty() { 0.0 } else { f64::from(astrot_cv::fops::pairwise_sum(&pos) / pos.len() as f32) };
        if med <= 0.0 {
            return;
        }
    }
    let g = target / med;
    if !g.is_finite() || g <= 0.0 {
        return;
    }
    let g = g as f32;
    crate::parx::each_mut(a, |v| *v *= g);
}

/// `_linear_scale_to_unity`.
fn scale_to_unity(a: &mut [f32]) {
    crate::parx::each_mut(a, |v| {
        if !v.is_nan() {
            *v = v.max(0.0);
        }
    });
    let nan = crate::parx::any(a, |v| v.is_nan());
    let mx = crate::parx::extremes(a).1;
    if !nan && mx > 1.0 {
        crate::parx::each_mut(a, |v| *v /= mx);
    }
}

/// `_extract_channels`: the two lines.
fn extract(planes: &[Vec<f32>], m: &Matrix, q: [f64; 2], match_median_on: bool) -> [Vec<f32>; 2] {
    let n = planes[0].len();
    let floor: Vec<f32> = planes
        .iter()
        .map(|p| {
            let mn = crate::parx::extremes(p).0;
            if mn.is_finite() { mn } else { 0.0 }
        })
        .collect();
    let src: Vec<Vec<f32>> = planes.iter().zip(&floor).map(|(p, f)| crate::parx::map_collect(&p[..], |v| v - f)).collect();
    // `extract_channels_nnls`: the pseudo inverse through the dgemm of OpenBLAS (fused, over the
    // channels in their order), the negative part taken away
    let pinv = m.pinv();
    let solve = |k: usize| -> Vec<f32> {
        crate::parx::collect_range(n, |i| {
            let v = [src[0][i], src[1][i], src[2][i]];
            if !v.iter().all(|x| x.is_finite()) {
                return f32::NAN;
            }
            let [r, g, b] = v.map(f64::from);
            pinv[k][2].mul_add(b, pinv[k][1].mul_add(g, pinv[k][0] * r)).max(0.0) as f32
        })
    };
    [0, 1].map(|k| {
        let mut line = solve(k);
        let (best, second) = m.prior(k);
        let mut raw = match second {
            Some(s) => crate::parx::collect_range(n, |i| 0.5 * (src[best][i] + src[s][i])),
            None => src[best].clone(),
        };
        let dom = m.dominant(k);
        if match_median_on {
            let target = f64::from(nanmedian(&src[dom]));
            if target > 1e-6 {
                match_median(&mut line, target);
                match_median(&mut raw, target);
            }
        }
        let (a, b, f) = (q[k] as f32, (1.0 - q[k]) as f32, floor[dom]);
        let mut out = crate::parx::collect_range(n, |i| (a * line[i] + b * raw[i]) + f);
        scale_to_unity(&mut out);
        out
    })
}

/// `_run_wb_fallback`: the star based balance with its colour matrix, and the channel of each
/// line by its wavelength.
fn fallback(e: &mut Engine, p: &NbParams, l: &Lines) -> Result<([Vec<f32>; 2], String)> {
    let original = e.image()?.clone();
    let outcome = e.exec_json(
        "whitebalance",
        &json!({ "mode": "star", "threshold": p.sigma, "auto_sigma": false, "color_matrix": true, "strength": 0.7 }),
    );
    let balanced = std::mem::replace(e.image_mut()?, original.clone());
    let note = match outcome {
        Ok(o) => o.messages.join("; "),
        Err(err) => format!("white balance failed ({err}), raw channels used"),
    };
    let channel = |nm: f64| {
        if nm < 520.0 {
            2
        } else if nm > 600.0 {
            0
        } else {
            1
        }
    };
    let mut out: [Vec<f32>; 2] = [Vec::new(), Vec::new()];
    for (k, slot) in out.iter_mut().enumerate() {
        let c = channel(l.center[k]);
        let mut v = balanced.plane(c).map(<[f32]>::to_vec).unwrap_or_default();
        if p.match_median {
            let target = f64::from(nanmedian(original.plane(c).unwrap_or_default()));
            if target > 1e-6 {
                match_median(&mut v, target);
            }
        }
        scale_to_unity(&mut v);
        *slot = v;
    }
    Ok((out, note))
}

/// The line in a file name.
fn safe(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: NbParams = de(v)?;
    check(&p)?;
    let l = lines(&p);
    let img = e.image()?;
    if img.channels() != 3 {
        return Err(Error::param("nbextract", "the extraction needs an image of three channels"));
    }
    let (w, h) = (img.width(), img.height());
    let mut messages = Vec::new();
    let mut data = json!({ "lines": l.names, "center": l.center, "bandwidth": l.bw });
    let mut lines_out: Option<[Vec<f32>; 2]> = None;
    let mut cards: Vec<(&str, CardValue, &str)> = Vec::new();
    let given = !p.matrix.trim().is_empty();
    let calibrated = if given { None } else { Some(field_spectra(e, img).and_then(|table| calibrate(img, &p, &l, &table))) };
    let matrix = match calibrated {
        None => Some(read_matrix(&p.matrix)?),
        Some(Ok(c)) => {
            let k = c.matrix.condition();
            messages.push(format!(
                "Calibrated from {} Gaia XP stars ({} re-detected, {} outliers clipped)",
                c.used,
                c.matched,
                c.stars - c.used
            ));
            messages.push(format!("Channel sensitivity ({}, {}):", l.names[0], l.names[1]));
            for (row, name) in c.matrix.0.iter().zip(["R", "G", "B"]) {
                let total = row[0] + row[1];
                let pct = |v: f64| if total <= 0.0 { 0.0 } else { 100.0 * v / total };
                messages.push(format!("{name}: {} {:.3}, {} {:.3}", l.names[0], pct(row[0]) / 100.0, l.names[1], pct(row[1]) / 100.0));
            }
            data["stars"] = json!(c.stars);
            data["used"] = json!(c.used);
            data["matched"] = json!(c.matched);
            data["records"] = json!(c.records);
            cards.push(("NBE_NCAL", CardValue::Int(c.stars as i64), "Calibration stars"));
            // the fallback is only offered where the separation is too poor
            if k >= 100.0 && p.fallback && !p.calibrate { None } else { Some(c.matrix) }
        }
        Some(Err(err)) if !p.fallback => return Err(err),
        Some(Err(err)) => {
            messages.push(format!("{err}: stellar flux color mixing used instead"));
            None
        }
    };
    if let Some(m) = matrix {
        let k = m.condition();
        let auto = auto_q(&m);
        let q = [p.q1.unwrap_or(auto[0]), p.q2.unwrap_or(auto[1])];
        messages.push(format!("Condition number {k:.2}, Q1={:.2} Q2={:.2}", q[0], q[1]));
        messages.extend(condition_warning(k));
        data["matrix"] = json!(m.0.iter().flatten().copied().collect::<Vec<f64>>());
        data["condition"] = json!(k);
        data["q"] = json!(q);
        data["auto_q"] = json!(auto);
        if !p.calibrate {
            let planes: Vec<Vec<f32>> = e.image()?.planes().map(<[f32]>::to_vec).collect();
            lines_out = Some(extract(&planes, &m, q, p.match_median));
            cards.push(("NBE_Q1", CardValue::Real(q[0]), "Mixing strength of line 1"));
            cards.push(("NBE_Q2", CardValue::Real(q[1]), "Mixing strength of line 2"));
        }
    } else if p.calibrate {
        return Err(Error::param("nbextract", "the mixing matrix could not be fitted"));
    } else {
        let (out, note) = fallback(e, &p, &l)?;
        messages.push(note);
        data["fallback"] = json!(true);
        cards.push(("NBE_METH", CardValue::Str("wb_fallback".into()), "Extraction method"));
        lines_out = Some(out);
    }
    if let Some(out) = lines_out {
        let img = e.image()?;
        let stem = if p.out.trim().is_empty() {
            e.image_path.as_deref().and_then(astrot_core::paths::image_stem).unwrap_or_else(|| "image".to_string())
        } else {
            p.out.clone()
        };
        let written: Vec<Result<_>> = crate::parx::task_range(out.len(), |k| {
            let mut mono = Image::from_planar(w, h, 1, crate::parx::copied(&out[k]))?;
            mono.meta = img.meta.clone();
            mono.meta.source_format = Some(astrot_core::SampleFormat::F32);
            mono.meta.set("NBE_LINE", CardValue::Str(l.names[k].clone()), "Extracted emission line");
            mono.meta.set("NBE_CTR", CardValue::Real(l.center[k]), "Centre of the passband (nm)");
            mono.meta.set("NBE_BW", CardValue::Real(l.bw[k]), "Width of the passband (nm)");
            for (key, value, comment) in &cards {
                mono.meta.set(key, value.clone(), comment);
            }
            let path = e.resolve(&format!("{stem}_{}.{}", safe(&l.names[k]), e.fits_ext));
            astrot_io::save(&path, &mono, &astrot_io::SaveOptions { sample: astrot_core::SampleFormat::F32, ..Default::default() })?;
            Ok(path)
        });
        let mut files = Vec::new();
        for (k, path) in written.into_iter().enumerate() {
            let path = path?;
            messages.push(format!("{} written to {}", l.names[k], path.display()));
            files.push(path.display().to_string());
        }
        data["files"] = json!(files);
    }
    Ok(Outcome { messages, data: Some(data) })
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "nbextract",
        aliases: &[],
        usage: USAGE,
        summary: "Narrowband extraction: the two emission lines a dual band colour frame is a mixture of, calibrated on its stars",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const M: Matrix = Matrix([[0.8, 0.05], [0.1, 0.6], [0.02, 0.4]]);

    #[test]
    fn the_fit_finds_the_matrix_of_the_stars() {
        let stars: Vec<Record> = (0..40)
            .map(|i| {
                let s = [1.0 + 0.1 * f64::from(i % 7), 2.0 - 0.03 * f64::from(i)];
                let rgb = [0, 1, 2].map(|c| M.0[c][0] * s[0] + M.0[c][1] * s[1]);
                Record { x: 0.0, y: 0.0, s, rgb }
            })
            .collect();
        let (m, used) = fit_matrix(&stars).expect("a matrix");
        // the sigma clipping may drop stars on the rounding of an exact fit
        assert!(used >= 30, "{used}");
        for (a, b) in m.0.iter().flatten().zip(M.0.iter().flatten()) {
            assert!((a - b).abs() < 1e-9, "{a} {b}");
        }
    }

    #[test]
    fn the_pseudo_inverse_undoes_the_mixture() {
        let p = M.pinv();
        for i in 0..2 {
            for j in 0..2 {
                let v: f64 = (0..3).map(|k| p[i][k] * M.0[k][j]).sum();
                assert!((v - f64::from(u8::from(i == j))).abs() < 1e-12, "{v}");
            }
        }
    }

    #[test]
    fn the_two_lines_come_out_of_the_mixture() {
        let dir = std::env::temp_dir().join(format!("astrot_nbe_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (16usize, 12usize);
        let l1: Vec<f64> = (0..w * h).map(|i| 0.05 * (i % 5) as f64).collect();
        let l2: Vec<f64> = (0..w * h).map(|i| 0.04 * (i % 7) as f64).collect();
        let data: Vec<f32> =
            (0..3).flat_map(|c| (0..w * h).map(|i| (M.0[c][0] * l1[i] + M.0[c][1] * l2[i]) as f32).collect::<Vec<_>>()).collect();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        e.image = Some(Image::from_planar(w, h, 3, data).unwrap());
        let out = e.exec_line("nbextract -matrix=0.8,0.05,0.1,0.6,0.02,0.4 -q1=1 -q2=1 -nomatch -out=t").unwrap();
        assert_eq!(out.data.as_ref().unwrap()["files"].as_array().unwrap().len(), 2);
        let ha = astrot_io::load(dir.join(format!("t_Ha.{}", e.fits_ext))).unwrap();
        for (a, b) in ha.data().iter().zip(&l1) {
            assert!((f64::from(*a) - b).abs() < 1e-5);
        }
        assert_eq!(e.image.as_ref().unwrap().channels(), 3, "the image is left as it is");
        assert!(e.exec_line("nbextract").unwrap_err().to_string().contains("plate solved"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
