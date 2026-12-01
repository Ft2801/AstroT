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

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::wavelets::{self, TO_PAVE_BSPLINE, TO_PAVE_LINEAR};

/// `WD_MAX_PLAN`: the largest number of planes the per-scale factors are computed for.
pub const WD_MAX_PLAN: usize = 16;

/// `WD_THRESHOLD`: k-sigma thresholding of each detail plane.
pub const WD_THRESHOLD: i32 = 0;
/// `WD_BISHRINK`: Sendur-Selesnick bivariate shrinkage (the engine's default method).
pub const WD_BISHRINK: i32 = 1;
/// `WD_SIGMA_PROPAGATED`: one noise estimate scaled by the per-scale factors.
pub const WD_SIGMA_PROPAGATED: i32 = 0;
/// `WD_SIGMA_PER_BAND`: every detail plane measures its own noise.
pub const WD_SIGMA_PER_BAND: i32 = 1;

/// `ANSCOMBE_USHORT_SCALE`: the 16-bit wavelet buffer is already in ADU.
pub const ANSCOMBE_USHORT_SCALE: f64 = 1.0;
/// `ANSCOMBE_FLOAT_SCALE`: map normalised [0, 1] data to ADU-like values.
pub const ANSCOMBE_FLOAT_SCALE: f64 = 65535.0;

/// `MAD_TO_SIGMA`: `1 / 0.6744897501960817`, the MAD of a Gaussian as a standard deviation.
const MAD_TO_SIGMA: f64 = 1.482_602_218_505_602;
/// `WD_BISHRINK_RADIUS`: half width of the local-variance window.
const WD_BISHRINK_RADIUS: i32 = 3;
/// `WD_BOX_BAND_ROWS`: rows of the running-sum band of the local-variance column pass.
const WD_BOX_BAND_ROWS: usize = 512;

/// `struct denoise_params`: how the detail planes of a transform are shrunk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DenoiseParams {
    /// Master switch (`-denoise`); nothing is done when it is off.
    pub enabled: bool,
    /// [`WD_THRESHOLD`] or [`WD_BISHRINK`].
    pub method: i32,
    /// Global k-sigma multiplier; `<= 0` falls back to the 3 of `denoise_params_init`.
    pub k: f32,
    /// Per detail scale factor: the effective threshold is `k * f[j] * sigma_j`.
    pub f: [f32; WD_MAX_PLAN],
    /// [`WD_SIGMA_PROPAGATED`] or [`WD_SIGMA_PER_BAND`].
    pub sigma_source: i32,
    /// Soft (`copysign(max(|w| - t, 0), w)`) versus hard (`|w| <= t` set to zero).
    pub soft: bool,
    /// The transform was built in the Anscombe domain and has been inverted already.
    pub anscombe: bool,
}

impl Default for DenoiseParams {
    /// `denoise_params_init`: disabled, threshold method, k = 3, every factor 1, soft, propagated.
    fn default() -> Self {
        Self {
            enabled: false,
            method: WD_BISHRINK,
            k: 3.0,
            f: [1.0; WD_MAX_PLAN],
            sigma_source: WD_SIGMA_PROPAGATED,
            soft: true,
            anscombe: false,
        }
    }
}

/// Key of the factor cache: the transform type and the plane count.
type FactorKey = (i32, usize);

/// The factor cache of `wavelet_noise_factors`, keyed by transform type and plane count.
fn factor_cache() -> &'static Mutex<HashMap<FactorKey, Vec<f64>>> {
    static CACHE: OnceLock<Mutex<HashMap<FactorKey, Vec<f64>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `wavelet_noise_factors`: the L2 norm of each equivalent detail filter, obtained by pushing a
