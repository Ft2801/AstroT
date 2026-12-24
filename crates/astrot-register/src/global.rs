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

use astrot_cv::warp::Sample;
use astrot_cv::{Border, Interpolation, warp_perspective};
use rayon::prelude::*;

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
    astrot_ops::drizzle::prepare_h(h, scale, source_ry, target_ry)
}

/// `CLAMPING_FACTOR`.
const CLAMPING_FACTOR: f64 = 0.98;

/// Interleaves the engine planes (R, G, B) as OpenCV BGR.
/// A number of channels the interleaved layout of a mono or colour frame does not hold.
fn unpaired(channels: usize) -> bool {
    channels == 2 || channels > 3
}

fn to_bgr<T: Copy + Default + Send + Sync>(planes: &[Vec<T>]) -> Vec<T> {
    if planes.len() == 1 {
        return planes[0].clone();
    }
    let mut v = vec![T::default(); planes[0].len() * 3];
    crate::parx::chunks_mut_enum(&mut v[..], 3 * 4096, |k, chunk| {
        let at = k * 4096;
        for (i, px) in chunk.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            px[0] = planes[2][at + i];
            px[1] = planes[1][at + i];
            px[2] = planes[0][at + i];
        }
    });
    v
}

fn from_bgr<T: Copy + Default + Send + Sync>(v: &[T], cn: usize) -> Vec<Vec<T>> {
    if cn == 1 {
        return vec![v.to_vec()];
    }
    let n = v.len() / 3;
    let (mut r, mut g, mut b) = (vec![T::default(); n], vec![T::default(); n], vec![T::default(); n]);
    r.par_chunks_mut(4096).zip(g.par_chunks_mut(4096)).zip(b.par_chunks_mut(4096)).enumerate().for_each(|(k, ((r, g), b))| {
        crate::parx::simd(|| {
            let src = &v[k * 4096 * 3..];
            for i in 0..r.len() {
                b[i] = src[i * 3];
                g[i] = src[i * 3 + 1];
                r[i] = src[i * 3 + 2];
            }
        })
    });
    vec![r, g, b]
}

/// The clamping of `cvTransformImage`: `tmp1 = out < guide * CLAMPING_FACTOR`, dilated with the
/// 3x3 ellipse (a cross), then `copyTo(guide, out, tmp1)`, per channel.
fn clamp_with_guide<T: TransformSample>(out: &mut [T], guide: &[T], tw: usize, th: usize, cn: usize) {
    let row = tw * cn;
    let mut mask = vec![false; out.len()];
    mask.par_chunks_mut(row).zip(out.par_chunks(row)).zip(guide.par_chunks(row)).for_each(|((m, o), g)| {
        crate::parx::simd(|| {
            for ((m, o), g) in m.iter_mut().zip(o).zip(g) {
                *m = *o < g.scale_guide();
            }
        })
    });
    out.par_chunks_mut(row).zip(guide.par_chunks(row)).enumerate().for_each(|(y, (o, g))| {
        crate::parx::simd(|| {
            let here = &mask[y * row..(y + 1) * row];
            let above = (y > 0).then(|| &mask[(y - 1) * row..y * row]);
            let below = (y + 1 < th).then(|| &mask[(y + 1) * row..(y + 2) * row]);
            for (i, o_at) in o[..row].iter_mut().enumerate() {
                let on = here[i]
                    || (i >= cn && here[i - cn])
                    || (i + cn < row && here[i + cn])
                    || above.is_some_and(|a| a[i])
                    || below.is_some_and(|b| b[i]);
                if on {
                    *o_at = g[i];
                }
            }
        })
    });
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
    if unpaired(planes.len()) {
        // two channels, or more than three: each one on its own
        let one = |p: &Vec<T>| transform_planes(std::slice::from_ref(p), w, h, target_w, target_h, hom, scale, interp, clamp);
        return planes.iter().flat_map(one).collect();
    }
    let cn = planes.len();
    let src = to_bgr(planes);
    let m = prepare_h(hom, scale, h, target_h);
    let mut out = vec![T::default(); target_w * target_h * cn];
    warp_perspective(&src, w, h, cn, &mut out, target_w, target_h, &m, false, interp, Border::Transparent);
    if clamp && matches!(interp, Interpolation::Lanczos4 | Interpolation::Cubic) {
        let mut guide = vec![T::default(); target_w * target_h * cn];
        warp_perspective(&src, w, h, cn, &mut guide, target_w, target_h, &m, false, Interpolation::Area, Border::Transparent);
        clamp_with_guide(&mut out, &guide, target_w, target_h, cn);
    }
    from_bgr(&out, cn)
}

