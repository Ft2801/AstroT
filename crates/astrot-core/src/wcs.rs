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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file reproduces the behaviour of NumPy, SciPy and Astropy (hosted at
// https://numpy.org, https://scipy.org, https://www.astropy.org), which are
// licensed under BSD-3-Clause.  Original copyright their respective authors.
// -----------------------------------------------------------------------------

use crate::Metadata;

/// One term of a SIP polynomial: `coefficient * u^i * v^j`, with `u` and `v` the pixel offsets
/// from the reference pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SipTerm {
    /// Exponent of the `u` offset (along `x`).
    pub i: u32,
    /// Exponent of the `v` offset (along `y`).
    pub j: u32,
    /// The coefficient, in pixels.
    pub c: f64,
}

/// The astrometric solution of an image: the tangent point, the reference pixel, the matrix
/// that turns pixel offsets into degrees on the tangent plane, and the SIP distortion, forward
/// (`A`, `B`) and backward (`AP`, `BP`).
#[derive(Debug, Clone, PartialEq)]
pub struct Wcs {
    /// Right ascension and declination of the tangent point, in degrees (`CRVAL1`, `CRVAL2`).
    pub crval: [f64; 2],
    /// The reference pixel (`CRPIX1`, `CRPIX2`), one based.
    pub crpix: [f64; 2],
    /// `CD1_1`, `CD1_2`, `CD2_1`, `CD2_2`: degrees on the tangent plane per pixel.
    pub cd: [f64; 4],
    /// Forward distortion along `x` (`A_i_j`).
    pub sip_a: Vec<SipTerm>,
    /// Forward distortion along `y` (`B_i_j`).
    pub sip_b: Vec<SipTerm>,
    /// Backward distortion along `x` (`AP_i_j`).
    pub sip_ap: Vec<SipTerm>,
    /// Backward distortion along `y` (`BP_i_j`).
    pub sip_bp: Vec<SipTerm>,
}

impl Wcs {
    /// The solution of the keywords of an image: the linear part is enough, the distortion is
    /// added when the SIP terms are there. `CDELT` and `CROTA2` are read when the `CD` matrix is
    /// missing, as the engine's wcslib does.
    pub fn from_meta(meta: &Metadata) -> Option<Wcs> {
        let crval = [meta.get_f64("CRVAL1")?, meta.get_f64("CRVAL2")?];
        let crpix = [meta.get_f64("CRPIX1")?, meta.get_f64("CRPIX2")?];
        let cd = read_cd(meta)?;
        if !crval.iter().chain(cd.iter()).all(|v| v.is_finite()) || !crpix.iter().all(|v| v.is_finite()) {
            return None;
        }
        Some(Wcs {
            crval,
            crpix,
            cd,
            sip_a: read_sip(meta, 'A'),
            sip_b: read_sip(meta, 'B'),
            sip_ap: read_sip(meta, '\u{1}'),
            sip_bp: read_sip(meta, '\u{2}'),
        })
    }

    /// True when the solution carries the SIP distortion `disto` draws.
    pub fn has_distortion(&self) -> bool {
        self.a_order().max(self.b_order()) > 0
    }

    /// The order of the forward polynomial along `x`.
    pub fn a_order(&self) -> u32 {
        self.sip_a.iter().map(|t| t.i + t.j).max().unwrap_or(0)
    }

    /// The order of the forward polynomial along `y`.
    pub fn b_order(&self) -> u32 {
        self.sip_b.iter().map(|t| t.i + t.j).max().unwrap_or(0)
    }

    /// The scale of the solution, in arc seconds per pixel, along `x` and along `y`: the length
    /// of the two columns of the matrix.
    pub fn pixel_scale(&self) -> [f64; 2] {
        [self.cd[0].hypot(self.cd[2]) * 3600.0, self.cd[1].hypot(self.cd[3]) * 3600.0]
    }

    /// The position angle of the solution, in degrees, and whether the frame is mirrored: the
    /// decomposition of the matrix into a rotation, two scales and a flip.
    pub fn rotation(&self) -> (f64, bool) {
        let flip = self.cd[0] * self.cd[3] - self.cd[1] * self.cd[2] < 0.0;
        let angle = (self.cd[2] - self.cd[1]).atan2(self.cd[0] + self.cd[3]).to_degrees();
        (angle, flip)
    }

