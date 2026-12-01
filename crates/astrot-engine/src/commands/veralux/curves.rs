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
// This file is derived from VeraLux Curves version 1.0.1
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.
// Copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file reproduces the Akima interpolation of SciPy (hosted at
// https://github.com/scipy/scipy), which is licensed under BSD-3-Clause.
// Original copyright (C) 2001-2025 SciPy Developers.
// -----------------------------------------------------------------------------

//! VeraLux Curves: `CurvesCore.apply_pipeline`. Each channel (RGB/K, R, G, B, the Lab lightness
//! L, the HSV saturation S and the Lab chroma C) has its curve, a 65536-entry LUT from the Akima
//! spline of its points (a straight line for two points), applied with `np.interp` and optionally
//! confined to a feathered luminance range. One run of the command is one stage of the window.

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

const IDENTITY: &str = "0:0;1:1";
const LUT_SIZE: usize = 65536;

/// The curve of every channel (`x:y;x:y`) and its luminance range (`min,max,feather`, empty: the
/// whole image).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CurvesParams {
    pub rgbk: String,
    pub r: String,
    pub g: String,
    pub b: String,
    pub l: String,
    pub s: String,
    pub c: String,
    pub range_rgbk: String,
    pub range_r: String,
    pub range_g: String,
    pub range_b: String,
    pub range_l: String,
    pub range_s: String,
    pub range_c: String,
}

impl Default for CurvesParams {
    fn default() -> Self {
        let id = || IDENTITY.to_string();
        Self {
            rgbk: id(),
            r: id(),
            g: id(),
            b: id(),
            l: id(),
            s: id(),
            c: id(),
            range_rgbk: String::new(),
            range_r: String::new(),
            range_g: String::new(),
            range_b: String::new(),
            range_l: String::new(),
            range_s: String::new(),
            range_c: String::new(),
        }
    }
}

pub(crate) fn parse_curves(args: &[String]) -> Result<Value> {
    let mut p = CurvesParams::default();
    for a in args {
        let Some((k, v)) = a.strip_prefix('-').and_then(|s| s.split_once('=')) else {
            return Err(Error::param("veralux_curves", format!("unknown option `{a}`")));
        };
        let slot = match k {
            "rgbk" | "k" => &mut p.rgbk,
            "r" => &mut p.r,
            "g" => &mut p.g,
            "b" => &mut p.b,
            "l" => &mut p.l,
            "s" => &mut p.s,
            "c" => &mut p.c,
            "range_rgbk" | "range_k" => &mut p.range_rgbk,
            "range_r" => &mut p.range_r,
            "range_g" => &mut p.range_g,
            "range_b" => &mut p.range_b,
            "range_l" => &mut p.range_l,
            "range_s" => &mut p.range_s,
            "range_c" => &mut p.range_c,
            _ => return Err(Error::param("veralux_curves", format!("unknown option `{a}`"))),
        };
        *slot = v.to_string();
    }
    ser(&p)
}

/// The points of a curve.
fn parse_points(text: &str) -> Result<Vec<(f64, f64)>> {
    let mut pts = Vec::new();
    for item in text.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let (x, y) = item.split_once(':').ok_or_else(|| Error::param("veralux_curves", format!("`{item}` is not x:y")))?;
        let num = |v: &str| v.trim().parse::<f64>().map_err(|_| Error::param("veralux_curves", format!("`{v}` is not a number")));
        pts.push((num(x)?, num(y)?));
    }
    if pts.len() < 2 {
        return Err(Error::param("veralux_curves", "a curve needs at least two points"));
    }
    Ok(pts)
}

/// `_channel_is_linear`.
fn is_identity(pts: &[(f64, f64)]) -> bool {
    pts.len() == 2 && pts[0] == (0.0, 0.0) && pts[1] == (1.0, 1.0)
}

