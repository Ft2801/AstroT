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
// This file is derived from VeraLux Nox version 1.0.1
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.
// Copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoxParams {
    pub stiffness: f32,
    pub aggression: f32,
    pub fwhm: f32,
    pub mode: String,
    pub automask: bool,
    pub preserve_background: bool,
}

impl Default for NoxParams {
    fn default() -> Self {
        Self { stiffness: 2.0, aggression: 40.0, fwhm: 3.0, mode: "subtraction".into(), automask: true, preserve_background: true }
    }
}

pub(crate) fn parse_nox(args: &[String]) -> Result<Value> {
    let mut p = NoxParams::default();
    for a in args {
        if let Some(v) = a.strip_prefix("-stiffness=") {
            p.stiffness = words::num(v, "stiffness")? as f32;
        } else if let Some(v) = a.strip_prefix("-aggression=") {
            p.aggression = words::num(v, "aggression")? as f32;
        } else if let Some(v) = a.strip_prefix("-fwhm=") {
            p.fwhm = words::num(v, "fwhm")? as f32;
        } else if let Some(v) = a.strip_prefix("-mode=") {
            p.mode = v.into();
        } else if a == "-no_automask" {
            p.automask = false;
        } else if a == "-no_preserve" {
            p.preserve_background = false;
        }
    }
    ser(&p)
}

fn percentile(v: &[f32], pct: f64) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s: Vec<f32> = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = ((s.len() as f64) * (pct / 100.0)).clamp(0.0, (s.len() - 1) as f64) as usize;
    s[idx]
}

/// Downscale image to a lower-resolution grid with area averaging.
fn resize_area(src: &[f32], src_w: usize, src_h: usize, dst_w: usize, dst_h: usize) -> Vec<f32> {
    let mut dst = vec![0.0f32; dst_w * dst_h];
    let x_ratio = src_w as f64 / dst_w as f64;
    let y_ratio = src_h as f64 / dst_h as f64;

    for dy in 0..dst_h {
        let sy0 = (dy as f64 * y_ratio) as usize;
        let sy1 = (((dy + 1) as f64 * y_ratio).ceil() as usize).min(src_h);
        for dx in 0..dst_w {
            let sx0 = (dx as f64 * x_ratio) as usize;
            let sx1 = (((dx + 1) as f64 * x_ratio).ceil() as usize).min(src_w);

            let mut sum = 0.0f64;
            let mut count = 0usize;
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    sum += src[sy * src_w + sx] as f64;
                    count += 1;
                }
            }
            dst[dy * dst_w + dx] = if count > 0 { (sum / count as f64) as f32 } else { 0.0 };
        }
    }
    dst
}

/// Cubic Hermite / Catmull-Rom interpolation for 1D.
#[inline]
fn cubic_interp(p0: f32, p1: f32, p2: f32, p3: f32, t: f32) -> f32 {
    let a0 = -0.5 * p0 + 1.5 * p1 - 1.5 * p2 + 0.5 * p3;
    let a1 = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
    let a2 = -0.5 * p0 + 0.5 * p2;
    let a3 = p1;
    a0 * t * t * t + a1 * t * t + a2 * t + a3
}

/// Bicubic interpolation to resize grid back to full image resolution.
fn resize_bicubic(src: &[f32], src_w: usize, src_h: usize, dst_w: usize, dst_h: usize) -> Vec<f32> {
    let mut dst = vec![0.0f32; dst_w * dst_h];
    let x_scale = src_w as f32 / dst_w as f32;
    let y_scale = src_h as f32 / dst_h as f32;

    let sample = |x: i32, y: i32| -> f32 {
        let cx = x.clamp(0, src_w as i32 - 1) as usize;
        let cy = y.clamp(0, src_h as i32 - 1) as usize;
        src[cy * src_w + cx]
    };

    for dy in 0..dst_h {
        let src_y = (dy as f32 + 0.5) * y_scale - 0.5;
        let y_int = src_y.floor() as i32;
        let ty = src_y - y_int as f32;

        for dx in 0..dst_w {
            let src_x = (dx as f32 + 0.5) * x_scale - 0.5;
            let x_int = src_x.floor() as i32;
            let tx = src_x - x_int as f32;

            let mut row = [0.0f32; 4];
            for j in 0..4 {
                let y = y_int - 1 + j as i32;
                let p0 = sample(x_int - 1, y);
                let p1 = sample(x_int, y);
                let p2 = sample(x_int + 1, y);
                let p3 = sample(x_int + 2, y);
                row[j] = cubic_interp(p0, p1, p2, p3, tx);
            }
            dst[dy * dst_w + dx] = cubic_interp(row[0], row[1], row[2], row[3], ty);
        }
    }
    dst
}

