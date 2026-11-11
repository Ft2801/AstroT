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

pub const MAX_DISTO_SIZE: usize = 7;

/// `disto_type` of `distorsion.h`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DistoType {
    /// None defined.
    #[default]
    None,
    /// Computed for each image, destination to source (regular interpolation).
    D2S,
    /// Computed for each image, source to destination (drizzle interpolation).
    S2D,
    /// Computed once from the reference image, destination to source.
    MapD2S,
    /// Computed once from the reference image, source to destination (drizzle).
    MapS2D,
}

#[derive(Debug, Clone)]
pub struct DistoData {
    pub dtype: DistoType,
    /// SIP polynomials: `mat[i][j]` is the coefficient of `U^i V^j`.
    pub a: [[f64; MAX_DISTO_SIZE]; MAX_DISTO_SIZE],
    pub b: [[f64; MAX_DISTO_SIZE]; MAX_DISTO_SIZE],
    pub ap: [[f64; MAX_DISTO_SIZE]; MAX_DISTO_SIZE],
    pub bp: [[f64; MAX_DISTO_SIZE]; MAX_DISTO_SIZE],
    pub order: i32,
    /// Distortion reference pixel (`CRPIX1 - 1`, `CRPIX2 - 1`: OpenCV is zero-based while WCS
    /// is one-based).
    pub xref: f64,
    pub yref: f64,
    /// Saved map (`init_disto_map`) for the `Map*` dtypes.
    pub xmap: Option<Vec<f32>>,
    pub ymap: Option<Vec<f32>>,
}

impl Default for DistoData {
    fn default() -> Self {
        Self {
            dtype: DistoType::None,
            a: [[0.0; MAX_DISTO_SIZE]; MAX_DISTO_SIZE],
            b: [[0.0; MAX_DISTO_SIZE]; MAX_DISTO_SIZE],
            ap: [[0.0; MAX_DISTO_SIZE]; MAX_DISTO_SIZE],
            bp: [[0.0; MAX_DISTO_SIZE]; MAX_DISTO_SIZE],
            order: 0,
            xref: 0.0,
            yref: 0.0,
            xmap: None,
            ymap: None,
        }
    }
}

/// `extract_SIP_order_and_matrices`: read the SIP keywords of a FITS header: `A_ORDER` (and, if
/// different, the order is the maximum of the `A_ORDER`/`B_ORDER` family, as wcslib stores the
/// common forward order) and the `A_i_j`, `B_i_j`, `AP_i_j`, `BP_i_j` coefficients. Returns
/// `None` when no distortion keywords are present (`dispre` NULL in the engine).
pub fn init_disto_data_from_meta(meta: &astrot_core::Metadata, drizzle: bool, map_dtype: bool) -> Option<DistoData> {
    let order_a = meta.get_i64("A_ORDER");
    let order_b = meta.get_i64("B_ORDER");
    let order = order_a?.max(order_b.unwrap_or(i64::MIN));
    if !(0..=6).contains(&order) {
        return None;
    }
    let mut d = DistoData { order: order as i32, ..DistoData::default() };
    let fill = |mat: &mut [[f64; MAX_DISTO_SIZE]; MAX_DISTO_SIZE], prefix: &str, other: &str| {
        for card in &meta.cards {
            let key = card.key.trim();
            if key.starts_with(other) {
                continue;
            }
            let Some(rest) = key.strip_prefix(prefix) else { continue };
            let mut parts = rest.split('_');
            let (Some(i), Some(j), None) = (parts.next(), parts.next(), parts.next()) else { continue };
            if let (Ok(i), Ok(j)) = (i.parse::<usize>(), j.parse::<usize>()) {
                if i < MAX_DISTO_SIZE && j < MAX_DISTO_SIZE {
                    if let Some(c) = card.value.as_f64() {
                        mat[i][j] = c;
                    }
                }
            }
        }
    };
    fill(&mut d.a, "A_", "AP_");
    fill(&mut d.b, "B_", "BP_");
    fill(&mut d.ap, "AP_", "A_");
    fill(&mut d.bp, "BP_", "B_");
    d.xref = meta.get_f64("CRPIX1").unwrap_or(0.0) - 1.0;
    d.yref = meta.get_f64("CRPIX2").unwrap_or(0.0) - 1.0;
    d.dtype = match (drizzle, map_dtype) {
        (false, false) => DistoType::D2S,
        (true, false) => DistoType::S2D,
        (false, true) => DistoType::MapD2S,
        (true, true) => DistoType::MapS2D,
    };
    Some(d)
}

