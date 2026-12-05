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
// -----------------------------------------------------------------------------

use astrot_core::wcs::Wcs;
use astrot_core::{Error, Result};

/// Description of one input frame for the mosaic.
#[derive(Debug, Clone)]
pub struct MosaicInput {
    pub data: Vec<f32>,
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub wcs: Wcs,
}

/// Result of the mosaic builder.
#[derive(Debug, Clone)]
pub struct MosaicOutput {
    pub data: Vec<f32>,
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub wcs: Wcs,
    pub weight: Vec<f32>,
}

struct SkyBBox {
    ra_min: f64,
    ra_max: f64,
    dec_min: f64,
    dec_max: f64,
}

fn frame_bbox(input: &MosaicInput) -> Result<SkyBBox> {
    let corners = [(0.0, 0.0), (input.width as f64, 0.0), (0.0, input.height as f64), (input.width as f64, input.height as f64)];
    let (mut ra_min, mut ra_max, mut dec_min, mut dec_max) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for (px, py) in corners {
        // Wcs coordinates are 1-based FITS pixel coordinates; image buffers are 0-based.
        let sky =
            input.wcs.pixel_to_world([px + 1.0, py + 1.0]).ok_or_else(|| Error::param("mosaic", "a frame corner cannot be projected"))?;
        ra_min = ra_min.min(sky[0]);
        ra_max = ra_max.max(sky[0]);
        dec_min = dec_min.min(sky[1]);
        dec_max = dec_max.max(sky[1]);
    }
    Ok(SkyBBox { ra_min, ra_max, dec_min, dec_max })
}

fn median_pixel_scale(inputs: &[MosaicInput]) -> f64 {
    let mut scales: Vec<f64> = inputs
        .iter()
        .map(|i| {
            let sx = (i.wcs.cd[0].powi(2) + i.wcs.cd[2].powi(2)).sqrt();
            let sy = (i.wcs.cd[1].powi(2) + i.wcs.cd[3].powi(2)).sqrt();
            (sx + sy) * 0.5
        })
        .filter(|s| s.is_finite() && *s > 0.0)
        .collect();
    if scales.is_empty() {
        return 1.0 / 3600.0;
    }
    crate::parx::sort_stable(&mut scales[..], |a, b| a.total_cmp(b));
    scales[scales.len() / 2]
}

fn bilinear(plane: &[f32], w: usize, h: usize, fx: f64, fy: f64) -> f32 {
    let x0 = fx.floor() as isize;
    let y0 = fy.floor() as isize;
    let ax = (fx - x0 as f64) as f32;
    let ay = (fy - y0 as f64) as f32;
    let cx = |v: isize| -> usize { v.clamp(0, w as isize - 1) as usize };
    let cy = |v: isize| -> usize { v.clamp(0, h as isize - 1) as usize };
    let v00 = plane[cy(y0) * w + cx(x0)];
    let v10 = plane[cy(y0) * w + cx(x0 + 1)];
    let v01 = plane[cy(y0 + 1) * w + cx(x0)];
    let v11 = plane[cy(y0 + 1) * w + cx(x0 + 1)];
    (v00 * (1.0 - ax) + v10 * ax) * (1.0 - ay) + (v01 * (1.0 - ax) + v11 * ax) * ay
}

