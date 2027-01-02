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
// This file is derived from Seti Astro Suite Pro by Franklin Marek
// (planetprojection.py, https://github.com/setiastro/setiastrosuitepro, GPL-3.0).
// Translated to Rust by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! Planet Projection: the stereo pair of a planetary disc re-projected on a sphere (with the
//! rings of Saturn as a flat annulus in front of and behind it), the pseudo surface stereo of any
//! frame, the red/cyan anaglyph of either pair and the face-on view of a galaxy. Every image is
//! the one the dialog of the reference pushes to a new document: 8-bit RGB, here as floats.
//!
//! The arithmetic keeps the types of NumPy: float32 arrays with Python floats stay in single
//! precision, float32 arrays with NumPy float64 scalars are promoted to double precision.

use astrot_core::{Error, Result};
use astrot_cv::warp::{Border, Interpolation, remap};
use serde_json::{Value, json};

use super::veralux::np::{median32, percentile32};
use crate::{Engine, Outcome};

/// The six outputs of the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Parallel,
    Cross,
    Anaglyph,
    Galaxy,
}

/// The four kinds of subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Planet,
    Saturn,
    Pseudo,
    Galaxy,
}

/// The settings of the dialog, with its defaults.
#[derive(Debug, Clone)]
struct Params {
    mode: Mode,
    kind: Kind,
    theta: f64,
    ring_pa: f64,
    ring_tilt: f64,
    ring_outer: f64,
    ring_inner: f64,
    rings: bool,
    pad: f64,
    min_size: f64,
    max_size: f64,
    starfield: bool,
    density: f64,
    seed: u64,
    bg_depth: f64,
    ps_gamma: f64,
    ps_blur: f64,
    ps_invert: bool,
    disk: Option<(f64, f64, f64)>,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            mode: Mode::Parallel,
            kind: Kind::Planet,
            theta: 6.0,
            ring_pa: 0.0,
            ring_tilt: 0.35,
            ring_outer: 2.2,
            ring_inner: 1.25,
            rings: true,
            pad: 3.2,
            min_size: 240.0,
            max_size: 900.0,
            starfield: true,
            density: 0.03,
            seed: 1,
            bg_depth: 300.0,
            ps_gamma: 1.15,
            ps_blur: 1.2,
            ps_invert: true,
            disk: None,
        }
    }
}

pub(crate) const USAGE: &str = "planetproj [-mode=parallel|cross|anaglyph|galaxy] [-type=planet|saturn|pseudo|galaxy] [-theta=deg] \
[-disk=cx,cy,r] [-ringpa=deg] [-ringtilt=b/a] [-ringouter=k] [-ringinner=k] [-norings] [-pad=k] [-min=px] [-max=px] \
[-nostars] [-density=f] [-seed=n] [-bgdepth=n] [-psgamma=f] [-psblur=px] [-inverted]";

pub(crate) fn parse(args: &[String]) -> Result<Value> {
    let bad = |a: &str| Error::param("planetproj", format!("Unknown parameter {a}, aborting."));
    let d = Params::default();
    let mut v = json!({
        "mode": 0, "kind": 0, "theta": d.theta, "ring_pa": d.ring_pa, "ring_tilt": d.ring_tilt,
        "ring_outer": d.ring_outer, "ring_inner": d.ring_inner, "rings": d.rings, "pad": d.pad,
        "min_size": d.min_size as i64, "max_size": d.max_size as i64, "starfield": d.starfield,
        "density": d.density, "seed": d.seed as i64, "bg_depth": d.bg_depth as i64, "ps_gamma": d.ps_gamma,
        "ps_blur": d.ps_blur, "ps_invert": d.ps_invert,
    });
    for a in args {
        match a.as_str() {
            "-norings" => v["rings"] = json!(false),
            "-nostars" => v["starfield"] = json!(false),
            "-inverted" => v["ps_invert"] = json!(false),
            _ => {
                let Some((key, value)) = a.strip_prefix('-').and_then(|s| s.split_once('=')) else { return Err(bad(a)) };
                let num = || -> Result<f64> {
                    value.trim().parse::<f64>().map_err(|_| Error::param("planetproj", format!("Wrong value for {a}, aborting.")))
                };
                match key {
                    "mode" => {
                        v["mode"] = json!(match value.to_ascii_lowercase().as_str() {
                            "parallel" => 0,
                            "cross" => 1,
                            "anaglyph" => 3,
                            "galaxy" => 5,
                            _ => return Err(bad(a)),
                        })
                    }
                    "type" => {
                        v["kind"] = json!(match value.to_ascii_lowercase().as_str() {
                            "planet" => 0,
                            "saturn" => 1,
                            "pseudo" => 2,
                            "galaxy" => 3,
                            _ => return Err(bad(a)),
                        })
                    }
                    "disk" => {
                        let p: Vec<f64> = value.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                        if p.len() != 3 || p[2] <= 0.0 {
                            return Err(Error::param("planetproj", "-disk= needs cx,cy,r with r > 0".to_string()));
                        }
                        v["disk"] = json!(p);
                    }
                    "theta" => v["theta"] = json!(num()?.clamp(0.2, 25.0)),
                    "ringpa" => v["ring_pa"] = json!(num()?.clamp(-180.0, 180.0)),
                    "ringtilt" => v["ring_tilt"] = json!(num()?.clamp(0.05, 1.0)),
                    "ringouter" => v["ring_outer"] = json!(num()?.clamp(1.0, 4.0)),
                    "ringinner" => v["ring_inner"] = json!(num()?.clamp(0.2, 3.5)),
                    "pad" => v["pad"] = json!(num()?.clamp(1.5, 6.0)),
                    "min" => v["min_size"] = json!(num()?.round().clamp(128.0, 2000.0) as i64),
                    "max" => v["max_size"] = json!(num()?.round().clamp(128.0, 5000.0) as i64),
                    "density" => v["density"] = json!(num()?.clamp(0.0, 0.2)),
                    "seed" => v["seed"] = json!(num()?.round().clamp(0.0, 999_999.0) as i64),
                    "bgdepth" => v["bg_depth"] = json!(num()?.round().clamp(-1000.0, 1000.0) as i64),
                    "psgamma" => v["ps_gamma"] = json!(num()?.clamp(0.3, 4.0)),
                    "psblur" => v["ps_blur"] = json!(num()?.clamp(0.0, 12.0)),
                    _ => return Err(bad(a)),
                }
            }
        }
    }
    Ok(v)
}

