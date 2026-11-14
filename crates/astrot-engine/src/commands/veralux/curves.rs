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
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

pub const LUT_SIZE: usize = 65536;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurvesParams {
    pub channel: String,
    pub curve_points: String,
    pub lum_range_enabled: bool,
    pub lum_min: f32,
    pub lum_max: f32,
    pub feather_sigma: f32,
    pub contrast: f32,
    pub brightness: f32,
}

impl Default for CurvesParams {
    fn default() -> Self {
        Self {
            channel: "RGB/K".into(),
            curve_points: "0.0:0.0;1.0:1.0".into(),
            lum_range_enabled: false,
            lum_min: 0.0,
            lum_max: 1.0,
            feather_sigma: 0.25,
            contrast: 0.0,
            brightness: 0.0,
        }
    }
}

pub(crate) fn parse_curves(args: &[String]) -> Result<Value> {
    let mut p = CurvesParams::default();
    for a in args {
        if let Some(v) = a.strip_prefix("-channel=") {
            p.channel = v.into();
        } else if let Some(v) = a.strip_prefix("-points=") {
            p.curve_points = v.into();
        } else if a == "-lum_mask" {
            p.lum_range_enabled = true;
        } else if let Some(v) = a.strip_prefix("-lum_min=") {
            p.lum_min = words::num(v, "lum_min")? as f32;
        } else if let Some(v) = a.strip_prefix("-lum_max=") {
            p.lum_max = words::num(v, "lum_max")? as f32;
        } else if let Some(v) = a.strip_prefix("-feather=") {
            p.feather_sigma = words::num(v, "feather")? as f32;
        } else if let Some(v) = a.strip_prefix("-contrast=") {
            p.contrast = words::num(v, "contrast")? as f32;
        } else if let Some(v) = a.strip_prefix("-brightness=") {
            p.brightness = words::num(v, "brightness")? as f32;
        }
    }
    ser(&p)
}

/// Parse point pairs formatted like "0.0:0.0;0.5:0.6;1.0:1.0"
pub fn parse_points(s: &str) -> Vec<(f32, f32)> {
    let mut pts: Vec<(f32, f32)> = Vec::new();
    for seg in s.split(';') {
        let seg = seg.trim();
        if seg.is_empty() {
            continue;
        }
        let parts: Vec<&str> = seg.split(':').collect();
        if parts.len() == 2 {
            if let (Ok(x), Ok(y)) = (parts[0].trim().parse::<f32>(), parts[1].trim().parse::<f32>()) {
                pts.push((x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)));
            }
        }
    }
    if pts.is_empty() {
        pts.push((0.0, 0.0));
        pts.push((1.0, 1.0));
    }
    pts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    pts
}