    /// The field of view of an image of `width` x `height` pixels, in degrees, along its two
    /// axes.
    pub fn field_of_view(&self, width: usize, height: usize) -> [f64; 2] {
        let s = self.pixel_scale();
        [s[0] * width as f64 / 3600.0, s[1] * height as f64 / 3600.0]
    }

    /// The shift the distortion of the solution gives to a pixel, in pixels: nothing at all
    /// when the solution carries no SIP term.
    pub fn distortion_at(&self, p: [f64; 2]) -> [f64; 2] {
        let (u, v) = (p[0] - self.crpix[0], p[1] - self.crpix[1]);
        [poly(&self.sip_a, u, v), poly(&self.sip_b, u, v)]
    }

    /// `pix2wcs`: the right ascension and the declination, in degrees, of a pixel. Anything
    /// beyond ninety degrees from the tangent point has no image.
    pub fn pixel_to_world(&self, p: [f64; 2]) -> Option<[f64; 2]> {
        let d = self.distortion_at(p);
        let u = (p[0] - self.crpix[0] + d[0]) * self.cd[0] + (p[1] - self.crpix[1] + d[1]) * self.cd[1];
        let v = (p[0] - self.crpix[0] + d[0]) * self.cd[2] + (p[1] - self.crpix[1] + d[1]) * self.cd[3];
        let (xi, eta) = (u.to_radians(), v.to_radians());
        let w = 1.0 / (1.0 + xi * xi + eta * eta).sqrt();
        let (x, y) = (xi * w, eta * w);
        let (sd0, cd0) = (self.crval[1].to_radians().sin(), self.crval[1].to_radians().cos());
        let dec = (y * cd0 + w * sd0).clamp(-1.0, 1.0).asin().to_degrees();
        let ra = self.crval[0] + x.atan2(-y * sd0 + w * cd0).to_degrees();
        Some([ra.rem_euclid(360.0), dec])
    }

    /// `wcs2pix`: the pixel a right ascension and a declination fall on, or nothing when they
    /// lie on the other half of the sky. The inverse of the distortion is iterated, as the SIP
    /// convention asks.
    pub fn world_to_pixel(&self, ra: f64, dec: f64) -> Option<[f64; 2]> {
        let dec0 = self.crval[1].to_radians();
        let dra = (ra - self.crval[0] + 180.0).rem_euclid(360.0) - 180.0;
        let (dra, d) = (dra.to_radians(), dec.to_radians());
        let (sd, cd) = (d.sin(), d.cos());
        let w = sd * dec0.sin() + cd * dec0.cos() * dra.cos();
        if w <= 0.0 {
            return None;
        }
        let (xi, eta) = ((cd * dra.sin() / w).to_degrees(), ((sd * dec0.cos() - cd * dec0.sin() * dra.cos()) / w).to_degrees());
        let mut uv = self.intermediate_to_offset([xi, eta]);
        for _ in 0..4 {
            let (u, v) = (uv[0], uv[1]);
            let (du, dv) = (poly(&self.sip_a, u, v), poly(&self.sip_b, u, v));
            uv = self
                .intermediate_to_offset([xi - self.offset_to_intermediate([du, dv])[0], eta - self.offset_to_intermediate([du, dv])[1]]);
        }
        Some([uv[0] + self.crpix[0], uv[1] + self.crpix[1]])
    }

    /// Degrees on the tangent plane to pixel offsets: the inverse of the matrix.
    fn intermediate_to_offset(&self, x: [f64; 2]) -> [f64; 2] {
        let det = self.cd[0] * self.cd[3] - self.cd[1] * self.cd[2];
        if det == 0.0 {
            return [f64::NAN, f64::NAN];
        }
        [(x[0] * self.cd[3] - x[1] * self.cd[1]) / det, (x[1] * self.cd[0] - x[0] * self.cd[2]) / det]
    }

    /// Pixel offsets to degrees on the tangent plane.
    fn offset_to_intermediate(&self, d: [f64; 2]) -> [f64; 2] {
        [d[0] * self.cd[0] + d[1] * self.cd[1], d[0] * self.cd[2] + d[1] * self.cd[3]]
    }
}

