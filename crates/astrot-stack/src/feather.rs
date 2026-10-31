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

pub const RAMP_PACE: usize = 1000;

/// the engine `get_ramped_value`: smootherstep of the `(x * RAMP_PACE)` truncated table index
/// (clamped to the table, as the stack code only calls it inside `[0, 1)`).
pub fn get_ramped_value(x: f64) -> f64 {
    let idx = (x * RAMP_PACE as f64) as usize;
    let idx = idx.min(RAMP_PACE);
    let r = idx as f64 / RAMP_PACE as f64;
    r * r * r * (6.0 * r * r - 15.0 * r + 10.0)
}

/// The ramped mask value for a pixel at distance `d` (already in output pixels) with feather
/// width `distf` (`median_and_mean.c`: `mask > distf ? 1 : ramped(mask / distf)`; the zero
/// pixels of the mask stay zero and imply the frame is skipped there).
pub fn masked_weight(d: f32, distf: f32) -> f64 {
    if d <= 0.0 {
        return 0.0;
    }
    let df = f64::from(d);
    let dist = f64::from(distf);
    if df > dist { 1.0 } else { get_ramped_value(df / dist) }
}

/// 1D exact squared euclidean distance transform (Felzenszwalb and Huttenlocher, 2012) of a
/// row where `f[i] == 0.0` marks a target (zero) site and `f[i] == INF` a site whose distance
/// is computed. Returns the squared distances.
fn edt1d(f: &[f64], out: &mut [f64]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut v = vec![0usize; n];
    let mut z = vec![0.0f64; n + 1];
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    let intersection = |p: usize, q: usize| -> f64 {
        let (p, q) = (p as f64, q as f64);
        (f[q as usize] + q * q - f[p as usize] - p * p) / (2.0 * q - 2.0 * p)
    };
    for q in 1..n {
        let mut s = intersection(v[k], q);
        while s <= z[k] {
            k -= 1;
            s = intersection(v[k], q);
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f64::INFINITY;
    }
    k = 0;
    for (q, o) in out.iter_mut().enumerate().take(n) {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let p = v[k] as f64;
        let q = q as f64;
        *o = (q - p) * (q - p) + f[p as usize];
    }
}

/// Exact L2 distance of every pixel to the nearest zero pixel of the (w+2)x(h+2) ring-padded
/// binary image (like OpenCV's `distanceTransform` on the padded buffer), in pixels.
///
/// # Panics
///
/// `binary.len() == w * h` is a call contract.
pub fn distance_map(binary: &[bool], w: usize, h: usize) -> Vec<f32> {
    assert_eq!(binary.len(), w * h, "distance map needs a full plane");
    let (pw, ph) = (w + 2, h + 2);
    let inf = f64::INFINITY;
    // f[y][x] = 0 at zero sites (image zeros plus the padded ring), INF elsewhere.
    let mut f = vec![inf; pw * ph];
    for y in 0..ph {
        f[y * pw] = 0.0;
        f[y * pw + pw - 1] = 0.0;
    }
    for x in 0..pw {
        f[x] = 0.0;
        f[(ph - 1) * pw + x] = 0.0;
    }
    for y in 0..h {
        for x in 0..w {
            if !binary[y * w + x] {
                f[(y + 1) * pw + (x + 1)] = 0.0;
            }
        }
    }
    // Column pass then row pass of the 2D separable transform.
    let mut col_out = vec![0.0f64; ph];
    let mut tmp1 = vec![0.0f64; ph];
    for x in 0..pw {
        for y in 0..ph {
            tmp1[y] = f[y * pw + x];
        }
        edt1d(&tmp1, &mut col_out);
        for y in 0..ph {
            f[y * pw + x] = col_out[y];
        }
    }
    let mut row_out = vec![0.0f64; pw];
    let mut tmp2 = vec![0.0f64; pw];
    for y in 0..ph {
        tmp2.copy_from_slice(&f[y * pw..y * pw + pw]);
        edt1d(&tmp2, &mut row_out);
        f[y * pw..y * pw + pw].copy_from_slice(&row_out);
    }
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            out[y * w + x] = f[(y + 1) * pw + (x + 1)].sqrt() as f32;
        }
    }
    out
}

/// The feather mask of one frame plane (`pixel != 0` marks a valid pixel), native size, ramped
/// over `feather` pixels; distances are scaled by `scale` when the frame is integrated on the
/// upscaled grid (the engine computes the transform on the upscaled sequence: doubling duplicate
/// distances by the same factor).
pub fn frame_mask(plane_nonzero: &[bool], w: usize, h: usize, feather: u32, scale: usize) -> Vec<f32> {
    let dmap = distance_map(plane_nonzero, w, h);
    let distf = (feather as usize * scale.max(1)) as f32;
    dmap.into_iter()
        .map(|d| {
            let d = d * scale as f32;
            if d > distf { 1.0 } else { get_ramped_value(f64::from(d) / f64::from(distf)) as f32 }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ramp_is_the_smootherstep_lookup() {
        assert_eq!(get_ramped_value(0.0), 0.0);
        assert_eq!(get_ramped_value(1.0), 1.0);
        assert_eq!(get_ramped_value(0.5), 0.5);
        // index 100 of the table: r = 0.1 -> 0.1^3 (6*0.01 - 1.5 + 10)
        let expect = 0.001f64 * (0.06 - 1.5 + 10.0);
        assert!((get_ramped_value(0.1) - expect).abs() < 1e-12);
        let r = 0.37f64;
        let expect = r * r * r * (6.0 * r * r - 15.0 * r + 10.0);
        assert!((get_ramped_value(0.37) - expect).abs() < 1e-12, "{} != {}", get_ramped_value(0.37), expect);
    }

    #[test]
    fn distance_map_measures_exact_euclidean_distances() {
        // 5x5 all valid: the one-pixel padded ring gives the centre a distance of 3.
        let bin = vec![true; 25];
        let d = distance_map(&bin, 5, 5);
        assert!((d[12] - 3.0).abs() < 1e-5, "centre distance {}", d[12]);
        assert!((d[0] - 1.0).abs() < 1e-5, "corner distance {}", d[0]);
        assert!((d[2] - 1.0).abs() < 1e-5, "top edge distance {}", d[2]);
        assert!((d[7] - 2.0).abs() < 1e-5, "one row in distance {}", d[7]);
        // One zero in the middle of the centre line.
        let mut bin2 = vec![true; 25];
        bin2[6] = false;
        let d2 = distance_map(&bin2, 5, 5);
        assert!((d2[6] - 0.0).abs() < 1e-5);
        assert!((d2[7] - 1.0).abs() < 1e-5);
        assert!((d2[8] - 2.0).abs() < 1e-5, "two off the hole {}", d2[8]);
        assert!((d2[12] - std::f32::consts::SQRT_2).abs() < 1e-4, "diagonal to the hole {}", d2[12]);
    }

    #[test]
    fn masked_weight_follows_the_reference_rule() {
        assert_eq!(masked_weight(0.0, 10.0), 0.0);
        assert_eq!(masked_weight(10.0 + 0.5, 10.0), 1.0);
        assert_eq!(masked_weight(5.0, 10.0), 0.5);
    }
}