/// unit impulse through the actual kernels.
///
/// The impulse lives in the smallest grid `wavelet_transform_data` accepts,
/// `2^(nbr_plan + 2)` a side, which leaves several times the filter support as margin, so the
/// compact-support response is captured exactly and the replicated borders never intrude.
/// `None` when the type or the plane count is out of range, or when the work buffer would not
/// fit (the engine lets the allocation fail and reports the same failure).
pub fn noise_factors(kind: i32, nbr_plan: usize) -> Option<Vec<f64>> {
    if kind != TO_PAVE_LINEAR && kind != TO_PAVE_BSPLINE {
        return None;
    }
    if !(2..=WD_MAX_PLAN).contains(&nbr_plan) {
        return None;
    }
    if let Ok(cache) = factor_cache().lock() {
        if let Some(e) = cache.get(&(kind, nbr_plan)) {
            return Some(e.clone());
        }
    }

    let ndetail = nbr_plan - 1;
    let n = 1usize << (nbr_plan + 2);
    let npix = n.checked_mul(n)?;
    // One transform of npix samples per plane: refuse the sizes no real frame can ask for
    // instead of exhausting the machine (a 4k frame stops at nine planes).
    if npix.checked_mul(nbr_plan)? > (1usize << 28) {
        return None;
    }
    let mut impulse = vec![0.0f32; npix];
    impulse[(n / 2) * n + (n / 2)] = 1.0;
    let t = wavelets::transform(&impulse, n, n, nbr_plan, kind)?;

    let mut e = Vec::with_capacity(ndetail);
    for j in 0..ndetail {
        let mut ss = 0.0f64;
        for &v in t.plane(j) {
            ss += f64::from(v) * f64::from(v);
        }
        e.push(ss.sqrt());
    }

    if let Ok(mut cache) = factor_cache().lock() {
        cache.insert((kind, nbr_plan), e.clone());
    }
    Some(e)
}

/// `quickmedian_float`'s result for an ascending slice: the middle sample, or the mean of the two
/// middle samples for an even length.
fn median_sorted(v: &[f32]) -> f64 {
    let n = v.len();
    if n == 0 {
        0.0
    } else if n % 2 == 1 {
        f64::from(v[n / 2])
    } else {
        (f64::from(v[n / 2 - 1]) + f64::from(v[n / 2])) / 2.0
    }
}

/// `wavelet_mad_sigma_float`: `1.4826 * median(|x - median(x)|)` of a coefficient band. The band
/// is left untouched; the medians are taken on a copy.
pub fn mad_sigma(band: &[f32]) -> Option<f64> {
    if band.is_empty() {
        return Some(0.0);
    }
    let mut buf = band.to_vec();
    crate::parx::sort_total(&mut buf[..]);
    let median = median_sorted(&buf) as f32;
    let mut dev: Vec<f32> = crate::parx::map_collect(band, |&v| (v - median).abs());
    crate::parx::sort_total(&mut dev[..]);
    Some(median_sorted(&dev) * MAD_TO_SIGMA)
}

/// `wavelet_estimate_noise_float`: the global noise sigma from the finest detail plane and that
/// scale's propagation factor.
pub fn estimate_noise(band0: &[f32], e1: f64) -> Option<f64> {
    if e1 <= 0.0 {
        return None;
    }
    Some(mad_sigma(band0)? / e1)
}

/// `anscombe_forward`: `2 * sqrt(scale * x + 3/8)`, negative samples clamped at zero.
pub fn anscombe_forward(data: &mut [f32], scale: f64) {
    if scale <= 0.0 {
        return;
    }
    crate::parx::each_mut(&mut (data)[..], |v| {
        let x = (f64::from(*v) * scale).max(0.0);
        *v = (2.0 * (x + 0.375).sqrt()) as f32;
    });
}

/// `anscombe_inverse`: the algebraic inverse `(y^2 / 4 - 3/8) / scale`.
pub fn anscombe_inverse(data: &mut [f32], scale: f64) {
    if scale <= 0.0 {
        return;
    }
    crate::parx::each_mut(&mut (data)[..], |v| {
        let y = f64::from(*v);
        *v = ((y * y * 0.25 - 0.375) / scale) as f32;
    });
}