fn params_of(p: &Value) -> Params {
    let d = Params::default();
    let f = |k: &str, dv: f64| p.get(k).and_then(Value::as_f64).unwrap_or(dv);
    let b = |k: &str, dv: bool| p.get(k).and_then(Value::as_bool).unwrap_or(dv);
    let mode = match p.get("mode").and_then(Value::as_i64).unwrap_or(0) {
        1 => Mode::Cross,
        3 => Mode::Anaglyph,
        5 => Mode::Galaxy,
        _ => Mode::Parallel,
    };
    let kind = match p.get("kind").and_then(Value::as_i64).unwrap_or(0) {
        1 => Kind::Saturn,
        2 => Kind::Pseudo,
        3 => Kind::Galaxy,
        _ => Kind::Planet,
    };
    let disk = p.get("disk").and_then(Value::as_array).and_then(|a| {
        let v: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
        (v.len() == 3).then(|| (v[0], v[1], v[2]))
    });
    Params {
        mode,
        kind,
        theta: f("theta", d.theta),
        ring_pa: f("ring_pa", d.ring_pa),
        ring_tilt: f("ring_tilt", d.ring_tilt),
        ring_outer: f("ring_outer", d.ring_outer),
        ring_inner: f("ring_inner", d.ring_inner),
        rings: b("rings", d.rings),
        pad: f("pad", d.pad),
        min_size: f("min_size", d.min_size),
        max_size: f("max_size", d.max_size),
        starfield: b("starfield", d.starfield),
        density: f("density", d.density),
        seed: f("seed", 1.0) as u64,
        bg_depth: f("bg_depth", d.bg_depth),
        ps_gamma: f("ps_gamma", d.ps_gamma),
        ps_blur: f("ps_blur", d.ps_blur),
        ps_invert: b("ps_invert", d.ps_invert),
        disk,
    }
}

/// An interleaved RGB frame.
#[derive(Debug, Clone)]
struct Rgb {
    w: usize,
    h: usize,
    d: Vec<f32>,
}

impl Rgb {
    fn zeros(w: usize, h: usize) -> Self {
        Self { w, h, d: vec![0.0; w * h * 3] }
    }
}

/// A boolean mask with its size.
type Mask = Vec<bool>;

/// `x ** 2` of a Python float: the runtime `pow`.
fn pw2(x: f64) -> f64 {
    astrot_cv::npmath::scalar_pow(x, 2.0)
}

/// `float(np.deg2rad(x))`.
fn deg2rad(x: f64) -> f64 {
    x * (std::f64::consts::PI / 180.0)
}

/// `np.clip(x, 0, 1) * 255` truncated to a byte, back as the float of that byte.
fn to_u8(v: f32) -> u8 {
    (v * 255.0).clamp(0.0, 255.0) as u8
}