/// The luminance range of a channel: `(min, max, feather)`.
fn parse_range(text: &str) -> Result<Option<(f64, f64, f64)>> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let v: Vec<f64> = t
        .split(',')
        .map(|s| s.trim().parse::<f64>())
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| Error::param("veralux_curves", format!("`{t}` is not min,max,feather")))?;
    match v.as_slice() {
        [lo, hi] => Ok(Some((*lo, *hi, 0.25))),
        [lo, hi, f] => Ok(Some((*lo, *hi, *f))),
        _ => Err(Error::param("veralux_curves", format!("`{t}` is not min,max,feather"))),
    }
}

/// `np.linspace(0, 1, n, dtype=np.float32)`.
fn linspace32(n: usize) -> Vec<f32> {
    let step = 1.0 / (n - 1) as f64;
    let mut v: Vec<f32> = (0..n).map(|i| (i as f64 * step) as f32).collect();
    v[n - 1] = 1.0;
    v
}

/// `Akima1DInterpolator(x, y)` evaluated as `PPoly` does: the Hermite coefficients and the sum of
/// the powers of the offset in the interval; NaN outside `[x0, xn]`.
fn akima(x: &[f64], y: &[f64], at: &[f64]) -> Vec<f64> {
    let n = x.len();
    let mut m = vec![0f64; n + 3];
    for i in 0..n - 1 {
        m[i + 2] = (y[i + 1] - y[i]) / (x[i + 1] - x[i]);
    }
    m[1] = 2.0 * m[2] - m[3];
    m[0] = 2.0 * m[1] - m[2];
    m[n + 1] = 2.0 * m[n] - m[n - 1];
    m[n + 2] = 2.0 * m[n + 1] - m[n];
    let mut t: Vec<f64> = (0..n).map(|i| 0.5 * (m[i + 3] + m[i])).collect();
    let dm: Vec<f64> = m.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    let f12: Vec<f64> = (0..n).map(|i| dm[i + 2] + dm[i]).collect();
    let mmax = f12.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    for i in 0..n {
        if f12[i] > 1e-9 * mmax {
            t[i] = m[i + 1] + (dm[i] / f12[i]) * (m[i + 2] - m[i + 1]);
        }
    }
    let coef: Vec<[f64; 4]> = (0..n - 1)
        .map(|i| {
            let dx = x[i + 1] - x[i];
            let slope = (y[i + 1] - y[i]) / dx;
            let tt = (t[i] + t[i + 1] - 2.0 * slope) / dx;
            [tt / dx, (slope - t[i]) / dx - tt, t[i], y[i]]
        })
        .collect();
    at.iter()
        .map(|&v| {
            if !(v >= x[0] && v <= x[n - 1]) {
                return f64::NAN;
            }
            let i = if v == x[n - 1] { n - 2 } else { x.partition_point(|xi| *xi <= v) - 1 };
            let s = v - x[i];
            let c = &coef[i];
            let (mut res, mut z) = (0.0f64, 1.0f64);
            for kp in 0..4 {
                res += c[3 - kp] * z * 1.0;
                if kp < 3 {
                    z *= s;
                }
            }
            res
        })
        .collect()
}

/// `np.interp(x, xp, fp)` of one value (double precision, the slopes of the intervals).
fn interp(x: f64, xp: &[f64], fp: &[f64], slopes: Option<&[f64]>) -> f64 {
    let n = xp.len();
    if x.is_nan() {
        return x;
    }
    if x > xp[n - 1] {
        return fp[n - 1];
    }
    if x < xp[0] {
        return fp[0];
    }
    let j = xp.partition_point(|v| *v <= x) - 1;
    if j == n - 1 {
        return fp[j];
    }
    if xp[j] == x {
        return fp[j];
    }
    let slope = slopes.map_or_else(|| (fp[j + 1] - fp[j]) / (xp[j + 1] - xp[j]), |s| s[j]);
    let mut r = slope * (x - xp[j]) + fp[j];
    if r.is_nan() {
        r = slope * (x - xp[j + 1]) + fp[j + 1];
        if r.is_nan() && fp[j] == fp[j + 1] {
            r = fp[j];
        }
    }
    r
}