/// A right ascension in degrees as the engine writes it in the log of its catalogues, `HH MM SS.S`
/// (`world_cs_alpha_format_from_double` with the `%02d %02d %04.1lf` of the command).
pub fn format_ra(ra: f64) -> String {
    let h = ra.rem_euclid(360.0) / 15.0;
    let (hh, rest) = (h.floor(), (h - h.floor()) * 60.0);
    let (mm, ss) = (rest.floor(), (rest - rest.floor()) * 60.0);
    format!("{:02.0} {:02.0} {:04.1}", hh, mm, ss)
}

/// A declination in degrees as the engine writes it, `+DD MM SS.S`, the sign always given
/// (`world_cs_delta_format_from_double` with `%c%02d %02d %04.1lf`).
pub fn format_dec(dec: f64) -> String {
    let (sign, d) = if dec < 0.0 { ('-', -dec) } else { ('+', dec) };
    let (dd, rest) = (d.floor(), (d - d.floor()) * 60.0);
    let (mm, ss) = (rest.floor(), (rest - rest.floor()) * 60.0);
    format!("{}{:02.0} {:02.0} {:04.1}", sign, dd, mm, ss)
}

/// One SIP polynomial at `(u, v)`.
fn poly(terms: &[SipTerm], u: f64, v: f64) -> f64 {
    let mut sum = 0.0;
    for t in terms {
        sum += t.c * u.powi(t.i as i32) * v.powi(t.j as i32);
    }
    sum
}

/// The linear matrix of the solution. The `CD` keywords win when they are all there; otherwise a
/// `PC` matrix is scaled by `CDELT` (FITS 3.0, the form astropy writes by default and the engine's
/// wcslib accepts), and a header with neither is rebuilt from `CDELT` and the rotation `CROTA2`.
fn read_cd(meta: &Metadata) -> Option<[f64; 4]> {
    let cd: Vec<Option<f64>> =
        [["CD1_1", "CD1_2"], ["CD2_1", "CD2_2"]].iter().flat_map(|row| row.iter().map(|k| meta.get_f64(k))).collect();
    // An element of `CD` that is not written is zero, when another one is.
    if cd.iter().any(Option::is_some) {
        let v = |k: usize| cd[k].unwrap_or(0.0);
        let m = [v(0), v(1), v(2), v(3)];
        return (m[0] * m[3] - m[1] * m[2] != 0.0).then_some(m);
    }
    let (d1, d2) = (meta.get_f64("CDELT1"), meta.get_f64("CDELT2"));
    let has_pc = ["PC1_1", "PC1_2", "PC2_1", "PC2_2"].iter().any(|k| meta.get_f64(k).is_some());
    if has_pc || d1.is_some() || d2.is_some() {
        // A missing `PC` element is the corresponding element of the identity, a missing
        // `CDELT` is one.
        let pc = |k: &str, default: f64| meta.get_f64(k).unwrap_or(default);
        let d1 = d1.unwrap_or(1.0);
        let d2 = d2.unwrap_or(1.0);
        if has_pc {
            return Some([d1 * pc("PC1_1", 1.0), d1 * pc("PC1_2", 0.0), d2 * pc("PC2_1", 0.0), d2 * pc("PC2_2", 1.0)]);
        }
        let rot = meta.get_f64("CROTA2").or_else(|| meta.get_f64("CROTA1")).unwrap_or(0.0).to_radians();
        let (sin, cos) = rot.sin_cos();
        return Some([d1 * cos, -d2 * sin, d1 * sin, d2 * cos]);
    }
    None
}