/// `threshold_plane`: soft or hard k-sigma thresholding of one plane at threshold `t`. A
/// non-positive threshold (a zero factor, or a noise-free scale) leaves the plane alone.
pub fn threshold_plane(plane: &mut [f32], t: f32, soft: bool) {
    if t <= 0.0 {
        return;
    }
    if soft {
        crate::parx::each_mut(&mut (plane)[..], |v| {
            let a = v.abs() - t;
            *v = if a > 0.0 { a.copysign(*v) } else { 0.0 };
        });
    } else {
        crate::parx::each_mut(&mut (plane)[..], |v| {
            if v.abs() <= t {
                *v = 0.0;
            }
        });
    }
}

/// `box_mean_sq`: the local mean of `src^2` over a `(2r+1)^2` window with replicated borders,
/// `r = WD_BISHRINK_RADIUS`, separable. `tmp` is scratch of `nl * nc` samples.
///
/// The row pass sums in double from `-r` to `+r`, so `v*v` is exact for a float `v`. The column
/// pass keeps a running row sum, re-seeded every [`WD_BOX_BAND_ROWS`] rows so the drift stays
/// bounded and independent of the thread count.
pub fn box_mean_sq(src: &[f32], dst: &mut [f32], tmp: &mut [f32], nl: usize, nc: usize) {
    if nl == 0 || nc == 0 {
        return;
    }
    let r = WD_BISHRINK_RADIUS;
    let norm = 1.0 / f64::from(2 * r + 1).powi(2);
    let clampi = |v: i64, hi: i64| v.clamp(0, hi) as usize;

    crate::parx::chunks_mut_enum(&mut tmp[..nl * nc], nc, |y, out| {
        let row = &src[y * nc..(y + 1) * nc];
        for x in 0..nc {
            let mut sum = 0.0f64;
            for dx in -r..=r {
                let v = f64::from(row[clampi(x as i64 + i64::from(dx), nc as i64 - 1)]);
                sum += v * v;
            }
            out[x] = sum as f32;
        }
    });

    let band_elems = WD_BOX_BAND_ROWS * nc;
    crate::parx::chunks_mut_enum_init(
        &mut dst[..nl * nc],
        band_elems,
        || vec![0.0f64; nc],
        |band_idx, band_dst, acc| {
            let y0 = band_idx * WD_BOX_BAND_ROWS;
            let band_rows = band_dst.len() / nc;
            for (x, a) in acc.iter_mut().enumerate() {
                let mut s = 0.0f64;
                for dy in -r..=r {
                    let t = clampi(y0 as i64 + i64::from(dy), nl as i64 - 1);
                    s += f64::from(tmp[t * nc + x]);
                }
                *a = s;
                band_dst[x] = (s * norm) as f32;
            }
            for dy_row in 1..band_rows {
                let y = y0 + dy_row;
                let add = clampi(y as i64 + i64::from(r), nl as i64 - 1);
                let sub = clampi(y as i64 - 1 - i64::from(r), nl as i64 - 1);
                let dst_row = &mut band_dst[dy_row * nc..(dy_row + 1) * nc];
                for (x, a) in acc.iter_mut().enumerate() {
                    *a += f64::from(tmp[add * nc + x]) - f64::from(tmp[sub * nc + x]);
                    dst_row[x] = (*a * norm) as f32;
                }
            }
        },
    );
}

/// `bishrink_plane`: Sendur-Selesnick bivariate shrinkage of one detail plane, in place.
///
/// `parent` is the next coarser detail plane, or `None` for the coarsest detail scale, where the
/// rule reduces to a locally adaptive soft threshold. `locms` is the local mean of `child^2`
/// computed by [`box_mean_sq`] and `sigma_n` the effective noise standard deviation of the scale.
pub fn bishrink_plane(child: &mut [f32], parent: Option<&[f32]>, locms: &[f32], sigma_n: f64) {
    let sn2 = sigma_n * sigma_n;
    let sqrt3 = 1.732_050_807_568_877_2;
    crate::parx::each_mut_enum(&mut (child)[..], |i, c| {
        let y = f64::from(*c);
        let p = parent.map_or(0.0, |par| f64::from(par[i]));
        let r = (y * y + p * p).sqrt();
        if r <= 0.0 {
            *c = 0.0;
            return;
        }
        let sig = (f64::from(locms[i]) - sn2).max(0.0).sqrt();
        if sig < 1e-12 {
            *c = 0.0;
            return;
        }
        let t = sqrt3 * sn2 / sig;
        let fac = ((r - t) / r).max(0.0);
        *c = (y * fac) as f32;
    });
}

