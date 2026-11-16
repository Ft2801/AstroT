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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

pub const TO_PAVE_LINEAR: i32 = 1;
/// B3-spline scaling function (`TO_PAVE_BSPLINE`).
pub const TO_PAVE_BSPLINE: i32 = 2;

/// `test_ind`: clamp an index to `[0, n - 1]`.
fn test_ind(ind: i64, n: i64) -> usize {
    if ind < 0 {
        0
    } else if ind >= n {
        (n - 1) as usize
    } else {
        ind as usize
    }
}

/// `Step = pow(2, Num_Plan) + 0.5` truncated.
fn step_of(num_plan: usize) -> i64 {
    (2f64.powi(num_plan as i32) + 0.5) as i64
}

/// `pave_2d_linear_smooth` (single precision throughout).
pub fn linear_smooth(imag: &[f32], smooth: &mut [f32], nl: usize, nc: usize, num_plan: usize) {
    let step = step_of(num_plan);
    let (nli, nci) = (nl as i64, nc as i64);
    crate::parx::chunks_mut_enum(&mut (smooth)[..], nc, |i, row_out| {
        if i >= nl {
            return;
        }
        let ii = i as i64;
        let i1 = test_ind(ii - step, nli);
        let i2 = test_ind(ii + step, nli);
        for j in 0..nc {
            let jj = j as i64;
            let j1 = test_ind(jj - step, nci);
            let j2 = test_ind(jj + step, nci);
            let at = |r: usize, c: usize| imag[r * nc + c];
            row_out[j] = (1.0f32 / 16.0) * (at(i1, j1) + at(i1, j2) + at(i2, j1) + at(i2, j2))
                + (1.0f32 / 8.0) * (at(i1, j) + at(i, j1) + at(i, j2) + at(i2, j))
                + (1.0f32 / 4.0) * at(i, j);
        }
    });
}

/// `pave_2d_bspline_smooth`: single precision group sums scaled by double constants, summed in
/// double and rounded to float.
pub fn bspline_smooth(imag: &[f32], smooth: &mut [f32], nl: usize, nc: usize, num_plan: usize) {
    let step = step_of(num_plan);
    let (nli, nci) = (nl as i64, nc as i64);
    crate::parx::chunks_mut_enum(&mut (smooth)[..], nc, |i, row_out| {
        if i >= nl {
            return;
        }
        let ii = i as i64;
        let i1 = test_ind(ii - step, nli);
        let i2 = test_ind(ii + step, nli);
        let i3 = test_ind(ii - 2 * step, nli);
        let i4 = test_ind(ii + 2 * step, nli);
        for j in 0..nc {
            let jj = j as i64;
            let j1 = test_ind(jj - step, nci);
            let j2 = test_ind(jj + step, nci);
            let j3 = test_ind(jj - 2 * step, nci);
            let j4 = test_ind(jj + 2 * step, nci);
            let at = |r: usize, c: usize| imag[r * nc + c];
            let g1 = at(i3, j3) + at(i3, j4) + at(i4, j3) + at(i4, j4);
            let g2 = at(i4, j2) + at(i3, j2) + at(i4, j1) + at(i3, j1) + at(i2, j3) + at(i2, j4) + at(i1, j3) + at(i1, j4);
            let g3 = at(i3, j) + at(i4, j) + at(i, j3) + at(i, j4);
            let g4 = at(i1, j1) + at(i1, j2) + at(i2, j1) + at(i2, j2);
            let g5 = at(i1, j) + at(i2, j) + at(i, j1) + at(i, j2);
            let v = 0.003_906_25 * f64::from(g1)
                + 0.015_625 * f64::from(g2)
                + 0.023_437_5 * f64::from(g3)
                + 0.0625 * f64::from(g4)
                + 0.093_75 * f64::from(g5)
                + 0.140_625 * f64::from(at(i, j));
            row_out[j] = v as f32;
        }
    });
}

/// A computed transform: `nbr_plan` planes of `nl x nc` samples (the last one is the smoothed
/// residual), as the engine keeps it in its `.wave` files.
#[derive(Debug, Clone, PartialEq)]
pub struct Transform {
    /// Rows (`Nbr_Ligne`).
    pub nl: usize,
    /// Columns (`Nbr_Col`).
    pub nc: usize,
    /// Number of planes (`Nbr_Plan`).
    pub nbr_plan: usize,
    /// `TO_PAVE_LINEAR` or `TO_PAVE_BSPLINE`.
    pub kind: i32,
    /// Planes, concatenated.
    pub pave: Vec<f32>,
}

impl Transform {
    /// Plane `k` (`pave_2d_extract_plan`).
    pub fn plane(&self, k: usize) -> &[f32] {
        let n = self.nl * self.nc;
        &self.pave[k * n..(k + 1) * n]
    }
}

/// `maxplan = log(min(rx, ry)) / log(2) - 2` truncated (the `wavelet` and `extract` limit).
pub fn max_plans(rx: usize, ry: usize) -> i64 {
    let mins = rx.min(ry) as f64;
    (mins.ln() / 2f64.ln() - 2.0) as i64
}

/// `wavelet_transform_data` plane-count test: `min(Nl, Nc) >= (int)(2^(Nbr_Plan + 2) + 0.5)`.
pub fn plane_count_fits(nl: usize, nc: usize, nbr_plan: usize) -> bool {
    let temp = (2f64.powf(nbr_plan as f64 + 2.0) + 0.5) as i64;
    (nl.min(nc) as i64) >= temp
}

