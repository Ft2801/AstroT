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
// -----------------------------------------------------------------------------

use super::config::MppConfig;

/// One alignment point, mirrors `mpp_ap_record_t`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ApRecord {
    pub y: i32,
    pub x: i32,
    pub box_y_low: i32,
    pub box_y_high: i32,
    pub box_x_low: i32,
    pub box_x_high: i32,
    pub patch_y_low: i32,
    pub patch_y_high: i32,
    pub patch_x_low: i32,
    pub patch_x_high: i32,
    pub structure: f64,
}

/// The whole grid (`mpp_aps_t`).
#[derive(Debug, Clone, Default)]
pub struct MppAps {
    pub records: Vec<ApRecord>,
    pub dropped_dim: usize,
    pub dropped_structure: usize,
}

/// `ap_locations(num_pixels, min_boundary_distance, step_size, even)`.
pub fn ap_locations(num_pixels: i32, min_boundary_distance: i32, step_size: i32, even: bool) -> Vec<i32> {
    let span = num_pixels - 2 * min_boundary_distance;
    if span <= 0 || step_size <= 0 {
        return Vec::new();
    }
    let num_interior_odd = (span as f64 / step_size as f64).ceil() as i32;
    if num_interior_odd <= 0 {
        return Vec::new();
    }
    let num_interior_even = num_interior_odd + 1;
    let distance_corrected = span as f64 / num_interior_odd as f64;
    let count = if even { num_interior_even } else { num_interior_odd };
    let offset = if even { 0.0 } else { 0.5 };
    (0..count).map(|i| (min_boundary_distance as f64 + (offset + i as f64) * distance_corrected) as i32).collect()
}

/// `ap_quality_measure`: min(mean |dx|, mean |dy|) over the box (i32 data).
pub fn ap_quality_measure(box_data: &[i32], width: usize, height: usize) -> f64 {
    if height < 2 || width < 2 {
        return 0.0;
    }
    let mut sum_dx = 0.0f64;
    let mut sum_dy = 0.0f64;
    crate::parx::simd(|| {
        for y in 0..height {
            for x in 0..width - 1 {
                sum_dx += f64::from(box_data[y * width + x + 1] - box_data[y * width + x]).abs();
            }
        }
    });
    for y in 0..height - 1 {
        for x in 0..width {
            sum_dy += f64::from(box_data[(y + 1) * width + x] - box_data[y * width + x]).abs();
        }
    }
    let mean_dx = sum_dx / (height * (width - 1)) as f64;
    let mean_dy = sum_dy / ((height - 1) * width) as f64;
    mean_dx.min(mean_dy)
}

/// `ap_center_of_mass` (i32 data).
pub fn ap_center_of_mass(box_data: &[i32], width: usize, height: usize) -> (i32, i32) {
    let mut total = 0.0f64;
    let mut wy = 0.0f64;
    let mut wx = 0.0f64;
    crate::parx::simd(|| {
        for y in 0..height {
            for x in 0..width {
                let v = f64::from(box_data[y * width + x]);
                total += v;
                wy += y as f64 * v;
                wx += x as f64 * v;
            }
        }
    });
    if total == 0.0 {
        return ((height / 2) as i32, (width / 2) as i32);
    }
    ((wy / total) as i32, (wx / total) as i32)
}

struct Ext {
    x_low: bool,
    x_high: bool,
    y_low: bool,
    y_high: bool,
}

fn fill_ap_record(ap: &mut ApRecord, y: i32, x: i32, ext: &Ext, num_pixels_y: i32, num_pixels_x: i32, cfg: &MppConfig) -> bool {
    let hb = cfg.alignment_points_half_box_width;
    let hp = cfg.half_patch_width();
    let sw = cfg.alignment_points_search_width;
    let min_dist = (hb + sw).max(hp);
    if y < min_dist || y > num_pixels_y - min_dist || x < min_dist || x > num_pixels_x - min_dist {
        return false;
    }
    ap.y = y;
    ap.x = x;
    ap.box_y_low = y - hb;
    ap.box_y_high = y + hb;
    ap.box_x_low = x - hb;
    ap.box_x_high = x + hb;
    ap.patch_y_low = if ext.y_low { 0 } else { y - hp };
    ap.patch_y_high = if ext.y_high { num_pixels_y } else { y + hp };
    ap.patch_x_low = if ext.x_low { 0 } else { x - hp };
    ap.patch_x_high = if ext.x_high { num_pixels_x } else { x + hp };
    ap.structure = 0.0;
    true
}

/// `blur_mean_frame_for_ap`: u16 cast → GaussianBlur(frames_gauss_width) →
/// back to i32 (as f64 storage for later structure measurements).
pub fn blur_mean_frame_for_ap(mean_frame_i32: &[i32], width: usize, height: usize, cfg: &MppConfig) -> Vec<i32> {
    let u16_data: Vec<u16> = crate::parx::map_collect(mean_frame_i32, |&v| v.clamp(0, 65535) as u16);
    let mut blurred = vec![0u16; u16_data.len()];
    astrot_cv::smooth::gaussian_blur_16u_ksize(&u16_data, &mut blurred, width, height, cfg.frames_gauss_width.max(1) as usize, 0.0);

    crate::parx::map_collect(&blurred[..], |&v| i32::from(v))
}

