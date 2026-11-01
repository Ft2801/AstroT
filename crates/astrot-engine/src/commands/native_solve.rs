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

//! The native plate solver (`platesolve -solver=native`): the stars of the frame are matched
//! with the stars of a catalogue projected on the tangent plane of the hinted centre, with the
//! star matcher of the registration, and the matched pairs give the linear solution (`CRVAL`,
//! `CRPIX`, `CD`) by least squares.

use astrot_core::wcs::Wcs;
use astrot_core::{Error, Result};
use serde_json::{Value, json};

use crate::{Engine, Outcome};
use astrot_register::PsfStar;
use astrot_register::atpmatch::{MatchOutcome, Transformation, star_match_and_checks};

/// A pixel of the frame and the tangent plane position (east, north) of the star it matched.
type Pair = ((f64, f64), (f64, f64));

/// A synthetic field: the true solution, the stars of the frame and the catalogue.
#[cfg(test)]
type TestField = (Wcs, Vec<(f64, f64)>, Vec<(f64, f64, f64)>);

/// The solution and what it rests on.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Solution {
    pub wcs: Wcs,
    pub matched: usize,
    /// Root mean square of the residuals of the pairs, in arc seconds.
    pub rms_arcsec: f64,
    /// `true` when the frame is mirrored with respect to the sky.
    pub mirrored: bool,
}

fn psf(x: f64, y: f64, mag: f64) -> PsfStar {
    PsfStar {
        profile: astrot_register::psf::Profile::Gaussian,
        b: 0.0,
        a: 1.0,
        x0: x,
        y0: y,
        beta: 0.0,
        sx: 1.0,
        sy: 1.0,
        fwhmx: 3.0,
        fwhmy: 3.0,
        angle: 0.0,
        mag,
        rmse: 0.0,
        xpos: x,
        ypos: y,
        layer: 0,
        sat: 0.0,
        r: 0,
        has_saturated: false,
        fwhmx_arcsec: 0.0,
        fwhmy_arcsec: 0.0,
        ra: 0.0,
        dec: 0.0,
    }
}

/// The gnomonic projection of a sky position on the tangent plane of `(ra0, dec0)`: east and
/// north, in degrees.
pub(crate) fn tangent(ra0: f64, dec0: f64, ra: f64, dec: f64) -> Option<(f64, f64)> {
    let (a0, d0, a, d) = (ra0.to_radians(), dec0.to_radians(), ra.to_radians(), dec.to_radians());
    let cosc = d0.sin() * d.sin() + d0.cos() * d.cos() * (a - a0).cos();
    if cosc <= 1e-6 {
        return None;
    }
    let xi = d.cos() * (a - a0).sin() / cosc;
    let eta = (d0.cos() * d.sin() - d0.sin() * d.cos() * (a - a0).cos()) / cosc;
    Some((xi.to_degrees(), eta.to_degrees()))
}

/// Least squares of `v = c0 + c1 x + c2 y` over the points.
#[allow(clippy::needless_range_loop)]
fn fit_plane(pts: &[(f64, f64, f64)]) -> Option<[f64; 3]> {
    let mut m = [[0.0f64; 4]; 3];
    for &(x, y, v) in pts {
        let row = [1.0, x, y];
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += row[i] * row[j];
            }
            m[i][3] += row[i] * v;
        }
    }
    for c in 0..3 {
        let p = (c..3).max_by(|a, b| m[*a][c].abs().total_cmp(&m[*b][c].abs()))?;
        if m[p][c].abs() < 1e-12 {
            return None;
        }
        m.swap(c, p);
        for r in 0..3 {
            if r != c {
                let k = m[r][c] / m[c][c];
                for j in c..4 {
                    m[r][j] -= k * m[c][j];
                }
            }
        }
    }
    Some([m[0][3] / m[0][0], m[1][3] / m[1][1], m[2][3] / m[2][2]])
}

