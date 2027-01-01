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

//! `light_period`: the period of a variable star, a transit or a turning asteroid from its light curves
//! of one night or more. At every frequency a wave with its harmonics is fitted to the points; the one
//! that leaves the least behind is the period, and the points are folded on it.

use std::path::{Path, PathBuf};

use astrot_core::{Error, Result, SampleFormat};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::sequence_tools::RawParams;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

const USAGE: &str =
    "light_period curve.csv [curve2.csv ...] [-from=days] [-to=days] [-harmonics=2] [-period=days] [-align | -noalign] [-out=file]";

/// Trials for each resolved frequency.
const OVERSAMPLE: f64 = 8.0;
/// The most frequencies tried.
const MOST_TRIALS: f64 = 400_000.0;
/// Points of the periodogram kept for the window.
const SHOWN: usize = 1600;
/// The best periods listed.
const PEAKS: usize = 5;

/// One night of a light curve.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    pub file: PathBuf,
    pub points: usize,
    /// What was taken from its magnitudes to bring it on the others.
    pub offset: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct FoldedPoint {
    pub jd: f64,
    /// The magnitude, brought on the other curves.
    pub mag: f64,
    pub err: f64,
    /// The curve it comes from.
    pub curve: usize,
    pub phase: f64,
}

/// The curves, their periodogram and the period.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Folded {
    pub curves: Vec<Curve>,
    pub points: Vec<FoldedPoint>,
    /// Days.
    pub period: f64,
    pub error: f64,
    /// The part of the variation the wave explains, 0 to 1.
    pub power: f64,
    /// The chance that noise alone gives a peak as high.
    pub chance: f64,
    /// The time of the least light (phase 0).
    pub epoch: f64,
    pub amplitude: f64,
    /// Periods looked for, in days.
    pub range: (f64, f64),
    pub harmonics: usize,
    pub aligned: bool,
    /// Whether the times are the ones of the Sun.
    pub heliocentric: bool,
    /// The periodogram: the period and its power.
    pub spectrum: Vec<(f64, f64)>,
    /// The highest peaks: the period and its power.
    pub peaks: Vec<(f64, f64)>,
    /// The wave over one turn: the phase and the magnitude.
    pub wave: Vec<(f64, f64)>,
    pub written: Vec<PathBuf>,
}

/// The Julian date a light that reached the Earth at `jd` passed the Sun, for a star at (`ra`, `dec`).
pub(super) fn heliocentric(jd: f64, ra: f64, dec: f64) -> f64 {
    let n = jd - 2_451_545.0;
    let g = (357.528 + 0.985_600_3 * n).to_radians();
    let long = (280.460 + 0.985_647_4 * n + 1.915 * g.sin() + 0.020 * (2.0 * g).sin()).to_radians();
    let r = 1.000_14 - 0.016_71 * g.cos() - 0.000_14 * (2.0 * g).cos();
    let tilt = (23.439 - 4.0e-7 * n).to_radians();
    let (ra, dec) = (ra.to_radians(), dec.to_radians());
    let sun = [r * long.cos(), r * tilt.cos() * long.sin(), r * tilt.sin() * long.sin()];
    let along = sun[0] * dec.cos() * ra.cos() + sun[1] * dec.cos() * ra.sin() + sun[2] * dec.sin();
    jd - along * 499.004_784 / 86400.0
}

/// The points of a file: a table with names over its columns, or three columns of date, magnitude and
/// error. Whether the dates are the ones of the Sun, and whether the magnitudes are only differences.
struct Table {
    points: Vec<(f64, f64, f64)>,
    heliocentric: Option<Vec<f64>>,
    difference: bool,
}