/// Write `wcs` into `meta` in place of whatever solution the header had: the tangent point,
/// the reference pixel, the matrix and, when there is one, the SIP distortion with its orders.
pub fn write(meta: &mut Metadata, wcs: &Wcs) {
    let stale = |k: &str| {
        matches!(
            k,
            "CTYPE1"
                | "CTYPE2"
                | "CRVAL1"
                | "CRVAL2"
                | "CRPIX1"
                | "CRPIX2"
                | "CD1_1"
                | "CD1_2"
                | "CD2_1"
                | "CD2_2"
                | "PC1_1"
                | "PC1_2"
                | "PC2_1"
                | "PC2_2"
                | "CDELT1"
                | "CDELT2"
                | "CROTA1"
                | "CROTA2"
        ) || ["A_", "B_", "AP_", "BP_"].iter().any(|p| {
            k.strip_prefix(p).is_some_and(|r| r == "ORDER" || (!r.is_empty() && r.chars().all(|c| c.is_ascii_digit() || c == '_')))
        })
    };
    meta.cards.retain(|c| !stale(c.key.trim()));
    let sip = wcs.has_distortion();
    let suffix = if sip { "-SIP" } else { "" };
    meta.set("CTYPE1", crate::CardValue::Str(format!("RA---TAN{suffix}")), "TAN (gnomonic) projection");
    meta.set("CTYPE2", crate::CardValue::Str(format!("DEC--TAN{suffix}")), "TAN (gnomonic) projection");
    let real = |meta: &mut Metadata, k: &str, v: f64| meta.set(k, crate::CardValue::Real(v), "");
    real(meta, "CRVAL1", wcs.crval[0]);
    real(meta, "CRVAL2", wcs.crval[1]);
    real(meta, "CRPIX1", wcs.crpix[0]);
    real(meta, "CRPIX2", wcs.crpix[1]);
    for (k, v) in ["CD1_1", "CD1_2", "CD2_1", "CD2_2"].into_iter().zip(wcs.cd) {
        real(meta, k, v);
    }
    for (name, terms) in [("A", &wcs.sip_a), ("B", &wcs.sip_b), ("AP", &wcs.sip_ap), ("BP", &wcs.sip_bp)] {
        if terms.is_empty() {
            continue;
        }
        let order = terms.iter().map(|t| t.i + t.j).max().unwrap_or(0);
        meta.set(&format!("{name}_ORDER"), crate::CardValue::Int(i64::from(order)), "");
        for t in terms {
            real(meta, &format!("{name}_{}_{}", t.i, t.j), t.c);
        }
    }
}

/// The solution of an image whose pixels were moved: a pixel at `p` (one based) is now at
/// `m p + t`, with `m` = `[m11, m12, m21, m22]` (a crop, a flip, a quarter or any turn). The
/// reference pixel moves with the pixels, the matrix becomes `CD m^-1`, and the four SIP
/// polynomials are rewritten in the new axes (`A'(u) = m A(m^-1 u)`), so every pixel keeps its
/// place on the sky. Nothing happens when the image carries no solution.
pub fn remap_pixels(meta: &mut Metadata, m: [f64; 4], t: [f64; 2]) {
    let Some(wcs) = Wcs::from_meta(meta) else { return };
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() < 1e-12 {
        return;
    }
    let inv = [m[3] / det, -m[1] / det, -m[2] / det, m[0] / det];
    let crpix = [m[0] * wcs.crpix[0] + m[1] * wcs.crpix[1] + t[0], m[2] * wcs.crpix[0] + m[3] * wcs.crpix[1] + t[1]];
    let c = wcs.cd;
    let cd = [c[0] * inv[0] + c[1] * inv[2], c[0] * inv[1] + c[1] * inv[3], c[2] * inv[0] + c[3] * inv[2], c[2] * inv[1] + c[3] * inv[3]];
    let real = |meta: &mut Metadata, key: &str, v: f64| {
        let comment = meta.card(key).map(|c| c.comment.clone()).unwrap_or_default();
        meta.set(key, crate::CardValue::Real(v), &comment);
    };
    real(meta, "CRPIX1", crpix[0]);
    real(meta, "CRPIX2", crpix[1]);
    for (k, v) in ["CD1_1", "CD1_2", "CD2_1", "CD2_2"].into_iter().zip(cd) {
        real(meta, k, v);
    }
    // The matrix is written as CD: a PC or CROTA left beside it would tell another reader a
    // different story.
    for k in ["PC1_1", "PC1_2", "PC2_1", "PC2_2", "CROTA1", "CROTA2"] {
        meta.remove(k);
    }
    for (x, y) in [("A", "B"), ("AP", "BP")] {
        let (px, py) = (sip_cards(meta, x), sip_cards(meta, y));
        if px.is_empty() && py.is_empty() {
            continue;
        }
        let (sx, sy) = (substitute(&px, inv), substitute(&py, inv));
        let mut keys: Vec<(u32, u32)> = px.iter().chain(&py).map(|&(i, j, _)| (i, j)).collect();
        keys.extend(sx.keys().chain(sy.keys()).copied());
        keys.sort_unstable();
        keys.dedup();
        let at = |map: &std::collections::BTreeMap<(u32, u32), f64>, k: &(u32, u32)| map.get(k).copied().unwrap_or(0.0);
        for k in &keys {
            let (a, b) = (at(&sx, k), at(&sy, k));
            if !px.is_empty() {
                real(meta, &format!("{x}_{}_{}", k.0, k.1), m[0] * a + m[1] * b);
            }
            if !py.is_empty() {
                real(meta, &format!("{y}_{}_{}", k.0, k.1), m[2] * a + m[3] * b);
            }
        }
    }
}

