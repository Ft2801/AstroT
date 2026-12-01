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

const MAD_TO_SIGMA: f32 = 1.4826;
const BAD_LINE_SIGMA_THRESHOLD: f32 = 8.0;
const MIN_SIGMA: f32 = 1e-6;

/// Bayer patterns recognised by TStar `extractCfaPattern` helper (any of them maps to
/// the 2-phase CFA handling of `fix_banding_c` / `fix_bad_lines_c`).
pub const BAYER_PATTERNS: [&str; 4] = ["RGGB", "BGGR", "GBRG", "GRBG"];

fn median_of(slice: &mut [f32]) -> f32 {
    // Median with the same convention as qsort + indexing (`samples[len/2]`).
    slice.select_nth_unstable_by(slice.len() / 2, |a, b| crate::parx::cmp_nan_last(a, b));
    slice[slice.len() / 2]
}

/// Vertical phase count of the CFA: 6 for X-Trans, 2 for Bayer, 1 otherwise.
fn cfa_phases_y(channels: usize, cfa_code: i32) -> usize {
    match (channels, cfa_code) {
        (1, 4) => 6,
        (1, n) if n >= 0 => 2,
        _ => 1,
    }
}

/// `fix_banding_c`: estimate and subtract the per-row offset of every phase against the
/// 1st quartile background target of the phase, so stars and nebulosity do not pull the
/// target up (CMOS horizontal readout amplification banding).
pub fn fix_banding(data: &mut [f32], width: usize, height: usize, channels: usize, cfa_code: i32) {
    if width == 0 || height == 0 || channels == 0 {
        return;
    }
    let phases_y = cfa_phases_y(channels, cfa_code);
    for c in 0..channels {
        let mut targets = [0.0_f32; 6];
        crate::parx::each_mut_enum(&mut targets[..phases_y.min(6)], |p, targets_at| {
            // 1st quartile of the phase samples; subsample very large images with step 10.
            let step = if width * height > 2_000_000 { 10 } else { 1 };
            let mut samples: Vec<f32> = Vec::new();
            for y in (p..height).step_by(phases_y) {
                for x in (0..width).step_by(step) {
                    samples.push(data[(y * width + x) * channels + c]);
                }
            }
            if !samples.is_empty() {
                let q1 = samples.len() / 4;
                samples.select_nth_unstable_by(q1, |a, b| crate::parx::cmp_nan_last(a, b));
                (*targets_at) = samples[q1];
            }
        });
        // Per-row 1st quartile; the correction brings the row background to the phase target.
        crate::parx::chunks_exact_mut_enum(&mut data[..height * width * channels], width * channels, |y, row_data| {
            let mut row: Vec<f32> = (0..width).map(|x| row_data[x * channels + c]).collect();
            row.select_nth_unstable_by(width / 4, |a, b| crate::parx::cmp_nan_last(a, b));
            let correction = targets[y % phases_y] - row[width / 4];
            for x in 0..width {
                row_data[x * channels + c] += correction;
            }
        });
    }
}