/// 2D discrete second difference regularizer operator D^T D:
/// (D^T D z)[y, x] = d_xx(d_xx z) + d_yy(d_yy z)
fn apply_regularizer(z: &[f32], h: usize, w: usize, out: &mut [f32]) {
    out.fill(0.0);

    // D_w^T D_w in horizontal direction
    // D2 = [1, -2, 1]
    // D2^T D2 = [1, -4, 6, -4, 1]
    for y in 0..h {
        for x in 0..w {
            let z_c = z[y * w + x];
            let z_l1 = if x > 0 { z[y * w + x - 1] } else { z_c };
            let z_l2 = if x > 1 { z[y * w + x - 2] } else { z_l1 };
            let z_r1 = if x + 1 < w { z[y * w + x + 1] } else { z_c };
            let z_r2 = if x + 2 < w { z[y * w + x + 2] } else { z_r1 };

            let val_x = z_l2 - 4.0 * z_l1 + 6.0 * z_c - 4.0 * z_r1 + z_r2;

            let z_u1 = if y > 0 { z[(y - 1) * w + x] } else { z_c };
            let z_u2 = if y > 1 { z[(y - 2) * w + x] } else { z_u1 };
            let z_d1 = if y + 1 < h { z[(y + 1) * w + x] } else { z_c };
            let z_d2 = if y + 2 < h { z[(y + 2) * w + x] } else { z_d1 };

            let val_y = z_u2 - 4.0 * z_u1 + 6.0 * z_c - 4.0 * z_d1 + z_d2;

            out[y * w + x] = val_x + val_y;
        }
    }
}