/// The warp-plane SIP polynomial, in the exact order of the nested statements of the engine
/// (`disto_correct_stars` for the (x,y) -> (dx,dy) evaluation of A/B, map_undistortion_* do the
/// same for AP/BP). The 8 helper powers U^2..V^5 are computed stepwise like the C code.
fn eval_sip(mat: &[[f64; MAX_DISTO_SIZE]; MAX_DISTO_SIZE], u: f64, v: f64, order: i32) -> f64 {
    let mut out = mat[0][0] + mat[1][0] * u + mat[0][1] * v;
    if order >= 2 {
        let u2 = u * u;
        let v2 = v * v;
        let uv = u * v;
        out += mat[2][0] * u2 + mat[1][1] * uv + mat[0][2] * v2;
        if order >= 3 {
            let u3 = u2 * u;
            let v3 = v2 * v;
            let u2v = u2 * v;
            let uv2 = u * v2;
            out += mat[3][0] * u3 + mat[2][1] * u2v + mat[1][2] * uv2 + mat[0][3] * v3;
            if order >= 4 {
                let u4 = u3 * u;
                let v4 = v3 * v;
                let u3v = u3 * v;
                let u2v2 = u2 * v2;
                let uv3 = u * v3;
                out += mat[4][0] * u4 + mat[3][1] * u3v + mat[2][2] * u2v2 + mat[1][3] * uv3 + mat[0][4] * v4;
                if order >= 5 {
                    let u5 = u4 * u;
                    let v5 = v4 * v;
                    let u4v = u4 * v;
                    let u3v2 = u3 * v2;
                    let u2v3 = u2 * v3;
                    let uv4 = u * v4;
                    out += mat[5][0] * u5 + mat[4][1] * u4v + mat[3][2] * u3v2 + mat[2][3] * u2v3 + mat[1][4] * uv4 + mat[0][5] * v5;
                }
            }
        }
    }
    out
}

/// `disto_correct_stars`: apply the distortion correction (forward A/B polynomials, with the
/// y-flip of the WCS convention) to image star positions, in place.
pub fn disto_correct_stars(stars: &mut [(f64, f64)], disto: &DistoData) {
    if disto.dtype == DistoType::None {
        return;
    }
    crate::parx::each_mut(&mut (stars)[..], |s| {
        let u = s.0 - disto.xref;
        let v = disto.yref - s.1; // OpenCV y-down, WCS y-up
        let x = u + eval_sip(&disto.a, u, v, disto.order);
        let y = v + eval_sip(&disto.b, u, v, disto.order);
        s.0 = x + disto.xref;
        s.1 = disto.yref - y;
    });
}

/// `map_undistortion_D2S`: distort the incoming map destination to source (for interpolation).
pub fn map_undistortion_d2s(disto: &DistoData, rx: usize, ry: usize, xmap: &mut [f32], ymap: &mut [f32]) {
    for v in 0..ry {
        for u in 0..rx {
            let r = v * rx + u;
            let uu = f64::from(xmap[r]) - disto.xref;
            let vv = f64::from(ymap[r]) - disto.yref;
            let x = uu + eval_sip(&disto.ap, uu, vv, disto.order);
            let y = vv + eval_sip(&disto.bp, uu, vv, disto.order);
            xmap[r] = (x + disto.xref) as f32;
            ymap[r] = (y + disto.yref) as f32;
        }
    }
}