fn read_table(text: &str) -> std::result::Result<Table, String> {
    let cut = |line: &str| -> Vec<String> {
        let sep = [',', ';', '\t'].into_iter().find(|c| line.contains(*c));
        match sep {
            // a file name in quotes may hold the separator
            Some(c) => {
                let (mut out, mut now, mut inside) = (Vec::new(), String::new(), false);
                for ch in line.chars() {
                    if ch == '"' {
                        inside = !inside;
                    } else if ch == c && !inside {
                        out.push(std::mem::take(&mut now));
                    } else {
                        now.push(ch);
                    }
                }
                out.push(now);
                out.iter().map(|v| v.trim().to_string()).collect()
            }
            None => line.split_whitespace().map(str::to_string).collect(),
        }
    };
    let mut names: Option<Vec<String>> = None;
    let mut table = Table { points: Vec::new(), heliocentric: None, difference: text.contains("V-C") };
    let mut sun = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let cells = cut(line);
        let number = |i: usize| cells.get(i).and_then(|c| c.parse::<f64>().ok()).filter(|v| v.is_finite());
        if names.is_none() && table.points.is_empty() && !cells.iter().any(|c| c.parse::<f64>().is_ok()) {
            names = Some(cells.iter().map(|c| c.to_ascii_lowercase()).collect());
            continue;
        }
        let of = |wanted: &[&str], place: usize| match &names {
            Some(n) => wanted.iter().find_map(|w| n.iter().position(|c| c == w)),
            None => Some(place),
        };
        let date = of(&["jd", "jd_utc", "date", "hjd", "bjd", "bjd_tdb", "time"], 0).ok_or("no column with the dates (jd)")?;
        let mag = of(&["magnitude", "mag", "difference", "v-c"], 1).ok_or("no column with the magnitudes (magnitude)")?;
        let err = of(&["error", "err", "uncertainty", "merr", "magerr"], 2);
        if names.as_ref().is_some_and(|n| n.iter().any(|c| c == "difference")) {
            table.difference = true;
        }
        let (Some(mut jd), Some(m)) = (number(date), number(mag)) else { continue };
        if jd < 200_000.0 {
            // a modified Julian date
            jd += 2_400_000.5;
        }
        table.points.push((jd, m, err.and_then(number).filter(|e| *e > 0.0).unwrap_or(0.0)));
        if names.is_some()
            && let Some(h) = of(&["hjd", "bjd", "bjd_tdb"], 0).and_then(number)
        {
            sun.push(h);
        }
    }
    if table.points.is_empty() {
        return Err("no points in it".into());
    }
    table.heliocentric = (sun.len() == table.points.len()).then_some(sun);
    Ok(table)
}

/// Points worked on together.
const LANES: usize = 8;
/// Frequencies one after the other whose waves are turned on from the first one.
const RUN: usize = 64;
/// The most harmonics.
const MOST_WAVES: usize = 8;
const MOST_TERMS: usize = 2 * MOST_WAVES;

type Lanes = [f64; LANES];

/// The points in blocks of [`LANES`], those of each group filled up with points of no weight.
struct Fit {
    t: Vec<Lanes>,
    w: Vec<Lanes>,
    wy: Vec<Lanes>,
    /// Where the blocks of each group end, and the weight of its points; one group when the curves
    /// are on one level.
    groups: Vec<(usize, f64)>,
    harmonics: usize,
    /// The weighted sum of the squares of `y`, whose groups have mean 0.
    whole: f64,
}

/// The equations of the least squares of one frequency: the lower half of the matrix and the right
/// hand side, with the cosine and the sine of each harmonic one after the other.
struct Equations {
    a: [f64; MOST_TERMS * MOST_TERMS],
    b: [f64; MOST_TERMS],
}

impl Fit {
    fn new(t: &[f64], y: &[f64], w: &[f64], group: &[usize], groups: usize, harmonics: usize) -> Fit {
        let whole = y.iter().zip(w).map(|(y, w)| w * y * y).sum();
        let mut f = Fit { t: Vec::new(), w: Vec::new(), wy: Vec::new(), groups: Vec::new(), harmonics, whole };
        for g in 0..groups {
            let of: Vec<usize> = (0..t.len()).filter(|i| group[*i] == g).collect();
            for block in of.chunks(LANES) {
                let lanes = |v: &dyn Fn(usize) -> f64| std::array::from_fn(|l| block.get(l).map_or(0.0, |i| v(*i)));
                f.t.push(lanes(&|i| t[i]));
                f.w.push(lanes(&|i| w[i]));
                f.wy.push(lanes(&|i| w[i] * y[i]));
            }
            f.groups.push((f.t.len(), of.iter().map(|i| w[*i]).sum()));
        }
        f
    }

    /// The cosine and the sine of the first harmonic of each point, at `f` turns a day.
    fn turn(&self, f: f64) -> Vec<(Lanes, Lanes)> {
        let angle = |t: &f64| std::f64::consts::TAU * (t * f).fract();
        self.t.iter().map(|t| (std::array::from_fn(|l| angle(&t[l]).cos()), std::array::from_fn(|l| angle(&t[l]).sin()))).collect()
    }