/// Akima 1D spline interpolation to generate a 65536-entry lookup table.
pub fn generate_akima_lut(points: &[(f32, f32)], contrast: f32, brightness: f32) -> Vec<f32> {
    let mut cleaned: Vec<(f64, f64)> = Vec::with_capacity(points.len());
    let mut last_x = -1.0f64;
    for &(px, py) in points {
        let mut x = f64::from(px);
        let mut y = f64::from(py);

        // Apply contrast & brightness to curve points
        if contrast.abs() > 0.001 {
            let factor = (1.0 + f64::from(contrast)) / (1.0 - f64::from(contrast) * 0.99).max(0.01);
            y = (y - 0.5) * factor + 0.5;
        }
        if brightness.abs() > 0.001 {
            y += f64::from(brightness);
        }
        y = y.clamp(0.0, 1.0);

        if x <= last_x {
            x = last_x + 1e-6;
        }
        x = x.clamp(0.0, 1.0);
        cleaned.push((x, y));
        last_x = x;
    }

    let mut lut = vec![0.0f32; LUT_SIZE];
    let n = cleaned.len();
    if n == 0 {
        for (i, v) in lut.iter_mut().enumerate() {
            *v = (i as f32) / (LUT_SIZE as f32 - 1.0);
        }
        return lut;
    }
    if n <= 2 {
        let (x0, y0) = cleaned[0];
        let (x1, y1) = cleaned[cleaned.len() - 1];
        let dx = (x1 - x0).max(1e-9);
        for i in 0..LUT_SIZE {
            let x = (i as f64) / (LUT_SIZE as f64 - 1.0);
            let y = if x <= x0 {
                y0
            } else if x >= x1 {
                y1
            } else {
                y0 + (x - x0) * (y1 - y0) / dx
            };
            lut[i] = y.clamp(0.0, 1.0) as f32;
        }
        return lut;
    }

    // Akima slopes
    let mut m = vec![0.0f64; n - 1];
    for i in 0..n - 1 {
        let dx = cleaned[i + 1].0 - cleaned[i].0;
        let dy = cleaned[i + 1].1 - cleaned[i].1;
        m[i] = if dx.abs() > 1e-12 { dy / dx } else { 0.0 };
    }

    // Boundary extension
    let m_m1 = 2.0 * m[0] - m[1];
    let m_m2 = 2.0 * m_m1 - m[0];
    let m_p1 = 2.0 * m[n - 2] - m[n - 3];
    let m_p2 = 2.0 * m_p1 - m[n - 2];

    let mut ext_m = Vec::with_capacity(n + 3);
    ext_m.push(m_m2);
    ext_m.push(m_m1);
    ext_m.extend_from_slice(&m);
    ext_m.push(m_p1);
    ext_m.push(m_p2);

    // Compute derivative s_i at each node
    let mut s = vec![0.0f64; n];
    for i in 0..n {
        let w1 = (ext_m[i + 3] - ext_m[i + 2]).abs();
        let w2 = (ext_m[i + 1] - ext_m[i]).abs();
        if w1 + w2 < 1e-12 {
            s[i] = 0.5 * (ext_m[i + 1] + ext_m[i + 2]);
        } else {
            s[i] = (w1 * ext_m[i + 1] + w2 * ext_m[i + 2]) / (w1 + w2);
        }
    }

    // Evaluate on LUT domain
    let min_x = cleaned[0].0;
    let max_x = cleaned[n - 1].0;

    let mut seg = 0;
    for i in 0..LUT_SIZE {
        let x = (i as f64) / (LUT_SIZE as f64 - 1.0);
        if x <= min_x {
            lut[i] = cleaned[0].1.clamp(0.0, 1.0) as f32;
            continue;
        }
        if x >= max_x {
            lut[i] = cleaned[n - 1].1.clamp(0.0, 1.0) as f32;
            continue;
        }

        while seg < n - 2 && x > cleaned[seg + 1].0 {
            seg += 1;
        }

        let x0 = cleaned[seg].0;
        let x1 = cleaned[seg + 1].0;
        let y0 = cleaned[seg].1;
        let y1 = cleaned[seg + 1].1;
        let dx = (x1 - x0).max(1e-12);
        let m_seg = (y1 - y0) / dx;
        let s0 = s[seg];
        let s1 = s[seg + 1];

        let c2 = (3.0 * m_seg - 2.0 * s0 - s1) / dx;
        let c3 = (s0 + s1 - 2.0 * m_seg) / (dx * dx);

        let t = x - x0;
        let y = y0 + s0 * t + c2 * t * t + c3 * t * t * t;
        lut[i] = y.clamp(0.0, 1.0) as f32;
    }

    lut
}