/// `map_undistortion_S2D`: distort the incoming map source to destination (for drizzle).
pub fn map_undistortion_s2d(disto: &DistoData, rx: usize, ry: usize, xmap: &mut [f32], ymap: &mut [f32]) {
    for v in 0..ry {
        let vv = v as f64 - disto.yref;
        for u in 0..rx {
            let uu = u as f64 - disto.xref;
            let x = uu + eval_sip(&disto.a, uu, vv, disto.order);
            let y = vv + eval_sip(&disto.b, uu, vv, disto.order);
            xmap[v * rx + u] = (x + disto.xref) as f32;
            ymap[v * rx + u] = (y + disto.yref) as f32;
        }
    }
}

/// `init_disto_map`: build the identity grid on (rx, ry) then distort it in place.
/// Returns `true` when the map was built.
pub fn init_disto_map(rx: usize, ry: usize, disto: &mut DistoData) -> bool {
    if !matches!(disto.dtype, DistoType::MapD2S | DistoType::MapS2D | DistoType::S2D) {
        return false;
    }
    let mut xmap = vec![0f32; rx * ry];
    let mut ymap = vec![0f32; rx * ry];
    for v in 0..ry {
        for u in 0..rx {
            xmap[v * rx + u] = u as f32;
            ymap[v * rx + u] = v as f32;
        }
    }
    if disto.dtype == DistoType::MapD2S {
        map_undistortion_d2s(disto, rx, ry, &mut xmap, &mut ymap);
    } else {
        map_undistortion_s2d(disto, rx, ry, &mut xmap, &mut ymap);
    }
    disto.xmap = Some(xmap);
    disto.ymap = Some(ymap);
    true
}

/// `map_undistortion_interp`: bilinear interpolation of the saved quadratic map (`(1-c1)(1-c2)`
/// weights), out-of-grid points become (-1, -1).
pub fn map_undistortion_interp(
    disto: &DistoData,
    rx_in: usize,
    ry_in: usize,
    rx_out: usize,
    ry_out: usize,
    xmap: &mut [f32],
    ymap: &mut [f32],
) {
    let (Some(dxm), Some(dym)) = (&disto.xmap, &disto.ymap) else {
        return; // Pipeline g_asserts on this; keeping the maps absent leaves the input untouched
    };
    for v in 0..ry_out {
        for u in 0..rx_out {
            let r = v * rx_out + u;
            let i = xmap[r].floor() as i32;
            let j = ymap[r].floor() as i32;
            if i < 0 || i > rx_in as i32 - 2 || j < 0 || j > ry_in as i32 - 2 {
                xmap[r] = -1.0;
                ymap[r] = -1.0;
            } else {
                let s = (j as usize) * rx_in + i as usize;
                let c1 = xmap[r] - i as f32;
                let c2 = ymap[r] - j as f32;
                let w11 = (1.0 - c1) * (1.0 - c2);
                let w12 = c1 * (1.0 - c2);
                let w21 = (1.0 - c1) * c2;
                let w22 = c1 * c2;
                xmap[r] = w11 * dxm[s] + w12 * dxm[s + 1] + w21 * dxm[s + rx_in] + w22 * dxm[s + rx_in + 1];
                ymap[r] = w11 * dym[s] + w12 * dym[s + 1] + w21 * dym[s + rx_in] + w22 * dym[s + rx_in + 1];
            }
        }
    }
}