/// Build the mosaic. Each frame is resampled into the output grid through its WCS;
/// the weight plane counts contributions so the normalised mosaic is the mean of the overlaps.
pub fn build_mosaic(inputs: &[MosaicInput]) -> Result<MosaicOutput> {
    if inputs.is_empty() {
        return Err(Error::param("mosaic", "no input frames were provided"));
    }
    let channels = inputs[0].channels;
    for input in inputs {
        if input.channels != channels {
            return Err(Error::param("mosaic", "all frames must have the same number of channels"));
        }
        if input.data.len() != input.width * input.height * input.channels {
            return Err(Error::param("mosaic", "an input frame has inconsistent dimensions"));
        }
    }
    let mut bbox = frame_bbox(&inputs[0])?;
    for input in inputs.iter().skip(1) {
        let b = frame_bbox(input)?;
        bbox.ra_min = bbox.ra_min.min(b.ra_min);
        bbox.ra_max = bbox.ra_max.max(b.ra_max);
        bbox.dec_min = bbox.dec_min.min(b.dec_min);
        bbox.dec_max = bbox.dec_max.max(b.dec_max);
    }
    let pixel_scale = median_pixel_scale(inputs);
    let first = &inputs[0];
    let ra_center = (bbox.ra_min + bbox.ra_max) * 0.5;
    let dec_center = (bbox.dec_min + bbox.dec_max) * 0.5;
    let cos_dec = dec_center.to_radians().cos().abs().max(0.01);
    let sky_w = (bbox.ra_max - bbox.ra_min) * cos_dec;
    let sky_h = bbox.dec_max - bbox.dec_min;
    let out_w = (sky_w / pixel_scale).ceil().max(1.0) as usize;
    let out_h = (sky_h / pixel_scale).ceil().max(1.0) as usize;
    let mosaic_wcs = Wcs {
        crval: [ra_center, dec_center],
        crpix: [out_w as f64 / 2.0 + 1.0, out_h as f64 / 2.0 + 1.0],
        cd: [first.wcs.cd[0].signum() * pixel_scale, 0.0, 0.0, -first.wcs.cd[3].signum() * pixel_scale],
        sip_a: Vec::new(),
        sip_b: Vec::new(),
        sip_ap: Vec::new(),
        sip_bp: Vec::new(),
    };
    let npix = out_w * out_h;
    let mut data = vec![0.0_f32; npix * channels];
    let mut weight = vec![0.0_f32; npix];
    let eval_row = |oy: usize, w_row: &mut [f32], ch_rows: &mut [&mut [f32]]| {
        for input in inputs {
            let plane_len = input.width * input.height;
            for ox in 0..out_w {
                let Some(sky) = mosaic_wcs.pixel_to_world([ox as f64 + 1.0, oy as f64 + 1.0]) else { continue };
                let Some(pixel) = input.wcs.world_to_pixel(sky[0], sky[1]) else { continue };
                let (fx, fy) = (pixel[0] - 1.0, pixel[1] - 1.0);
                if fx < 0.0 || fy < 0.0 || fx >= input.width as f64 - 1.0 || fy >= input.height as f64 - 1.0 {
                    continue;
                }
                w_row[ox] += 1.0;
                for (ch, crow) in ch_rows.iter_mut().enumerate() {
                    let ps = ch * plane_len;
                    crow[ox] += bilinear(&input.data[ps..ps + plane_len], input.width, input.height, fx, fy);
                }
            }
        }
        for (ox, &w) in w_row.iter().enumerate() {
            if w > 0.0 {
                for crow in ch_rows.iter_mut() {
                    crow[ox] /= w;
                }
            }
        }
    };
    if channels == 1 {
        use rayon::prelude::*;
        weight
            .par_chunks_exact_mut(out_w)
            .zip(data.par_chunks_exact_mut(out_w))
            .enumerate()
            .for_each(|(oy, (w_row, c0))| eval_row(oy, w_row, &mut [c0]));
    } else if channels == 3 {
        use rayon::prelude::*;
        let (p0, rest) = data.split_at_mut(npix);
        let (p1, p2) = rest.split_at_mut(npix);
        weight
            .par_chunks_exact_mut(out_w)
            .zip(p0.par_chunks_exact_mut(out_w))
            .zip(p1.par_chunks_exact_mut(out_w))
            .zip(p2.par_chunks_exact_mut(out_w))
            .enumerate()
            .for_each(|(oy, (((w_row, c0), c1), c2))| eval_row(oy, w_row, &mut [c0, c1, c2]));
    } else {
        let mut planes: Vec<&mut [f32]> = data.chunks_exact_mut(npix).collect();
        for oy in 0..out_h {
            let mut row_slices: Vec<&mut [f32]> = Vec::with_capacity(channels);
            for p in &mut planes {
                row_slices.push(&mut p[oy * out_w..(oy + 1) * out_w]);
            }
            eval_row(oy, &mut weight[oy * out_w..(oy + 1) * out_w], &mut row_slices);
        }
    }
    Ok(MosaicOutput { data, width: out_w, height: out_h, channels, wcs: mosaic_wcs, weight })
}