/// `pave_2d_tfo`: `None` when the type is unknown, the plane count is zero or too high for the
/// image, or `pict` is shorter than `nl x nc`.
pub fn transform(pict: &[f32], nl: usize, nc: usize, nbr_plan: usize, kind: i32) -> Option<Transform> {
    let n = nl * nc;
    if nbr_plan == 0 || pict.len() < n || !plane_count_fits(nl, nc, nbr_plan) {
        return None;
    }
    if kind != TO_PAVE_LINEAR && kind != TO_PAVE_BSPLINE {
        return None;
    }
    let mut pave = vec![0.0f32; n * nbr_plan];
    let mut imag = pict[..n].to_vec();
    for num_plan in 0..nbr_plan - 1 {
        let plan = &mut pave[n * num_plan..n * (num_plan + 1)];
        plan.copy_from_slice(&imag);
        if kind == TO_PAVE_LINEAR {
            linear_smooth(plan, &mut imag, nl, nc, num_plan);
        } else {
            bspline_smooth(plan, &mut imag, nl, nc, num_plan);
        }
        crate::parx::each_mut_zip(&mut (plan)[..], &(imag)[..], |p, s| {
            *p -= *s;
        });
    }
    pave[n * (nbr_plan - 1)..].copy_from_slice(&imag);
    Some(Transform { nl, nc, nbr_plan, kind, pave })
}

/// `pave_2d_build`: `sum coef[k] x plane k`, accumulated from the first plane to the residual in
/// single precision, skipping the planes whose coefficient is exactly zero.
///
/// The order and the shortcut are the ones of the reference and matter: adding the planes in
/// another order changes the last bits of the result, and a zero coefficient never touches it.
/// Callers pass one coefficient per plane (`wrecons` rejects fewer: the engine would read uninitialised
/// stack values); a missing one counts as 1.
pub fn build(t: &Transform, coef: &[f32]) -> Vec<f32> {
    let n = t.nl * t.nc;
    let mut imag = vec![0.0f32; n];
    // `pave_2d_build`: from the residual (the last plane) down to the finest one.
    for num_plan in (0..t.nbr_plan).rev() {
        let c = coef.get(num_plan).copied().unwrap_or(1.0);
        crate::parx::each_mut_zip(&mut (imag)[..], t.plane(num_plan), |o, p| {
            *o += c * *p;
        });
    }
    imag
}

/// `round_to_WORD(double)`.
fn round_to_word(x: f64) -> u16 {
    let x = x + 0.5;
    let x = if x > 65535.0 { 65535.0 } else { x };
    let x = if x < 0.0 { 0.0 } else { x };
    x as u16
}

/// `reget_rawdata`: rescale to 65535 when the maximum exceeds it, then `round_to_WORD`.
pub fn reget_rawdata(imag: &[f32]) -> Vec<u16> {
    let mut maximum = 0.0f32;
    for &v in imag {
        if v > maximum {
            maximum = v;
        }
    }
    let ratio = if maximum > 65535.0 { 65535.0f64 / f64::from(maximum) } else { 1.0 };

    crate::parx::map_collect(imag, |&v| round_to_word(f64::from(v) * ratio))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(nl: usize, nc: usize) -> Vec<f32> {
        (0..nl * nc).map(|k| ((k * 37 % 101) as f32) / 100.0).collect()
    }

    #[test]
    fn unit_coefficients_rebuild_the_image() {
        let (nl, nc) = (40, 36);
        let img = ramp(nl, nc);
        for kind in [TO_PAVE_LINEAR, TO_PAVE_BSPLINE] {
            let t = transform(&img, nl, nc, 3, kind).unwrap_or_else(|| Transform { nl: 0, nc: 0, nbr_plan: 0, kind, pave: vec![] });
            assert_eq!(t.nbr_plan, 3);
            let r = build(&t, &[1.0, 1.0, 1.0]);
            for (a, b) in r.iter().zip(&img) {
                assert!((a - b).abs() < 1e-5, "{a} {b}");
            }
        }
    }

    #[test]
    fn limits_follow_the_reference() {
        assert_eq!(max_plans(320, 240), 5);
        assert_eq!(max_plans(64, 64), 4);
        assert!(plane_count_fits(240, 320, 5));
        assert!(!plane_count_fits(100, 320, 5));
        assert!(transform(&ramp(8, 8), 8, 8, 1, 3).is_none());
        assert!(transform(&ramp(8, 8), 8, 8, 0, TO_PAVE_LINEAR).is_none());
    }

    #[test]
    fn constant_image_has_zero_detail() {
        let img = vec![0.25f32; 16 * 16];
        let t =
            transform(&img, 16, 16, 2, TO_PAVE_BSPLINE).unwrap_or_else(|| Transform { nl: 0, nc: 0, nbr_plan: 0, kind: 0, pave: vec![] });
        assert!(t.plane(0).iter().all(|&v| v == 0.0));
        assert!(t.plane(1).iter().all(|&v| v == 0.25));
    }

    #[test]
    fn reget_rescales_and_rounds() {
        assert_eq!(reget_rawdata(&[-3.0, 1.4, 1.5, 100.0]), vec![0, 1, 2, 100]);
        let v = reget_rawdata(&[131070.0, 65535.0]);
        assert_eq!(v, vec![65535, 32768]);
    }
}