/// `wavelet_denoise_planes`: shrink the detail planes of an in-memory transform, in place.
///
/// `pave` holds `nbr_plan` planes of `nl * nc` samples, plane `p` at offset `p * nl * nc`; the
/// coarsest plane is the residual and is never modified. Returns `false` only on a transform
/// that cannot be denoised (unknown type, missing planes, no noise factors): a disabled
/// parameter set is a no-op, as the engine's `wavelet_denoise_planes` returning 0.
pub fn denoise_planes(pave: &mut [f32], kind: i32, nbr_plan: usize, nl: usize, nc: usize, dp: &DenoiseParams) -> bool {
    if !dp.enabled || nbr_plan < 2 {
        return true;
    }
    let npix = nl * nc;
    if npix == 0 || pave.len() < npix * nbr_plan {
        return false;
    }
    let ndetail = nbr_plan - 1;
    let Some(e) = noise_factors(kind, nbr_plan) else { return false };
    let per_band = dp.sigma_source == WD_SIGMA_PER_BAND;

    let sigma_g = if per_band {
        0.0
    } else {
        match estimate_noise(&pave[..npix], e[0]) {
            Some(s) => s,
            None => return false,
        }
    };
    let k = if dp.k > 0.0 { dp.k } else { 3.0 };

    let mut locms = vec![0.0f32; npix];
    let mut tmp = vec![0.0f32; npix];
    for j in 0..ndetail {
        let sigma_j = if per_band {
            match mad_sigma(&pave[npix * j..npix * (j + 1)]) {
                Some(s) => s,
                None => return false,
            }
        } else {
            sigma_g * e[j]
        };
        if dp.method == WD_BISHRINK {
            // k = 3 is the neutral point: sigma_n = (k / 3) * f_j * sigma_j
            let sigma_n = f64::from(k / 3.0) * f64::from(dp.f[j]) * sigma_j;
            if sigma_n <= 0.0 {
                continue;
            }
            let (head, rest) = pave.split_at_mut(npix * (j + 1));
            let plane = &mut head[npix * j..];
            let parent = if j + 1 < ndetail { Some(&rest[..npix]) } else { None };
            box_mean_sq(plane, &mut locms, &mut tmp, nl, nc);
            bishrink_plane(plane, parent, &locms, sigma_n);
        } else {
            let t = (f64::from(k) * f64::from(dp.f[j]) * sigma_j) as f32;
            threshold_plane(&mut pave[npix * j..npix * (j + 1)], t, dp.soft);
        }
    }
    true
}

#[cfg(test)]
#[allow(clippy::expect_used)] // the assertions read the fixtures field by field
mod tests {
    use super::*;

    fn ramp(nl: usize, nc: usize) -> Vec<f32> {
        (0..nl * nc).map(|i| ((i % nc) as f32 * 3.7 + (i / nc) as f32 * 1.3).sin()).collect()
    }

    /// A flat band has no deviation, so the MAD is zero and so is the noise.
    #[test]
    fn a_flat_band_has_no_noise() {
        let band = vec![0.25f32; 256];
        assert_eq!(mad_sigma(&band), Some(0.0));
        assert_eq!(estimate_noise(&band, 0.7), Some(0.0));
    }