/// `_planet_centroid_and_area(img[..., 1])`: percentile stretch to bytes, Gaussian blur, Otsu,
/// opening and closing with a 7x7 ellipse, the largest 8-connected blob.
fn planet_centroid_and_area(ch: &[f32], w: usize, h: usize) -> Option<(f64, f64, f64)> {
    let p1 = percentile32(ch, 1.0);
    let p99 = percentile32(ch, 99.5);
    if p99 <= p1 {
        return None;
    }
    let k = (255.0 / (f64::from(p99) - f64::from(p1))) as f32;
    let mut scaled = vec![0u8; w * h];
    crate::parx::each_mut_enum(&mut scaled[..], |i, out| *out = ((ch[i] - p1) * k).clamp(0.0, 255.0) as u8);
    let mut blurred = vec![0u8; w * h];
    let ks = astrot_cv::smooth::kernel_size(1.2, true);
    astrot_cv::smooth::gaussian_blur_8u_ksize(&scaled, &mut blurred, w, h, ks, 1.2);
    let (_, bw) = astrot_cv::ocv::threshold_otsu_u8(&blurred);
    let bwf: Vec<f32> = crate::parx::map_collect(&bw[..], |&v| f32::from(v));
    let mut open = vec![0.0f32; w * h];
    astrot_cv::morph::morphology_ex_32f(&bwf, &mut open, w, h, 1, 2, 7, 1);
    let mut closed = vec![0.0f32; w * h];
    astrot_cv::morph::morphology_ex_32f(&open, &mut closed, w, h, 1, 3, 7, 2);
    let mask: Mask = crate::parx::map_collect(&closed[..], |&v| v > 0.0);
    let comps = astrot_cv::ocv::connected_components_stats_8(&mask, w, h);
    let mut best: Option<&astrot_cv::ocv::Component> = None;
    for c in &comps {
        if best.is_none_or(|b| c.area > b.area) {
            best = Some(c);
        }
    }
    let c = best?;
    if (c.area as f64) < 200.0 {
        return None;
    }
    Some((c.cx, c.cy, c.area as f64))
}

/// `cv2.remap` of an RGB frame with float maps and a zero constant border.
fn remap_rgb(src: &Rgb, mx: &[f32], my: &[f32], w: usize, h: usize, interp: Interpolation) -> Rgb {
    let mut out = Rgb::zeros(w, h);
    remap(&src.d, src.w, src.h, 3, &mut out.d, w, h, mx, my, interp, Border::Constant(0.0));
    out
}

/// `cv2.remap(mask_u8, ..., INTER_NEAREST) > 127`.
fn remap_mask(m: &[bool], sw: usize, sh: usize, mx: &[f32], my: &[f32], w: usize, h: usize) -> Mask {
    let src: Vec<f32> = crate::parx::map_collect(m, |&b| if b { 255.0 } else { 0.0 });
    let mut out = vec![0.0f32; w * h];
    remap(&src, sw, sh, 1, &mut out, w, h, mx, my, Interpolation::Nearest, Border::Constant(0.0));
    crate::parx::map_collect(&out[..], |&v| v > 127.0)
}

/// `cv2.moments(mask, binaryImage=True)` centroid.
fn mask_centroid(m: &[bool], w: usize) -> Option<(f64, f64)> {
    // sums of whole numbers: exact in any order
    let (m00, m10, m01) = crate::parx::blocks(m, |first, part| {
        let on = part.iter().enumerate().filter(|(_, b)| **b).map(|(i, _)| first + i);
        on.fold((0usize, 0usize, 0usize), |(n, x, y), i| (n + 1, x + i % w, y + i / w))
    })
    .into_iter()
    .fold((0, 0, 0), |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2));
    (m00 > 0).then_some((m10 as f64 / m00 as f64, m01 as f64 / m00 as f64))
}

/// The fixed-point source position of `cv2.warpAffine` for the translation `(dx, dy)` (the
/// matrix in float32, inverted in double precision): `AB_BITS = 10`, the rounding delta of the
/// interpolation, then the integer pixel and the 1/32 fractions (or the nearest pixel).
fn shift_coords(x: usize, y: usize, dx: f32, dy: f32, nearest: bool) -> (i64, i64, usize, usize) {
    let round_delta: i64 = if nearest { 512 } else { 16 };
    let x0 = (-f64::from(dx) * 1024.0).round_ties_even() as i64 + round_delta;
    let y0 = ((y as f64 - f64::from(dy)) * 1024.0).round_ties_even() as i64 + round_delta;
    let xx = x0 + (x as i64) * 1024;
    if nearest {
        return (xx >> 10, y0 >> 10, 0, 0);
    }
    let (xs, ys) = (xx >> 5, y0 >> 5);
    (xs >> 5, ys >> 5, (xs & 31) as usize, (ys & 31) as usize)
}

/// `_shift_image`: `cv2.warpAffine` by `(dx, dy)`, bilinear, zero border.
fn shift_image(img: &Rgb, dx: f64, dy: f64) -> Rgb {
    let (dx, dy) = (dx as f32, dy as f32);
    let (w, h) = (img.w, img.h);
    let mut out = Rgb::zeros(w, h);
    crate::parx::chunks_mut_enum(&mut out.d[..], w * 3, |y, row| {
        for x in 0..w {
            let (ix, iy, ax, ay) = shift_coords(x, y, dx, dy, false);
            let fx = ax as f32 * (1.0 / 32.0);
            let fy = ay as f32 * (1.0 / 32.0);
            let wts = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
            let at = |px: i64, py: i64, c: usize| -> f32 {
                if px < 0 || py < 0 || px >= w as i64 || py >= h as i64 { 0.0 } else { img.d[(py as usize * w + px as usize) * 3 + c] }
            };
            if ix >= w as i64 || ix + 1 < 0 || iy >= h as i64 || iy + 1 < 0 {
                continue;
            }
            for c in 0..3 {
                row[x * 3 + c] =
                    at(ix, iy, c) * wts[0] + at(ix + 1, iy, c) * wts[1] + at(ix, iy + 1, c) * wts[2] + at(ix + 1, iy + 1, c) * wts[3];
            }
        }
    });
    out
}