/// `CurvesCore.generate_lut`: the 65536 samples of the curve over [0, 1].
fn generate_lut(points: &[(f64, f64)]) -> Vec<f32> {
    let mut pts = points.to_vec();
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut last = -1.0f64;
    let mut x = Vec::with_capacity(pts.len());
    let mut y = Vec::with_capacity(pts.len());
    for (px, py) in pts {
        let mut px = px;
        if px <= last {
            px = last + 1e-6;
        }
        px = px.clamp(0.0, 1.0);
        x.push(px);
        y.push(py);
        last = px;
    }
    let dom = linspace32(LUT_SIZE);
    let (min_x, max_x) = (x[0], x[x.len() - 1]);
    let (lo32, hi32) = (min_x as f32, max_x as f32);
    let inner: Vec<usize> = (0..LUT_SIZE).filter(|i| dom[*i] >= lo32 && dom[*i] <= hi32).collect();
    let at: Vec<f64> = inner.iter().map(|i| f64::from(dom[*i])).collect();
    let values = if x.len() > 2 { akima(&x, &y, &at) } else { at.iter().map(|v| interp(*v, &x, &y, None)).collect() };
    let mut lut = vec![0f32; LUT_SIZE];
    for (i, v) in inner.iter().zip(values) {
        lut[*i] = v as f32;
    }
    for (i, d) in dom.iter().enumerate() {
        if min_x > 0.0 && *d < lo32 {
            lut[i] = y[0] as f32;
        }
        if max_x < 1.0 && *d > hi32 {
            lut[i] = y[y.len() - 1] as f32;
        }
    }
    crate::parx::each_mut(&mut lut[..], |v| {
        *v = v.clamp(0.0, 1.0);
    });
    lut
}

/// A LUT ready for `np.interp`: the grid, the values and the slopes in double precision.
struct Lut {
    xp: Vec<f64>,
    fp: Vec<f64>,
    slopes: Vec<f64>,
}

impl Lut {
    fn new(lut: &[f32]) -> Self {
        let xp: Vec<f64> = linspace32(lut.len()).iter().map(|v| f64::from(*v)).collect();
        let fp: Vec<f64> = lut.iter().map(|v| f64::from(*v)).collect();
        let slopes = (0..xp.len() - 1).map(|j| (fp[j + 1] - fp[j]) / (xp[j + 1] - xp[j])).collect();
        Self { xp, fp, slopes }
    }

    fn apply(&self, v: f32) -> f64 {
        interp(f64::from(v), &self.xp, &self.fp, Some(&self.slopes))
    }

    /// `apply_with_mask` of one value.
    fn blend(&self, v: f32, mask: Option<f32>) -> f32 {
        let t = self.apply(v);
        match mask {
            None => t as f32,
            Some(m) => (f64::from(v * (1.0 - m)) + t * f64::from(m)) as f32,
        }
    }
}

/// `np.mean(img, axis=2)` of an interleaved RGB image.
fn mean3(img: &[f32]) -> Vec<f32> {
    img.chunks_exact(3).map(|p| (p[0] + p[1] + p[2]) / 3.0).collect()
}