#[inline]
fn expit(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

pub fn compute_luminance_mask(r: &[f32], g: &[f32], b: &[f32], lum_min: f32, lum_max: f32, feather: f32) -> Vec<f32> {
    let n = r.len();
    let mut mask = vec![1.0f32; n];
    let k_smooth = 2.5f32;
    let f = feather.max(1e-6);

    for i in 0..n {
        let lum = (r[i] + g[i] + b[i]) / 3.0;
        let mut m = 1.0f32;
        if lum_min > 0.0 {
            let dist_lower = (lum - lum_min) / f;
            m = m.min(expit(k_smooth * dist_lower));
        }
        if lum_max < 1.0 {
            let dist_upper = (lum_max - lum) / f;
            m = m.min(expit(k_smooth * dist_upper));
        }
        mask[i] = m.clamp(0.0, 1.0);
    }
    mask
}

#[inline]
fn apply_lut_val(lut: &[f32], v: f32) -> f32 {
    let x = v.clamp(0.0, 1.0) * (LUT_SIZE as f32 - 1.0);
    let idx = x as usize;
    if idx >= LUT_SIZE - 1 {
        lut[LUT_SIZE - 1]
    } else {
        let frac = x - (idx as f32);
        lut[idx] * (1.0 - frac) + lut[idx + 1] * frac
    }
}

pub fn execute_curves_on_image(img: &mut Image, p: &CurvesParams) -> Result<()> {
    let pts = parse_points(&p.curve_points);
    let lut = generate_akima_lut(&pts, p.contrast, p.brightness);

    let n = img.width() * img.height();
    let is_rgb = img.channels() >= 3;

    let mask = if p.lum_range_enabled && is_rgb {
        let data = img.data();
        Some(compute_luminance_mask(&data[0..n], &data[n..2 * n], &data[2 * n..3 * n], p.lum_min, p.lum_max, p.feather_sigma))
    } else {
        None
    };

    let ch = p.channel.to_ascii_uppercase();
    match ch.as_str() {
        "RGB/K" | "RGB" | "K" => {
            for c in 0..img.channels() {
                let plane = &mut img.data_mut()[c * n..(c + 1) * n];
                if let Some(ref m) = mask {
                    for i in 0..n {
                        let orig = plane[i];
                        let trans = apply_lut_val(&lut, orig);
                        plane[i] = orig * (1.0 - m[i]) + trans * m[i];
                    }
                } else {
                    for v in plane.iter_mut() {
                        *v = apply_lut_val(&lut, *v);
                    }
                }
            }
        }
        "R" | "RED" => {
            let plane = &mut img.data_mut()[0..n];
            if let Some(ref m) = mask {
                for i in 0..n {
                    let orig = plane[i];
                    let trans = apply_lut_val(&lut, orig);
                    plane[i] = orig * (1.0 - m[i]) + trans * m[i];
                }
            } else {
                for v in plane.iter_mut() {
                    *v = apply_lut_val(&lut, *v);
                }
            }
        }
        "G" | "GREEN" => {
            if img.channels() >= 2 {
                let plane = &mut img.data_mut()[n..2 * n];
                if let Some(ref m) = mask {
                    for i in 0..n {
                        let orig = plane[i];
                        let trans = apply_lut_val(&lut, orig);
                        plane[i] = orig * (1.0 - m[i]) + trans * m[i];
                    }
                } else {
                    for v in plane.iter_mut() {
                        *v = apply_lut_val(&lut, *v);
                    }
                }
            }
        }
        "B" | "BLUE" => {
            if img.channels() >= 3 {
                let plane = &mut img.data_mut()[2 * n..3 * n];
                if let Some(ref m) = mask {
                    for i in 0..n {
                        let orig = plane[i];
                        let trans = apply_lut_val(&lut, orig);
                        plane[i] = orig * (1.0 - m[i]) + trans * m[i];
                    }
                } else {
                    for v in plane.iter_mut() {
                        *v = apply_lut_val(&lut, *v);
                    }
                }
            }
        }
        "L" => {
            if !is_rgb {
                let plane = &mut img.data_mut()[0..n];
                for v in plane.iter_mut() {
                    *v = apply_lut_val(&lut, *v);
                }
            } else {
                // Interleaved BGR for OpenCV cv2.COLOR_RGB2Lab
                let (r, rest) = img.data().split_at(n);
                let (g, b) = rest.split_at(n);
                let mut bgr = vec![0.0f32; n * 3];
                for i in 0..n {
                    bgr[i * 3] = b[i];
                    bgr[i * 3 + 1] = g[i];
                    bgr[i * 3 + 2] = r[i];
                }
                let mut lab = vec![0.0f32; n * 3];
                astrot_cv::lab::bgr_to_lab_32f(&bgr, &mut lab, n);

                for i in 0..n {
                    let l_norm = lab[i * 3] / 100.0;
                    let l_trans = apply_lut_val(&lut, l_norm);
                    let final_l = if let Some(ref m) = mask { l_norm * (1.0 - m[i]) + l_trans * m[i] } else { l_trans };
                    lab[i * 3] = final_l.clamp(0.0, 1.0) * 100.0;
                }

                astrot_cv::lab::lab_to_bgr_32f(&lab, &mut bgr, n);
                let (r_out, rest_out) = img.data_mut().split_at_mut(n);
                let (g_out, b_out) = rest_out.split_at_mut(n);
                for i in 0..n {
                    b_out[i] = bgr[i * 3].clamp(0.0, 1.0);
                    g_out[i] = bgr[i * 3 + 1].clamp(0.0, 1.0);
                    r_out[i] = bgr[i * 3 + 2].clamp(0.0, 1.0);
                }
            }
        }
        "C" => {
            if is_rgb {
                let (r, rest) = img.data().split_at(n);
                let (g, b) = rest.split_at(n);
                let mut bgr = vec![0.0f32; n * 3];
                for i in 0..n {
                    bgr[i * 3] = b[i];
                    bgr[i * 3 + 1] = g[i];
                    bgr[i * 3 + 2] = r[i];
                }
                let mut lab = vec![0.0f32; n * 3];
                astrot_cv::lab::bgr_to_lab_32f(&bgr, &mut lab, n);

                let scale = 128.0f32;
                for i in 0..n {
                    let a_val = lab[i * 3 + 1];
                    let b_val = lab[i * 3 + 2];
                    let chroma = (a_val * a_val + b_val * b_val).sqrt();
                    let c_norm = (chroma / scale).clamp(0.0, 1.0);
                    let c_trans = apply_lut_val(&lut, c_norm);
                    let final_c = if let Some(ref m) = mask { c_norm * (1.0 - m[i]) + c_trans * m[i] } else { c_trans } * scale;

                    let mul = if chroma > 1e-6 { final_c / chroma } else { 1.0 };
                    lab[i * 3 + 1] = a_val * mul;
                    lab[i * 3 + 2] = b_val * mul;
                }

                astrot_cv::lab::lab_to_bgr_32f(&lab, &mut bgr, n);
                let (r_out, rest_out) = img.data_mut().split_at_mut(n);
                let (g_out, b_out) = rest_out.split_at_mut(n);
                for i in 0..n {
                    b_out[i] = bgr[i * 3].clamp(0.0, 1.0);
                    g_out[i] = bgr[i * 3 + 1].clamp(0.0, 1.0);
                    r_out[i] = bgr[i * 3 + 2].clamp(0.0, 1.0);
                }
            }
        }
        _ => return Err(Error::param("veralux_curves", format!("unsupported channel {}", p.channel))),
    }

    Ok(())
}

pub(crate) fn exec_curves(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: CurvesParams = de(p)?;
    let img = e.image_mut()?;
    execute_curves_on_image(img, &params)?;
    Ok(Outcome::msg(format!(
        "VeraLux Curves applied: channel {}, points count {}",
        params.channel,
        parse_points(&params.curve_points).len()
    )))
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_curves",
        aliases: &["vcurves"],
        usage: "veralux_curves [-channel=RGB/K|R|G|B|L|C] [-points=0:0;0.5:0.6;1:1] [-lum_mask] [-lum_min=0.0] [-lum_max=1.0] [-feather=0.25] [-contrast=0.0] [-brightness=0.0]",
        summary: "VeraLux Curves: precision Akima-spline transformation engine with luminance masking",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_curves,
        exec: exec_curves,
        params: &[],
    }
}