    /// The MAD is scaled by 1.4826: a two-level band split in half deviates by half the step
    /// everywhere. An unbalanced split puts the median on the larger level, so its MAD is zero.
    #[test]
    fn the_mad_follows_the_gaussian_constant() {
        let band: Vec<f32> = (0..100).map(|i| if i < 50 { 0.0 } else { 1.0 }).collect();
        let s = mad_sigma(&band).expect("sigma");
        assert!((s - 0.5 * MAD_TO_SIGMA).abs() < 1e-12, "{s}");
        let unbalanced: Vec<f32> = (0..100).map(|i| if i < 40 { 0.0 } else { 1.0 }).collect();
        assert_eq!(mad_sigma(&unbalanced), Some(0.0));
        assert_eq!(estimate_noise(&band, 0.0), None);
    }

    /// The linear transform detail filter is `delta - [1 2 1]/4 (x) [1 2 1]/4`: its L2 norm is
    /// `sqrt(0.75^2 + 4 * 0.125^2 + 4 * 0.0625^2) = 0.8003905...`.
    #[test]
    fn the_factors_of_the_linear_transform_are_the_filter_norms() {
        let e = noise_factors(TO_PAVE_LINEAR, 3).expect("factors");
        assert_eq!(e.len(), 2);
        assert!((e[0] - 0.640_625f64.sqrt()).abs() < 1e-6, "{e:?}");
        // Each further scale splits a narrower band, so its factor is smaller.
        assert!(e[1] < e[0] && e[1] > 0.0, "{e:?}");
        assert_eq!(noise_factors(TO_PAVE_BSPLINE, 3).map(|v| v.len()), Some(2));
        assert!(noise_factors(9, 3).is_none());
        assert!(noise_factors(TO_PAVE_LINEAR, 1).is_none());
        assert!(noise_factors(TO_PAVE_LINEAR, WD_MAX_PLAN + 1).is_none());
    }

    /// Soft thresholding keeps the sign and removes `t`; hard thresholding zeroes the small
    /// samples; a zero threshold changes nothing.
    #[test]
    fn the_thresholding_keeps_the_sign() {
        let mut soft = vec![-2.0f32, -0.5, 0.0, 0.5, 2.0];
        threshold_plane(&mut soft, 1.0, true);
        assert_eq!(soft, vec![-1.0, 0.0, 0.0, 0.0, 1.0]);
        let mut hard = vec![-2.0f32, -0.5, 0.0, 0.5, 2.0];
        threshold_plane(&mut hard, 1.0, false);
        assert_eq!(hard, vec![-2.0, 0.0, 0.0, 0.0, 2.0]);
        let mut same = vec![0.25f32; 4];
        threshold_plane(&mut same, 0.0, true);
        assert_eq!(same, vec![0.25; 4]);
    }

    /// A band whose local energy equals the noise energy is indistinguishable from noise and
    /// is zeroed, with or without a parent.
    #[test]
    fn the_shrinkage_zeroes_a_pure_noise_band() {
        let sn = 0.5;
        let locms = vec![(sn * sn) as f32; 4];
        let mut child = vec![0.5f32, -0.5, 0.5, -0.5];
        let parent = vec![0.5f32, 0.5, -0.5, -0.5];
        bishrink_plane(&mut child, Some(&parent), &locms, sn);
        assert_eq!(child, vec![0.0; 4]);
        let mut lone = vec![0.5f32, -0.5, 0.5, -0.5];
        bishrink_plane(&mut lone, None, &locms, sn);
        assert_eq!(lone, vec![0.0; 4]);
    }

    /// A strong coefficient in a quiet neighbourhood only loses the noise term.
    #[test]
    fn a_strong_coefficient_survives_the_shrinkage() {
        let sn = 0.1f64;
        let locms = vec![(100.0 + sn * sn) as f32];
        let mut child = vec![10.0f32];
        bishrink_plane(&mut child, Some(&[10.0f32]), &locms, sn);
        let r = 200f64.sqrt();
        let t = 1.732_050_807_568_877_2 * sn * sn / 10.0;
        let expected = (10.0 * (r - t) / r) as f32;
        assert!((child[0] - expected).abs() < 1e-5, "{} vs {expected}", child[0]);
    }

