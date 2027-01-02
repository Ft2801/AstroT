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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! The astrometric solution other programs keep in the properties of an image, turned into the
//! keywords of the header.

use astrot_core::Metadata;
use astrot_core::wcs::{self, SipTerm, Wcs};

use crate::{BlockRef, ImageHeader, SOLUTION, load_block};

/// The powers of the polynomial that follows the control points: the constant and the linear
/// terms first, then the distortion.
const POWERS: [(u32, u32); 10] = [(0, 0), (1, 0), (0, 1), (2, 0), (1, 1), (0, 2), (3, 0), (2, 1), (1, 2), (0, 3)];
/// The fewest control points a distortion is taken from.
const FEWEST: usize = 30;
/// The longest list of control points, in bytes.
const LONGEST: usize = 64 << 20;

/// The solution of the image, when the file holds one on a tangent plane. The blocks that `file`
/// does not hold are left out.
pub(crate) fn read(file: &[u8], hdr: &ImageHeader) -> Option<Wcs> {
    let projection = hdr.properties.iter().find(|p| p.0.strip_prefix(SOLUTION) == Some("ProjectionSystem"))?;
    if !projection.2.trim().eq_ignore_ascii_case("Gnomonic") {
        return None;
    }
    let numbers = |name: &str| -> Option<Vec<f64>> {
        let block: &BlockRef = &hdr.solution.iter().find(|(part, _)| part == name)?.1;
        let bytes = load_block(file, block, LONGEST).ok()?;
        let values: Vec<f64> = bytes.as_chunks::<8>().0.iter().map(|b| f64::from_le_bytes(*b)).collect();
        values.iter().all(|v| v.is_finite()).then_some(values)
    };
    let matrix = numbers("LinearTransformationMatrix")?;
    let sky = numbers("ReferenceCelestialCoordinates")?;
    let pixel = numbers("ReferenceImageCoordinates")?;
    let (&[m11, m12, m21, m22], &[ra, dec], &[x, y]) = (&matrix[..], &sky[..], &pixel[..]) else { return None };
    if m11 * m22 - m12 * m21 == 0.0 {
        return None;
    }
    // The file counts from the corner of the top row, the header from the middle of the first
    // pixel of the bottom one.
    let rows = hdr.height as f64;
    let turned = |x: f64, y: f64| [x + 0.5, rows - y + 0.5];
    let linear = Wcs {
        crval: [ra, dec],
        crpix: turned(x, y),
        cd: [m11, -m12, m21, -m22],
        sip_a: Vec::new(),
        sip_b: Vec::new(),
        sip_ap: Vec::new(),
        sip_bp: Vec::new(),
    };
    let points = numbers("SplineWorldTransformation:ControlPoints:Image").zip(numbers("SplineWorldTransformation:ControlPoints:World"));
    let Some((image, world)) = points.filter(|(image, world)| image.len() == world.len()) else { return Some(linear) };
    let image: Vec<[f64; 2]> = image.as_chunks::<2>().0.iter().map(|p| turned(p[0], p[1])).collect();
    let side = hdr.width.max(hdr.height) as f64 * 0.5;
    Some(distorted(&linear, &image, world.as_chunks::<2>().0, side).unwrap_or(linear))
}

/// The header with the solution in its keywords, and without the properties it came from: they
/// would stay behind at the first crop.
pub(crate) fn keep(meta: &mut Metadata, solution: Option<Wcs>) {
    meta.xisf_properties.retain(|(id, _, _)| !id.starts_with(SOLUTION));
    if let Some(solution) = solution {
        wcs::write(meta, &solution);
    }
}

