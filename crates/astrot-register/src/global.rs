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

use astrot_cv::linalg::{gemm33, solve3x3};
use astrot_cv::warp::Sample;
use astrot_cv::{Border, Interpolation, warp_perspective};

use crate::PsfStar;

/// `FWHM_stats(stars, nb, ...)`: mean FWHM along both axes and mean background of the
/// non-saturated stars.
pub fn fwhm_stats(stars: &[PsfStar]) -> (f32, f32, f32) {
    if stars.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let (mut fx, mut fy, mut b) = (0.0f64, 0.0f64, 0.0f64);
    let mut n = 0usize;
    for s in stars {
        if !s.has_saturated {
            fx += s.fwhmx;
            fy += s.fwhmy;
            b += s.b;
            n += 1;
        }
    }
    let n = n.max(1) as f64;
    ((fx / n) as f32, (fy / n) as f32, (b / n) as f32)
}

/// `print_alignment_results`: the lines the engine logs for a registered image.
pub fn alignment_report(h: &[f64; 9], pair_matched: i32, inliers: i32, filenum: i32, fwhm: f32, roundness: f32) -> Vec<String> {
    let ratio = 1.0 - (f64::from(pair_matched) - f64::from(inliers)) / f64::from(pair_matched);
    let scale_x = (h[0] * h[0] + h[1] * h[1]).sqrt();
    let scale_y = (h[3] * h[3] + h[4] * h[4]).sqrt();
    let scale = (scale_x + scale_y) * 0.5;
    let rotation = h[1].atan2(h[0]) * 180.0 / std::f64::consts::PI;
    vec![
        format!("Matching stars in image {filenum}: done"),
        format!("Initial pair matches: {pair_matched}"),
        format!("Pair matches after fitting: {inliers}"),
        format!("Inliers:{ratio:11.3}"),
        format!("scaleX:{scale_x:12.3}"),
        format!("scaleY:{scale_y:12.3}"),
        format!("scale:{scale:13.3}"),
        format!("rotation:{rotation:+10.3} deg"),
        format!("dx:{:+15.2} px", -h[2]),
        format!("dy:{:+15.2} px", -h[5]),
        format!("FWHM:{fwhm:13.2} px"),
        format!("roundness:{roundness:8.2}"),
    ]
}

/// `cvPrepareH`: scaling about the image centre, then the Y flips between the engine's frame (row 0
/// at the bottom, star coordinates) and OpenCV's (row 0 first).
pub fn prepare_h(h: &[f64; 9], scale: f64, source_ry: usize, target_ry: usize) -> [f64; 9] {
    let mut hh = *h;
    if scale != 1.0 {
        let mut s = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        s[0] = scale;
        s[4] = scale;
        s[2] -= 0.5 * (1.0 - scale);
        s[5] -= 0.5 * (1.0 - scale);
        hh = gemm33(&s, &hh);
    }
    let mut f1 = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    f1[4] = -1.0;
    f1[5] = source_ry as f64 - 1.0;
    let mut f2 = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    f2[4] = -1.0;
    f2[5] = target_ry as f64 - 1.0;
    // F2.inv() * H * F1: MatOp_Solve (LU) then gemm.
    gemm33(&solve3x3(&f2, &hh), &f1)
}

/// `CLAMPING_FACTOR`.
const CLAMPING_FACTOR: f64 = 0.98;

/// Interleaves the engine planes (R, G, B) as OpenCV BGR.
fn to_bgr<T: Copy>(planes: &[Vec<T>]) -> Vec<T> {
    if planes.len() == 1 {
        return planes[0].clone();
    }
    let mut v = Vec::with_capacity(planes[0].len() * 3);
    for ((r, g), b) in planes[0].iter().zip(&planes[1]).zip(&planes[2]) {
        v.push(*b);
        v.push(*g);
        v.push(*r);
    }
    v
}

fn from_bgr<T: Copy>(v: &[T], cn: usize) -> Vec<Vec<T>> {
    if cn == 1 {
        return vec![v.to_vec()];
    }
    let n = v.len() / 3;
    let mut r = Vec::with_capacity(n);
    let mut g = Vec::with_capacity(n);
    let mut b = Vec::with_capacity(n);
    for i in 0..n {
        b.push(v[i * 3]);
        g.push(v[i * 3 + 1]);
        r.push(v[i * 3 + 2]);
    }
    vec![r, g, b]
}

/// Sample types of `cvTransformImage`: the guide scaling of the clamp (`guide * 0.98` through
/// `convertTo`, single precision, rounded for WORD data).
pub trait TransformSample: Sample + PartialOrd {
    fn scale_guide(self) -> Self;
}

