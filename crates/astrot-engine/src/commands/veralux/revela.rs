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
// This file is derived from VeraLux Revela version 1.0.2
// (https://gitlab.com/RikyPate/vera-lux-siril-scripts), licensed under
// GPL-3.0-or-later.
// Copyright (C) 2025 Riccardo Paterniti.
// Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! VeraLux Revela: `StructureCore.process_structure`. The lightness (Lab, or the frame itself
//! for a mono image) is split by a six-scale a trous transform; the first two scales (texture)
//! and the next three (structure) are boosted where the Shadow Authority signal mask and the
//! star protection allow it, and the lightness is put back together.

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::super::{de, ser};
use super::np;
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RevelaParams {
    /// Texture (fine detail), percent.
    pub texture: i64,
    /// Structure (mid scales), percent.
    pub structure: i64,
    /// Shadow Authority, 0 .. 100.
    pub shadow_auth: i64,
    /// Isolate Stars (Prevent Raccoon Eyes).
    pub protect_stars: bool,
    /// Show the structure mask instead of the result.
    pub return_mask: bool,
}

impl Default for RevelaParams {
    fn default() -> Self {
        Self { texture: 0, structure: 0, shadow_auth: 33, protect_stars: true, return_mask: false }
    }
}

pub(crate) fn parse_revela(args: &[String]) -> Result<Value> {
    let mut p = RevelaParams::default();
    for a in args {
        let int = |v: &str, name: &str| -> Result<i64> { Ok(words::num(v, name)?.round() as i64) };
        if let Some(v) = a.strip_prefix("-texture=") {
            p.texture = int(v, "texture")?;
        } else if let Some(v) = a.strip_prefix("-structure=") {
            p.structure = int(v, "structure")?;
        } else if let Some(v) = a.strip_prefix("-shadow_auth=") {
            p.shadow_auth = int(v, "shadow_auth")?;
        } else if a == "-no_stars" {
            p.protect_stars = false;
        } else if a == "-mask" {
            p.return_mask = true;
        } else {
            return Err(Error::param("veralux_revela", format!("unknown option `{a}`")));
        }
    }
    ser(&p)
}

/// `StructureCore.normalize_input` of a floating point frame.
fn normalize_input(planes: &mut [Vec<f32>]) {
    let max = f64::from(planes.iter().flatten().copied().fold(f32::NEG_INFINITY, f32::max));
    if max > 1.0 + 1e-5 && max <= 65535.0 {
        for p in planes.iter_mut() {
            crate::parx::each_mut(p, |v| *v /= 65535.0);
        }
    }
}

/// `StructureCore.atrous_decomposition`: the detail planes and the residual of the B3 spline
/// transform, each scale a `sepFilter2D` with the kernel dilated by `2^s` (`BORDER_REFLECT`).
fn atrous(img: &[f32], w: usize, h: usize, scales: usize) -> (Vec<Vec<f32>>, Vec<f32>) {
    let kernel = [1.0f32 / 16.0, 4.0 / 16.0, 6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];
    let mut current = img.to_vec();
    let mut planes = Vec::with_capacity(scales);
    for s in 0..scales {
        let step = 1usize << s;
        let mut k = vec![0f32; 5 + 4 * (step - 1)];
        for (i, v) in kernel.iter().enumerate() {
            k[i * step] = *v;
        }
        let smooth = astrot_cv::smooth::sep_filter_32f_411(&current, w, h, &k, false);
        let mut diff = current;
        crate::parx::each_mut_zip(&mut diff, &smooth, |c, s| *c -= *s);
        planes.push(diff);
        current = smooth;
    }
    (planes, current)
}

/// The robust sigma of the scripts (`1.4826 * MAD`): a NumPy single precision value, or the
/// Python float 1e-6 when it is smaller.
#[derive(Clone, Copy)]
enum Sigma {
    Single(f32),
    Floor,
}