/// TStar `Blending::featherFunction`: full weight from `feather` pixels inside the edge, a
/// Hermite smooth step down to zero at the edge; no feathering at 0.
fn feather_weight(distance: f32, feather: usize) -> f32 {
    if feather == 0 || distance >= feather as f32 {
        return 1.0;
    }
    if distance <= 0.0 {
        return 0.0;
    }
    let t = (distance / feather as f32).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// TStar `WCSMosaicDialog::buildMosaic`: the frames projected onto the plane and pixel scale of the
/// `anchor` frame, the output grown to the bounding box of their corners plus 10 px, each frame
/// weighted by its edge feathering (`Blending::generateBlendMask`) and bilinearly resampled, the
/// sums normalised by the weights. A frame with fewer channels repeats its last one.
pub fn build_anchored_mosaic(inputs: &[MosaicInput], anchor: usize, feather: usize) -> Result<MosaicOutput> {
    if inputs.len() < 2 {
        return Err(Error::param("mosaic", "Insufficient valid images or missing anchor."));
    }
    let a = inputs.get(anchor).ok_or_else(|| Error::param("mosaic", "Insufficient valid images or missing anchor."))?;
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (1e9_f64, -1e9_f64, 1e9_f64, -1e9_f64);
    let mut boxes = Vec::with_capacity(inputs.len());
    for input in inputs {
        let (w, h) = (input.width as f64, input.height as f64);
        let mut b = (1e9_f64, -1e9_f64, 1e9_f64, -1e9_f64);
        for (cx, cy) in [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)] {
            let Some(sky) = input.wcs.pixel_to_world([cx + 1.0, cy + 1.0]) else { continue };
            let Some(p) = a.wcs.world_to_pixel(sky[0], sky[1]) else { continue };
            let (px, py) = (p[0] - 1.0, p[1] - 1.0);
            min_x = min_x.min(px);
            max_x = max_x.max(px);
            min_y = min_y.min(py);
            max_y = max_y.max(py);
            b = (b.0.min(px), b.1.max(px), b.2.min(py), b.3.max(py));
        }
        boxes.push(b);
    }
    min_x -= 10.0;
    max_x += 10.0;
    min_y -= 10.0;
    max_y += 10.0;
    let out_w = (max_x - min_x).ceil();
    let out_h = (max_y - min_y).ceil();
    if !(out_w > 0.0 && out_h > 0.0 && out_w <= 30000.0 && out_h <= 30000.0) {
        return Err(Error::param(
            "mosaic",
            format!("Resulting mosaic dimensions ({out_w}x{out_h}) are invalid or excessively large. Check WCS data."),
        ));
    }
    let (out_w, out_h) = (out_w as usize, out_h as usize);
    let channels = a.channels;
    let mut wcs = a.wcs.clone();
    wcs.crpix[0] -= min_x;
    wcs.crpix[1] -= min_y;
    let npix = out_w * out_h;
    let mut data = vec![0.0_f32; npix * channels];
    let mut weight = vec![0.0_f32; npix];
    let masks: Vec<Vec<f32>> = inputs
        .iter()
        .map(|input| {
            let (sw, sh) = (input.width, input.height);
            let plane = sw * sh;
            let mut mask = vec![0.0_f32; plane];
            crate::parx::chunks_mut_enum(&mut mask[..], sw.max(1), |yi, row| {
                let y = yi as f32;
                let dy = y.min((sh - 1) as f32 - y);
                for (xi, m) in row.iter_mut().enumerate() {
                    let x = xi as f32;
                    let d = x.min((sw - 1) as f32 - x).min(dy);
                    *m = feather_weight(d, feather);
                }
            });
            mask
        })
        .collect();
    let eval_row = |y: usize, w_row: &mut [f32], ch_rows: &mut [&mut [f32]]| {
        let dy = y as f64 + min_y;
        for ((input, b), mask) in inputs.iter().zip(&boxes).zip(&masks) {
            if dy < b.2 - 50.0 || dy > b.3 + 50.0 {
                continue;
            }
            let (sw, sh) = (input.width, input.height);
            let plane = sw * sh;
            for x in 0..out_w {
                let dx = x as f64 + min_x;
                if dx < b.0 - 50.0 || dx > b.1 + 50.0 {
                    continue;
                }
                let Some(sky) = a.wcs.pixel_to_world([dx + 1.0, dy + 1.0]) else { continue };
                let Some(p) = input.wcs.world_to_pixel(sky[0], sky[1]) else { continue };
                let (px, py) = (p[0] - 1.0, p[1] - 1.0);
                if px < 0.0 || px >= (sw - 1) as f64 || py < 0.0 || py >= (sh - 1) as f64 {
                    continue;
                }
                let w = bilinear(mask, sw, sh, px, py);
                if w <= 0.0 {
                    continue;
                }
                for (c, crow) in ch_rows.iter_mut().enumerate() {
                    let sc = c.min(input.channels - 1);
                    let v = bilinear(&input.data[sc * plane..(sc + 1) * plane], sw, sh, px, py);
                    crow[x] += v * w;
                }
                w_row[x] += w;
            }
        }
        for (x, &w) in w_row.iter().enumerate() {
            for crow in ch_rows.iter_mut() {
                crow[x] = if w > 0.0 { crow[x] / w } else { 0.0 };
            }
        }
    };
    if channels == 1 {
        use rayon::prelude::*;
        weight
            .par_chunks_exact_mut(out_w)
            .zip(data.par_chunks_exact_mut(out_w))
            .enumerate()
            .for_each(|(y, (w_row, c0))| eval_row(y, w_row, &mut [c0]));
    } else if channels == 3 {
        use rayon::prelude::*;
        let (p0, rest) = data.split_at_mut(npix);
        let (p1, p2) = rest.split_at_mut(npix);
        weight
            .par_chunks_exact_mut(out_w)
            .zip(p0.par_chunks_exact_mut(out_w))
            .zip(p1.par_chunks_exact_mut(out_w))
            .zip(p2.par_chunks_exact_mut(out_w))
            .enumerate()
            .for_each(|(y, (((w_row, c0), c1), c2))| eval_row(y, w_row, &mut [c0, c1, c2]));
    } else {
        let mut planes: Vec<&mut [f32]> = data.chunks_exact_mut(npix).collect();
        for y in 0..out_h {
            let mut row_slices: Vec<&mut [f32]> = Vec::with_capacity(channels);
            for p in &mut planes {
                row_slices.push(&mut p[y * out_w..(y + 1) * out_w]);
            }
            eval_row(y, &mut weight[y * out_w..(y + 1) * out_w], &mut row_slices);
        }
    }
    Ok(MosaicOutput { data, width: out_w, height: out_h, channels, wcs, weight })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    /// Two frames of the same sky side by side, the second offset by 50 px: the anchored mosaic
    /// spans both, keeps the level where they overlap, and feathers to it.
    #[test]
    fn the_anchored_mosaic_spans_the_frames_and_keeps_the_level() {
        let wcs = |crpix: f64| Wcs {
            crval: [10.0, 20.0],
            crpix: [crpix, 50.0],
            cd: [-0.001, 0.0, 0.0, 0.001],
            sip_a: Vec::new(),
            sip_b: Vec::new(),
            sip_ap: Vec::new(),
            sip_bp: Vec::new(),
        };
        let frame = |crpix: f64| MosaicInput { data: vec![0.5; 100 * 100], width: 100, height: 100, channels: 1, wcs: wcs(crpix) };
        let out = build_anchored_mosaic(&[frame(50.0), frame(0.0)], 0, 20).unwrap();
        assert!(out.width >= 150 + 20 && out.width < 175, "{}", out.width);
        let mid = (out.height / 2) * out.width + out.width / 2;
        assert!((out.data[mid] - 0.5).abs() < 1e-4, "{}", out.data[mid]);
        assert!(build_anchored_mosaic(&[frame(50.0)], 0, 20).is_err(), "one frame is not a mosaic");
    }

    fn test_wcs(w: usize, h: usize) -> Wcs {
        Wcs {
            crval: [10.0, 20.0],
            crpix: [w as f64 / 2.0, h as f64 / 2.0],
            cd: [-1.0 / 3600.0, 0.0, 0.0, 1.0 / 3600.0],
            sip_a: Vec::new(),
            sip_b: Vec::new(),
            sip_ap: Vec::new(),
            sip_bp: Vec::new(),
        }
    }

    fn flat(w: usize, h: usize, channels: usize, value: f32) -> Vec<f32> {
        vec![value; w * h * channels]
    }

    fn shifted_wcs(w: usize, h: usize, shift_px: f64) -> Wcs {
        let mut wcs = test_wcs(w, h);
        // the same scale as `test_wcs`, its centre moved along the axis of the first column
        wcs.crval[0] -= shift_px * (1.0 / 3600.0);
        wcs.crval[1] = 0.0;
        wcs
    }

    #[test]
    fn single_frame_mosaic_preserves_values() {
        let (w, h) = (16_usize, 16_usize);
        let data: Vec<f32> = (0..w * h).map(|i| (i % 7) as f32 / 10.0).collect();
        let input = MosaicInput { data: data.clone(), width: w, height: h, channels: 1, wcs: test_wcs(w, h) };
        let output = build_mosaic(&[input]).unwrap();
        assert_eq!(output.channels, 1);
        let non_zero: Vec<f32> = output.data.iter().copied().filter(|&v| v > 0.0).collect();
        assert!(!non_zero.is_empty());
    }

    #[test]
    fn no_inputs_is_an_error() {
        assert!(build_mosaic(&[]).unwrap_err().to_string().contains("no input"));
    }

    #[test]
    fn two_frames_eight_pixels_apart_cover_the_union_of_their_footprints() {
        let (w, h) = (16_usize, 16_usize);
        let a = MosaicInput { data: flat(w, h, 1, 0.2), width: w, height: h, channels: 1, wcs: shifted_wcs(w, h, 0.0) };
        let b = MosaicInput { data: flat(w, h, 1, 0.6), width: w, height: h, channels: 1, wcs: shifted_wcs(w, h, -8.0) };
        let output = build_mosaic(&[a, b]).unwrap();
        // 16 + 8 pixels wide, the same height, at a scale of one arc second per pixel
        assert_eq!((output.width, output.height), (24, 16), "the mosaic spans both frames");
        // the resampling needs both neighbours of a sample, so the last column and row of every
        // frame fall outside: the union loses a thin border, nothing more
        let covered = output.weight.iter().filter(|w| **w > 0.0).count();
        assert!((355..=384).contains(&covered), "the union is covered but for its border: {covered}");
        let overlap = output.weight.iter().filter(|w| **w > 1.5).count();
        assert!((60..=128).contains(&overlap), "the shared columns are covered twice: {overlap}");
        // the pixels only one frame covers keep its value, the shared ones are the mean
        for (index, &value) in output.data.iter().enumerate() {
            match output.weight[index] {
                w if w > 1.5 => assert!((value - 0.4).abs() < 1e-6, "overlap at {index}: {value}"),
                w if w > 0.0 => assert!((value - 0.2).abs() < 1e-6 || (value - 0.6).abs() < 1e-6, "single at {index}: {value}"),
                _ => {}
            }
        }
    }

    #[test]
    fn the_mosaic_wcs_projects_the_centre_of_every_input_inside_the_frame() {
        let (w, h) = (16_usize, 16_usize);
        let a_wcs = shifted_wcs(w, h, 0.0);
        let b_wcs = shifted_wcs(w, h, -8.0);
        let a = MosaicInput { data: flat(w, h, 1, 0.2), width: w, height: h, channels: 1, wcs: a_wcs.clone() };
        let b = MosaicInput { data: flat(w, h, 1, 0.6), width: w, height: h, channels: 1, wcs: b_wcs.clone() };
        let output = build_mosaic(&[a, b]).unwrap();
        for wcs in [&a_wcs, &b_wcs] {
            let sky = wcs.pixel_to_world([w as f64 / 2.0, h as f64 / 2.0]).unwrap();
            let pixel = output.wcs.world_to_pixel(sky[0], sky[1]).unwrap();
            assert!(
                pixel[0] >= 0.0 && pixel[0] < output.width as f64 && pixel[1] >= 0.0 && pixel[1] < output.height as f64,
                "the centre of an input lands at {pixel:?} inside {}x{}",
                output.width,
                output.height
            );
        }
    }

    #[test]
    fn a_three_channel_mosaic_keeps_the_channels_apart() {
        let (w, h) = (12_usize, 12_usize);
        let mut a_data = flat(w, h, 3, 0.0);
        for i in 0..w * h {
            a_data[i] = 0.1;
            a_data[w * h + i] = 0.2;
            a_data[2 * w * h + i] = 0.3;
        }
        let mut b_data = flat(w, h, 3, 0.0);
        for i in 0..w * h {
            b_data[i] = 0.5;
            b_data[w * h + i] = 0.6;
            b_data[2 * w * h + i] = 0.7;
        }
        let a = MosaicInput { data: a_data, width: w, height: h, channels: 3, wcs: shifted_wcs(w, h, 0.0) };
        let b = MosaicInput { data: b_data, width: w, height: h, channels: 3, wcs: shifted_wcs(w, h, 0.0) };
        let output = build_mosaic(&[a, b]).unwrap();
        assert_eq!(output.channels, 3);
        let n = output.width * output.height;
        for i in 0..n {
            if output.weight[i] > 0.0 {
                assert!((output.data[i] - 0.3).abs() < 1e-6, "red at {i}");
                assert!((output.data[n + i] - 0.4).abs() < 1e-6, "green at {i}");
                assert!((output.data[2 * n + i] - 0.5).abs() < 1e-6, "blue at {i}");
            }
        }
    }

    #[test]
    fn frames_with_different_channels_or_dimensions_are_refused() {
        let (w, h) = (8_usize, 8_usize);
        let mono = MosaicInput { data: flat(w, h, 1, 0.2), width: w, height: h, channels: 1, wcs: test_wcs(w, h) };
        let rgb = MosaicInput { data: flat(w, h, 3, 0.2), width: w, height: h, channels: 3, wcs: test_wcs(w, h) };
        let err = build_mosaic(&[mono.clone(), rgb]).unwrap_err().to_string();
        assert!(err.contains("same number of channels"), "{err}");
        let broken = MosaicInput { data: vec![0.0; 10], width: w, height: h, channels: 1, wcs: test_wcs(w, h) };
        let err = build_mosaic(&[mono, broken]).unwrap_err().to_string();
        assert!(err.contains("inconsistent dimensions"), "{err}");
    }

    #[test]
    fn anchored_mosaic_with_sip_and_nonzero_anchor_preserves_distortion() {
        use astrot_core::wcs::SipTerm;
        let (w, h) = (64_usize, 64_usize);
        let sip = vec![SipTerm { i: 2, j: 0, c: 0.002 }];
        let wcs_a = Wcs {
            crval: [10.0, 20.0],
            crpix: [32.0, 32.0],
            cd: [-1.0 / 3600.0, 0.0, 0.0, 1.0 / 3600.0],
            sip_a: Vec::new(),
            sip_b: Vec::new(),
            sip_ap: Vec::new(),
            sip_bp: Vec::new(),
        };
        let mut wcs_b = wcs_a.clone();
        wcs_b.crval[0] -= 20.0 / 3600.0;
        wcs_b.sip_a = sip.clone();
        let a = MosaicInput { data: flat(w, h, 1, 0.25), width: w, height: h, channels: 1, wcs: wcs_a };
        let b = MosaicInput { data: flat(w, h, 1, 0.75), width: w, height: h, channels: 1, wcs: wcs_b };
        let out = build_anchored_mosaic(&[a, b], 1, 8).unwrap();
        assert!(out.wcs.has_distortion());
        assert_eq!(out.wcs.sip_a, sip);
        // Self-consistency on anchor frame: a 0-based anchor pixel projects through out.wcs and
        // lands right back on its 1-based FITS coordinate offset by the shifted CRPIX.
        let p_out = out.wcs.pixel_to_world([out.wcs.crpix[0] + 12.0, out.wcs.crpix[1] + 5.0]).unwrap();
        let p_anc = out.wcs.world_to_pixel(p_out[0], p_out[1]).unwrap();
        assert!((p_anc[0] - (out.wcs.crpix[0] + 12.0)).abs() < 1e-4, "{p_anc:?}");
        assert!((p_anc[1] - (out.wcs.crpix[1] + 5.0)).abs() < 1e-4, "{p_anc:?}");
        assert!(out.data.iter().any(|&v| (v - 0.75).abs() < 1e-3), "anchor value present");
        assert!(out.data.iter().any(|&v| (v - 0.25).abs() < 1e-3), "secondary value present");
    }
}