/// Every coefficient `prefix_i_j` of the header, the constant one included.
fn sip_cards(meta: &Metadata, prefix: &str) -> Vec<(u32, u32, f64)> {
    let mut out = Vec::new();
    for card in &meta.cards {
        let Some(rest) = card.key.trim().strip_prefix(prefix).and_then(|r| r.strip_prefix('_')) else { continue };
        let mut parts = rest.split('_');
        if let (Some(i), Some(j), None) = (parts.next(), parts.next(), parts.next())
            && let (Ok(i), Ok(j), Some(c)) = (i.parse::<u32>(), j.parse::<u32>(), card.value.as_f64())
        {
            out.push((i, j, c));
        }
    }
    out
}

/// The polynomial `sum c u^i v^j` with `u = n11 u' + n12 v'` and `v = n21 u' + n22 v'`
/// expanded in `u'` and `v'`.
fn substitute(terms: &[(u32, u32, f64)], n: [f64; 4]) -> std::collections::BTreeMap<(u32, u32), f64> {
    // The binomial expansion of `(a u' + b v')^k`: the coefficient of `u'^r v'^(k-r)`.
    fn power(a: f64, b: f64, k: u32) -> Vec<f64> {
        let mut out = vec![1.0];
        for _ in 0..k {
            let mut next = vec![0.0; out.len() + 1];
            for (r, c) in out.iter().enumerate() {
                next[r + 1] += c * a;
                next[r] += c * b;
            }
            out = next;
        }
        out
    }
    let mut out = std::collections::BTreeMap::new();
    for &(i, j, c) in terms {
        let (pu, pv) = (power(n[0], n[1], i), power(n[2], n[3], j));
        for (r, cu) in pu.iter().enumerate() {
            for (s, cv) in pv.iter().enumerate() {
                let (p, q) = ((r + s) as u32, i + j - (r + s) as u32);
                *out.entry((p, q)).or_insert(0.0) += c * cu * cv;
            }
        }
    }
    out
}