/// `_shift_mask`: `cv2.warpAffine` of the mask by `(dx, dy)`, nearest neighbour.
fn shift_mask(m: &[bool], w: usize, h: usize, dx: f64, dy: f64) -> Mask {
    let (dx, dy) = (dx as f32, dy as f32);
    let mut out = vec![false; w * h];
    crate::parx::chunks_mut_enum(&mut out[..], w, |y, row| {
        for (x, o) in row.iter_mut().enumerate() {
            let (ix, iy, _, _) = shift_coords(x, y, dx, dy, true);
            *o = ix >= 0 && iy >= 0 && ix < w as i64 && iy < h as i64 && m[iy as usize * w + ix as usize];
        }
    });
    out
}

/// `_sphere_reproject_maps`: the left and right views of a sphere of radius `r` turned by
/// `±theta` around the vertical axis. The depth of the disc is single precision, the rotation
/// double precision (NumPy float64 scalars), the vertical map single precision.
fn sphere_maps(w: usize, h: usize, theta: f64, r: f64) -> [Vec<f32>; 4] {
    let cx = (w as f64 - 1.0) * 0.5;
    let cy = (h as f64 - 1.0) * 0.5;
    let (cxf, cyf, rf) = (cx as f32, cy as f32, r as f32);
    let a = deg2rad(theta);
    let (ca, sa) = (a.cos(), a.sin());
    let mut lx = vec![-1.0f32; w * h];
    let mut ly = vec![-1.0f32; w * h];
    let mut rx = vec![-1.0f32; w * h];
    crate::parx::chunks_mut_enum3(&mut lx[..], &mut ly[..], &mut rx[..], w, |j, lx_row, ly_row, rx_row| {
        let y = (j as f32 - cyf) / rf;
        let y2 = y * y;
        let my = cyf + rf * y;
        for i in 0..w {
            let x = (i as f32 - cxf) / rf;
            let rr2 = x * x + y2;
            if rr2 > 1.0 {
                continue;
            }
            let z = (0.0f32).max(1.0 - rr2).sqrt();
            lx_row[i] = (cx + r * (f64::from(x) * ca + f64::from(z) * sa)) as f32;
            ly_row[i] = my;
            rx_row[i] = (cx + r * (f64::from(x) * ca + f64::from(z) * -sa)) as f32;
        }
    });
    let ry = ly.clone();
    [lx, ly, rx, ry]
}

/// `_ellipse_annulus_mask` (double precision: the rotation is a NumPy float64 scalar).
#[allow(clippy::too_many_arguments)]
fn annulus_mask(w: usize, h: usize, cx: f64, cy: f64, a_out: f64, b_out: f64, a_in: f64, b_in: f64, pa: f64) -> Mask {
    let th = deg2rad(pa);
    let (c, s) = (th.cos(), th.sin());
    let (ao, bo, ai, bi) = (a_out * a_out + 1e-9, b_out * b_out + 1e-9, a_in * a_in + 1e-9, b_in * b_in + 1e-9);
    let (cxf, cyf) = (cx as f32, cy as f32);
    let mut m = vec![false; w * h];
    crate::parx::chunks_mut_enum(&mut m[..], w, |j, row| {
        for (i, o) in row.iter_mut().enumerate() {
            let x = f64::from(i as f32 - cxf);
            let y = f64::from(j as f32 - cyf);
            let xr = x * c + y * s;
            let yr = -x * s + y * c;
            let outer = (xr * xr) / ao + (yr * yr) / bo <= 1.0;
            let inner = (xr * xr) / ai + (yr * yr) / bi <= 1.0;
            *o = outer && !inner;
        }
    });
    m
}