    /// A box mean of squares is the mean of the squared window, replicated at the borders:
    /// a constant plane of `v` gives `v^2` everywhere.
    #[test]
    fn the_local_mean_of_squares_is_flat_on_a_flat_plane() {
        let (nl, nc) = (5usize, 7usize);
        let src = vec![0.75f32; nl * nc];
        let mut dst = vec![0.0f32; nl * nc];
        let mut tmp = vec![0.0f32; nl * nc];
        box_mean_sq(&src, &mut dst, &mut tmp, nl, nc);
        assert!(dst.iter().all(|&v| (v - 0.5625).abs() < 1e-6), "{dst:?}");
    }

    /// The band seeding of the column pass matches a direct window sum on a ramp longer than
    /// one band.
    #[test]
    fn the_running_sum_matches_a_direct_sum() {
        let (nl, nc) = (WD_BOX_BAND_ROWS + 3, 6usize);
        let src = ramp(nl, nc);
        let mut dst = vec![0.0f32; nl * nc];
        let mut tmp = vec![0.0f32; nl * nc];
        box_mean_sq(&src, &mut dst, &mut tmp, nl, nc);
        let r = WD_BISHRINK_RADIUS as i64;
        for y in [0usize, 7, WD_BOX_BAND_ROWS, nl - 1] {
            for x in 0..nc {
                let mut sum = 0.0f64;
                for dy in -r..=r {
                    for dx in -r..=r {
                        let yy = (y as i64 + dy).clamp(0, nl as i64 - 1) as usize;
                        let xx = (x as i64 + dx).clamp(0, nc as i64 - 1) as usize;
                        let v = f64::from(src[yy * nc + xx]);
                        sum += v * v;
                    }
                }
                let want = (sum / 49.0) as f32;
                assert!((dst[y * nc + x] - want).abs() <= 1e-5 * want.max(1.0), "({x}, {y}): {} vs {want}", dst[y * nc + x]);
            }
        }
    }

    /// The Anscombe pair is algebraic: `inverse(forward(x)) == x` up to float rounding.
    #[test]
    fn the_anscombe_pair_round_trips() {
        let mut data = vec![0.0f32, 0.5, 1.0, 12.5, 65535.0];
        anscombe_forward(&mut data, 1.0);
        anscombe_inverse(&mut data, 1.0);
        for (got, want) in data.iter().zip([0.0f32, 0.5, 1.0, 12.5, 65535.0]) {
            assert!((got - want).abs() <= 1e-3 * want.max(1.0), "{got} vs {want}");
        }
        let mut untouched = vec![1.0f32; 3];
        anscombe_forward(&mut untouched, 0.0);
        assert_eq!(untouched, vec![1.0; 3]);
    }

    /// A disabled parameter set does nothing, and so does a single-plane transform.
    #[test]
    fn the_denoising_is_off_until_it_is_asked_for() {
        let (nl, nc, nbr_plan) = (32usize, 32usize, 3usize);
        let t = wavelets::transform(&ramp(nl, nc), nl, nc, nbr_plan, TO_PAVE_LINEAR).expect("the transform");
        let before = t.pave.clone();
        let mut off = t.pave.clone();
        assert!(denoise_planes(&mut off, TO_PAVE_LINEAR, nbr_plan, nl, nc, &DenoiseParams::default()));
        assert_eq!(off, before);

        let mut on = t.pave.clone();
        let dp = DenoiseParams { enabled: true, ..DenoiseParams::default() };
        assert!(denoise_planes(&mut on, TO_PAVE_LINEAR, nbr_plan, nl, nc, &dp));
        // The residual plane is the smooth part and must come out untouched.
        let npix = nl * nc;
        assert_eq!(on[npix * (nbr_plan - 1)..], before[npix * (nbr_plan - 1)..]);
        assert_ne!(on[..npix], before[..npix], "the detail planes are shrunk");
    }
}