/// The SIP terms of one family: `A` and `B` for the forward distortion, `AP` and `BP` for the
/// backward one. The keywords are read from the cards, not by name, because their number is
/// only known from the header itself.
fn read_sip(meta: &Metadata, family: char) -> Vec<SipTerm> {
    let (prefix, other) = match family {
        'A' => ("A_", "AP_"),
        'B' => ("B_", "BP_"),
        '\u{1}' => ("AP_", "A_"),
        '\u{2}' => ("BP_", "B_"),
        _ => return Vec::new(),
    };
    let mut terms = Vec::new();
    for card in &meta.cards {
        let key = card.key.trim();
        let rest = match key.strip_prefix(prefix) {
            Some(r) => r,
            None => continue,
        };
        // `A_1_0` is a term of the family, `AP_1_0` is one of the other: the prefix alone is
        // not enough to tell them apart.
        if (family == 'A' || family == 'B') && key.starts_with(other) {
            continue;
        }
        let mut parts = rest.split('_');
        let (i, j) = match (parts.next(), parts.next(), parts.next()) {
            (Some(i), Some(j), None) => (i.parse::<u32>().ok(), j.parse::<u32>().ok()),
            _ => (None, None),
        };
        if let (Some(i), Some(j), Some(c)) = (i, j, card.value.as_f64())
            && i + j > 0
        {
            terms.push(SipTerm { i, j, c });
        }
    }
    terms
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CardValue;

    /// A solution with no distortion: the tangent point at the centre of a 200 x 200 frame, one
    /// arc second per pixel and no rotation.
    fn plain() -> Wcs {
        Wcs {
            crval: [10.0, 20.0],
            crpix: [100.0, 100.0],
            cd: [-1.0 / 3600.0, 0.0, 0.0, 1.0 / 3600.0],
            sip_a: Vec::new(),
            sip_b: Vec::new(),
            sip_ap: Vec::new(),
            sip_bp: Vec::new(),
        }
    }

    #[test]
    fn a_missing_element_of_the_matrix_is_zero() {
        let mut meta = Metadata::default();
        for (k, v) in [("CRVAL1", 83.0), ("CRVAL2", 22.0), ("CRPIX1", 10.0), ("CRPIX2", 20.0), ("CD1_1", -3e-4), ("CD2_2", 3e-4)] {
            meta.set(k, crate::CardValue::Real(v), "");
        }
        assert_eq!(Wcs::from_meta(&meta).map(|w| w.cd), Some([-3e-4, 0.0, 0.0, 3e-4]));
        meta.remove("CD2_2");
        assert!(Wcs::from_meta(&meta).is_none(), "a matrix without an inverse is no solution");
    }

    #[test]
    fn a_cdelt_and_crota2_header_gives_the_same_matrix() {
        // The form astropy writes for `WCS(naxis=2)` without an explicit `CD`.
        let mut m = Metadata::default();
        for (k, v) in [("CDELT1", -0.001), ("CDELT2", 0.001), ("CRVAL1", 150.0), ("CRVAL2", 2.0), ("CRPIX1", 100.0), ("CRPIX2", 100.0)] {
            m.set(k, CardValue::Real(v), "");
        }
        let w = Wcs::from_meta(&m).expect("a solution from CDELT");
        assert!((w.cd[0] + 0.001).abs() < 1e-12 && w.cd[1].abs() < 1e-12 && w.cd[2].abs() < 1e-12);
        assert!((w.cd[3] - 0.001).abs() < 1e-12);
        let p = w.world_to_pixel(150.0, 2.0).expect("the tangent point");
        assert!((p[0] - 100.0).abs() < 1e-6 && (p[1] - 100.0).abs() < 1e-6, "{p:?}");
        // A rotation of ninety degrees swaps the axes.
        m.set("CROTA2", CardValue::Real(90.0), "");
        let r = Wcs::from_meta(&m).expect("a rotated solution");
        assert!((r.cd[0]).abs() < 1e-12 && (r.cd[1] + 0.001).abs() < 1e-12);
        assert!((r.cd[2] + 0.001).abs() < 1e-12 && r.cd[3].abs() < 1e-12);
    }

    #[test]
    fn a_pc_matrix_is_scaled_by_cdelt() {
        // astropy writes `PC` with `CDELT=1` for a `WCS` built from a `cd` array, and `PC` with the
        // real step otherwise: both must give the same pixels as the equivalent `CD` matrix.
        let mut m = Metadata::default();
        for (k, v) in [
            ("CRVAL1", 150.0),
            ("CRVAL2", 2.0),
            ("CRPIX1", 100.0),
            ("CRPIX2", 100.0),
            ("PC1_1", -1.0),
            ("PC2_2", 1.0),
            ("CDELT1", 0.001),
            ("CDELT2", 0.001),
        ] {
            m.set(k, CardValue::Real(v), "");
        }
        let w = Wcs::from_meta(&m).expect("a solution from PC");
        assert!((w.cd[0] + 0.001).abs() < 1e-12 && (w.cd[3] - 0.001).abs() < 1e-12);
        // FITS pixel coordinates are one based: the centre of the (50, 100) pixel of an
        // astropy array is (51, 101) here.
        let p = w.world_to_pixel(150.04903, 2.000999).expect("a pixel");
        assert!((p[0] - 51.0).abs() < 0.05 && (p[1] - 101.0).abs() < 0.05, "{p:?}");
    }

    /// Moving the pixels (a flip, a quarter turn, any turn, a shift) moves the solution with
    /// them: every pixel keeps its place on the sky, distortion included, both ways.
    #[test]
    fn a_moved_frame_keeps_its_sky() {
        let mut base = Metadata::default();
        for (k, v) in [
            ("CRVAL1", 85.386),
            ("CRVAL2", -2.16),
            ("CRPIX1", 1385.8),
            ("CRPIX2", 814.7),
            ("CD1_1", -2.557e-5),
            ("CD1_2", -7.6736e-4),
            ("CD2_1", -7.6683e-4),
            ("CD2_2", 2.668e-5),
            ("A_2_0", -4.9e-7),
            ("A_1_1", 8.2e-7),
            ("A_0_2", -6.7e-8),
            ("B_2_0", 2.3e-7),
            ("B_1_1", -4.9e-7),
            ("B_0_2", 1.25e-7),
            ("AP_2_0", 4.9e-7),
            ("AP_1_1", -8.2e-7),
            ("AP_0_2", 6.6e-8),
            ("BP_2_0", -2.3e-7),
            ("BP_1_1", 4.9e-7),
            ("BP_0_2", -1.25e-7),
        ] {
            base.set(k, CardValue::Real(v), "");
        }
        base.set("A_ORDER", CardValue::Int(2), "");
        base.set("B_ORDER", CardValue::Int(2), "");
        let (w, h) = (2065.0, 1377.0);
        let (c, s) = (0.3f64.cos(), 0.3f64.sin());
        let moves: [([f64; 4], [f64; 2]); 7] = [
            ([1.0, 0.0, 0.0, 1.0], [-310.0, -51.0]),
            ([-1.0, 0.0, 0.0, 1.0], [w + 1.0, 0.0]),
            ([1.0, 0.0, 0.0, -1.0], [0.0, h + 1.0]),
            ([-1.0, 0.0, 0.0, -1.0], [w + 1.0, h + 1.0]),
            ([0.0, -1.0, 1.0, 0.0], [h + 1.0, 0.0]),
            ([0.0, 1.0, -1.0, 0.0], [0.0, w + 1.0]),
            ([c, -s, s, c], [40.0, -25.0]),
        ];
        let before = Wcs::from_meta(&base).expect("the solution");
        for (m, t) in moves {
            let mut meta = base.clone();
            remap_pixels(&mut meta, m, t);
            let after = Wcs::from_meta(&meta).expect("the moved solution");
            for p in [[1.0, 1.0], [w, 1.0], [1.0, h], [w, h], [700.0, 900.0], [1385.8, 814.7]] {
                let q = [m[0] * p[0] + m[1] * p[1] + t[0], m[2] * p[0] + m[3] * p[1] + t[1]];
                let (a, b) = (before.pixel_to_world(p).unwrap(), after.pixel_to_world(q).unwrap());
                let arcsec = ((a[0] - b[0]) * a[1].to_radians().cos()).hypot(a[1] - b[1]) * 3600.0;
                assert!(arcsec < 1e-3, "{m:?} {p:?}: {arcsec} arcsec");
                let back = after.world_to_pixel(a[0], a[1]).unwrap();
                assert!((back[0] - q[0]).hypot(back[1] - q[1]) < 1e-3, "{m:?} {p:?}: {back:?} vs {q:?}");
            }
        }
    }

    #[test]
    fn the_centre_of_the_frame_is_the_tangent_point() {
        let w = plain();
        let (ra, dec) = {
            let v = w.pixel_to_world([100.0, 100.0]).expect("the centre");
            (v[0], v[1])
        };
        assert!((ra - 10.0).abs() < 1e-9, "{ra}");
        assert!((dec - 20.0).abs() < 1e-9, "{dec}");
        let p = w.world_to_pixel(10.0, 20.0).expect("the pixel");
        assert!((p[0] - 100.0).abs() < 1e-6 && (p[1] - 100.0).abs() < 1e-6, "{p:?}");
    }

    #[test]
    fn the_projection_round_trips() {
        let w = plain();
        for p in [[1.0, 1.0], [200.0, 200.0], [37.0, 151.0], [100.0, 42.0]] {
            let sky = w.pixel_to_world(p).expect("the sky");
            let back = w.world_to_pixel(sky[0], sky[1]).expect("the pixel");
            assert!((back[0] - p[0]).abs() < 1e-6 && (back[1] - p[1]).abs() < 1e-6, "{p:?} {back:?}");
        }
        // A minute of right ascension is sixty pixels of true angle, but at twenty degrees of
        // declination it only spans sixty times its cosine: the scale of the solution is a
        // scale of angles, not one of right ascension.
        let p = w.world_to_pixel(10.0 + 1.0 / 60.0, 20.0).expect("the pixel");
        assert!((p[0] - (100.0 - 60.0 * 20f64.to_radians().cos())).abs() < 1e-4, "{p:?}");
    }

    #[test]
    fn right_ascension_wraps_across_zero_during_the_inverse_projection() {
        let mut w = plain();
        w.crval[0] = 359.99;
        for pixel in [[1.0, 1.0], [100.0, 100.0], [200.0, 200.0]] {
            let sky = w.pixel_to_world(pixel).expect("the sky coordinate");
            let back = w.world_to_pixel(sky[0], sky[1]).expect("the sky wraps back onto the image");
            assert!((back[0] - pixel[0]).abs() < 1e-6 && (back[1] - pixel[1]).abs() < 1e-6, "{pixel:?} -> {sky:?} -> {back:?}");
        }
    }

    #[test]
    fn the_scale_and_the_angle_of_a_solution() {
        let w = plain();
        let s = w.pixel_scale();
        assert!((s[0] - 1.0).abs() < 1e-9 && (s[1] - 1.0).abs() < 1e-9, "{s:?}");
        let (angle, flip) = w.rotation();
        assert!(angle.abs() < 1e-9, "{angle}");
        // Right ascension grows to the left of a frame that has north up: the determinant of
        // the matrix is negative, as it is for every frame of the sky held this way round.
        assert!(flip);
        let fov = w.field_of_view(200, 200);
        assert!((fov[0] - 200.0 / 3600.0).abs() < 1e-9, "{fov:?}");
    }

    #[test]
    fn the_distortion_of_the_solution() {
        let mut w = plain();
        assert!(!w.has_distortion());
        assert_eq!(w.distortion_at([50.0, 50.0]), [0.0, 0.0]);
        w.sip_a = vec![SipTerm { i: 2, j: 0, c: 1e-5 }, SipTerm { i: 0, j: 1, c: 0.5 }];
        assert!(w.has_distortion());
        assert_eq!(w.a_order(), 2);
        // 1e-5 * (-50)^2 + 0.5 * (-50) = -24.975
        let d = w.distortion_at([50.0, 50.0]);
        assert!((d[0] + 24.975).abs() < 1e-9, "{d:?}");
    }

    #[test]
    fn the_coordinates_as_plan_writes_them() {
        assert_eq!(format_ra(0.0), "00 00 00.0");
        assert_eq!(format_ra(33.4275), "02 13 42.6");
        assert_eq!(format_ra(359.999), "23 59 59.8");
        assert_eq!(format_dec(0.0), "+00 00 00.0");
        assert_eq!(format_dec(-4.01), "-04 00 36.0");
        assert_eq!(format_dec(-0.5), "-00 30 00.0");
    }

    #[test]
    fn the_solution_of_the_keywords_of_an_image() {
        let mut meta = Metadata::default();
        assert!(Wcs::from_meta(&meta).is_none());
        meta.set("CRVAL1", CardValue::Real(10.0), "ra");
        meta.set("CRVAL2", CardValue::Real(20.0), "dec");
        meta.set("CRPIX1", CardValue::Real(100.0), "x");
        meta.set("CRPIX2", CardValue::Real(100.0), "y");
        meta.set("CD1_1", CardValue::Real(-1.0 / 3600.0), "cd");
        meta.set("CD1_2", CardValue::Real(0.0), "cd");
        meta.set("CD2_1", CardValue::Real(0.0), "cd");
        meta.set("CD2_2", CardValue::Real(1.0 / 3600.0), "cd");
        meta.set("A_ORDER", CardValue::Int(2), "sip");
        meta.set("A_2_0", CardValue::Real(1e-5), "sip");
        meta.set("A_0_2", CardValue::Real(2e-5), "sip");
        meta.set("AP_1_1", CardValue::Real(3e-5), "sip");
        let w = Wcs::from_meta(&meta).expect("the solution");
        assert_eq!(w.crval, [10.0, 20.0]);
        assert_eq!(w.cd, [-1.0 / 3600.0, 0.0, 0.0, 1.0 / 3600.0]);
        // The two forward terms are read, the backward one is kept apart from them.
        assert_eq!(w.sip_a.len(), 2, "{:?}", w.sip_a);
        assert!(w.sip_b.is_empty());
        assert_eq!(w.sip_ap, vec![SipTerm { i: 1, j: 1, c: 3e-5 }]);
        assert_eq!(w.a_order(), 2);
    }
}