/// `_add_starfield`: random points of the generator of NumPy, blurred, added to every channel.
fn add_starfield(bg: &Rgb, density: f64, seed: u64) -> Rgb {
    let (w, h) = (bg.w, bg.h);
    let n = (density.clamp(0.0, 0.5) * h as f64 * w as f64) as usize;
    if n == 0 {
        return bg.clone();
    }
    let mut rng = astrot_cv::nprandom::Generator::new(seed);
    let ys: Vec<usize> = (0..n).map(|_| rng.integers(0, h as i64) as usize).collect();
    let xs: Vec<usize> = (0..n).map(|_| rng.integers(0, w as i64) as usize).collect();
    let mut vals: Vec<f32> = (0..n).map(|_| rng.random() as f32).collect();
    let brightness = 0.9f32;
    crate::parx::each_mut(&mut vals[..], |v| {
        let sq = *v * *v;
        *v = (0.15 + 0.85 * sq) * brightness;
    });
    let bright_n = (n / 80).max(1);
    let bi: Vec<usize> = (0..bright_n).map(|_| rng.integers(0, n as i64) as usize).collect();
    let boosted: Vec<f32> = bi.iter().map(|&k| (vals[k] * 2.5).clamp(0.0, 1.0)).collect();
    for (&k, &v) in bi.iter().zip(&boosted) {
        vals[k] = v;
    }
    let mut stars = vec![0.0f32; w * h];
    let gathered: Vec<f32> = ys.iter().zip(&xs).map(|(&y, &x)| stars[y * w + x]).collect();
    for ((&y, &x), (&g, &v)) in ys.iter().zip(&xs).zip(gathered.iter().zip(&vals)) {
        stars[y * w + x] = g.max(v);
    }
    let mut blurred = vec![0.0f32; w * h];
    astrot_cv::smooth::gaussian_blur_plane_32f(&stars, &mut blurred, w, h, 1, 0, 0.8);
    let mut out = bg.clone();
    crate::parx::each_mut_enum(&mut out.d[..], |k, o| *o = (*o + blurred[k / 3]).clamp(0.0, 1.0));
    out
}

/// `_make_anaglyph`: red from the luminance of the left view, green and blue from the right one.
fn anaglyph(l: &[u8], r: &[u8]) -> Vec<u8> {
    let lum = |p: &[u8]| 0.299f32 * f32::from(p[0]) + 0.587f32 * f32::from(p[1]) + 0.114f32 * f32::from(p[2]);
    let mut out = vec![0u8; l.len()];
    crate::parx::chunks_mut_enum(&mut out[..], 3, |k, px| {
        let a = lum(&l[k * 3..k * 3 + 3]).clamp(0.0, 255.0) as u8;
        let b = lum(&r[k * 3..k * 3 + 3]).clamp(0.0, 255.0) as u8;
        px[0] = a;
        px[1] = b;
        px[2] = b;
    });
    out
}

/// `_compose_side_by_side_u8` with the gap of 16 pixels.
fn side_by_side(l: &[u8], r: &[u8], w: usize, h: usize, swap: bool) -> (Vec<u8>, usize, usize) {
    let (a, b) = if swap { (r, l) } else { (l, r) };
    let gap = 16;
    let ow = 2 * w + gap;
    let mut out = vec![0u8; ow * h * 3];
    crate::parx::chunks_exact_mut_enum(&mut out, ow * 3, |y, row| {
        row[..w * 3].copy_from_slice(&a[y * w * 3..(y + 1) * w * 3]);
        row[(w + gap) * 3..].copy_from_slice(&b[y * w * 3..(y + 1) * w * 3]);
    });
    (out, ow, h)
}

fn bytes(img: &Rgb) -> Vec<u8> {
    let mut out = vec![0u8; img.d.len()];
    crate::parx::each_mut_enum(&mut out[..], |k, o| *o = to_u8(img.d[k]));
    out
}

/// `make_pseudo_surface_pair`: the luminance around its median, scaled by its MAD, drives a
/// horizontal disparity of the whole frame.
fn pseudo_pair(img: &Rgb, p: &Params) -> (Vec<u8>, Vec<u8>) {
    let (w, h) = (img.w, img.h);
    let xf: Vec<f32> = crate::parx::map_collect(&img.d, |v| v.clamp(0.0, 1.0));
    let lum: Vec<f32> = crate::parx::collect_range(w * h, |k| 0.299f32 * xf[3 * k] + 0.587f32 * xf[3 * k + 1] + 0.114f32 * xf[3 * k + 2]);
    let lum_s = if p.ps_blur > 0.0 {
        let mut o = vec![0.0f32; w * h];
        astrot_cv::smooth::gaussian_blur_plane_32f(&lum, &mut o, w, h, 1, 0, p.ps_blur);
        o
    } else {
        lum
    };
    let med = median32(&lum_s);
    let mut hgt: Vec<f32> = crate::parx::map_collect(&lum_s, |&v| v - med);
    let g = p.ps_gamma.max(1e-6);
    if (g - 1.0).abs() > 1e-6 {
        let gf = g as f32;
        crate::parx::each_mut(&mut hgt[..], |v| {
            let s = if *v > 0.0 {
                1.0
            } else if *v < 0.0 {
                -1.0
            } else {
                0.0
            };
            *v = s * v.abs().powf(std::hint::black_box(gf));
        });
    }
    if p.ps_invert {
        crate::parx::each_mut(&mut hgt[..], |v| *v = -*v);
    }
    let abs: Vec<f32> = hgt.iter().map(|v| v.abs()).collect();
    let mad = median32(&abs) + 1e-9f32;
    let div = (6.0 * f64::from(mad)) as f32;
    let m = w.min(h) as f64;
    let max_disp = ((p.theta / 25.0) * (0.12 * m)).clamp(0.0, 0.35 * m) as f32;
    let mut lx = vec![0.0f32; w * h];
    let mut rx = vec![0.0f32; w * h];
    let mut my = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum3(&mut lx[..], &mut rx[..], &mut my[..], w, |y, lx_row, rx_row, my_row| {
        let yf = y as f32;
        let h_row = &hgt[y * w..y * w + w];
        my_row.fill(yf);
        for x in 0..w {
            let disp = (h_row[x] / div).clamp(-1.0, 1.0) * max_disp;
            let xx = x as f32;
            lx_row[x] = xx + 0.5 * disp;
            rx_row[x] = xx - 0.5 * disp;
        }
    });
    let src = Rgb { w, h, d: xf };
    let l = remap_rgb(&src, &lx, &my, w, h, Interpolation::Linear);
    let r = remap_rgb(&src, &rx, &my, w, h, Interpolation::Linear);
    (bytes(&l), bytes(&r))
}