impl TransformSample for f32 {
    fn scale_guide(self) -> Self {
        self * CLAMPING_FACTOR as f32
    }
}

impl TransformSample for u16 {
    fn scale_guide(self) -> Self {
        Sample::cast(f32::from(self) * CLAMPING_FACTOR as f32)
    }
}

/// `cvTransformImage(image, width, height, H, scale, interpolation, clamp, NULL)` on planes in
/// the engine's memory order. Returns the new planes (`target_w x target_h`).
#[allow(clippy::too_many_arguments)]
pub fn transform_planes<T: TransformSample>(
    planes: &[Vec<T>],
    w: usize,
    h: usize,
    target_w: usize,
    target_h: usize,
    hom: &[f64; 9],
    scale: f64,
    interp: Interpolation,
    clamp: bool,
) -> Vec<Vec<T>> {
    let cn = planes.len();
    let src = to_bgr(planes);
    let m = prepare_h(hom, scale, h, target_h);
    let mut out = vec![T::default(); target_w * target_h * cn];
    warp_perspective(&src, w, h, cn, &mut out, target_w, target_h, &m, false, interp, Border::Transparent);
    if clamp && matches!(interp, Interpolation::Lanczos4 | Interpolation::Cubic) {
        let mut guide = vec![T::default(); target_w * target_h * cn];
        warp_perspective(&src, w, h, cn, &mut guide, target_w, target_h, &m, false, Interpolation::Area, Border::Transparent);
        // tmp1 = out < guide * CLAMPING_FACTOR, dilated with the 3x3 ellipse (a cross), then
        // copyTo(guide, out, tmp1), per channel.
        let mask: Vec<bool> = out.iter().zip(&guide).map(|(o, g)| *o < g.scale_guide()).collect();
        let (tw, th) = (target_w, target_h);
        for y in 0..th {
            for x in 0..tw {
                for c in 0..cn {
                    let at = |yy: usize, xx: usize| mask[(yy * tw + xx) * cn + c];
                    let on = at(y, x)
                        || (x > 0 && at(y, x - 1))
                        || (x + 1 < tw && at(y, x + 1))
                        || (y > 0 && at(y - 1, x))
                        || (y + 1 < th && at(y + 1, x));
                    if on {
                        let i = (y * tw + x) * cn + c;
                        out[i] = guide[i];
                    }
                }
            }
        }
    }
    from_bgr(&out, cn)
}