fn apply(h: &[f64; 9], x: f64, y: f64) -> (f64, f64) {
    let w = h[6] * x + h[7] * y + h[8];
    ((h[0] * x + h[1] * y + h[2]) / w, (h[3] * x + h[4] * y + h[5]) / w)
}

/// Solve a frame of `width` x `height` pixels from its stars (FITS pixel positions, brightest
/// first) and the catalogue stars `(ra, dec, mag)` of the field, around the hinted centre and
/// with the pixel scale in arc seconds.
pub(crate) fn solve(
    stars: &[(f64, f64)],
    catalogue: &[(f64, f64, f64)],
    centre: (f64, f64),
    scale_arcsec: f64,
    width: usize,
    height: usize,
) -> Result<Solution, String> {
    if stars.len() < 6 {
        return Err(format!("only {} stars were found in the frame, at least 6 are needed", stars.len()));
    }
    if scale_arcsec <= 0.0 {
        return Err("the native solver needs the pixel scale of the frame".into());
    }
    let sd = scale_arcsec / 3600.0;
    let (cx, cy) = (width as f64 * 0.5 + 0.5, height as f64 * 0.5 + 0.5);
    let sky: Vec<(f64, f64, f64, f64)> =
        catalogue.iter().filter_map(|&(ra, dec, mag)| tangent(centre.0, centre.1, ra, dec).map(|(xi, eta)| (xi, eta, mag, 0.0))).collect();
    if sky.len() < 6 {
        return Err(format!("the catalogue gave {} stars for the field, at least 6 are needed", sky.len()));
    }
    let image: Vec<PsfStar> = stars.iter().take(150).enumerate().map(|(i, s)| psf(s.0, s.1, i as f64)).collect();
    let mut best: Option<(Solution, usize)> = None;
    for mirrored in [false, true] {
        let sign = if mirrored { 1.0 } else { -1.0 };
        let reference: Vec<PsfStar> = {
            // The stars of the frame, with a margin for the error of the hint: the matcher is
            // given the part of the sky the frame can cover, not the whole cone.
            let (mx, my) = (width as f64 * 0.25, height as f64 * 0.25);
            let mut v: Vec<(f64, f64, f64)> = sky
                .iter()
                .map(|s| (cx + sign * s.0 / sd, cy + s.1 / sd, s.2))
                .filter(|q| q.0 > -mx && q.0 < width as f64 + mx && q.1 > -my && q.1 < height as f64 + my)
                .collect();
            v.sort_by(|a, b| a.2.total_cmp(&b.2));
            v.iter().take(250).enumerate().map(|(i, q)| psf(q.0, q.1, i as f64)).collect()
        };
        let MatchOutcome::Matched { h, .. } = star_match_and_checks(&reference, &image, Transformation::Similarity, 6, 0) else {
            continue;
        };
        // The matrix goes one way or the other: the direction that lands the stars on the
        // projected catalogue is the one that holds.
        let inv = astrot_cv::linalg::solve3x3(&[1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], &h.h);
        for m in [h.h, inv] {
            let pairs: Vec<Pair> = stars
                .iter()
                .filter_map(|&(x, y)| {
                    let (qx, qy) = apply(&m, x, y);
                    let near = sky
                        .iter()
                        .map(|s| (s, (cx + sign * s.0 / sd - qx).hypot(cy + s.1 / sd - qy)))
                        .min_by(|a, b| a.1.total_cmp(&b.1))?;
                    (near.1 < 4.0).then_some(((x, y), (near.0.0, near.0.1)))
                })
                .collect();
            if pairs.len() < 6 {
                continue;
            }
            if let Some(sol) = refine(&pairs, centre, width, height) {
                let better = best.as_ref().is_none_or(|(_, n)| pairs.len() > *n);
                if better {
                    best = Some((Solution { mirrored, ..sol }, pairs.len()));
                }
            }
        }
    }
    best.map(|(s, _)| s).ok_or_else(|| "the stars of the frame do not match the stars of the catalogue".to_string())
}