/// `deproject_galaxy_topdown_u8`: the disc of a galaxy seen face-on, the frame sampled along the
/// ellipse of axis ratio `tilt` turned by the position angle (single precision maps).
fn galaxy_topdown(img: &Rgb, cx0: f64, cy0: f64, rpx: f64, pa: f64, tilt: f64, out_size: usize) -> Vec<u8> {
    let out = out_size.max(64);
    let half = ((out as f64 - 1.0) * 0.5) as f32;
    let tilt = tilt.clamp(0.02, 1.0) as f32;
    let a = deg2rad(pa);
    let (ca, sa) = (a.cos() as f32, a.sin() as f32);
    let (cxf, cyf, rf) = (cx0 as f32, cy0 as f32, rpx as f32);
    let mut mx = vec![0.0f32; out * out];
    let mut my = vec![0.0f32; out * out];
    let mut rho = vec![0.0f32; out * out];
    crate::parx::chunks_mut_enum3(&mut mx[..], &mut my[..], &mut rho[..], out, |y, mx_row, my_row, rho_row| {
        let v = (y as f32 - half) / half;
        let v2 = v * v;
        let ye = v * tilt;
        let ye_sa = ye * sa;
        let ye_ca = ye * ca;
        for x in 0..out {
            let u = (x as f32 - half) / half;
            let xr = u * ca - ye_sa;
            let yr = u * sa + ye_ca;
            mx_row[x] = cxf + xr * rf;
            my_row[x] = cyf + yr * rf;
            rho_row[x] = (u * u + v2).sqrt();
        }
    });
    let src = Rgb { w: img.w, h: img.h, d: crate::parx::map_collect(&img.d, |v| v.clamp(0.0, 1.0)) };
    let mut top = remap_rgb(&src, &mx, &my, out, out, Interpolation::Linear);
    crate::parx::each_mut_enum(&mut top.d[..], |k, o| {
        if rho[k / 3] > 1.0 {
            *o = 0.0;
        }
    });
    bytes(&top)
}

/// `np.pad(img, ..., mode="reflect")` index.
fn reflect(i: i64, n: usize) -> usize {
    let n = n as i64;
    if n == 1 {
        return 0;
    }
    let period = 2 * (n - 1);
    let mut m = i.rem_euclid(period);
    if m >= n {
        m = period - m;
    }
    m as usize
}