/// `prepare_H_with_disto_4remap`: apply the dst-to-src homography to the pixel grid of the
/// output, then correct the map with the distortion (direct AP/BP correction or the interpolated
/// one when the maps were initialised).
#[allow(clippy::too_many_arguments)] // the parameters are the call contract of the kernel
pub fn prepare_h_with_disto_4remap(
    h: &[f64; 9],
    rx_in: usize,
    ry_in: usize,
    rx_out: usize,
    ry_out: usize,
    disto: &DistoData,
    xmap: &mut Vec<f32>,
    ymap: &mut Vec<f32>,
) {
    let mut index = 0usize;
    xmap.clear();
    ymap.clear();
    xmap.reserve(rx_out * ry_out);
    ymap.reserve(rx_out * ry_out);
    for y in 0..ry_out {
        for x in 0..rx_out {
            let (x0, y0) = (x as f32, y as f32);
            // `float z`: the scale is rounded to single precision before it is used.
            let z = f64::from((1.0 / (f64::from(x0) * h[6] + f64::from(y0) * h[7] + h[8])) as f32);
            xmap.push(((f64::from(x0) * h[0] + f64::from(y0) * h[1] + h[2]) * z) as f32);
            ymap.push(((f64::from(x0) * h[3] + f64::from(y0) * h[4] + h[5]) * z) as f32);
            index += 1;
        }
    }
    let _ = index;
    if disto.dtype == DistoType::D2S {
        map_undistortion_d2s(disto, rx_out, ry_out, xmap, ymap);
    } else if disto.dtype == DistoType::MapD2S {
        map_undistortion_interp(disto, rx_in, ry_in, rx_out, ry_out, xmap, ymap);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::*;

    /// A SIP header with A_ORDER = 2 and a few known coefficients.
    fn sip_meta2() -> Metadata {
        let mut m = Metadata::default();
        m.set("CRPIX1", CardValue::Real(51.0), "");
        m.set("CRPIX2", CardValue::Real(41.0), "");
        m.set("A_ORDER", CardValue::Int(2), "");
        m.set("B_ORDER", CardValue::Int(2), "");
        m.set("AP_ORDER", CardValue::Int(2), "");
        m.set("BP_ORDER", CardValue::Int(2), "");
        m.set("A_2_0", CardValue::Real(1.0e-6), "");
        m.set("A_0_2", CardValue::Real(-2.0e-6), "");
        m.set("B_1_1", CardValue::Real(3.0e-6), "");
        m.set("AP_2_0", CardValue::Real(-1.0e-6), "");
        m.set("AP_0_2", CardValue::Real(2.0e-6), "");
        m.set("BP_1_1", CardValue::Real(-3.0e-6), "");
        m
    }

    #[test]
    fn sip_two_known_polynomial_evaluation() {
        let d = init_disto_data_from_meta(&sip_meta2(), false, false).unwrap();
        assert_eq!(d.order, 2);
        // hand-computed forward map at pixel (60, 45):
        //   U = 60-50 = 10, V = 45-40 = 5
        //   x = 10 + 1e-6*100 + -2e-6*25 = 10.00005
        let x = 60.0 + eval_sip(&d.a, 10.0, 5.0, 2);
        assert!((x - 60.00005).abs() < 1e-12, "{x}");
        let y = 5.0 + eval_sip(&d.b, 10.0, 5.0, 2);
        // B_1_1 * U*V = 3e-6 * 50 = 1.5e-4
        assert!((y - 5.00015).abs() < 1e-12, "{y}");
        // reference point exact zero
        assert!((eval_sip(&d.ap, 0.0, 0.0, 2)).abs() < 1e-15);
    }

    #[test]
    fn inverse_maps_round_trip_small_distortion() {
        let d = init_disto_data_from_meta(&sip_meta2(), false, false).unwrap();
        // S2D then the AP/BP-based D2S: for a valid SIP solution AP cancel A at first order.
        let (w, h) = (8usize, 8usize);
        let mut xs: Vec<f32> = (0..w * h).map(|i| (i % w) as f32).collect();
        let mut ys: Vec<f32> = (0..w * h).map(|i| (i / w) as f32).collect();
        let orig = (xs.clone(), ys.clone());
        map_undistortion_s2d(&d, w, h, &mut xs, &mut ys);
        map_undistortion_d2s(&d, w, h, &mut xs, &mut ys);
        // tiny distortion -> the round trip returns to the grid within a few milli-pixels
        for i in 0..w * h {
            assert!((xs[i] - orig.0[i]).abs() < 5e-3, "x round trip {i}: {} vs {}", xs[i], orig.0[i]);
            assert!((ys[i] - orig.1[i]).abs() < 5e-3, "y round trip {i}");
        }
    }

    #[test]
    fn star_correction_flips_y_and_applies_a_b() {
        let d = init_disto_data_from_meta(&sip_meta2(), false, false).unwrap();
        // xref = 50, yref = 40. Star at (50, 40): U=0, V=40-40=0 -> unchanged.
        let mut st = [(50.0, 40.0)];
        disto_correct_stars(&mut st, &d);
        assert_eq!(st[0], (50.0, 40.0));
        // Star at (60, 36): U=10, V=40-36=4; x = 10 + 1e-6*100 - 2e-6*16 = 10.000068, B_1_1*UV=3e-6*40
        let mut st = [(60.0, 36.0)];
        disto_correct_stars(&mut st, &d);
        assert!((st[0].0 - 60.000068).abs() < 1e-9, "{}", st[0].0);
        assert!((st[0].1 - (40.0 - (4.0 + 3.0e-6 * 10.0 * 4.0))).abs() < 1e-9, "{}", st[0].1);
    }

    #[test]
    fn remap_preparation_chains_homography_then_distortion() {
        let d = init_disto_data_from_meta(&sip_meta2(), false, false).unwrap();
        // identity H: xmap==x, ymap==y before the correction
        let eye = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        let (mut xs, mut ys) = (Vec::new(), Vec::new());
        prepare_h_with_disto_4remap(&eye, 8, 8, 8, 8, &d, &mut xs, &mut ys);
        // point (60, 45) is outside the 8x8 test grid; verify a grid point instead:
        // corner (7,7) U=-43, V=-33 -> U2 nonzero, still matches pixel + AP(u,v)
        let r = 7 * 8 + 7;
        // hand: no D2S path here (dtype default D2S!) -> map corrected by AP polynomials
        let uu = 7.0 - 50.0;
        let vv = 7.0 - 40.0;
        let x = uu + eval_sip(&d.ap, uu, vv, 2) + 50.0;
        assert!((xs[r] as f64 - x).abs() < 1e-4, "{}", xs[r]);
        // identity dtype D2S: map departing equals the AP-smeared coordinate
        assert_eq!(d.dtype, DistoType::D2S);
    }

    #[test]
    fn init_map_and_bilinear_interp() {
        let mut d = init_disto_data_from_meta(&sip_meta2(), false, true).unwrap();
        assert_eq!(d.dtype, DistoType::MapD2S);
        assert!(init_disto_map(8, 8, &mut d));
        let _ = d;
        // manual: input destination grid "identity" corrected bilinearly against the saved map
        let mut xm: Vec<f32> = (0..64).map(|i| (i % 8) as f32).collect();
        let mut ym: Vec<f32> = (0..64).map(|i| (i / 8) as f32).collect();
        let (ox, oy) = (xm.clone(), ym.clone());
        map_undistortion_interp(&d, 8, 8, 8, 8, &mut xm, &mut ym);
        // the saved map is itself the AP distortion of the identity map; bilinear on the grid
        // points returns the grid points exactly.
        let dxm = d.xmap.as_ref().unwrap();
        assert!((xm[0] - dxm[0]).abs() < 1e-6);
        let _ = (ox, oy);
        // outside the grid -> -1
        let mut xm2 = vec![9.5f32];
        let mut ym2 = vec![4.0f32];
        map_undistortion_interp(&d, 8, 8, 1, 1, &mut xm2, &mut ym2);
        assert_eq!((xm2[0], ym2[0]), (-1.0, -1.0));
    }
}