/// `ap_create_grid(mean_frame_i32, cfg)`.
pub fn ap_create_grid(mean_frame_i32: &[i32], width: usize, height: usize, cfg: &MppConfig) -> MppAps {
    let mut out = MppAps::default();
    let h = height as i32;
    let w = width as i32;
    let hb = cfg.alignment_points_half_box_width;
    let hp = cfg.half_patch_width();
    let sw = cfg.alignment_points_search_width;
    let step = cfg.step_size();
    let min_dist = (hb + sw).max(hp);
    let brightness_thresh = f64::from(cfg.alignment_points_brightness_threshold) * 256.0;
    let contrast_thresh = f64::from(cfg.alignment_points_contrast_threshold) * 256.0;

    let ys = ap_locations(h, min_dist, step, true);
    let xs_e = ap_locations(w, min_dist, step, true);
    let xs_o = ap_locations(w, min_dist, step, false);
    if ys.is_empty() || xs_e.is_empty() || xs_o.is_empty() {
        return out;
    }

    let mut kept: Vec<ApRecord> = Vec::new();
    let mut even_row = true;
    let box_w = (2 * hb) as usize;
    let mut box_buf = vec![0i32; box_w * box_w];

    for (iy, &y) in ys.iter().enumerate() {
        let ext_y_low = iy == 0;
        let ext_y_high = iy == ys.len() - 1;
        let xs = if even_row { &xs_e } else { &xs_o };
        even_row = !even_row;
        for (ix, &x) in xs.iter().enumerate() {
            let ext = Ext { x_low: ix == 0, x_high: ix == xs.len() - 1, y_low: ext_y_low, y_high: ext_y_high };
            let mut ap = ApRecord::default();
            if !fill_ap_record(&mut ap, y, x, &ext, h, w, cfg) {
                continue;
            }
            let fill_box = |ap: &ApRecord, box_buf: &mut Vec<i32>| {
                for yy in 0..box_w {
                    let src_y = (ap.box_y_low + yy as i32) as usize;
                    for xx in 0..box_w {
                        box_buf[yy * box_w + xx] = mean_frame_i32[src_y * width + (ap.box_x_low + xx as i32) as usize];
                    }
                }
            };
            fill_box(&ap, &mut box_buf);

            let mut min_b = i32::MAX;
            let mut max_b = i32::MIN;
            let mut dim_cnt = 0usize;
            for &v in &box_buf {
                min_b = min_b.min(v);
                max_b = max_b.max(v);
                if (v as f64) < brightness_thresh {
                    dim_cnt += 1;
                }
            }
            if !(max_b as f64 > brightness_thresh && (max_b - min_b) as f64 > contrast_thresh) {
                out.dropped_dim += 1;
                continue;
            }

            let dim_fraction = dim_cnt as f64 / (box_w * box_w) as f64;
            if dim_fraction > cfg.alignment_points_dim_fraction_threshold {
                let com = ap_center_of_mass(&box_buf, box_w, box_w);
                let mut y_adapt = y + com.0 - hb;
                let mut x_adapt = x + com.1 - hb;
                let (y_hi, x_hi) = (h.saturating_sub(min_dist), w.saturating_sub(min_dist));
                y_adapt = if min_dist <= y_hi { y_adapt.clamp(min_dist, y_hi) } else { h / 2 };
                x_adapt = if min_dist <= x_hi { x_adapt.clamp(min_dist, x_hi) } else { w / 2 };
                if !fill_ap_record(&mut ap, y_adapt, x_adapt, &ext, h, w, cfg) {
                    out.dropped_dim += 1;
                    continue;
                }
                fill_box(&ap, &mut box_buf);
            }

            ap.structure = ap_quality_measure(&box_buf, box_w, box_w);
            kept.push(ap);
        }
    }

    if !kept.is_empty() {
        let smax = kept.iter().map(|a| a.structure).fold(0.0f64, f64::max);
        if smax > 0.0 {
            let mut filtered = Vec::with_capacity(kept.len());
            for mut ap in kept {
                ap.structure /= smax;
                if ap.structure < cfg.alignment_points_structure_threshold {
                    out.dropped_structure += 1;
                    continue;
                }
                filtered.push(ap);
            }
            kept = filtered;
        }
    }

    out.records = kept;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locations_matches_pss_even_mode() {
        // the engine mpp_ap.cpp ap_locations: span=80 → ceil(80/20)=4 interior,
        // even mode → 5 locations at 10,30,50,70,90.
        let locs = ap_locations(100, 10, 20, true);
        assert_eq!(locs.len(), 5);
        assert_eq!(locs[0], 10);
        assert_eq!(locs[4], 90);
        // Odd mode staggers the grid by half a cell: 4 locations 20..80.
        let locs_o = ap_locations(100, 10, 20, false);
        assert_eq!(locs_o.len(), 4);
        assert_eq!(locs_o[0], 20);
        assert_eq!(locs_o[3], 80);
    }

    #[test]
    fn locations_empty_when_span_too_small() {
        assert!(ap_locations(10, 10, 5, true).is_empty());
    }
}