/// The stereo pair of a planet (and its rings), as the dialog builds it: the ROI around the disc,
/// the sphere re-projection, the alignment of the two discs, the starfield and the background
/// parallax, the rings in front of and behind the disc.
fn planet_pair(img: &Rgb, p: &Params, cx: f64, cy: f64, r: f64) -> (Vec<u8>, Vec<u8>, usize, usize) {
    let (wf, hf) = (img.w, img.h);
    let min_sz = if p.min_size.is_finite() { p.min_size.max(1.0) } else { 1.0 };
    let max_sz = if p.max_size.is_finite() { p.max_size.max(min_sz) } else { min_sz };
    let mut s = (r * p.pad).clamp(min_sz, max_sz) as i64;
    let rings_on = p.kind == Kind::Saturn && p.rings;
    let ring_geom = |k: f64, boost: f64| {
        let a = k * r * boost;
        (a, (a * p.ring_tilt).max(1.0))
    };
    if rings_on {
        let (a_out, b_out) = ring_geom(p.ring_outer, 1.05);
        let th = deg2rad(p.ring_pa);
        let (cth, sth) = (th.cos(), th.sin());
        let dx = (pw2(a_out * cth) + pw2(b_out * sth)).sqrt();
        let dy = (pw2(a_out * sth) + pw2(b_out * cth)).sqrt();
        let need_half = dx.max(dy);
        s = s.max((2.0 * (need_half + 12.0)).ceil() as i64);
    }
    s = s.max((2.0 * r).ceil() as i64 + 4);
    s = (s as f64).clamp(min_sz, max_sz * 4.0) as i64;
    let (cx_i, cy_i) = (cx.round_ties_even() as i64, cy.round_ties_even() as i64);
    let half = s / 2;
    let su = s as usize;
    let mut roi = Rgb::zeros(su, su);
    crate::parx::chunks_mut_enum(&mut roi.d[..], su * 3, |j, row| {
        let sy = reflect(cy_i - half + j as i64, hf);
        for i in 0..su {
            let q = (sy * wf + reflect(cx_i - half + i as i64, wf)) * 3;
            row[i * 3..i * 3 + 3].copy_from_slice(&img.d[q..q + 3]);
        }
    });
    let (w0, h0) = (su, su);
    let c0 = half as f64;
    let c0f = c0 as f32;
    let r2 = pw2(r) as f32;
    let disk: Mask = crate::parx::collect_range(w0 * h0, |k| {
        let dx = (k % w0) as f32 - c0f;
        let dy = (k / w0) as f32 - c0f;
        dx * dx + dy * dy <= r2
    });
    let radius = r.max(16.0);
    let [lx, ly, rx, ry] = sphere_maps(w0, h0, p.theta, radius);
    let mut lw = remap_rgb(&roi, &lx, &ly, w0, h0, Interpolation::Lanczos4);
    let mut rw = remap_rgb(&roi, &rx, &ry, w0, h0, Interpolation::Lanczos4);
    let mut mask_l = remap_mask(&disk, w0, h0, &lx, &ly, w0, h0);
    let mut mask_r = remap_mask(&disk, w0, h0, &rx, &ry, w0, h0);

    let mut rings: Option<(Rgb, Rgb, Mask, Mask, Mask, Mask)> = None;
    if rings_on {
        let (a_out, b_out) = ring_geom(p.ring_outer, 1.05);
        let (a_in, b_in) = ring_geom(p.ring_inner, 1.0);
        let ring = annulus_mask(w0, h0, c0, c0, a_out, b_out, a_in, b_in, p.ring_pa);
        let mut tex = roi.clone();
        crate::parx::chunks_mut_enum(&mut tex.d[..], 3, |k, px| {
            if !ring[k] {
                px.fill(0.0);
            }
        });
        // `_yaw_warp_maps`: both eyes get the same planar squeeze.
        let ca = deg2rad(p.theta).cos();
        let n = w0 * h0;
        let yx: Vec<f32> = crate::parx::collect_range(n, |k| (c0 + f64::from((k % w0) as f32 - c0f) * ca) as f32);
        let yy: Vec<f32> = crate::parx::collect_range(n, |k| (k / w0) as f32);
        let ring_l = remap_rgb(&tex, &yx, &yy, w0, h0, Interpolation::Linear);
        let ring_r = ring_l.clone();
        let th = deg2rad(p.ring_pa + 90.0);
        let (nx, ny) = (th.cos(), th.sin());
        let side = |k: usize| f64::from((k % w0) as f32 - c0f) * nx + f64::from((k / w0) as f32 - c0f) * ny;
        let front: Mask = crate::parx::collect_range(n, |k| ring[k] && side(k) > 0.0);
        let back: Mask = crate::parx::collect_range(n, |k| ring[k] && side(k) <= 0.0);
        let lf = remap_mask(&front, w0, h0, &yx, &yy, w0, h0);
        let lb = remap_mask(&back, w0, h0, &yx, &yy, w0, h0);
        rings = Some((ring_l, ring_r, lf.clone(), lb.clone(), lf, lb));
    }

    if let (Some(cl), Some(cr)) = (mask_centroid(&mask_l, w0), mask_centroid(&mask_r, w0)) {
        let tx = 0.5 * (cl.0 + cr.0);
        let ty = 0.5 * (cl.1 + cr.1);
        let (dxl, dyl) = (tx - cl.0, ty - cl.1);
        let (dxr, dyr) = (tx - cr.0, ty - cr.1);
        lw = shift_image(&lw, dxl, dyl);
        rw = shift_image(&rw, dxr, dyr);
        mask_l = shift_mask(&mask_l, w0, h0, dxl, dyl);
        mask_r = shift_mask(&mask_r, w0, h0, dxr, dyr);
        if let Some((rl, rr, lf, lb, rf, rb)) = rings.as_mut() {
            *rl = shift_image(rl, dxl, dyl);
            *rr = shift_image(rr, dxr, dyr);
            *lf = shift_mask(lf, w0, h0, dxl, dyl);
            *lb = shift_mask(lb, w0, h0, dxl, dyl);
            *rf = shift_mask(rf, w0, h0, dxr, dyr);
            *rb = shift_mask(rb, w0, h0, dxr, dyr);
        }
    }

    let mut bg = Rgb::zeros(w0, h0);
    if p.starfield {
        bg = add_starfield(&bg, p.density, p.seed);
    }
    let planet_disp = match (mask_centroid(&mask_l, w0), mask_centroid(&mask_r, w0)) {
        (Some(a), Some(b)) => a.0 - b.0,
        _ => 0.0,
    };
    let v = if p.kind == Kind::Saturn { -p.bg_depth } else { p.bg_depth };
    let depth_pct = v / 100.0;
    let bg_disp = planet_disp * depth_pct;
    let max_bg = 10.0 * (w0.min(h0) as f64);
    let bg_shift = (0.5 * bg_disp).clamp(-max_bg, max_bg);
    let mut ld = shift_image(&bg, bg_shift, 0.0);
    let mut rd = shift_image(&bg, -bg_shift, 0.0);
    let put = |dst: &mut Rgb, src: &Rgb, sel: &(dyn Fn(usize) -> bool + Sync)| {
        crate::parx::chunks_mut_enum(&mut dst.d[..], 3, |k, px| {
            if sel(k) {
                px.copy_from_slice(&src.d[k * 3..k * 3 + 3]);
            }
        });
    };
    if let Some((rl, rr, _, lb, _, rb)) = rings.as_ref() {
        put(&mut ld, rl, &|k| lb[k] && !mask_l[k]);
        put(&mut rd, rr, &|k| rb[k] && !mask_r[k]);
    }
    put(&mut ld, &lw, &|k| mask_l[k]);
    put(&mut rd, &rw, &|k| mask_r[k]);
    if let Some((rl, rr, lf, _, rf, _)) = rings.as_ref() {
        put(&mut ld, rl, &|k| lf[k]);
        put(&mut rd, rr, &|k| rf[k]);
    }
    (bytes(&ld), bytes(&rd), w0, h0)
}

