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

//! `astrometric_distortion`: the "Astrometric Distortion & Histogram" view of the Image Peeker
//! (`DistortionGridDialog`). The stars of the frame (SEP at 50 sigma, 10 when none is found, the
//! thousand brightest), their SIP displacement in arc seconds and its histogram, and the grid of
//! the frame warped by the polynomials, sampled for the window that draws it at any warp.

use astrot_core::{Error, Result};
use astrot_ops::peeker::SipPolynomials;
use astrot_register::sep;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

/// Points of every grid line (`np.linspace(0, W-1, 200)`).
const LINE_POINTS: usize = 200;
/// Bins of the residual histogram (`ax.hist(..., bins=30)`).
const HIST_BINS: usize = 30;
/// Stars kept, the brightest (`_target_max`).
const TARGET_MAX: usize = 1000;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Params {
    /// Grid lines per side (`n_grid_lines`).
    grid: usize,
    /// The warp of the grid (`amplify`, the slider of the window).
    amplify: f64,
}

fn parse(args: &[String]) -> Result<Value> {
    let mut p = Params { grid: 10, amplify: 60.0 };
    for a in args {
        if let Some(v) = words::opt(std::slice::from_ref(a), "grid") {
            p.grid = words::int(v, "grid")?.clamp(0, 100) as usize;
        } else if let Some(v) = words::opt(std::slice::from_ref(a), "amplify") {
            p.amplify = words::num(v, "amplify")?;
        } else {
            return Err(Error::param("astrometric_distortion", format!("Unknown parameter {a}, aborting.")));
        }
    }
    if p.grid < 1 {
        return Err(Error::param("astrometric_distortion", "-grid must be at least 1"));
    }
    if !(0.0..=200.0).contains(&p.amplify) {
        return Err(Error::param("astrometric_distortion", "-amplify runs from 0 to 200"));
    }
    ser(&p)
}

/// `u**i` of NumPy on a float array: 1, the value, its square, else the `pow` of the C library.
fn np_pow(u: f64, i: usize) -> f64 {
    match i {
        0 => 1.0,
        1 => u,
        2 => u * u,
        _ => u.powf(i as f64),
    }
}

/// `eval_sip`: the displacement in pixels at `u = x - CRPIX1`, `v = y - CRPIX2`, term by term
/// as the vectorised loop adds them.
fn eval_sip(sip: &SipPolynomials, u: f64, v: f64) -> (f64, f64) {
    let (mut dx, mut dy) = (0.0, 0.0);
    for i in 0..=sip.order {
        for j in 0..=(sip.order - i) {
            let a = sip.a.get(i).and_then(|r| r.get(j)).copied().unwrap_or(0.0);
            let b = sip.b.get(i).and_then(|r| r.get(j)).copied().unwrap_or(0.0);
            if a != 0.0 {
                dx += a * np_pow(u, i) * np_pow(v, j);
            }
            if b != 0.0 {
                dy += b * np_pow(u, i) * np_pow(v, j);
            }
        }
    }
    (dx, dy)
}