fn robust_sigma(v: &[f32]) -> (f32, Sigma) {
    let median = np::median32(v);
    let dev: Vec<f32> = crate::parx::map_collect(v, |x| (x - median).abs());
    let sigma = 1.4826f32 * np::median32(&dev);
    (median, if sigma < 1e-6f32 { Sigma::Floor } else { Sigma::Single(sigma) })
}

/// `median + k * sigma` and `m * sigma + 1e-9` with the types of the script.
fn offset(base: f32, k: f64, s: Sigma) -> f32 {
    match s {
        Sigma::Single(v) => base + k as f32 * v,
        Sigma::Floor => base + (k * 1e-6) as f32,
    }
}

fn width(m: f64, s: Sigma) -> f32 {
    match s {
        Sigma::Single(v) => m as f32 * v + 1e-9f32,
        Sigma::Floor => (m * 1e-6 + 1e-9) as f32,
    }
}

/// `StructureCore.compute_signal_mask` (Shadow Authority).
fn signal_mask(l: &[f32], w: usize, h: usize, threshold_sigma: f64) -> Vec<f32> {
    let mut l_norm: Vec<f32> = crate::parx::map_collect(l, |v| v / 100.0);
    let (median, sigma) = robust_sigma(&l_norm);
    let floor = offset(median, threshold_sigma, sigma);
    let den = width(2.0, sigma);
    crate::parx::each_mut(&mut l_norm[..], |v| *v = ((*v - floor) / den).clamp(0.0, 1.0));
    astrot_cv::smooth::box_blur_32f_reflect(&l_norm, w, h, 3)
}

/// `StructureCore.compute_star_protection` with strength 1.
fn star_protection(planes: &[Vec<f32>], w: usize, h: usize) -> Vec<f32> {
    let mut energy: Vec<f32> = crate::parx::collect_range(w * h, |i| {
        let fine = planes[0][i].abs() + planes[1][i].abs();
        let mid = planes[2][i].abs() + planes[3][i].abs();
        fine + 0.5 * mid
    });
    let (median, sigma) = robust_sigma(&energy);
    let thr = offset(median, 4.0, sigma);
    let den = width(2.0, sigma);
    crate::parx::each_mut(&mut energy[..], |e| *e = ((*e - thr) / den).clamp(0.0, 1.0));
    let mut map = astrot_cv::smooth::box_blur_32f_reflect(&energy, w, h, 5);
    crate::parx::each_mut(&mut map, |v| *v = (*v * 1.5).clamp(0.0, 1.0));
    let mut map = astrot_cv::smooth::box_blur_32f_reflect(&map, w, h, 5);
    crate::parx::each_mut(&mut map, |v| *v = (1.0 - *v * 1.0).clamp(0.0, 1.0));
    map
}

/// `StructureCore.process_structure` of the lightness `l` (0 .. 100): the new lightness, or the
/// structure mask with `return_mask`.
fn process_lightness(l: &[f32], w: usize, h: usize, p: &RevelaParams) -> Vec<f32> {
    let (mut planes, residual) = atrous(l, w, h, 6);
    let sigma_thresh = p.shadow_auth as f64 * 0.12 - 3.0;
    let signal = signal_mask(l, w, h, sigma_thresh);
    let (tex_mask, str_mask): (Vec<f32>, Vec<f32>) = if p.protect_stars {
        let star = star_protection(&planes, w, h);
        let tex = crate::parx::collect_range(signal.len(), |i| signal[i] * star[i]);
        let strm = crate::parx::collect_range(signal.len(), |i| signal[i] * (star[i] * star[i]).clamp(0.0, 1.0));
        (tex, strm)
    } else {
        (signal.clone(), signal)
    };
    if p.return_mask {
        return str_mask;
    }
    let t_gain = 1.0 + (p.texture as f64 / 100.0) * 1.5;
    let s_gain = 1.0 + (p.structure as f64 / 100.0) * 1.0;
    let (tg, sg) = ((t_gain - 1.0) as f32, (s_gain - 1.0) as f32);
    for k in 0..2 {
        crate::parx::each_mut_zip(&mut planes[k], &tex_mask, |v, m| *v *= 1.0 + tg * *m);
    }
    for k in 2..5 {
        crate::parx::each_mut_zip(&mut planes[k], &str_mask, |v, m| *v *= 1.0 + sg * *m);
    }
    crate::parx::collect_range(w * h, |i| {
        let mut sum = planes[0][i];
        for plane in &planes[1..] {
            sum += plane[i];
        }
        (residual[i] + sum).clamp(0.0, 100.0)
    })
}