pub(crate) fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    let p = params_of(p);
    let img = e.image_mut()?;
    if img.channels() < 3 {
        return Err(Error::param("planetproj", "the image must be RGB (3 channels)".to_string()));
    }
    let (w, h) = (img.width(), img.height());
    let mut rgb = Rgb::zeros(w, h);
    let plane = |c: usize| img.plane(c).ok_or_else(|| Error::Internal { op: "planetproj".into(), message: format!("channel {c} missing") });
    let (red, green, blue) = (plane(0)?, plane(1)?, plane(2)?);
    crate::parx::chunks_mut_enum(&mut rgb.d, w * 3, |y, row| {
        let line = y * w..(y + 1) * w;
        let samples = red[line.clone()].iter().zip(&green[line.clone()]).zip(&blue[line]);
        for (out, ((r, g), b)) in row.as_chunks_mut::<3>().0.iter_mut().zip(samples) {
            *out = [*r, *g, *b];
        }
    });
    let (cx, cy, r) = match p.disk {
        Some(d) => d,
        None => match planet_centroid_and_area(green, w, h) {
            Some((cx, cy, area)) => (cx, cy, 32.0f64.max((area / std::f64::consts::PI).sqrt())),
            None => (0.5 * (w as f64 - 1.0), 0.5 * (h as f64 - 1.0), 0.25 * (w.min(h) as f64)),
        },
    };
    let (out, ow, oh, what) = if p.kind == Kind::Pseudo {
        let (l, r8) = pseudo_pair(&rgb, &p);
        match p.mode {
            Mode::Anaglyph => (anaglyph(&l, &r8), w, h, "pseudo surface anaglyph"),
            Mode::Cross => {
                let (o, a, b) = side_by_side(&l, &r8, w, h, true);
                (o, a, b, "pseudo surface cross-eye pair")
            }
            _ => {
                let (o, a, b) = side_by_side(&l, &r8, w, h, false);
                (o, a, b, "pseudo surface parallel pair")
            }
        }
    } else if p.kind == Kind::Galaxy || p.mode == Mode::Galaxy {
        let size = (w.max(h)).clamp(256, 2400);
        (galaxy_topdown(&rgb, cx, cy, r, p.ring_pa, p.ring_tilt, size), size, size, "galaxy face-on view")
    } else {
        let (l, r8, sw, sh) = planet_pair(&rgb, &p, cx, cy, r);
        match p.mode {
            Mode::Anaglyph => (anaglyph(&l, &r8), sw, sh, "anaglyph"),
            Mode::Cross => {
                let (o, a, b) = side_by_side(&l, &r8, sw, sh, true);
                (o, a, b, "cross-eye pair")
            }
            _ => {
                let (o, a, b) = side_by_side(&l, &r8, sw, sh, false);
                (o, a, b, "parallel pair")
            }
        }
    };
    let n = ow * oh;
    let mut data = vec![0.0f32; n * 3];
    crate::parx::each_mut_enum(&mut data[..], |k, o| {
        let (c, i) = (k / n, k % n);
        *o = f32::from(out[i * 3 + c]) / 255.0;
    });
    let fresh = img.with_data(ow, oh, 3, data)?;
    e.image = Some(fresh);
    Ok(Outcome::msg(format!("planetproj: {what} {ow}x{oh} (disc center {cx:.1},{cy:.1}, radius {r:.1})")))
}