fn expit(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// `CurvesCore.compute_luminance_mask`.
fn luminance_mask(img: &[f32], (lum_min, lum_max, feather): (f64, f64, f64)) -> Vec<f32> {
    let lum = mean3(img);
    let (lo, hi) = (lum_min as f32, lum_max as f32);
    if feather < 1e-6 {
        return lum.iter().map(|l| if *l >= lo && *l <= hi { 1.0 } else { 0.0 }).collect();
    }
    let f = feather as f32;
    lum.iter()
        .map(|l| {
            let mut m = 1.0f32;
            if lum_min > 0.0 {
                m = m.min(expit(2.5 * ((l - lo) / f)));
            }
            if lum_max < 1.0 {
                m = m.min(expit(2.5 * ((hi - l) / f)));
            }
            m.clamp(0.0, 1.0)
        })
        .collect()
}

/// The Lab lightness / colour planes of an interleaved RGB image (OpenCV `COLOR_RGB2Lab`).
fn to_lab(img: &[f32]) -> Vec<f32> {
    let n = img.len() / 3;
    let mut bgr = vec![0f32; img.len()];
    for i in 0..n {
        bgr[i * 3] = img[i * 3 + 2];
        bgr[i * 3 + 1] = img[i * 3 + 1];
        bgr[i * 3 + 2] = img[i * 3];
    }
    let mut lab = vec![0f32; img.len()];
    astrot_cv::lab::bgr_to_lab_32f(&bgr, &mut lab, n);
    lab
}

fn from_lab(lab: &[f32], w: usize, h: usize) -> Vec<f32> {
    let n = lab.len() / 3;
    let mut bgr = vec![0f32; lab.len()];
    astrot_cv::lab::lab_to_bgr_32f_rows(lab, &mut bgr, w, h);
    let mut out = vec![0f32; lab.len()];
    for i in 0..n {
        out[i * 3] = bgr[i * 3 + 2].clamp(0.0, 1.0);
        out[i * 3 + 1] = bgr[i * 3 + 1].clamp(0.0, 1.0);
        out[i * 3 + 2] = bgr[i * 3].clamp(0.0, 1.0);
    }
    out
}

/// One channel to apply: its LUT and its luminance range.
struct Stage {
    lut: Lut,
    range: Option<(f64, f64, f64)>,
}

fn stage(points: &str, range: &str) -> Result<Option<Stage>> {
    let pts = parse_points(points)?;
    if is_identity(&pts) {
        return Ok(None);
    }
    Ok(Some(Stage { lut: Lut::new(&generate_lut(&pts)), range: parse_range(range)? }))
}

/// `CurvesCore.apply_pipeline` of an interleaved RGB image in [0, 1].
pub fn apply_pipeline(img: &mut [f32], w: usize, h: usize, p: &CurvesParams) -> Result<()> {
    let n = w * h;
    crate::parx::each_mut(&mut img[..], |v| {
        *v = v.clamp(0.0, 1.0);
    });
    let mask_of = |img: &[f32], s: &Stage| s.range.map(|r| luminance_mask(img, r));
    if let Some(s) = stage(&p.rgbk, &p.range_rgbk)? {
        let mask = mask_of(img, &s);
        for (i, v) in img.iter_mut().enumerate() {
            *v = s.lut.blend(*v, mask.as_ref().map(|m| m[i / 3])).clamp(0.0, 1.0);
        }
    }
    for (c, (pts, range)) in [(&p.r, &p.range_r), (&p.g, &p.range_g), (&p.b, &p.range_b)].into_iter().enumerate() {
        if let Some(s) = stage(pts, range)? {
            let mask = mask_of(img, &s);
            for i in 0..n {
                img[i * 3 + c] = s.lut.blend(img[i * 3 + c], mask.as_ref().map(|m| m[i]));
            }
        }
    }
    crate::parx::each_mut(&mut img[..], |v| {
        *v = v.clamp(0.0, 1.0);
    });
    if let Some(s) = stage(&p.l, &p.range_l)? {
        let mask = mask_of(img, &s);
        let mut lab = to_lab(img);
        for i in 0..n {
            let l = lab[i * 3] / 100.0;
            lab[i * 3] = s.lut.blend(l, mask.as_ref().map(|m| m[i])).clamp(0.0, 1.0) * 100.0;
        }
        img.copy_from_slice(&from_lab(&lab, w, h));
    }
    if let Some(s) = stage(&p.s, &p.range_s)? {
        let mask = mask_of(img, &s);
        let mut hsv = astrot_cv::ocv::rgb_to_hsv_f32(img, w, h);
        for i in 0..n {
            hsv[i * 3 + 1] = s.lut.blend(hsv[i * 3 + 1], mask.as_ref().map(|m| m[i])).clamp(0.0, 1.0);
        }
        let rgb = astrot_cv::ocv::hsv_to_rgb_f32(&hsv);
        for (o, v) in img.iter_mut().zip(rgb) {
            *o = v.clamp(0.0, 1.0);
        }
    }
    if let Some(s) = stage(&p.c, &p.range_c)? {
        let mask = mask_of(img, &s);
        let mut lab = to_lab(img);
        for i in 0..n {
            let (a, b) = (lab[i * 3 + 1], lab[i * 3 + 2]);
            let chroma = (a * a + b * b).sqrt();
            let c_norm = (chroma / 128.0).clamp(0.0, 1.0);
            let c_new = s.lut.blend(c_norm, mask.as_ref().map(|m| m[i])) * 128.0;
            let mul = if chroma == 0.0 { 1.0 } else { c_new / chroma };
            lab[i * 3 + 1] = a * mul;
            lab[i * 3 + 2] = b * mul;
        }
        img.copy_from_slice(&from_lab(&lab, w, h));
    }
    Ok(())
}

/// `CurvesCore.normalize_input` of a floating point frame.
fn normalize_input(data: &mut [f32]) {
    let mn = data.iter().copied().fold(f32::INFINITY, f32::min);
    if f64::from(mn) < 0.0 {
        crate::parx::each_mut(&mut data[..], |v| {
            *v = v.max(0.0);
        });
    }
    let mx = data.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if f64::from(mx) > 1.0 + 1e-4 {
        let p = f64::from(super::np::percentile32(data, 99.99));
        if p > 0.0 {
            let p = p as f32;
            crate::parx::each_mut(&mut data[..], |v| {
                *v /= p;
            });
        }
    }
    crate::parx::each_mut(&mut data[..], |v| {
        *v = v.clamp(0.0, 1.0);
    });
}

pub fn execute_curves_on_image(img: &mut Image, p: &CurvesParams) -> Result<()> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let n = w * h;
    let mono = c < 3;
    let mut data = img.data()[..n * if mono { 1 } else { 3 }].to_vec();
    normalize_input(&mut data);
    let mut hwc = vec![0f32; n * 3];
    crate::parx::chunks_mut_enum(&mut hwc, 3, |i, px| {
        if mono {
            let v = data[i];
            px[0] = v;
            px[1] = v;
            px[2] = v;
        } else {
            px[0] = data[i];
            px[1] = data[n + i];
            px[2] = data[2 * n + i];
        }
    });
    apply_pipeline(&mut hwc, w, h, p)?;
    if mono {
        *img = img.with_data(w, h, 1, astrot_cv::ocv::rgb_to_gray_f32_411(&hwc))?;
    } else {
        let mut out = vec![0f32; n * 3];
        let (p0, rest) = out.split_at_mut(n);
        let (p1, p2) = rest.split_at_mut(n);
        crate::parx::each_mut_enum3(p0, p1, p2, |i, r, g, b| {
            *r = hwc[i * 3];
            *g = hwc[i * 3 + 1];
            *b = hwc[i * 3 + 2];
        });
        *img = img.with_data(w, h, 3, out)?;
    }
    Ok(())
}

pub(crate) fn exec_curves(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: CurvesParams = de(p)?;
    execute_curves_on_image(e.image_mut()?, &params)?;
    Ok(Outcome::msg("VeraLux Curves Applied."))
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_curves",
        aliases: &["vcurves"],
        usage: "veralux_curves [-rgbk=x:y;..] [-r=..] [-g=..] [-b=..] [-l=..] [-s=..] [-c=..] [-range_<channel>=min,max,feather]",
        summary: "VeraLux Curves: Akima-spline curves per channel (RGB/K, R, G, B, Lab L, HSV S, Lab chroma) with luminance range masks",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_curves,
        exec: exec_curves,
        params: &[],
    }
}