pub fn execute_revela_on_image(img: &mut Image, p: &RevelaParams) -> Result<()> {
    let (w, h) = (img.width(), img.height());
    let n = w * h;
    if img.channels() < 3 {
        let mut planes = vec![img.data()[..n].to_vec()];
        normalize_input(&mut planes);
        let l: Vec<f32> = crate::parx::map_collect(&planes[0], |v| v * 100.0);
        let mut out = process_lightness(&l, w, h, p);
        if !p.return_mask {
            crate::parx::each_mut(&mut out, |v| *v /= 100.0);
        }
        *img = img.with_data(w, h, 1, out)?;
        return Ok(());
    }
    let mut planes: Vec<Vec<f32>> = (0..3).map(|k| img.data()[k * n..(k + 1) * n].to_vec()).collect();
    normalize_input(&mut planes);
    let mut bgr = vec![0f32; n * 3];
    let (p0, p1, p2) = (planes[0].as_slice(), planes[1].as_slice(), planes[2].as_slice());
    crate::parx::chunks_exact_mut_enum(&mut bgr, 3, |i, px| {
        px[0] = p2[i];
        px[1] = p1[i];
        px[2] = p0[i];
    });
    let mut lab = vec![0f32; n * 3];
    astrot_cv::lab::bgr_to_lab_32f(&bgr, &mut lab, n);
    let l: Vec<f32> = crate::parx::collect_range(n, |i| lab[i * 3]);
    let new_l = process_lightness(&l, w, h, p);
    if p.return_mask {
        *img = img.with_data(w, h, 1, new_l)?;
        return Ok(());
    }
    crate::parx::chunks_exact_mut_enum(&mut lab, 3, |i, px| {
        px[0] = new_l[i];
    });
    let mut out = vec![0f32; n * 3];
    astrot_cv::lab::lab_to_bgr_32f_rows(&lab, &mut out, w, h);
    let mut data = vec![0f32; n * 3];
    let (r_out, rest) = data.split_at_mut(n);
    let (g_out, b_out) = rest.split_at_mut(n);
    crate::parx::each_mut_enum3(r_out, g_out, b_out, |i, rv, gv, bv| {
        *rv = out[i * 3 + 2].clamp(0.0, 1.0);
        *gv = out[i * 3 + 1].clamp(0.0, 1.0);
        *bv = out[i * 3].clamp(0.0, 1.0);
    });
    *img = img.with_data(w, h, 3, data)?;
    Ok(())
}

pub(crate) fn exec_revela(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let params: RevelaParams = de(p)?;
    execute_revela_on_image(e.image_mut()?, &params)?;
    Ok(Outcome::msg(if params.return_mask { "VeraLux Revela: structure mask shown." } else { "VeraLux Revela applied successfully." }))
}

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "veralux_revela",
        aliases: &["revela"],
        usage: "veralux_revela [-texture=0] [-structure=0] [-shadow_auth=33] [-no_stars] [-mask]",
        summary: "VeraLux Revela: multiscale structure and micro-contrast enhancement engine",
        origins: &[Origin::Application],
        needs_image: true,
        records_history: true,
        parse: parse_revela,
        exec: exec_revela,
        params: &[],
    }
}