/// One orientation pass of `fix_bad_lines_c`: `lines` is the number of lines, `line_len`
/// their length in pixels, and `pixel_at(line, x)` the absolute index of the pixel.
fn fix_bad_lines_pass<F>(data: &mut [f32], lines: usize, line_len: usize, phases: usize, pixel_at: F)
where
    F: Fn(usize, usize) -> usize + Sync,
{
    // Median of every line.
    let line_meds: Vec<f32> = if lines * line_len < crate::parx::MIN_LEN {
        (0..lines)
            .map(|y| {
                let mut samples: Vec<f32> = (0..line_len).map(|x| data[pixel_at(y, x)]).collect();
                median_of(&mut samples)
            })
            .collect()
    } else {
        use rayon::prelude::*;
        (0..lines)
            .into_par_iter()
            .map_init(
                || Vec::with_capacity(line_len),
                |samples, y| {
                    samples.clear();
                    for x in 0..line_len {
                        samples.push(data[pixel_at(y, x)]);
                    }
                    median_of(samples)
                },
            )
            .collect()
    };
    for p in 0..phases {
        let p_vals: Vec<f32> = (p..lines).step_by(phases).map(|y| line_meds[y]).collect();
        let count = p_vals.len();
        if count < 7 {
            continue;
        }
        // High-pass residuals (local trend removed) and the MAD-sigma threshold.
        let mut resid: Vec<f32> = (1..count - 1).map(|i| (p_vals[i] - 0.5 * (p_vals[i - 1] + p_vals[i + 1])).abs()).collect();
        let sigma = (median_of(&mut resid) * MAD_TO_SIGMA).max(MIN_SIGMA);
        let thresh = BAD_LINE_SIGMA_THRESHOLD * sigma;
        // First pass: every line above the threshold is marked bad.
        let mut is_bad = vec![false; count];
        for i in 1..count - 1 {
            if (p_vals[i] - 0.5 * (p_vals[i - 1] + p_vals[i + 1])).abs() > thresh {
                is_bad[i] = true;
            }
        }
        // Second pass: a bad line takes the mean of its nearest good neighbours of the
        // same phase (or the only available one), read from the original pixels.
        let mut corrections: Vec<(usize, f32)> = Vec::new();
        for i in 1..count - 1 {
            if !is_bad[i] {
                continue;
            }
            let mut prev_i = i as isize - 1;
            while prev_i >= 0 && is_bad[prev_i as usize] {
                prev_i -= 1;
            }
            let mut next_i = i + 1;
            while next_i < count && is_bad[next_i] {
                next_i += 1;
            }
            let y = p + i * phases;
            let prev_y = (prev_i >= 0).then_some(p + prev_i as usize * phases);
            let next_y = (next_i < count).then_some(p + next_i * phases);
            for x in 0..line_len {
                let v1 = prev_y.map(|py| data[pixel_at(py, x)]);
                let v2 = next_y.map(|ny| data[pixel_at(ny, x)]);
                let new_value = match (v1, v2) {
                    (Some(a), Some(b)) => 0.5 * (a + b),
                    (Some(a), None) => a,
                    (None, Some(b)) => b,
                    (None, None) => continue,
                };
                corrections.push((pixel_at(y, x), new_value));
            }
        }
        for (idx, v) in corrections {
            data[idx] = v;
        }
    }
}

/// `fix_bad_lines_c`: the horizontal then vertical bad-line repair, per channel.
pub fn fix_bad_lines(data: &mut [f32], width: usize, height: usize, channels: usize, cfa_code: i32) {
    if width == 0 || height == 0 || channels == 0 {
        return;
    }
    let phases_y = cfa_phases_y(channels, cfa_code);
    let phases_x = phases_y;
    for c in 0..channels {
        fix_bad_lines_pass(data, height, width, phases_y, |y, x| (y * width + x) * channels + c);
        fix_bad_lines_pass(data, width, height, phases_x, |x, y| (y * width + x) * channels + c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banding_brings_offsets_down_to_the_targets() {
        // Constant background 10 with a uniform offset row 5 (+4).
        let w = 32;
        let h = 16;
        let mut data = vec![10.0_f32; w * h];
        for x in 0..w {
            data[5 * w + x] += 4.0;
        }
        fix_banding(&mut data, w, h, 1, -1);
        assert!((data[5 * w + 3] - 10.0).abs() < 1e-3, "row 5 corrected: {}", data[5 * w + 3]);
        assert!((data[3] - 10.0).abs() < 1e-3, "others keep their level: {}", data[3]);
    }

    #[test]
    fn bad_line_is_replaced_by_the_neighbour_mean() {
        // One hot line (y=4, value 900) between clean neighbours (value 10).
        let w = 24;
        let h = 10;
        let mut data = vec![10.0_f32; w * h];
        for x in 0..w {
            data[4 * w + x] = 900.0;
        }
        fix_bad_lines(&mut data, w, h, 1, -1);
        for x in 0..w {
            assert!((data[4 * w + x] - 10.0).abs() < 1e-3, "x={x}: {}", data[4 * w + x]);
        }
        for x in 0..w {
            assert_eq!(data[7 * w + x], 10.0, "clean lines are untouched (x={x})");
        }
    }

    #[test]
    fn bad_column_is_replaced_too() {
        let w = 10;
        let h = 24;
        let mut data = vec![10.0_f32; w * h];
        for y in 0..h {
            data[y * w + 4] = 900.0;
        }
        fix_bad_lines(&mut data, w, h, 1, -1);
        for y in 0..h {
            assert!((data[y * w + 4] - 10.0).abs() < 1e-3, "y={y}: {}", data[y * w + 4]);
        }
    }

    #[test]
    fn uniform_image_is_unchanged() {
        let w = 16;
        let h = 16;
        let mut data = vec![42.0_f32; w * h];
        fix_banding(&mut data, w, h, 1, -1);
        fix_bad_lines(&mut data, w, h, 1, -1);
        assert!(data.iter().all(|&v| v == 42.0));
    }
}