/// `math.hypot(x, y)` of Python (CPython `vector_norm`): the squares summed in double-length
/// arithmetic (`dl_mul` through a fused multiply-add, `dl_fast_sum`), the square root, then one
/// differential correction. It differs from the C library `hypot` by an ulp now and then.
fn py_hypot(x: f64, y: f64) -> f64 {
    let (x, y) = (x.abs(), y.abs());
    if x.is_infinite() || y.is_infinite() {
        return f64::INFINITY;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    let max = x.max(y);
    if max == 0.0 {
        return max;
    }
    if max < f64::MIN_POSITIVE {
        // `max_e < -1023`: scaled up by DBL_MIN first
        return f64::MIN_POSITIVE * py_hypot(x / f64::MIN_POSITIVE, y / f64::MIN_POSITIVE);
    }
    // frexp: max = m * 2^e with m in [0.5, 1)
    let max_e = ((max.to_bits() >> 52) & 0x7ff) as i32 - 1022;
    let scale = 2f64.powi(-max_e);
    let dl_mul = |a: f64, b: f64| {
        let hi = a * b;
        (hi, a.mul_add(b, -hi))
    };
    let dl_fast_sum = |a: f64, b: f64| {
        let hi = a + b;
        (hi, (a - hi) + b)
    };
    let (mut csum, mut frac1, mut frac2) = (1.0_f64, 0.0_f64, 0.0_f64);
    for v in [x, y] {
        let v = v * scale;
        let (hi, lo) = dl_mul(v, v);
        let (s_hi, s_lo) = dl_fast_sum(csum, hi);
        csum = s_hi;
        frac1 += lo;
        frac2 += s_lo;
    }
    let mut h = (csum - 1.0 + (frac1 + frac2)).sqrt();
    let (hi, lo) = dl_mul(-h, h);
    let (s_hi, s_lo) = dl_fast_sum(csum, hi);
    csum = s_hi;
    frac1 += lo;
    frac2 += s_lo;
    let x = csum - 1.0 + (frac1 + frac2);
    h += x / (2.0 * h);
    h / scale
}

/// `_arcsec_per_pix_from_header`: the scale of `PC x CDELT`, else of the CD matrix, else of the
/// pixel size and the focal length.
fn arcsec_per_pixel(meta: &astrot_core::Metadata) -> Option<f64> {
    let get = |k: &str| meta.get_f64(k);
    if get("PC1_1").is_some() || get("PC2_2").is_some() {
        let (c1, c2) = (get("CDELT1").unwrap_or(1.0), get("CDELT2").unwrap_or(1.0));
        let (cd11, cd12) = (c1 * get("PC1_1").unwrap_or(1.0), c1 * get("PC1_2").unwrap_or(0.0));
        let (cd21, cd22) = (c2 * get("PC2_1").unwrap_or(0.0), c2 * get("PC2_2").unwrap_or(1.0));
        let scale = (cd11 * cd22 - cd12 * cd21).abs().sqrt();
        if scale > 0.0 {
            return Some(scale * 3600.0);
        }
    }
    if let Some(cd11) = get("CD1_1") {
        let (cd12, cd21, cd22) = (get("CD1_2").unwrap_or(0.0), get("CD2_1").unwrap_or(0.0), get("CD2_2").unwrap_or(0.0));
        let scale = (cd11 * cd22 - cd12 * cd21).abs().sqrt();
        if scale > 0.0 {
            return Some(scale * 3600.0);
        }
    }
    match (get("XPIXSZ"), get("FOCALLEN")) {
        (Some(px), Some(fl)) if px > 0.0 && fl > 0.0 => Some(206.264806 * (px / fl)),
        _ => None,
    }
}

/// `np.linspace(start, stop, num)`: `start + k * step`, the last point exactly `stop`.
fn linspace(start: f64, stop: f64, num: usize) -> Vec<f64> {
    if num == 1 {
        return vec![start];
    }
    let step = (stop - start) / (num - 1) as f64;
    let mut out: Vec<f64> = (0..num).map(|k| k as f64 * step + start).collect();
    out[num - 1] = stop;
    out
}

/// `np.histogram(values, bins)`: the edges between the extremes (widened by a half when they
/// are equal) and the counts, the last bin closed.
fn np_histogram(values: &[f64], bins: usize) -> (Vec<f64>, Vec<u64>) {
    let mut counts = vec![0u64; bins];
    if values.is_empty() {
        return (linspace(0.0, 1.0, bins + 1), counts);
    }
    let (mut first, mut last) = values.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    if first == last {
        first -= 0.5;
        last += 0.5;
    }
    let edges = linspace(first, last, bins + 1);
    let norm = bins as f64 / (last - first);
    for &v in values {
        if v < first || v > last {
            continue;
        }
        let mut k = ((v - first) * norm) as usize;
        if k == bins {
            k -= 1;
        }
        if v < edges[k] {
            k = k.saturating_sub(1);
        } else if k + 1 < bins && v >= edges[k + 1] {
            k += 1;
        }
        counts[k] += 1;
    }
    (edges, counts)
}

fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: Params = de(v)?;
    let img = e.image()?;
    let (w, h, c) = (img.width(), img.height(), img.channels());
    // Without SIP terms the reason depends on the header: a frame that was never plate solved
    // is told so, a solved one is told it needs a SIP-enabled solve.
    let mut sip = SipPolynomials::from_cards(&img.meta.cards).ok_or_else(|| {
        if astrot_core::wcs::Wcs::from_meta(&img.meta).is_none() {
            return Error::param("astrometric_distortion", "The frame has no astrometric solution, aborting.");
        }
        Error::param(
            "astrometric_distortion",
            "This image has a valid WCS, but no SIP distortion terms (A_*, B_*).\nAstrometric distortion analysis requires a SIP-enabled solve.",
        )
    })?;
    let asp = arcsec_per_pixel(&img.meta).ok_or_else(|| Error::param("astrometric_distortion", "Cannot determine pixel scale."))?;
    // The reference works on the frame top down: a frame stored bottom up is turned over on load
    // with its header (`_flip_vertical_wcs_header`): CRPIX2 about the centre, the A terms times
    // (-1)^j, the B terms times -(-1)^j, each only when its `_ORDER` card is there.
    let bottom_up = !img.meta.display_top_down;
    if bottom_up {
        sip.crpix.1 = (h as f64 + 1.0) - sip.crpix.1;
        let has = |k: &str| img.meta.cards.iter().any(|c| c.key == k);
        let (flip_a, flip_b) = (has("A_ORDER"), has("B_ORDER"));
        for i in 0..sip.a.len() {
            for j in 0..sip.a[i].len() {
                let sign = if j % 2 == 1 { -1.0 } else { 1.0 };
                if flip_a {
                    sip.a[i][j] *= sign;
                }
                if flip_b {
                    sip.b[i][j] = -(sip.b[i][j] * sign);
                }
            }
        }
    }
    // `img.mean(-1)` of `np.clip(arr, 0, 1)`, in single precision, rows top down
    let planes: Vec<&[f32]> = img.planes().collect();
    let mut gray = vec![0.0_f32; w * h];
    crate::parx::chunks_mut_enum(&mut gray[..], w, |y, row| {
        let src_row = if bottom_up { (h - 1 - y) * w } else { y * w };
        for (x, o) in row.iter_mut().enumerate() {
            let k = src_row + x;
            let mut sum = 0.0_f32;
            for plane in &planes {
                sum += plane[k].clamp(0.0, 1.0);
            }
            *o = sum / c as f32;
        }
    });
    let bkg = sep::Background::new(&gray, w, h, None, sep::BackgroundOptions::default());
    let back = bkg.back();
    let mut sub = gray;
    crate::parx::each_mut_zip(&mut sub[..], &back[..], |v, &b| *v -= b);
    let noise = sep::Noise::StdDev(f64::from(bkg.globalrms));
    let opt = sep::ExtractOptions::default();
    sep::extract::reset_rand();
    let extract = |thresh: f32| {
        sep::extract(&sub, w, h, thresh, noise, &opt).map_err(|err| Error::param("astrometric_distortion", format!("{err:?}")))
    };
    let mut stars = extract(50.0)?;
    if stars.is_empty() {
        stars = extract(10.0)?;
    }
    if stars.len() > TARGET_MAX {
        // `np.argsort(stars['flux'])[::-1][:_target_max]`
        let mut order: Vec<usize> = (0..stars.len()).collect();
        order.sort_by(|&a, &b| stars[a].flux.total_cmp(&stars[b].flux));
        order.reverse();
        stars = order.into_iter().take(TARGET_MAX).map(|k| stars[k].clone()).collect();
    }
    if stars.len() < 10 {
        return Err(Error::param("astrometric_distortion", "Not enough stars found."));
    }
    let (crpix1, crpix2) = sip.crpix;
    let residuals: Vec<f64> = stars
        .iter()
        .map(|s| {
            let (dx, dy) = eval_sip(&sip, s.x - crpix1, s.y - crpix2);
            dx.hypot(dy) * asp
        })
        .collect();
    let (edges, counts) = np_histogram(&residuals, HIST_BINS);
    // the grid lines, the displacement of each sample kept apart so the window warps them
    let n = p.grid;
    let (wf, hf) = ((w.max(1) - 1) as f64, (h.max(1) - 1) as f64);
    let sample = |x: f64, y: f64| {
        let (dx, dy) = eval_sip(&sip, x - crpix1, y - crpix2);
        [x, y, dx, dy]
    };
    let mut lines: Vec<Vec<[f64; 4]>> = Vec::with_capacity(2 * (n + 1));
    for i in 0..=n {
        let y0 = i as f64 * hf / n as f64;
        lines.push(linspace(0.0, wf, LINE_POINTS).into_iter().map(|x| sample(x, y0)).collect());
    }
    for j in 0..=n {
        let x0 = j as f64 * wf / n as f64;
        lines.push(linspace(0.0, hf, LINE_POINTS).into_iter().map(|y| sample(x0, y)).collect());
    }
    let mut nodes: Vec<[f64; 5]> = Vec::with_capacity((n + 1) * (n + 1));
    for j in 0..=n {
        for i in 0..=n {
            let (x0, y0) = (j as f64 * wf / n as f64, i as f64 * hf / n as f64);
            let [x, y, dx, dy] = sample(x0, y0);
            // the label: `math.hypot(dxr[idx], dyr[idx]) * arcsec_per_pix`
            nodes.push([x, y, dx, dy, py_hypot(dx, dy) * asp]);
        }
    }
    let mean = residuals.iter().sum::<f64>() / residuals.len() as f64;
    let max = residuals.iter().copied().fold(0.0_f64, f64::max);
    Ok(Outcome {
        messages: vec![format!(
            "SIP order {}, {} stars, residual mean {mean:.3}\" max {max:.3}\" at {asp:.3}\"/px",
            sip.order,
            residuals.len()
        )],
        data: Some(json!({
            "width": w,
            "height": h,
            // the samples are in the rows of the frame as shown, top down
            "top_down": true,
            "order": sip.order,
            "grid": n,
            "amplify": p.amplify,
            "arcsec_per_pix": asp,
            "stars": residuals.len(),
            "residuals_arcsec": residuals,
            "edges": edges,
            "counts": counts,
            "lines": lines,
            "nodes": nodes,
        })),
    })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "astrometric_distortion",
        aliases: &[],
        usage: "astrometric_distortion [-grid=10] [-amplify=60]",
        summary: "Image Peeker: the SIP distortion grid, the star residuals and their histogram",
        origins: &[Origin::Toolkit],
        needs_image: true,
        records_history: false,
        parse,
        exec,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::{Card, CardValue};

    /// A field of 40 stars with a second order SIP and a solution of 2 arc seconds a pixel.
    fn engine(sip: bool) -> Engine {
        let mut e = Engine::new();
        let (w, h) = (160usize, 120usize);
        let mut data = vec![0.05_f32; w * h];
        for k in 0..40usize {
            let (cx, cy) = (8 + (k * 37) % 144, 8 + (k * 53) % 104);
            for dy in -3i64..=3 {
                for dx in -3i64..=3 {
                    let r2 = (dx * dx + dy * dy) as f32;
                    let idx = (cy as i64 + dy) as usize * w + (cx as i64 + dx) as usize;
                    data[idx] += 0.8 * (-r2 / 2.0).exp();
                }
            }
        }
        let mut img = astrot_core::Image::from_planar(w, h, 1, data).expect("the frame");
        img.meta.display_top_down = true;
        let mut cards = vec![("CRPIX1", 80.5), ("CRPIX2", 60.5), ("CD1_1", -2.0 / 3600.0), ("CD2_2", 2.0 / 3600.0)];
        if sip {
            cards.extend([("A_2_0", 5e-5), ("A_1_1", 1e-5), ("A_0_2", 0.0), ("B_2_0", 0.0), ("B_1_1", 0.0), ("B_0_2", -4e-5)]);
        }
        for (k, v) in cards {
            img.meta.cards.push(Card::new(k, CardValue::Real(v), ""));
        }
        e.image = Some(img);
        e
    }

    #[test]
    fn the_grid_and_the_histogram_are_reported() {
        let mut e = engine(true);
        let out = e.exec_line("astrometric_distortion -grid=4").expect("the grid");
        let d = out.data.unwrap_or(Value::Null);
        assert_eq!(d["order"], json!(2));
        assert!((d["arcsec_per_pix"].as_f64().unwrap_or(0.0) - 2.0).abs() < 1e-9);
        assert_eq!(d["lines"].as_array().map(Vec::len), Some(10));
        assert_eq!(d["lines"][0].as_array().map(Vec::len), Some(LINE_POINTS));
        assert_eq!(d["nodes"].as_array().map(Vec::len), Some(25));
        let counts: u64 = d["counts"].as_array().map(|a| a.iter().filter_map(Value::as_u64).sum()).unwrap_or(0);
        assert_eq!(counts, d["stars"].as_u64().unwrap_or(0));
        assert_eq!(d["edges"].as_array().map(Vec::len), Some(HIST_BINS + 1));
        // the corner node of the grid: (0, 0), 80.5 and 60.5 pixels from the reference
        let node = &d["nodes"][0];
        let (u, v) = (-80.5_f64, -60.5_f64);
        assert!((node[2].as_f64().unwrap_or(0.0) - (5e-5 * u * u + 1e-5 * u * v)).abs() < 1e-12);
        assert!((node[3].as_f64().unwrap_or(0.0) - (-4e-5 * v * v)).abs() < 1e-12);
    }

    /// A frame stored bottom up is measured as the reference measures it after its load: turned
    /// over with its header. The same frame stored top down with the turned header gives the same
    /// residuals.
    #[test]
    fn a_bottom_up_frame_is_measured_top_down_with_its_header_turned() {
        let mut top = engine(true);
        let (w, h) = (160usize, 120usize);
        let img = top.image.as_mut().expect("the frame");
        let order = |img: &mut astrot_core::Image| {
            for k in ["A_ORDER", "B_ORDER"] {
                img.meta.cards.push(Card::new(k, CardValue::Int(2), ""));
            }
        };
        order(img);
        let rows: Vec<f32> = (0..h).rev().flat_map(|y| img.data()[y * w..(y + 1) * w].to_vec()).collect();
        let mut bottom = astrot_core::Image::from_planar(w, h, 1, rows).expect("the frame");
        bottom.meta.display_top_down = false;
        // the header of the bottom up file, from which the load gives back the top down one
        for (k, v) in [
            ("CRPIX1", 80.5),
            ("CRPIX2", (h as f64 + 1.0) - 60.5),
            ("CD1_1", -2.0 / 3600.0),
            ("CD2_2", -2.0 / 3600.0),
            ("A_2_0", 5e-5),
            ("A_1_1", -1e-5),
            ("A_0_2", 0.0),
            ("B_2_0", -0.0),
            ("B_1_1", 0.0),
            ("B_0_2", 4e-5),
        ] {
            bottom.meta.cards.push(Card::new(k, CardValue::Real(v), ""));
        }
        order(&mut bottom);
        let mut low = Engine::new();
        low.image = Some(bottom);
        let a = top.exec_line("astrometric_distortion").expect("top down").data.unwrap_or(Value::Null);
        let b = low.exec_line("astrometric_distortion").expect("bottom up").data.unwrap_or(Value::Null);
        assert_eq!(a["stars"], b["stars"]);
        assert_eq!(a["residuals_arcsec"], b["residuals_arcsec"]);
        assert_eq!(a["counts"], b["counts"]);
    }

    #[test]
    fn the_histogram_is_the_one_of_numpy() {
        let (edges, counts) = np_histogram(&[0.0, 0.5, 1.0, 1.0, 2.0], 4);
        assert_eq!(edges, vec![0.0, 0.5, 1.0, 1.5, 2.0]);
        assert_eq!(counts, vec![1, 1, 2, 1]);
        let (edges, counts) = np_histogram(&[3.0, 3.0], 2);
        assert_eq!(edges, vec![2.5, 3.0, 3.5]);
        assert_eq!(counts, vec![0, 2]);
    }

    #[test]
    fn a_frame_without_sip_or_with_bad_options_is_refused() {
        // The fixture header has no full solution (no CRVAL): the reason says it is not solved.
        let mut e = engine(false);
        let err = e.exec_line("astrometric_distortion").expect_err("no SIP terms").to_string();
        assert!(err.contains("no astrometric solution"), "{err}");
        let mut e = engine(true);
        assert!(e.exec_line("astrometric_distortion -grid=0").is_err());
        assert!(e.exec_line("astrometric_distortion -amplify=300").is_err());
        assert!(e.exec_line("astrometric_distortion -bins=6").is_err());
    }
}