/// [`transform_planes`] for the registration of a sequence, sparing memory: the input planes are
/// released once interleaved, the guide and its mask once the clamping is done, and the result is
/// laid out straight as one planar buffer (rows reversed when `top_down`, AstroT's order of a
/// top-down image), the very samples [`transform_planes`] gives.
#[allow(clippy::too_many_arguments)]
pub fn transform_to_planar<T: TransformSample>(
    planes: Vec<Vec<T>>,
    w: usize,
    h: usize,
    target_w: usize,
    target_h: usize,
    hom: &[f64; 9],
    scale: f64,
    interp: Interpolation,
    clamp: bool,
    top_down: bool,
) -> Vec<T> {
    if unpaired(planes.len()) {
        let one = |p: Vec<T>| transform_to_planar(vec![p], w, h, target_w, target_h, hom, scale, interp, clamp, top_down);
        return planes.into_iter().flat_map(one).collect();
    }
    let cn = planes.len();
    let src = to_bgr(&planes);
    drop(planes);
    warp_to_planar(src, cn, w, h, target_w, target_h, hom, scale, interp, clamp, top_down)
}

/// [`transform_to_planar`] of an image held as one planar buffer: its planes are not copied first.
#[allow(clippy::too_many_arguments)]
pub fn transform_buffer_to_planar<T: TransformSample>(
    data: Vec<T>,
    cn: usize,
    w: usize,
    h: usize,
    target_w: usize,
    target_h: usize,
    hom: &[f64; 9],
    scale: f64,
    interp: Interpolation,
    clamp: bool,
    top_down: bool,
) -> Vec<T> {
    let src = if cn == 1 {
        data
    } else {
        let n = w * h;
        let (r, rest) = data.split_at(n);
        let (g, b) = rest.split_at(n);
        let mut v = vec![T::default(); n * 3];
        crate::parx::chunks_mut_enum(&mut v[..], 3 * 4096, |k, chunk| {
            let at = k * 4096;
            for (i, px) in chunk.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                px[0] = b[at + i];
                px[1] = g[at + i];
                px[2] = r[at + i];
            }
        });
        drop(data);
        v
    };
    warp_to_planar(src, cn, w, h, target_w, target_h, hom, scale, interp, clamp, top_down)
}