    /// Only the sums of the waves up to twice the harmonics are needed: the product of two waves is
    /// half the sum of two others.
    #[inline(always)]
    fn equations(&self, first: &[(Lanes, Lanes)], out: &mut Equations) {
        let (h, m) = (self.harmonics, 2 * self.harmonics);
        let (mut cos, mut sin) = ([0.0; MOST_TERMS + 1], [0.0; MOST_TERMS + 1]);
        out.a[..m * m].fill(0.0);
        out.b[..m].fill(0.0);
        let mut from = 0;
        for (end, weight) in &self.groups {
            let (mut c, mut s) = ([[0.0; LANES]; MOST_TERMS], [[0.0; LANES]; MOST_TERMS]);
            let (mut yc, mut ys) = ([[0.0; LANES]; MOST_WAVES], [[0.0; LANES]; MOST_WAVES]);
            for (((one, two), w), wy) in first[from..*end].iter().zip(&self.w[from..*end]).zip(&self.wy[from..*end]) {
                let (mut ck, mut sk) = (*one, *two);
                for k in 0..m {
                    for l in 0..LANES {
                        c[k][l] += w[l] * ck[l];
                        s[k][l] += w[l] * sk[l];
                    }
                    if k < h {
                        for l in 0..LANES {
                            yc[k][l] += wy[l] * ck[l];
                            ys[k][l] += wy[l] * sk[l];
                        }
                    }
                    for l in 0..LANES {
                        (ck[l], sk[l]) = (ck[l] * one[l] - sk[l] * two[l], sk[l] * one[l] + ck[l] * two[l]);
                    }
                }
            }
            from = *end;
            let sum = |v: &Lanes| v.iter().sum::<f64>();
            let mut mean = [0.0; MOST_TERMS];
            cos[0] += weight;
            for k in 0..m {
                let (c, s) = (sum(&c[k]), sum(&s[k]));
                cos[k + 1] += c;
                sin[k + 1] += s;
                if k < h {
                    (mean[2 * k], mean[2 * k + 1]) = (c, s);
                    out.b[2 * k] += sum(&yc[k]);
                    out.b[2 * k + 1] += sum(&ys[k]);
                }
            }
            // the level of each curve is free
            if *weight > 0.0 {
                for j in 0..m {
                    for k in 0..=j {
                        out.a[j * m + k] -= mean[j] * mean[k] / weight;
                    }
                }
            }
        }
        for p in 1..=h {
            for q in 1..=p {
                let (j, k) = (2 * p - 2, 2 * q - 2);
                out.a[j * m + k] += 0.5 * (cos[p - q] + cos[p + q]);
                out.a[(j + 1) * m + k + 1] += 0.5 * (cos[p - q] - cos[p + q]);
                out.a[(j + 1) * m + k] += 0.5 * (sin[p + q] + sin[p - q]);
                if q < p {
                    out.a[j * m + k + 1] += 0.5 * (sin[p + q] - sin[p - q]);
                }
            }
        }
    }

    /// The coefficients (cosine and sine of each harmonic) and the part of the variation explained.
    fn at(&self, f: f64) -> Option<(Vec<f64>, f64)> {
        let m = 2 * self.harmonics;
        let mut q = Equations { a: [0.0; MOST_TERMS * MOST_TERMS], b: [0.0; MOST_TERMS] };
        let first = self.turn(f);
        crate::parx::simd(|| self.equations(&first, &mut q));
        let x = solve(&mut q.a, &q.b[..m], m)?;
        let gain: f64 = x.iter().zip(&q.b).map(|(x, b)| x * b).sum();
        Some((x, (gain / self.whole).clamp(0.0, 1.0)))
    }

    fn power(&self, f: f64) -> f64 {
        let mut one = [0.0];
        self.powers(f, 0.0, &mut one);
        one[0]
    }

    /// The part explained at `out.len()` frequencies from `f`, `step` apart.
    fn powers(&self, f: f64, step: f64, out: &mut [f64]) {
        let mut first = self.turn(f);
        let on = if out.len() > 1 { self.turn(step) } else { Vec::new() };
        crate::parx::simd(|| {
            let mut q = Equations { a: [0.0; MOST_TERMS * MOST_TERMS], b: [0.0; MOST_TERMS] };
            for v in out {
                self.equations(&first, &mut q);
                *v = (gain(&mut q, 2 * self.harmonics) / self.whole).clamp(0.0, 1.0);
                for ((c, s), (dc, ds)) in first.iter_mut().zip(&on) {
                    for l in 0..LANES {
                        (c[l], s[l]) = (c[l] * dc[l] - s[l] * ds[l], s[l] * dc[l] + c[l] * ds[l]);
                    }
                }
            }
        });
    }
}

/// What the solution of the equations takes away from the squares; 0 when there is none.
#[inline(always)]
fn gain(q: &mut Equations, m: usize) -> f64 {
    if !factor(&mut q.a, m) {
        return 0.0;
    }
    let mut sum = 0.0;
    for j in 0..m {
        for k in 0..j {
            q.b[j] -= q.a[j * m + k] * q.b[k];
        }
        q.b[j] /= q.a[j * m + j];
        sum += q.b[j] * q.b[j];
    }
    sum
}

/// The cosine and the sine of each harmonic at `turns`.
fn waves(turns: f64, row: &mut [f64]) {
    let (s, c) = (std::f64::consts::TAU * turns.fract()).sin_cos();
    let (mut sk, mut ck) = (s, c);
    for pair in row.as_chunks_mut::<2>().0 {
        *pair = [ck, sk];
        (ck, sk) = (ck * c - sk * s, sk * c + ck * s);
    }
}