/// The linear solution with the distortion that brings the control points to their places on the
/// tangent plane. `side` is about half the image, in pixels.
fn distorted(linear: &Wcs, image: &[[f64; 2]], world: &[[f64; 2]], side: f64) -> Option<Wcs> {
    if image.len() < FEWEST {
        return None;
    }
    let first = fit(image, world, linear.crpix, side)?;
    // The pixel of the tangent point: where both polynomials are zero.
    let (mut u, mut v) = (0.0f64, 0.0f64);
    for _ in 0..20 {
        let at = |c: usize| POWERS.iter().zip(&first).map(|(p, k)| k[c] * term(*p, u, v)).sum::<f64>();
        let slope = |c: usize, du: f64, dv: f64| {
            POWERS
                .iter()
                .zip(&first)
                .map(|(&(i, j), k)| {
                    let along_u = if i == 0 { 0.0 } else { f64::from(i) * term((i - 1, j), u, v) };
                    let along_v = if j == 0 { 0.0 } else { f64::from(j) * term((i, j - 1), u, v) };
                    k[c] * (along_u * du + along_v * dv)
                })
                .sum::<f64>()
        };
        let (a, b, c, d) = (slope(0, 1.0, 0.0), slope(0, 0.0, 1.0), slope(1, 1.0, 0.0), slope(1, 0.0, 1.0));
        let det = a * d - b * c;
        if det == 0.0 {
            return None;
        }
        let (x, y) = (at(0), at(1));
        u -= (x * d - y * b) / det;
        v -= (y * a - x * c) / det;
    }
    let crpix = [linear.crpix[0] + u * side, linear.crpix[1] + v * side];
    if !(u.abs() < 1.0 && v.abs() < 1.0) {
        return None;
    }
    let k = fit(image, world, crpix, side)?;
    let cd = [k[1][0] / side, k[2][0] / side, k[1][1] / side, k[2][1] / side];
    let det = cd[0] * cd[3] - cd[1] * cd[2];
    if det == 0.0 {
        return None;
    }
    let (mut sip_a, mut sip_b) = (Vec::new(), Vec::new());
    for (&(i, j), c) in POWERS.iter().zip(&k).skip(3) {
        let unit = side.powi((i + j) as i32);
        sip_a.push(SipTerm { i, j, c: (c[0] * cd[3] - c[1] * cd[1]) / det / unit });
        sip_b.push(SipTerm { i, j, c: (c[1] * cd[0] - c[0] * cd[2]) / det / unit });
    }
    let solution = Wcs { crpix, cd, sip_a, sip_b, ..linear.clone() };
    (far(&solution, image, world) < far(linear, image, world)).then_some(solution)
}

fn term((i, j): (u32, u32), u: f64, v: f64) -> f64 {
    u.powi(i as i32) * v.powi(j as i32)
}

/// How far the solution leaves the control points from their places, as a sum of squares.
fn far(solution: &Wcs, image: &[[f64; 2]], world: &[[f64; 2]]) -> f64 {
    image
        .iter()
        .zip(world)
        .map(|(p, w)| {
            let d = solution.distortion_at(*p);
            let (u, v) = (p[0] - solution.crpix[0] + d[0], p[1] - solution.crpix[1] + d[1]);
            (u * solution.cd[0] + v * solution.cd[1] - w[0]).powi(2) + (u * solution.cd[2] + v * solution.cd[3] - w[1]).powi(2)
        })
        .sum()
}