/// The linear solution of the pairs `(pixel, (xi, eta))`, with one pass that drops the pairs far
/// from the fit.
fn refine(pairs: &[Pair], centre: (f64, f64), width: usize, height: usize) -> Option<Solution> {
    let mut kept: Vec<Pair> = pairs.to_vec();
    let mut fit = None;
    for _ in 0..3 {
        let px: Vec<(f64, f64, f64)> = kept.iter().map(|p| (p.0.0, p.0.1, p.1.0)).collect();
        let py: Vec<(f64, f64, f64)> = kept.iter().map(|p| (p.0.0, p.0.1, p.1.1)).collect();
        let (a, b) = (fit_plane(&px)?, fit_plane(&py)?);
        let resid: Vec<f64> = kept
            .iter()
            .map(|p| ((a[0] + a[1] * p.0.0 + a[2] * p.0.1 - p.1.0).hypot(b[0] + b[1] * p.0.0 + b[2] * p.0.1 - p.1.1)) * 3600.0)
            .collect();
        let rms = (resid.iter().map(|r| r * r).sum::<f64>() / resid.len() as f64).sqrt();
        fit = Some((a, b, rms, kept.len()));
        let limit = (rms * 2.5).max(0.3);
        let next: Vec<_> = kept.iter().zip(&resid).filter(|(_, r)| **r <= limit).map(|(p, _)| *p).collect();
        if next.len() == kept.len() || next.len() < 6 {
            break;
        }
        kept = next;
    }
    let (a, b, rms, n) = fit?;
    // The matrix of degrees per pixel and the pixel where the tangent point falls.
    let (m00, m01, m10, m11) = (a[1], a[2], b[1], b[2]);
    let det = m00 * m11 - m01 * m10;
    if det.abs() < 1e-18 {
        return None;
    }
    let x0 = -(m11 * a[0] - m01 * b[0]) / det;
    let y0 = -(-m10 * a[0] + m00 * b[0]) / det;
    let _ = (width, height);
    Some(Solution {
        wcs: Wcs {
            crval: [centre.0, centre.1],
            crpix: [x0, y0],
            cd: [m00, m01, m10, m11],
            sip_a: vec![],
            sip_b: vec![],
            sip_ap: vec![],
            sip_bp: vec![],
        },
        matched: n,
        rms_arcsec: rms,
        mirrored: false,
    })
}

/// The solution in the header, the way the other solver writes it.
fn store(img: &mut astrot_core::Image, wcs: &Wcs) {
    use astrot_core::CardValue::Real;
    img.meta.set("RA", Real(wcs.crval[0]), "Right ascension of the centre (deg)");
    img.meta.set("DEC", Real(wcs.crval[1]), "Declination of the centre (deg)");
    img.meta.set("CRVAL1", Real(wcs.crval[0]), "Right ascension of the reference pixel");
    img.meta.set("CRVAL2", Real(wcs.crval[1]), "Declination of the reference pixel");
    img.meta.set("CRPIX1", Real(wcs.crpix[0]), "Reference pixel axis 1");
    img.meta.set("CRPIX2", Real(wcs.crpix[1]), "Reference pixel axis 2");
    img.meta.set("CD1_1", Real(wcs.cd[0]), "PC matrix 1_1");
    img.meta.set("CD1_2", Real(wcs.cd[1]), "PC matrix 1_2");
    img.meta.set("CD2_1", Real(wcs.cd[2]), "PC matrix 2_1");
    img.meta.set("CD2_2", Real(wcs.cd[3]), "PC matrix 2_2");
    img.meta.push_history(format!("Plate solve (native): RA {} deg, Dec {} deg", wcs.crval[0], wcs.crval[1]));
}