/// `cvTransformImage` with a distortion: the dst-to-src homography is applied through the
/// pre-computed remnant map (`prepare_H_with_disto_4remap` + `cvRemap`) so the image is sampled
/// exactly once. The clamping guide is remapped with the same maps (interpolated with
/// [`Interpolation::Area`]), like the engine.
#[allow(clippy::too_many_arguments)]
pub fn transform_planes_disto<T: TransformSample>(
    planes: &[Vec<T>],
    w: usize,
    h: usize,
    target_w: usize,
    target_h: usize,
    hom: &[f64; 9],
    scale: f64,
    interp: Interpolation,
    clamp: bool,
    disto: &crate::distorsion::DistoData,
) -> Vec<Vec<T>> {
    use astrot_cv::linalg::solve3x3;
    let cn = planes.len();
    let src = to_bgr(planes);
    let m = prepare_h(hom, scale, h, target_h);
    // H.inv() of cvTransformImage (LU solve against the identity, as cvInvert with CV_LU)
    let eye = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let hinv = solve3x3(&m, &eye);
    let (mut xmap, mut ymap) = (Vec::new(), Vec::new());
    crate::distorsion::prepare_h_with_disto_4remap(&hinv, w, h, target_w, target_h, disto, &mut xmap, &mut ymap);
    let mut out = vec![T::default(); target_w * target_h * cn];
    astrot_cv::warp::remap(&src, w, h, cn, &mut out, target_w, target_h, &xmap, &ymap, interp, Border::Transparent);
    if clamp && matches!(interp, Interpolation::Lanczos4 | Interpolation::Cubic) {
        let mut guide = vec![T::default(); target_w * target_h * cn];
        astrot_cv::warp::remap(&src, w, h, cn, &mut guide, target_w, target_h, &xmap, &ymap, Interpolation::Area, Border::Transparent);
        let mask: Vec<bool> = out.iter().zip(&guide).map(|(o, g)| *o < g.scale_guide()).collect();
        let (tw, th) = (target_w, target_h);
        for y in 0..th {
            for x in 0..tw {
                for c in 0..cn {
                    let at = |yy: usize, xx: usize| mask[(yy * tw + xx) * cn + c];
                    let on = at(y, x)
                        || (x > 0 && at(y, x - 1))
                        || (x + 1 < tw && at(y, x + 1))
                        || (y > 0 && at(y - 1, x))
                        || (y + 1 < th && at(y + 1, x));
                    if on {
                        let i = (y * tw + x) * cn + c;
                        out[i] = guide[i];
                    }
                }
            }
        }
    }
    from_bgr(&out, cn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::distorsion::{DistoData, DistoType, init_disto_map};

    /// An identity distortion must give the very same image as the classic warp.
    #[test]
    fn disto_identity_matches_plain_transform() {
        let (w, h) = (32usize, 24usize);
        let mut p = vec![0f32; w * h];
        for (i, v) in p.iter_mut().enumerate() {
            *v = ((i * 2654435761usize) % 65536) as f32 / 65535.0;
        }
        let planes = vec![p];
        // a small similarity with rotation+shift
        let cos = 0.99998474f64;
        let sin = 0.00523598f64;
        let hom = [cos, -sin, 1.314, sin, cos, -2.718, 0.0, 0.0, 1.0];
        let plain = transform_planes(&planes, w, h, w, h, &hom, 1.0, Interpolation::Lanczos4, false);
        let mut disto = DistoData { dtype: DistoType::MapD2S, order: 2, xref: 15.5, yref: 11.5, ..DistoData::default() }; // all-zero SIP matrices: the identity distortion
        assert!(init_disto_map(w, h, &mut disto));
        let warped = transform_planes_disto(&planes, w, h, w, h, &hom, 1.0, Interpolation::Lanczos4, false, &disto);
        let mut maxdiff = 0f32;
        for (a, b) in plain[0].iter().zip(&warped[0]) {
            maxdiff = maxdiff.max((a - b).abs());
        }
        assert!(maxdiff < 1e-4, "identity disto must match the plain warp, maxdiff {maxdiff}");
    }

    #[test]
    fn prepare_identity_keeps_frame() {
        let id = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        let m = prepare_h(&id, 1.0, 100, 100);
        for (a, b) in m.iter().zip(&id) {
            assert!((a - b).abs() < 1e-12);
        }
        // a shift of +2 px in the engine y (upwards) is -2 rows in OpenCV's frame
        let sh = [1.0, 0.0, 0.0, 0.0, 1.0, 2.0, 0.0, 0.0, 1.0];
        let m = prepare_h(&sh, 1.0, 100, 100);
        assert!((m[5] + 2.0).abs() < 1e-12);
    }

    #[test]
    fn transform_identity_and_stats() {
        let (w, h) = (20, 16);
        let p: Vec<f32> = (0..w * h).map(|i| (i % 9) as f32 / 9.0).collect();
        let id = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        let out = transform_planes(std::slice::from_ref(&p), w, h, w, h, &id, 1.0, Interpolation::Lanczos4, true);
        assert_eq!(out[0], p);
        let rgb = vec![p.clone(), p.clone(), p.clone()];
        let out = transform_planes(&rgb, w, h, w, h, &id, 1.0, Interpolation::Cubic, true);
        assert_eq!(out[2], p);
        assert_eq!(fwhm_stats(&[]), (0.0, 0.0, 0.0));
        let lines = alignment_report(&id, 10, 9, 3, 2.5, 0.9);
        assert_eq!(lines[3], "Inliers:      0.900");
        assert_eq!(lines[8], "dx:          -0.00 px");
    }
}

#[cfg(test)]
mod transform_tests {
    use super::*;
    use astrot_cv::Interpolation;

    /// A translation of the homography moves the content by `(+dx, -dy)` in array rows: the
    /// homography speaks the engine's frame (row 0 at the bottom), the planes OpenCV's. The test is
    /// permanent: every caller that builds a shift from a the engine translation depends on the sign.
    #[test]
    fn the_sign_of_a_translation_in_transform_planes() {
        let (w, h) = (32usize, 32usize);
        let mut plane = vec![0.0f32; w * h];
        plane[10 * w + 10] = 1.0;
        let peak_at = |dx: f64, dy: f64| -> (usize, usize) {
            let m = [1.0, 0.0, dx, 0.0, 1.0, dy, 0.0, 0.0, 1.0];
            let out = transform_planes(&[plane.clone()], w, h, w, h, &m, 1.0, Interpolation::Nearest, false);
            let peak = out[0].iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).expect("a peak");
            (peak.0 % w, peak.0 / w)
        };
        assert_eq!(peak_at(2.0, 3.0), (12, 7));
        assert_eq!(peak_at(-2.0, -3.0), (8, 13));
    }
}