#[allow(clippy::too_many_arguments)]
fn warp_to_planar<T: TransformSample>(
    src: Vec<T>,
    cn: usize,
    w: usize,
    h: usize,
    target_w: usize,
    target_h: usize,
    hom: &[f64; 9],
    scale: f64,
    interp: Interpolation,
    clamp: bool,
    top_down: bool,
) -> Vec<T> {
    let m = prepare_h(hom, scale, h, target_h);
    let mut out = vec![T::default(); target_w * target_h * cn];
    warp_perspective(&src, w, h, cn, &mut out, target_w, target_h, &m, false, interp, Border::Transparent);
    if clamp && matches!(interp, Interpolation::Lanczos4 | Interpolation::Cubic) {
        let mut guide = vec![T::default(); target_w * target_h * cn];
        warp_perspective(&src, w, h, cn, &mut guide, target_w, target_h, &m, false, Interpolation::Area, Border::Transparent);
        drop(src);
        clamp_with_guide(&mut out, &guide, target_w, target_h, cn);
    } else {
        drop(src);
    }
    if cn == 1 {
        if top_down {
            let mut flipped = Vec::with_capacity(out.len());
            for row in out.chunks_exact(target_w).rev() {
                flipped.extend_from_slice(row);
            }
            return flipped;
        }
        return out;
    }
    // from_bgr, plane by plane (R, G, B), each row put in place.
    let n = target_w * target_h;
    let mut planar = vec![T::default(); n * cn];
    let (r, rest) = planar.split_at_mut(n);
    let (g, b) = rest.split_at_mut(n);
    let row_px = target_w;
    r.par_chunks_mut(row_px).zip(g.par_chunks_mut(row_px)).zip(b.par_chunks_mut(row_px)).enumerate().for_each(|(y, ((r, g), b))| {
        crate::parx::simd(|| {
            let src_row = if top_down { target_h - 1 - y } else { y };
            let src = &out[src_row * row_px * 3..(src_row + 1) * row_px * 3];
            for x in 0..row_px {
                b[x] = src[x * 3];
                g[x] = src[x * 3 + 1];
                r[x] = src[x * 3 + 2];
            }
        })
    });
    planar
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
    use astrot_cv::linalg::{invert3x3, solve3x3};
    if unpaired(planes.len()) {
        let one = |p: &Vec<T>| transform_planes_disto(std::slice::from_ref(p), w, h, target_w, target_h, hom, scale, interp, clamp, disto);
        return planes.iter().flat_map(one).collect();
    }
    let cn = planes.len();
    let src = to_bgr(planes);
    let m = prepare_h(hom, scale, h, target_h);
    // H.inv() of cvTransformImage: the direct formula OpenCV uses up to three rows.
    let eye = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let hinv = invert3x3(&m).unwrap_or_else(|| solve3x3(&m, &eye));
    let (mut xmap, mut ymap) = (Vec::new(), Vec::new());
    crate::distorsion::prepare_h_with_disto_4remap(&hinv, w, h, target_w, target_h, disto, &mut xmap, &mut ymap);
    let mut out = vec![T::default(); target_w * target_h * cn];
    astrot_cv::warp::remap(&src, w, h, cn, &mut out, target_w, target_h, &xmap, &ymap, interp, Border::Transparent);
    if clamp && matches!(interp, Interpolation::Lanczos4 | Interpolation::Cubic) {
        let mut guide = vec![T::default(); target_w * target_h * cn];
        astrot_cv::warp::remap(&src, w, h, cn, &mut guide, target_w, target_h, &xmap, &ymap, Interpolation::Area, Border::Transparent);
        clamp_with_guide(&mut out, &guide, target_w, target_h, cn);
    }
    from_bgr(&out, cn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::distorsion::{DistoData, DistoType, init_disto_map};

    /// Frames of two or four channels: every channel comes out as it does alone.
    #[test]
    fn any_number_of_channels_is_transformed() {
        let (w, h) = (20usize, 14usize);
        let plane = |k: usize| (0..w * h).map(|i| ((i * 37 + k * 11) % 101) as f32 / 101.0).collect::<Vec<f32>>();
        let hom = [0.99, -0.05, 1.5, 0.05, 0.99, -0.7, 0.0, 0.0, 1.0];
        let run = |p: &[Vec<f32>]| transform_planes(p, w, h, 24, 16, &hom, 1.0, Interpolation::Lanczos4, true);
        for n in [2usize, 4, 5] {
            let planes: Vec<Vec<f32>> = (0..n).map(plane).collect();
            let out = run(&planes);
            assert_eq!(out.len(), n);
            for (k, p) in out.iter().enumerate() {
                assert_eq!(p, &run(&planes[k..=k])[0]);
            }
            let flat = transform_to_planar(planes, w, h, 24, 16, &hom, 1.0, Interpolation::Lanczos4, true, false);
            assert_eq!(flat, out.concat());
        }
    }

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
    /// permanent: every caller that builds a shift from an engine translation depends on the sign.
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