/// `platesolve -solver=native`: the frame is solved on the stars of the Gaia catalogue around the
/// hinted centre, with the scale given or read from the header.
pub(crate) fn exec(e: &mut Engine, p: &Value) -> Result<Outcome> {
    e.require_online("platesolve")?;
    let num = |k: &str| p.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let (w, h) = {
        let img = e.image()?;
        (img.width(), img.height())
    };
    let (mut ra, mut dec, mut scale) = (num("ra"), num("dec"), num("pixelscale"));
    {
        let img = e.image()?;
        if let Some(wcs) = Wcs::from_meta(&img.meta) {
            if ra == 0.0 && dec == 0.0 {
                (ra, dec) = (wcs.crval[0], wcs.crval[1]);
            }
            if scale <= 0.0 {
                scale = wcs.pixel_scale()[0];
            }
        }
        if ra == 0.0 && dec == 0.0 {
            ra = img.meta.get_f64("RA").unwrap_or(0.0);
            dec = img.meta.get_f64("DEC").unwrap_or(0.0);
        }
        if scale <= 0.0
            && let (Some(px), Some(focal)) = (img.meta.get_f64("XPIXSZ"), img.meta.get_f64("FOCALLEN"))
            && px > 0.0
            && focal > 0.0
        {
            scale = 206.265 * px / focal;
        }
    }
    if ra == 0.0 && dec == 0.0 {
        return Err(Error::param(
            "platesolve",
            "The native solver needs the centre of the field: enter RA and Dec, or search the object with Simbad.",
        ));
    }
    if scale <= 0.0 {
        return Err(Error::param(
            "platesolve",
            "The native solver needs the pixel scale: enter the focal length and the pixel size, then Calculate.",
        ));
    }
    let mut messages = vec![format!("Starting the native solver. Centre: {ra:.4}, {dec:.4} Scale: {scale:.3} arcsec/px")];
    let found = {
        let img = e.image()?;
        let layer = usize::from(img.channels() > 1);
        super::stars::detect_frame_sigma(e, img, layer, 1000, None, None)?
    };
    messages.extend(found.messages.iter().cloned());
    let mut stars: Vec<(f64, f64, f64)> = found.stars.iter().map(|s| (s.xpos + 0.5, h as f64 - s.ypos + 0.5, s.mag)).collect();
    stars.sort_by(|a, b| a.2.total_cmp(&b.2));
    let pixels: Vec<(f64, f64)> = stars.iter().map(|s| (s.0, s.1)).collect();
    let radius = (w as f64).hypot(h as f64) * scale / 3600.0 / 2.0 * 1.3;
    let table = astrot_net::table("gaia").ok_or_else(|| Error::param("platesolve", "the Gaia table is not known"))?;
    let rows = astrot_net::cone_search(table, ra, dec, radius, Some(15.5), 4000)
        .map_err(|err| Error::param("platesolve", format!("the catalogue query failed: {err}")))?;
    let catalogue: Vec<(f64, f64, f64)> = rows.iter().filter_map(|r| r.mag.map(|m| (r.ra, r.dec, m))).collect();
    messages.push(format!("{} catalogue stars in a cone of {radius:.3} deg, {} stars in the frame", catalogue.len(), pixels.len()));
    let sol = solve(&pixels, &catalogue, (ra, dec), scale, w, h).map_err(|err| Error::param("platesolve", err))?;
    messages.push(format!(
        "Plate solved: RA {:.5} deg, Dec {:.5} deg, {} stars matched, rms {:.2} arcsec{}",
        sol.wcs.crval[0],
        sol.wcs.crval[1],
        sol.matched,
        sol.rms_arcsec,
        if sol.mirrored { ", mirrored frame" } else { "" }
    ));
    store(e.image_mut()?, &sol.wcs);
    Ok(Outcome {
        messages,
        data: Some(json!({
            "ra": sol.wcs.crval[0], "dec": sol.wcs.crval[1], "crpix1": sol.wcs.crpix[0], "crpix2": sol.wcs.crpix[1],
            "cd1_1": sol.wcs.cd[0], "cd1_2": sol.wcs.cd[1], "cd2_1": sol.wcs.cd[2], "cd2_2": sol.wcs.cd[3],
        })),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lcg(state: &mut u64) -> f64 {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((*state >> 33) as f64) / ((1u64 << 31) as f64)
    }

    /// A frame of 1200 x 900 pixels at 1.6 arc seconds per pixel, turned by 23 degrees, over a
    /// field of catalogue stars; the hint is off by a few arc minutes.
    fn field(mirror: bool) -> TestField {
        let rot = 23.0f64.to_radians();
        let s = 1.6 / 3600.0;
        let sign = if mirror { -1.0 } else { 1.0 };
        let truth = Wcs {
            crval: [150.1, 2.2],
            crpix: [600.5, 450.5],
            cd: [-s * rot.cos() * sign, s * rot.sin(), s * rot.sin() * sign, s * rot.cos()],
            sip_a: vec![],
            sip_b: vec![],
            sip_ap: vec![],
            sip_bp: vec![],
        };
        let mut state = 42u64;
        let mut catalogue = Vec::new();
        for _ in 0..900 {
            let ra = 150.1 + (lcg(&mut state) - 0.5) * 1.6;
            let dec = 2.2 + (lcg(&mut state) - 0.5) * 1.2;
            catalogue.push((ra, dec, 8.0 + lcg(&mut state) * 8.0));
        }
        let mut stars: Vec<(f64, f64, f64)> = Vec::new();
        for &(ra, dec, mag) in &catalogue {
            if let Some([x, y]) = truth.world_to_pixel(ra, dec)
                && x > 5.0
                && x < 1195.0
                && y > 5.0
                && y < 895.0
                && mag < 14.5
            {
                stars.push((x + (lcg(&mut state) - 0.5) * 0.4, y + (lcg(&mut state) - 0.5) * 0.4, mag));
            }
        }
        for _ in 0..8 {
            stars.push((lcg(&mut state) * 1200.0, lcg(&mut state) * 900.0, 12.0));
        }
        stars.sort_by(|a, b| a.2.total_cmp(&b.2));
        (truth, stars.iter().map(|s| (s.0, s.1)).collect(), catalogue)
    }

    #[test]
    fn a_turned_frame_is_solved_from_a_catalogue_and_a_hint_a_few_arcminutes_off() {
        for mirror in [false, true] {
            let (truth, stars, catalogue) = field(mirror);
            assert!(stars.len() > 30, "{} stars", stars.len());
            let sol = solve(&stars, &catalogue, (150.15, 2.17), 1.6, 1200, 900).expect("solved");
            for p in [[100.0, 100.0], [600.0, 450.0], [1100.0, 800.0]] {
                let (a, b) = (truth.pixel_to_world(p).unwrap(), sol.wcs.pixel_to_world(p).unwrap());
                let off = ((a[0] - b[0]) * a[1].to_radians().cos()).hypot(a[1] - b[1]) * 3600.0;
                assert!(off < 1.0, "mirror {mirror}: {off} arcsec at {p:?}");
            }
            assert!(sol.rms_arcsec < 1.0 && sol.matched > 25, "{} {}", sol.rms_arcsec, sol.matched);
        }
    }

    #[test]
    fn a_field_with_no_matching_stars_is_refused() {
        let (_, stars, _) = field(false);
        let mut state = 7u64;
        let catalogue: Vec<(f64, f64, f64)> = (0..400)
            .map(|_| (150.1 + (lcg(&mut state) - 0.5) * 1.6, 2.2 + (lcg(&mut state) - 0.5) * 1.2, 8.0 + lcg(&mut state) * 6.0))
            .collect();
        assert!(solve(&stars, &catalogue, (150.1, 2.2), 1.6, 1200, 900).is_err());
    }
}