/// The least squares polynomials from the pixels around `origin`, in units of `side`, to both
/// coordinates of the tangent plane.
fn fit(image: &[[f64; 2]], world: &[[f64; 2]], origin: [f64; 2], side: f64) -> Option<[[f64; 2]; POWERS.len()]> {
    const N: usize = POWERS.len();
    let mut rows = [[0.0f64; N + 2]; N];
    for (p, w) in image.iter().zip(world) {
        let (u, v) = ((p[0] - origin[0]) / side, (p[1] - origin[1]) / side);
        let terms = POWERS.map(|power| term(power, u, v));
        for (row, a) in rows.iter_mut().zip(terms) {
            for (cell, b) in row.iter_mut().zip(terms.into_iter().chain(*w)) {
                *cell += a * b;
            }
        }
    }
    // Gauss and Jordan, the largest pivot first.
    for c in 0..N {
        let pivot = (c..N).max_by(|&a, &b| rows[a][c].abs().total_cmp(&rows[b][c].abs()))?;
        rows.swap(c, pivot);
        let head = rows[c];
        if head[c].abs() < 1e-12 * image.len() as f64 {
            return None;
        }
        for (r, row) in rows.iter_mut().enumerate() {
            let share = if r == c { 1.0 - 1.0 / head[c] } else { row[c] / head[c] };
            for (cell, h) in row.iter_mut().zip(head) {
                *cell -= share * h;
            }
        }
    }
    Some(rows.map(|row| [row[N], row[N + 1]]))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use base64::Engine as _;

    use crate::{SIGNATURE, WriteOptions, read_image_bytes, write_image_bytes};

    /// A solution in the properties is read with its distortion, goes into the keywords and stays
    /// right when the image is written again.
    #[test]
    fn the_solution_of_the_properties_reaches_the_header() {
        let text = |values: &[f64]| {
            base64::engine::general_purpose::STANDARD.encode(values.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())
        };
        let (w, h, x0, y0, scale) = (400.0f64, 300.0f64, 210.0, 140.0, 4e-4);
        // the sky of a pixel counted from the top left corner, with a distortion of a few pixels
        let sky = |x: f64, y: f64| {
            let (u, v) = (x - x0, y - y0);
            let (du, dv) = (1e-5 * u * u + 2e-7 * u * v * v, -2e-5 * u * v);
            [-(u + du) * scale, -(v + dv) * scale]
        };
        let (mut image, mut world) = (Vec::new(), Vec::new());
        for j in 0..=12 {
            for i in 0..=16 {
                let (x, y) = (f64::from(i) * 25.0, f64::from(j) * 25.0);
                image.extend([x, y]);
                world.extend(sky(x, y));
            }
        }
        let property = |name: &str, values: &[f64]| {
            format!(
                "<Property id=\"PCL:AstrometricSolution:{name}\" type=\"F64Vector\" location=\"inline:base64\">{}</Property>",
                text(values)
            )
        };
        let xml = format!(
            "<xisf><Image geometry=\"{w}:{h}:1\" sampleFormat=\"UInt8\" colorSpace=\"Gray\" location=\"attachment:AT:{}\">\
             <Property id=\"PCL:AstrometricSolution:ProjectionSystem\" type=\"String\">Gnomonic</Property>{}{}{}{}{}\
             <Property id=\"Observation:Object:Name\" type=\"String\">M 45</Property></Image></xisf>",
            w * h,
            property("LinearTransformationMatrix", &[-scale, 0.0, 0.0, -scale]),
            property("ReferenceCelestialCoordinates", &[56.75, 24.1]),
            property("ReferenceImageCoordinates", &[x0, y0]),
            property("SplineWorldTransformation:ControlPoints:Image", &image),
            property("SplineWorldTransformation:ControlPoints:World", &world),
        );
        let xml = xml.replace("AT:", &format!("{}:", 16 + xml.len() + 6));
        let mut file = Vec::from(&SIGNATURE[..]);
        file.extend_from_slice(&(xml.len() as u32).to_le_bytes());
        file.extend_from_slice(&[0; 4]);
        file.extend_from_slice(xml.as_bytes());
        file.resize(file.len() + 16 + (w * h) as usize, 0);
        let img = read_image_bytes(&file, 0).unwrap();
        let again = write_image_bytes(&img, astrot_core::SampleFormat::U8, WriteOptions::default()).unwrap();
        let again = read_image_bytes(&again, 0).unwrap();
        for img in [&img, &again] {
            let solution = astrot_core::wcs::Wcs::from_meta(&img.meta).unwrap();
            assert!(solution.has_distortion());
            for (x, y) in [(10.0, 20.0), (210.0, 140.0), (390.0, 280.0)] {
                let plane = sky(x, y);
                let flat = astrot_core::wcs::Wcs {
                    crpix: [0.0, 0.0],
                    cd: [1.0, 0.0, 0.0, 1.0],
                    sip_a: Vec::new(),
                    sip_b: Vec::new(),
                    ..solution.clone()
                };
                let expected = flat.pixel_to_world(plane).unwrap();
                let at = solution.pixel_to_world([x + 0.5, h - y + 0.5]).unwrap();
                assert!((at[0] - expected[0]).abs() < 1e-7 && (at[1] - expected[1]).abs() < 1e-7, "{at:?} {expected:?}");
            }
            assert!(img.meta.xisf_properties.iter().all(|p| !p.0.starts_with(crate::SOLUTION)));
            assert!(img.meta.xisf_properties.iter().any(|p| p.2 == "M 45"));
        }
    }
}