/// The triangle whose square is the symmetric matrix `a`, of which the lower half is given; false
/// when its rows are not independent.
#[inline(always)]
fn factor(a: &mut [f64], m: usize) -> bool {
    let largest = (0..m).map(|i| a[i * m + i]).fold(0.0, f64::max);
    for j in 0..m {
        for k in 0..=j {
            let mut v = a[j * m + k];
            for i in 0..k {
                v -= a[j * m + i] * a[k * m + i];
            }
            if j == k {
                if v <= 1e-9 * largest {
                    return false;
                }
                a[j * m + j] = v.sqrt();
            } else {
                a[j * m + k] = v / a[k * m + k];
            }
        }
    }
    true
}

/// The solution of the symmetric system `a x = b`, of which the lower half is given.
pub(super) fn solve(a: &mut [f64], b: &[f64], m: usize) -> Option<Vec<f64>> {
    if !factor(a, m) {
        return None;
    }
    let mut x = b.to_vec();
    for j in 0..m {
        for k in 0..j {
            x[j] -= a[j * m + k] * x[k];
        }
        x[j] /= a[j * m + j];
    }
    for j in (0..m).rev() {
        for k in j + 1..m {
            x[j] -= a[k * m + j] * x[k];
        }
        x[j] /= a[j * m + j];
    }
    Some(x)
}

/// The chance that `trials` independent frequencies of pure noise reach `power`.
fn chance(power: f64, harmonics: usize, points: usize, groups: usize, trials: f64) -> f64 {
    let b = (points as f64 - (groups + 2 * harmonics) as f64) / 2.0;
    if b <= 0.0 || power >= 1.0 {
        return if power >= 1.0 && b > 0.0 { 0.0 } else { 1.0 };
    }
    let (mut term, mut sum) = (1.0, 1.0);
    for i in 1..harmonics {
        term *= (b + i as f64 - 1.0) / i as f64 * power;
        sum += term;
    }
    let one = ((1.0 - power).powf(b) * sum).clamp(0.0, 1.0);
    -(trials * (-one).ln_1p()).exp_m1()
}

/// What is asked of [`fold`].
#[derive(Debug, Clone, Default, PartialEq)]
struct Ask {
    files: Vec<String>,
    from: f64,
    to: f64,
    harmonics: usize,
    period: f64,
    align: Option<bool>,
    out: String,
}

fn parse(args: &[String]) -> Result<Value> {
    ask(args)?;
    ser(&RawParams { args: args.to_vec() })
}

fn ask(args: &[String]) -> Result<Ask> {
    let mut a = Ask { harmonics: 2, ..Ask::default() };
    for word in args {
        if !word.starts_with('-') {
            a.files.push(word.clone());
            continue;
        }
        match word.as_str() {
            "-align" => a.align = Some(true),
            "-noalign" => a.align = Some(false),
            _ => {
                let Some((key, value)) = word.split_once('=') else { return Err(words::usage_err(USAGE)) };
                let wrong = || Error::param(key, format!("`{value}` is not a valid value"));
                let days = || value.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).ok_or_else(wrong);
                match key {
                    "-from" => a.from = days()?,
                    "-to" => a.to = days()?,
                    "-period" => a.period = days()?,
                    "-harmonics" => a.harmonics = value.trim().parse().ok().filter(|k| (1..=MOST_WAVES).contains(k)).ok_or_else(wrong)?,
                    "-out" => a.out = value.to_string(),
                    _ => return Err(words::usage_err(USAGE)),
                }
            }
        }
    }
    if a.files.is_empty() {
        return Err(words::usage_err(USAGE));
    }
    if a.to > 0.0 && a.from >= a.to {
        return Err(Error::param("-to", "the longest period must be longer than the shortest one"));
    }
    Ok(a)
}