/// Matrix-free Conjugate Gradient solver for (diag(w + eps) + lambda * D^T D) z = b
fn solve_cg(w_diag: &[f32], b: &[f32], z: &mut [f32], h: usize, w: usize, lambda: f32, eps: f32, max_iter: usize, tol: f32) {
    let n = h * w;
    let mut r = vec![0.0f32; n];
    let mut reg_buf = vec![0.0f32; n];

    // Compute initial residual: r = b - A z
    apply_regularizer(z, h, w, &mut reg_buf);
    for i in 0..n {
        let az = (w_diag[i] + eps) * z[i] + lambda * reg_buf[i];
        r[i] = b[i] - az;
    }

    let mut p = r.clone();
    let mut rsold: f64 = r.iter().map(|&v| (v as f64) * (v as f64)).sum();

    if rsold.sqrt() < tol as f64 {
        return;
    }

    let mut ap = vec![0.0f32; n];

    for _ in 0..max_iter {
        apply_regularizer(&p, h, w, &mut reg_buf);
        for i in 0..n {
            ap[i] = (w_diag[i] + eps) * p[i] + lambda * reg_buf[i];
        }

        let p_dot_ap: f64 = p.iter().zip(ap.iter()).map(|(&pi, &api)| (pi as f64) * (api as f64)).sum();
        if p_dot_ap.abs() < 1e-18 {
            break;
        }

        let alpha = (rsold / p_dot_ap) as f32;
        for i in 0..n {
            z[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
        }

        let rsnew: f64 = r.iter().map(|&v| (v as f64) * (v as f64)).sum();
        if rsnew.sqrt() < tol as f64 {
            break;
        }

        let beta = (rsnew / rsold) as f32;
        for i in 0..n {
            p[i] = r[i] + beta * p[i];
        }
        rsold = rsnew;
    }
}

pub fn solve_membrane_channel(img: &[f32], w_orig: usize, h_orig: usize, stiffness: f32, aggression: f32) -> Vec<f32> {
    let max_grid = 50usize;
    let scale = (max_grid as f32 / (w_orig.max(h_orig) as f32)).min(1.0);
    let h_grid = ((h_orig as f32 * scale) as usize).max(8);
    let w_grid = ((w_orig as f32 * scale) as usize).max(8);

    let y_grid = resize_area(img, w_orig, h_orig, w_grid, h_grid);
    let n_grid = h_grid * w_grid;

    let lambda = 10.0f32.powf((stiffness - 1.0) * 1.66 + 0.7);
    let p_base = 10.0f32.powf(-3.0 - (aggression / 40.0));

    let mut w_dyn = vec![1.0f32; n_grid];
    let mut z = vec![0.0f32; n_grid];

    for loop_idx in 0..5 {
        let mut b = vec![0.0f32; n_grid];
        for i in 0..n_grid {
            b[i] = w_dyn[i] * y_grid[i];
        }

        solve_cg(&w_dyn, &b, &mut z, h_grid, w_grid, lambda, 1e-6, 300, 1e-6);

        let eff_i = loop_idx.min(4);
        let p_curr = p_base / (10.0f32.powi(eff_i as i32));

        for i in 0..n_grid {
            let res = y_grid[i] - z[i];
            if res > 0.0 {
                w_dyn[i] = p_curr;
            } else {
                w_dyn[i] = 1.0;
            }
        }
    }

    resize_bicubic(&z, w_grid, h_grid, w_orig, h_orig)
}

pub fn execute_nox_on_image(img: &mut Image, p: &NoxParams) -> Result<()> {
    let w = img.width();
    let h = img.height();
    let n = w * h;
    let channels = img.channels();

    let mut model = vec![0.0f32; channels * n];

    for c in 0..channels {
        let ch_data = &img.data()[c * n..(c + 1) * n];
        let ch_model = solve_membrane_channel(ch_data, w, h, p.stiffness, p.aggression);
        model[c * n..(c + 1) * n].copy_from_slice(&ch_model);
    }

    if p.mode == "division" {
        for c in 0..channels {
            let ch_data = &mut img.data_mut()[c * n..(c + 1) * n];
            let ch_model = &model[c * n..(c + 1) * n];
            let med_model = percentile(ch_model, 50.0).max(1e-6);
            for i in 0..n {
                let m = ch_model[i].max(1e-6);
                ch_data[i] = ((ch_data[i] / m) * med_model).clamp(0.0, 1.0);
            }
        }
    } else {
        // Subtraction with linked smart pedestal
        let mut corrected = vec![0.0f32; channels * n];
        for i in 0..channels * n {
            corrected[i] = img.data()[i] - model[i];
        }

        if p.preserve_background {
            let target_floor = 0.001f32;
            let mut min_floor = f32::MAX;
            for c in 0..channels {
                let ch_data = &corrected[c * n..(c + 1) * n];
                let floor_val = percentile(ch_data, 0.1);
                if floor_val < min_floor {
                    min_floor = floor_val;
                }
            }

            let common_offset = if min_floor < target_floor { target_floor - min_floor } else { 0.0 };

            for v in corrected.iter_mut() {
                *v = (*v + common_offset).clamp(0.0, 1.0);
            }
        } else {
            for v in corrected.iter_mut() {
                *v = v.clamp(0.0, 1.0);
            }
        }

        img.data_mut().copy_from_slice(&corrected);
    }

    Ok(())
}

pub(crate) fn exec_nox(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: NoxParams = de(p)?;
    let img = e.image_mut()?;
    execute_nox_on_image(img, &params)?;
    Ok(Outcome::msg(format!(
        "VeraLux Nox applied: stiffness {:.2}, aggression {:.1}, mode {}",
        params.stiffness, params.aggression, params.mode
    )))
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_nox",
        aliases: &["nox"],
        usage: "veralux_nox [-stiffness=2.0] [-aggression=40.0] [-fwhm=3.0] [-mode=subtraction|division] [-no_automask] [-no_preserve]",
        summary: "VeraLux Nox: physically faithful gradient reduction engine using 2D membrane regularizer",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_nox,
        exec: exec_nox,
        params: &[],
    }
}