fn middle(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// Finds the period of the curves and folds them on it.
#[allow(clippy::too_many_lines)]
fn fold(tables: Vec<(PathBuf, Table)>, a: &Ask) -> Result<Folded> {
    let fail = |text: String| Error::param("light_period", text);
    let sun = tables.iter().all(|t| t.1.heliocentric.is_some());
    // differences from other comparison stars have a level of their own
    let aligned = a.align.unwrap_or_else(|| tables.len() > 1 && tables.iter().any(|t| t.1.difference));
    let mut out = Folded { harmonics: a.harmonics, heliocentric: sun, ..Folded::default() };
    for (file, mut t) in tables {
        let mut order: Vec<usize> = (0..t.points.len()).collect();
        order.sort_by(|a, b| t.points[*a].0.total_cmp(&t.points[*b].0));
        t.points = order.iter().map(|i| t.points[*i]).collect();
        t.heliocentric = t.heliocentric.map(|h| order.iter().map(|i| h[*i]).collect());
        let mut before = f64::NEG_INFINITY;
        for (i, (jd, mag, err)) in t.points.iter().enumerate() {
            // more than six hours without a point: another night
            if *jd - before > 0.25 {
                out.curves.push(Curve { file: file.clone(), points: 0, offset: 0.0 });
            }
            before = *jd;
            let k = out.curves.len() - 1;
            out.curves[k].points += 1;
            let jd = if sun { t.heliocentric.as_ref().map_or(*jd, |h| h[i]) } else { *jd };
            out.points.push(FoldedPoint { jd, mag: *mag, err: *err, curve: k, phase: 0.0 });
        }
    }
    out.points.sort_by(|p, q| p.jd.total_cmp(&q.jd).then(p.curve.cmp(&q.curve)));
    let aligned = aligned && out.curves.len() > 1;
    out.aligned = aligned;
    let n = out.points.len();
    let groups = if aligned { out.curves.len() } else { 1 };
    if n < groups + 2 * a.harmonics + 3 {
        return Err(fail(format!("too few points ({n}) for {} harmonics", a.harmonics)));
    }
    let start = out.points[0].jd;
    let span = out.points[n - 1].jd - start;
    let t: Vec<f64> = out.points.iter().map(|p| p.jd - start).collect();
    let group: Vec<usize> = out.points.iter().map(|p| if aligned { p.curve } else { 0 }).collect();
    // a point with a tiny error does not weigh more than all the others
    let typical = middle(out.points.iter().map(|p| p.err).filter(|e| *e > 0.0).collect());
    let w: Vec<f64> = out
        .points
        .iter()
        .map(|p| {
            let e = if p.err > 0.0 { p.err.max(0.3 * typical) } else { typical.max(1e-3) };
            (e * e).recip()
        })
        .collect();
    let (mut level, mut sum) = (vec![0.0; groups], vec![0.0; groups]);
    for i in 0..n {
        level[group[i]] += w[i] * out.points[i].mag;
        sum[group[i]] += w[i];
    }
    for (l, s) in level.iter_mut().zip(&sum) {
        *l /= s.max(f64::MIN_POSITIVE);
    }
    let y: Vec<f64> = out.points.iter().zip(&group).map(|(p, g)| p.mag - level[*g]).collect();
    let fit = Fit::new(&t, &y, &w, &group, groups, a.harmonics);
    let whole = fit.whole;
    if span <= 0.0 || whole <= 0.0 {
        return Err(fail("the points do not vary".into()));
    }

    // the periods looked for
    let gaps: Vec<f64> = t.windows(2).map(|p| p[1] - p[0]).filter(|g| *g > 0.0).collect();
    let longest = (0..out.curves.len())
        .filter_map(|k| {
            let mut of = out.points.iter().filter(|p| p.curve == k).map(|p| p.jd);
            let first = of.next()?;
            Some(of.next_back().unwrap_or(first) - first)
        })
        .fold(0.0, f64::max);
    let from = if a.from > 0.0 { a.from } else { (4.0 * middle(gaps)).max(0.003).min(span / 4.0) };
    // the levels of the nights are free: a much longer wave would only be a guess
    let to = if a.to > 0.0 {
        a.to
    } else if aligned {
        span.min(4.0 * longest)
    } else {
        span
    };
    let to = if to > from { to } else { from * 2.0 };
    let (low, high) = (to.recip(), from.recip());
    let step = (OVERSAMPLE * a.harmonics as f64 * span).recip();
    let trials = ((high - low) / step).ceil() + 1.0;
    if trials > MOST_TRIALS {
        return Err(fail(format!(
            "the periods from {from:.4} to {to:.4} days are too many to try: give a longer shortest period with -from="
        )));
    }
    out.range = (from, to);
    let trials = trials as usize;
    let mut power = vec![0.0; trials];
    crate::parx::chunks_mut_enum(&mut power, RUN, |k, part| {
        astrot_core::stop::point();
        fit.powers(low + (k * RUN) as f64 * step, step, part);
    });
    // the highest value of each part, so that no peak is lost in the drawing
    let part = trials.div_ceil(SHOWN);
    for (k, c) in power.chunks(part).enumerate() {
        if let Some((i, p)) = c.iter().enumerate().max_by(|x, y| x.1.total_cmp(y.1)) {
            out.spectrum.push(((low + (k * part + i) as f64 * step).recip(), *p));
        }
    }
    // a peak, climbed to its top
    let climb = |mut f: f64| {
        let mut d = step;
        let mut best = fit.power(f);
        while d > step * 1e-4 {
            let (l, r) = (fit.power((f - d).max(low * 0.5)), fit.power(f + d));
            if l > best && l >= r {
                (f, best) = ((f - d).max(low * 0.5), l);
            } else if r > best {
                (f, best) = (f + d, r);
            } else {
                d *= 0.5;
            }
        }
        (f, best)
    };
    let mut tops: Vec<usize> =
        (0..trials).filter(|&i| (i == 0 || power[i] >= power[i - 1]) && (i + 1 == trials || power[i] > power[i + 1])).collect();
    tops.sort_by(|a, b| power[*b].total_cmp(&power[*a]).then(a.cmp(b)));
    let mut peaks: Vec<(f64, f64)> = Vec::new();
    for i in tops {
        if peaks.len() == PEAKS {
            break;
        }
        let (f, p) = climb(low + i as f64 * step);
        if peaks.iter().all(|q| (q.0 - f).abs() > 0.5 / span) {
            peaks.push((f, p));
        }
    }
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
    out.peaks = peaks.iter().map(|p| (p.0.recip(), p.1)).collect();
    let f = if a.period > 0.0 { a.period.recip() } else { peaks.first().map_or(low, |p| p.0) };
    let Some((x, power)) = fit.at(f) else {
        return Err(fail(format!("the points do not cover a period of {:.5} days", f.recip())));
    };
    out.period = f.recip();
    out.power = power;
    let independent = trials as f64 / (OVERSAMPLE * a.harmonics as f64);
    out.chance = chance(power, a.harmonics, n, groups, independent.max(1.0));
    // the error of the period: how far it moves before the points are worse by their own scatter
    let free = (n - groups - 2 * a.harmonics - 1).max(1) as f64;
    let d = 0.1 / span;
    let bend = whole * (2.0 * power - fit.power(f - d) - fit.power(f + d)) / (d * d);
    let rest = whole * (1.0 - power) / free;
    out.error = if bend > 0.0 { (2.0 * rest / bend).sqrt() / (f * f) } else { 0.0 };

    // the level of each curve under the wave, and the wave
    let mut row = vec![0.0; 2 * a.harmonics];
    let mut of = |turns: f64| {
        waves(turns, &mut row);
        row.iter().zip(&x).map(|(r, x)| r * x).sum::<f64>()
    };
    let (mut rest, mut weight) = (vec![0.0; groups], vec![0.0; groups]);
    for i in 0..n {
        rest[group[i]] += w[i] * (y[i] - of(t[i] * f));
        weight[group[i]] += w[i];
    }
    for (g, r) in rest.iter_mut().enumerate() {
        *r = level[g] + *r / weight[g].max(f64::MIN_POSITIVE);
    }
    let zero = rest.iter().zip(&weight).map(|(r, w)| r * w).sum::<f64>() / weight.iter().sum::<f64>();
    const STEPS: usize = 400;
    let shape: Vec<f64> = (0..STEPS).map(|k| of(k as f64 / STEPS as f64)).collect();
    let faint = (0..STEPS).max_by(|a, b| shape[*a].total_cmp(&shape[*b])).unwrap_or(0);
    let bright = shape.iter().copied().fold(f64::INFINITY, f64::min);
    out.amplitude = shape[faint] - bright;
    let turns = (span / 2.0 * f).floor() + faint as f64 / STEPS as f64;
    out.epoch = start + turns / f;
    out.wave = (0..=STEPS).map(|k| (k as f64 / STEPS as f64, zero + shape[(faint + k) % STEPS])).collect();
    for (k, c) in out.curves.iter_mut().enumerate() {
        c.offset = if aligned { rest[k] - zero } else { 0.0 };
    }
    for (p, g) in out.points.iter_mut().zip(&group) {
        p.mag -= if aligned { rest[*g] - zero } else { 0.0 };
        p.phase = ((p.jd - out.epoch) * f).rem_euclid(1.0);
    }
    Ok(out)
}

impl Folded {
    fn csv(&self) -> String {
        let mut out = String::from("phase,jd,magnitude,error,curve\n");
        let mut order: Vec<&FoldedPoint> = self.points.iter().collect();
        order.sort_by(|a, b| a.phase.total_cmp(&b.phase));
        for p in order {
            out += &format!("{:.6},{:.6},{:.5},{:.5},{}\n", p.phase, p.jd, p.mag, p.err, p.curve + 1);
        }
        out
    }

    fn lines(&self) -> Vec<String> {
        let time = if self.heliocentric { "HJD" } else { "JD" };
        let mut out = vec![
            format!("{} points of {} nights", self.points.len(), self.curves.len()),
            format!("Period: {:.6} days ({:.4} hours), error {:.6}", self.period, self.period * 24.0, self.error),
            format!("Minimum light: {time} {:.5}, amplitude {:.3} mag", self.epoch, self.amplitude),
            format!("The wave explains {:.1} % of the variation; chance of a false period {:.2e}", 100.0 * self.power, self.chance),
        ];
        let span = self.points.last().map_or(0.0, |l| l.jd) - self.points.first().map_or(0.0, |f| f.jd);
        if span < 1.5 * self.period {
            out.push("Warning: the points cover less than one turn and a half: the period is not sure yet".into());
        }
        out
    }
}

fn read_file(path: &Path) -> Result<Table> {
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
    read_table(&String::from_utf8_lossy(&bytes)).map_err(|why| Error::param("light_period", format!("{}: {why}", path.display())))
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: RawParams = de(v)?;
    let a = ask(&p.args)?;
    let mut tables = Vec::new();
    for f in &a.files {
        let path = e.resolve(f);
        tables.push((path.clone(), read_file(&path)?));
    }
    let mut s = fold(tables, &a)?;
    let mut messages = s.lines();
    if !a.out.is_empty() {
        let base = astrot_core::paths::without_extension(e.resolve(&a.out));
        let csv = PathBuf::from(format!("{}.csv", base.display()));
        astrot_core::textfile::write(&csv, &s.csv()).map_err(|err| Error::io(&csv, err))?;
        // two turns, to see the whole wave
        let mut points: Vec<super::lightcurve::LcPoint> = [0.0, 1.0]
            .iter()
            .flat_map(|k| s.points.iter().map(move |p| super::lightcurve::LcPoint { date: p.phase + k, mag: p.mag, err: p.err }))
            .collect();
        points.sort_by(|a, b| a.date.total_cmp(&b.date));
        let plot = super::lightcurve::light_curve_png(&points, &[], 1200, 800, true)?;
        let png = PathBuf::from(format!("{}.png", base.display()));
        astrot_io::save(&png, &plot, &astrot_io::SaveOptions { sample: SampleFormat::U8, ..Default::default() })?;
        s.written = vec![csv, png];
    }
    messages.extend(s.written.iter().map(|p| format!("{} has been saved.", p.display())));
    let data =
        json!({ "period": s.period, "error": s.error, "epoch": s.epoch, "amplitude": s.amplitude, "power": s.power, "chance": s.chance });
    e.folded = Some(s);
    Ok(Outcome { messages, data: Some(data) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "light_period",
        aliases: &["period_search"],
        usage: USAGE,
        summary: "The period of a variable star or of an asteroid that turns, from the light curves of one night or more, and the curve folded on it. The periods are in days; `-period=` folds on a known one, `-align` brings the nights to one level, as is done by itself with curves that are only differences",
        origins: &[Origin::Application],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_waves_turned_on_give_the_plain_least_squares() {
        let n = 53;
        let t: Vec<f64> = (0..n).map(|i| f64::from(i) * 0.013 + f64::from(i / 20) * 1.7).collect();
        let y: Vec<f64> = t.iter().map(|t| (t * 31.0).sin() + 0.3 * (t * 71.0).cos()).collect();
        let w: Vec<f64> = (0..n).map(|i| 1.0 + f64::from(i % 3)).collect();
        for (groups, harmonics) in [(1, 1), (1, 3), (3, 2), (2, 8)] {
            let group: Vec<usize> = (0..n as usize).map(|i| i * groups / n as usize).collect();
            let mut y = y.clone();
            for g in 0..groups {
                let of: Vec<usize> = (0..t.len()).filter(|i| group[*i] == g).collect();
                let mean = of.iter().map(|i| w[*i] * y[*i]).sum::<f64>() / of.iter().map(|i| w[*i]).sum::<f64>();
                of.iter().for_each(|i| y[*i] -= mean);
            }
            let fit = Fit::new(&t, &y, &w, &group, groups, harmonics);
            let mut many = vec![0.0; 64];
            fit.powers(2.0, 0.07, &mut many);
            let m = 2 * harmonics;
            for (i, p) in many.iter().enumerate() {
                let f = 2.0 + 0.07 * i as f64;
                // every wave less its mean over its group
                let mut rows: Vec<Vec<f64>> = vec![vec![0.0; m]; t.len()];
                for (row, t) in rows.iter_mut().zip(&t) {
                    waves(t * f, row);
                }
                for g in 0..groups {
                    let of: Vec<usize> = (0..t.len()).filter(|i| group[*i] == g).collect();
                    let sum: f64 = of.iter().map(|i| w[*i]).sum();
                    for j in 0..m {
                        let mean = of.iter().map(|i| w[*i] * rows[*i][j]).sum::<f64>() / sum;
                        of.iter().for_each(|i| rows[*i][j] -= mean);
                    }
                }
                let dot = |a: &dyn Fn(usize) -> f64, b: &dyn Fn(usize) -> f64| (0..t.len()).map(|i| w[i] * a(i) * b(i)).sum::<f64>();
                let mut a = vec![0.0; m * m];
                for j in 0..m {
                    for k in 0..m {
                        a[j * m + k] = dot(&|i| rows[i][j], &|i| rows[i][k]);
                    }
                }
                let b: Vec<f64> = (0..m).map(|j| dot(&|i| rows[i][j], &|i| y[i])).collect();
                let x = solve(&mut a, &b, m);
                let want = x.map_or(0.0, |x| (x.iter().zip(&b).map(|(x, b)| x * b).sum::<f64>() / fit.whole).clamp(0.0, 1.0));
                assert!((p - want).abs() < 1e-8, "{groups} {harmonics} {f}: {p} {want}");
            }
        }
    }

    /// Three nights of a star with a sharp minimum, each night on a level of its own.
    fn nights(period: f64, levels: [f64; 3]) -> Vec<(PathBuf, Table)> {
        let mut seed = 5u64;
        let mut noise = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as f64 / (1u64 << 31) as f64 - 0.5
        };
        [0.0, 1.03, 3.98]
            .iter()
            .zip(levels)
            .map(|(day, level)| {
                let points = (0..70)
                    .map(|k| {
                        let jd = 2_461_000.3 + day + k as f64 * 0.0035;
                        let turn = std::f64::consts::TAU * (jd - 2_461_000.35) / period;
                        (jd, level + 0.2 * turn.cos() + 0.07 * (2.0 * turn).cos() + 0.02 * noise(), 0.008)
                    })
                    .collect();
                (PathBuf::from("a.csv"), Table { points, heliocentric: None, difference: true })
            })
            .collect()
    }

    #[test]
    fn the_period_of_three_nights_is_found_and_the_nights_brought_together() {
        let s = fold(nights(0.1372, [0.0, 0.31, -0.2]), &Ask { harmonics: 2, ..Ask::default() }).unwrap();
        assert!((s.period - 0.1372).abs() < 4e-5, "{:?}", s.peaks);
        assert!((s.period - 0.1372).abs() < 5.0 * s.error && s.error < 2e-5, "{}", s.error);
        assert!(s.aligned && s.power > 0.97 && s.chance < 1e-20);
        assert!((s.curves[1].offset - s.curves[0].offset - 0.31).abs() < 0.006, "{:?}", s.curves);
        // the least light is where the wave has it
        let turns = (s.epoch - 2_461_000.35) / 0.1372;
        assert!((turns - turns.round()).abs() < 0.02, "{turns}");
        // twice the period is folded on demand
        let twice = fold(nights(0.1372, [0.0; 3]), &Ask { harmonics: 4, period: 0.2744, align: Some(false), ..Ask::default() }).unwrap();
        assert!(!twice.aligned && (twice.period - 0.2744).abs() < 1e-12 && twice.power > 0.9);
    }

    #[test]
    fn noise_alone_is_told_as_such() {
        let mut flat = nights(0.1372, [0.0; 3]);
        let mut seed = 77u64;
        for (_, t) in &mut flat {
            for p in &mut t.points {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                p.1 = (seed >> 33) as f64 / (1u64 << 31) as f64 * 0.02;
            }
        }
        assert!(fold(flat, &Ask { harmonics: 2, ..Ask::default() }).unwrap().chance > 0.01);
    }

    #[test]
    fn the_tables_are_read_by_the_names_of_their_columns() {
        let t =
            read_table("file,jd,hjd,airmass,fwhm,difference,error,check\n\"a,b.fit\",2461000.5,2461000.503,1.1,3.2,0.12,0.004,\n").unwrap();
        assert_eq!((t.points[0], t.difference, t.heliocentric), ((2_461_000.5, 0.12, 0.004), true, Some(vec![2_461_000.503])));
        let t = read_table("# JD_UT mag err\n61000.25 11.5 0.01\n61000.26 11.6 0.01\n").unwrap();
        assert_eq!((t.points.len(), t.points[0].0, t.difference), (2, 2_461_000.75, false));
        let t = read_table("JD,Magnitude,Uncertainty,Band\n2461000.1,12.1,,V\n").unwrap();
        assert_eq!(t.points, [(2_461_000.1, 12.1, 0.0)]);
        assert!(read_table("name,colour\nx,y\n").is_err() && read_table("a,b\n1,2\n").is_err());
    }

    #[test]
    fn the_light_reaches_the_sun_up_to_eight_minutes_apart() {
        // the Sun stands near 18h in December: a star there is seen from the far side
        let late = heliocentric(2_461_030.5, 90.0, 23.4) - 2_461_030.5;
        let early = heliocentric(2_461_030.5, 270.0, -23.4) - 2_461_030.5;
        assert!((late * 86400.0 - 490.0).abs() < 8.0 && (early * 86400.0 + 490.0).abs() < 8.0, "{late} {early}");
    }

    #[test]
    fn the_words_are_checked_and_the_files_written() {
        let dir = std::env::temp_dir().join(format!("astrot_period_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let text: String = nights(0.1, [11.0; 3])[0].1.points.iter().map(|p| format!("{},{},{}\n", p.0, p.1, p.2)).collect();
        std::fs::write(dir.join("one.csv"), format!("jd,magnitude,error\n{text}")).unwrap();
        assert!(e.exec_line("light_period").is_err());
        assert!(e.exec_line("light_period one.csv -harmonics=0").is_err());
        assert!(e.exec_line("light_period one.csv -from=1 -to=0.5").is_err());
        e.exec_line("light_period one.csv -out=folded").unwrap();
        let s = e.folded.take().unwrap();
        assert!((s.period - 0.1).abs() < 1e-3 && dir.join("folded.csv").is_file() && dir.join("folded.png").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
