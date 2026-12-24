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
// licensed under GPL-3.0-or-later, and from WCSLIB, Copyright (C) 1995-2024
// Mark Calabretta, licensed under LGPL-3.0-or-later.  Modified by Fabio
// Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The registration of a sequence from the plate solution of each frame (`astrometric.c` of the
//! engine), with the part of WCSLIB it needs: the linear transformation and the gnomonic
//! projection, in the order of operations of the library.

use astrot_core::Metadata;
use astrot_cv::linalg::{gemm33, invert3x3};
use astrot_cv::ptsetreg::find_homography;

use std::f64::consts::PI;
const EYE: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
/// `tol` of `sph.c`.
const SPH_TOL: f64 = 1.0e-5;
const WCSTRIG_TOL: f64 = 1.0e-10;

// `wcstrig.c`: exact values at the multiples of 90 degrees. `D2R` and `R2D` of `wcsmath.h` are
// bare macros, so `angle*D2R` is `(angle*PI)/180`.

fn cosd(angle: f64) -> f64 {
    if angle % 90.0 == 0.0 {
        return match ((angle / 90.0 + 0.5).floor() as i32).abs() % 4 {
            0 => 1.0,
            2 => -1.0,
            _ => 0.0,
        };
    }
    (angle * PI / 180.0).cos()
}

fn sind(angle: f64) -> f64 {
    if angle % 90.0 == 0.0 {
        return match ((angle / 90.0 - 0.5).floor() as i32).abs() % 4 {
            0 => 1.0,
            2 => -1.0,
            _ => 0.0,
        };
    }
    (angle * PI / 180.0).sin()
}

fn sincosd(angle: f64) -> (f64, f64) {
    if angle % 90.0 == 0.0 {
        return match ((angle / 90.0 + 0.5).floor() as i32).abs() % 4 {
            0 => (0.0, 1.0),
            1 => (if angle > 0.0 { 1.0 } else { -1.0 }, 0.0),
            2 => (0.0, -1.0),
            _ => (if angle > 0.0 { -1.0 } else { 1.0 }, 0.0),
        };
    }
    let a = angle * PI / 180.0;
    (a.sin(), a.cos())
}

fn acosd(v: f64) -> f64 {
    if v >= 1.0 {
        if v - 1.0 < WCSTRIG_TOL {
            return 0.0;
        }
    } else if v == 0.0 {
        return 90.0;
    } else if v <= -1.0 && v + 1.0 > -WCSTRIG_TOL {
        return 180.0;
    }
    v.acos() * 180.0 / PI
}

fn asind(v: f64) -> f64 {
    if v <= -1.0 {
        if v + 1.0 > -WCSTRIG_TOL {
            return -90.0;
        }
    } else if v == 0.0 {
        return 0.0;
    } else if v >= 1.0 && v - 1.0 < WCSTRIG_TOL {
        return 90.0;
    }
    v.asin() * 180.0 / PI
}

fn atan2d(y: f64, x: f64) -> f64 {
    if y == 0.0 {
        if x >= 0.0 {
            return 0.0;
        } else if x < 0.0 {
            return 180.0;
        }
    } else if x == 0.0 {
        if y > 0.0 {
            return 90.0;
        } else if y < 0.0 {
            return -90.0;
        }
    }
    y.atan2(x) * 180.0 / PI
}

/// `matinv` of `lin.c` for two axes.
fn matinv2(mat: &[f64; 4]) -> Option<[f64; 4]> {
    const N: usize = 2;
    let mut mxl = [0usize, 1];
    let mut lxm = [0usize; 2];
    let mut rowmax = [0.0f64; 2];
    let mut lu = *mat;
    for i in 0..N {
        for j in 0..N {
            let t = mat[i * N + j].abs();
            if t > rowmax[i] {
                rowmax[i] = t;
            }
        }
        if rowmax[i] == 0.0 {
            return None;
        }
    }
    for k in 0..N {
        let mut pivot = k;
        let mut colmax = lu[k * N + k].abs() / rowmax[k];
        for (i, max) in rowmax.iter().enumerate().skip(k + 1) {
            let t = lu[i * N + k].abs() / *max;
            if t > colmax {
                colmax = t;
                pivot = i;
            }
        }
        if pivot > k {
            for j in 0..N {
                lu.swap(pivot * N + j, k * N + j);
            }
            rowmax.swap(pivot, k);
            mxl.swap(pivot, k);
        }
        for i in k + 1..N {
            if lu[i * N + k] != 0.0 {
                lu[i * N + k] /= lu[k * N + k];
                for j in k + 1..N {
                    lu[i * N + j] -= lu[i * N + k] * lu[k * N + j];
                }
            }
        }
    }
    for i in 0..N {
        lxm[mxl[i]] = i;
    }
    let mut inv = [0.0f64; 4];
    for k in 0..N {
        inv[lxm[k] * N + k] = 1.0;
        for i in lxm[k] + 1..N {
            for j in lxm[k]..i {
                inv[i * N + k] -= lu[i * N + j] * inv[j * N + k];
            }
        }
        for i in (0..N).rev() {
            for j in i + 1..N {
                inv[i * N + k] -= lu[i * N + j] * inv[j * N + k];
            }
            inv[i * N + k] /= lu[i * N + i];
        }
    }
    Some(inv)
}

/// A linear TAN solution: `wcsprm` without its distortion.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TanWcs {
    pub crpix: [f64; 2],
    pub crval: [f64; 2],
    pub cdelt: [f64; 2],
    pub pc: [f64; 4],
    euler: [f64; 5],
    piximg: [f64; 4],
    imgpix: [f64; 4],
    simple: bool,
}

impl TanWcs {
    /// `wcsset` of a TAN solution with `LONPOLE = 180`: the reference point at the native pole.
    pub fn new(crpix: [f64; 2], crval: [f64; 2], cdelt: [f64; 2], pc: [f64; 4]) -> Option<Self> {
        let euler1 = 90.0 - crval[1];
        let (s, c) = sincosd(euler1);
        let piximg = [cdelt[0] * pc[0], cdelt[0] * pc[1], cdelt[1] * pc[2], cdelt[1] * pc[3]];
        let imgpix = matinv2(&piximg)?;
        let simple = pc == [1.0, 0.0, 0.0, 1.0];
        Some(Self { crpix, crval, cdelt, pc, euler: [crval[0], euler1, 180.0, c, s], piximg, imgpix, simple })
    }

    /// The solution in a header: `CRPIX`, `CRVAL`, `CDELT` with `PC`, or a `CD` matrix that is
    /// decomposed as `wcs_decompose_cd`.
    pub fn from_meta(meta: &Metadata) -> Option<Self> {
        let get = |k: &str| meta.get_f64(k);
        let crpix = [get("CRPIX1")?, get("CRPIX2")?];
        let crval = [get("CRVAL1")?, get("CRVAL2")?];
        if let (Some(c1), Some(c2)) = (get("CDELT1"), get("CDELT2"))
            && (get("PC1_1").is_some() || get("CD1_1").is_none())
        {
            let pc = [get("PC1_1").unwrap_or(1.0), get("PC1_2").unwrap_or(0.0), get("PC2_1").unwrap_or(0.0), get("PC2_2").unwrap_or(1.0)];
            return Self::new(crpix, crval, [c1, c2], pc);
        }
        // an element that is not written is zero, when another one is
        let cd = ["CD1_1", "CD1_2", "CD2_1", "CD2_2"].map(get);
        if cd.iter().all(Option::is_none) {
            return None;
        }
        let cd = cd.map(|v| v.unwrap_or(0.0));
        if cd[0] * cd[3] - cd[1] * cd[2] == 0.0 {
            return None;
        }
        let (cdelt, pc) = decompose_cd(&cd);
        Self::new(crpix, crval, cdelt, pc)
    }

    /// `wcsp2s` for one point, in FITS pixel coordinates.
    fn p2s(&self, pix: [f64; 2]) -> (f64, f64) {
        // `linp2x`
        let (x, y) = if self.simple {
            (self.cdelt[0] * (pix[0] - self.crpix[0]), self.cdelt[1] * (pix[1] - self.crpix[1]))
        } else {
            let (mut x, mut y) = (0.0, 0.0);
            let t0 = pix[0] - self.crpix[0];
            x += self.piximg[0] * t0;
            y += self.piximg[2] * t0;
            let t1 = pix[1] - self.crpix[1];
            x += self.piximg[1] * t1;
            y += self.piximg[3] * t1;
            (x, y)
        };
        // `tanx2s`
        let r = (x * x + y * y).sqrt();
        let phi = if r == 0.0 { 0.0 } else { atan2d(x, -y) };
        let theta = atan2d(180.0 / PI, r);
        self.sphx2s(phi, theta)
    }

    /// `sphx2s` for one point.
    fn sphx2s(&self, phi: f64, theta: f64) -> (f64, f64) {
        let eul = &self.euler;
        let normalise = |mut lng: f64| {
            if eul[0] >= 0.0 {
                if lng < 0.0 {
                    lng += 360.0;
                }
            } else if lng > 0.0 {
                lng -= 360.0;
            }
            if lng > 360.0 {
                lng -= 360.0;
            } else if lng < -360.0 {
                lng += 360.0;
            }
            lng
        };
        if eul[4] == 0.0 {
            return if eul[1] == 0.0 {
                let dlng = (eul[0] + 180.0 - eul[2]) % 360.0;
                (normalise(phi + dlng), theta)
            } else {
                let dlng = (eul[0] + eul[2]) % 360.0;
                (normalise(dlng - phi), -theta)
            };
        }
        let dphi = phi - eul[2];
        let (sinthe, costhe) = sincosd(theta);
        let (costhe3, costhe4, sinthe3, sinthe4) = (costhe * eul[3], costhe * eul[4], sinthe * eul[3], sinthe * eul[4]);
        let (sinphi, cosphi) = sincosd(dphi);
        let mut x = sinthe4 - costhe3 * cosphi;
        if x.abs() < SPH_TOL {
            x = -cosd(theta + eul[1]) + costhe3 * (1.0 - cosphi);
        }
        let y = -costhe * sinphi;
        let dlng = if x != 0.0 || y != 0.0 {
            atan2d(y, x)
        } else if eul[1] < 90.0 {
            dphi + 180.0
        } else {
            -dphi
        };
        let lng = normalise(eul[0] + dlng);
        let lat = if dphi % 180.0 == 0.0 {
            let mut lat = theta + cosphi * eul[1];
            if lat > 90.0 {
                lat = 180.0 - lat;
            }
            if lat < -90.0 {
                lat = -180.0 - lat;
            }
            lat
        } else {
            let z = sinthe3 + costhe4 * cosphi;
            if z.abs() > 0.99 { acosd((x * x + y * y).sqrt()).copysign(z) } else { asind(z) }
        };
        (lng, lat)
    }

    /// `wcss2p` for one point, in FITS pixel coordinates.
    fn s2p(&self, lng: f64, lat: f64) -> [f64; 2] {
        let (phi, theta) = self.sphs2x(lng, lat);
        // `tans2x`
        let (sinphi, cosphi) = sincosd(phi);
        let s = sind(theta);
        let (x, y) = if s == 0.0 {
            (0.0, 0.0)
        } else {
            let r = (180.0 / PI) * cosd(theta) / s;
            (r * sinphi, -r * cosphi)
        };
        // `linx2p`
        if self.simple {
            return [x / self.cdelt[0] + self.crpix[0], y / self.cdelt[1] + self.crpix[1]];
        }
        let mut p0 = 0.0;
        p0 += self.imgpix[0] * x;
        p0 += self.imgpix[1] * y;
        p0 += self.crpix[0];
        let mut p1 = 0.0;
        p1 += self.imgpix[2] * x;
        p1 += self.imgpix[3] * y;
        p1 += self.crpix[1];
        [p0, p1]
    }

    /// `sphs2x` for one point.
    fn sphs2x(&self, lng: f64, lat: f64) -> (f64, f64) {
        let eul = &self.euler;
        let normalise = |mut phi: f64| {
            if phi > 180.0 {
                phi -= 360.0;
            } else if phi < -180.0 {
                phi += 360.0;
            }
            phi
        };
        if eul[4] == 0.0 {
            return if eul[1] == 0.0 {
                let dphi = (eul[2] - 180.0 - eul[0]) % 360.0;
                (normalise((lng + dphi) % 360.0), lat)
            } else {
                let dphi = (eul[2] + eul[0]) % 360.0;
                (normalise((dphi - lng) % 360.0), -lat)
            };
        }
        let dlng = lng - eul[0];
        let (sinlat, coslat) = sincosd(lat);
        let (coslat3, coslat4, sinlat3, sinlat4) = (coslat * eul[3], coslat * eul[4], sinlat * eul[3], sinlat * eul[4]);
        let (sinlng, coslng) = sincosd(dlng);
        let mut x = sinlat4 - coslat3 * coslng;
        if x.abs() < SPH_TOL {
            x = -cosd(lat + eul[1]) + coslat3 * (1.0 - coslng);
        }
        let y = -coslat * sinlng;
        let dphi = if x != 0.0 || y != 0.0 {
            atan2d(y, x)
        } else if eul[1] < 90.0 {
            dlng - 180.0
        } else {
            -dlng
        };
        let phi = normalise((eul[2] + dphi) % 360.0);
        let theta = if dlng % 180.0 == 0.0 {
            let mut t = lat + coslng * eul[1];
            if t > 90.0 {
                t = 180.0 - t;
            }
            if t < -90.0 {
                t = -180.0 - t;
            }
            t
        } else {
            let z = sinlat3 + coslat4 * coslng;
            if z.abs() > 0.99 { acosd((x * x + y * y).sqrt()).copysign(z) } else { asind(z) }
        };
        (phi, theta)
    }

    /// `pix2wcs2`: from the coordinates of the engine, whose grid starts half a pixel away.
    pub fn pix2wcs(&self, x: f64, y: f64) -> (f64, f64) {
        self.p2s([x + 0.5, y + 0.5])
    }

    /// `wcs2pix2`: to the coordinates of the engine.
    pub fn wcs2pix(&self, ra: f64, dec: f64) -> (f64, f64) {
        let p = self.s2p(ra, dec);
        (p[0] - 0.5, p[1] - 0.5)
    }

    /// `center2wcs2`.
    fn centre(&self, width: usize, height: usize) -> (f64, f64) {
        self.p2s([width as f64 * 0.5 + 0.5, height as f64 * 0.5 + 0.5])
    }

    /// `image_is_flipped_from_wcs`.
    fn flipped(&self) -> bool {
        self.piximg[0] * self.piximg[3] - self.piximg[2] * self.piximg[1] > 0.0
    }

    /// `create_wcs`.
    fn create(ra0: f64, dec0: f64, scale: f64, framing: f64, rx: usize, ry: usize) -> Option<Self> {
        let (sa, ca) = sincosd(framing);
        Self::new([rx as f64 * 0.5 + 0.5, ry as f64 * 0.5 + 0.5], [ra0, dec0], [-scale, scale], [ca, -sa, sa, ca])
    }

    /// `reframe_wcs` of a pure shift or flip, the matrices of the framings.
    pub fn reframed(&self, h: &[f64; 9]) -> Option<Self> {
        let pc = [
            h[0] * self.pc[0] + h[1] * self.pc[1],
            h[3] * self.pc[0] + h[4] * self.pc[1],
            h[0] * self.pc[2] + h[1] * self.pc[3],
            h[3] * self.pc[2] + h[4] * self.pc[3],
        ];
        let scale_2 = (h[0] * h[4] - h[3] * h[1]).abs();
        let cdelt = [self.cdelt[0] / scale_2, self.cdelt[1] / scale_2];
        // wcs_pc_to_cd and wcs_decompose_cd
        let cd = [cdelt[0] * pc[0], cdelt[0] * pc[1], cdelt[1] * pc[2], cdelt[1] * pc[3]];
        let (cdelt, pc) = decompose_cd(&cd);
        let (xi, yi) = (self.crpix[0] - 0.5, self.crpix[1] - 0.5);
        let w = h[6] * xi + h[7] * yi + h[8];
        let crpix = [(h[0] * xi + h[1] * yi + h[2]) / w + 0.5, (h[3] * xi + h[4] * yi + h[5]) / w + 0.5];
        Self::new(crpix, self.crval, cdelt, pc)
    }

    /// The header cards of the solution, as `save_wcs_keywords` writes them without distortion.
    pub fn cards(&self) -> Vec<(&'static str, astrot_core::CardValue, &'static str)> {
        use astrot_core::CardValue::{Real, Str};
        vec![
            ("CTYPE1", Str("RA---TAN".into()), "Coordinate type for the first axis"),
            ("CTYPE2", Str("DEC--TAN".into()), "Coordinate type for the second axis"),
            ("CUNIT1", Str("deg".into()), "Unit of coordinates"),
            ("CUNIT2", Str("deg".into()), "Unit of coordinates"),
            ("EQUINOX", Real(2000.0), "Equatorial equinox"),
            ("CRPIX1", Real(self.crpix[0]), "Axis1 reference pixel"),
            ("CRPIX2", Real(self.crpix[1]), "Axis2 reference pixel"),
            ("CRVAL1", Real(self.crval[0]), "Axis1 reference value (deg)"),
            ("CRVAL2", Real(self.crval[1]), "Axis2 reference value (deg)"),
            ("LONPOLE", Real(180.0), "Native longitude of celestial pole"),
            ("CDELT1", Real(self.cdelt[0]), "X pixel size (deg)"),
            ("CDELT2", Real(self.cdelt[1]), "Y pixel size (deg)"),
            ("PC1_1", Real(self.pc[0]), "Linear transformation matrix (1, 1)"),
            ("PC1_2", Real(self.pc[1]), "Linear transformation matrix (1, 2)"),
            ("PC2_1", Real(self.pc[2]), "Linear transformation matrix (2, 1)"),
            ("PC2_2", Real(self.pc[3]), "Linear transformation matrix (2, 2)"),
        ]
    }
}

/// `wcs_decompose_cd`: `CDELT1` negative and `CDELT2` positive by convention.
pub(crate) fn decompose_cd(cd: &[f64; 4]) -> ([f64; 2], [f64; 4]) {
    let cdelt = [-(cd[0] * cd[0] + cd[1] * cd[1]).sqrt(), (cd[2] * cd[2] + cd[3] * cd[3]).sqrt()];
    (cdelt, [cd[0] / cdelt[0], cd[1] / cdelt[0], cd[2] / cdelt[1], cd[3] / cdelt[1]])
}

/// `compute_center_cog`.
fn centre_of_gravity(centres: &[Option<(f64, f64)>]) -> Option<(f64, f64)> {
    let d2r = std::f64::consts::PI / 180.0;
    let r2d = 180.0 / std::f64::consts::PI;
    let (mut x, mut y, mut z, mut nb) = (0.0f64, 0.0f64, 0.0f64, 0usize);
    for &(ra, dec) in centres.iter().flatten() {
        let (ra_rad, dec_rad) = (ra * d2r, dec * d2r);
        x += dec_rad.cos() * ra_rad.cos();
        y += dec_rad.cos() * ra_rad.sin();
        z += dec_rad.sin();
        nb += 1;
    }
    if nb == 0 {
        return None;
    }
    let n = nb as f64;
    (x, y, z) = (x / n, y / n, z / n);
    let norm = (x * x + y * y + z * z).sqrt();
    (x, y, z) = (x / norm, y / norm, z / norm);
    Some((y.atan2(x) * r2d, z.atan2((x * x + y * y).sqrt()) * r2d))
}

/// `cvRotMat3` with the rotations Z, X, Z, world to camera.
fn rotation(angles: [f64; 3]) -> [f64; 9] {
    let one = |deg: f64, about_z: bool| {
        let a = deg * (std::f64::consts::PI / 180.0);
        let (ca, sa) = (a.cos(), a.sin());
        if about_z { [ca, -sa, 0.0, sa, ca, 0.0, 0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0, 0.0, ca, -sa, 0.0, sa, ca] }
    };
    let mut r = EYE;
    for (angle, about_z) in angles.into_iter().zip([true, false, true]) {
        r = gemm33(&one(angle, about_z), &r);
    }
    transpose(&r)
}

fn transpose(m: &[f64; 9]) -> [f64; 9] {
    [m[0], m[3], m[6], m[1], m[4], m[7], m[2], m[5], m[8]]
}

/// `cvTransfPoint` with the identity as reference, for `compute_roi`.
fn roi_of(h: &[f64; 9], rx: usize, ry: usize) -> (i32, i32, i32, i32) {
    let (w, hh) = (rx as f64 - 1.0, ry as f64 - 1.0);
    let (mut xmin, mut xmax, mut ymin, mut ymax) = (f64::MAX, -f64::MAX, f64::MAX, -f64::MAX);
    for (mut x, mut y) in [(0.0, 0.0), (w, 0.0), (w, hh), (0.0, hh)] {
        super::seqreg::transf_point(&mut x, &mut y, h, &EYE, 1.0);
        xmin = xmin.min(x);
        ymin = ymin.min(y);
        xmax = xmax.max(x);
        ymax = ymax.max(y);
    }
    (xmin as i32, ymin as i32, xmax as i32 - xmin as i32 + 1, ymax as i32 - ymin as i32 + 1)
}

/// `gsl_min_fminimizer_brent` until `gsl_min_test_interval(a, b, 0.001, 0)`, at most 100 steps.
/// Returns the minimum, or `None` when the search did not converge.
fn brent_minimum(f: &dyn Fn(f64) -> f64, start: f64, lower: f64, upper: f64) -> Option<f64> {
    const GOLDEN: f64 = 0.381_966_0;
    const SQRT_DBL_EPSILON: f64 = 1.490_116_119_384_765_6e-8;
    let (mut x_lower, mut x_upper, mut z) = (lower, upper, start);
    let mut f_z = f(z);
    // gsl_min_fminimizer_set evaluates the three points; endpoints that do not enclose a minimum
    // are an error the engine does not look at, and the state of the method is never set.
    let (f_lower, f_upper) = (f(lower), f(upper));
    let encloses = f_z < f_lower && f_z < f_upper;
    let v0 = if encloses { x_lower + GOLDEN * (x_upper - x_lower) } else { 0.0 };
    let (mut v, mut w) = (v0, v0);
    let f_vw = if encloses { f(v0) } else { 0.0 };
    let (mut f_v, mut f_w) = (f_vw, f_vw);
    let (mut state_d, mut state_e) = (0.0f64, 0.0f64);
    for _ in 0..100 {
        let (x_left, x_right) = (x_lower, x_upper);
        let mut d = state_e;
        let mut e = state_d;
        let (w_lower, w_upper) = (z - x_left, x_right - z);
        let tolerance = SQRT_DBL_EPSILON * z.abs();
        let (mut p, mut q, mut r) = (0.0f64, 0.0f64, 0.0f64);
        let midpoint = 0.5 * (x_left + x_right);
        if e.abs() > tolerance {
            r = (z - w) * (f_z - f_v);
            q = (z - v) * (f_z - f_w);
            p = (z - v) * q - (z - w) * r;
            q = 2.0 * (q - r);
            if q > 0.0 {
                p = -p;
            } else {
                q = -q;
            }
            r = e;
            e = d;
        }
        if p.abs() < (0.5 * q * r).abs() && p < q * w_lower && p < q * w_upper {
            let t2 = 2.0 * tolerance;
            d = p / q;
            let u = z + d;
            if (u - x_left) < t2 || (x_right - u) < t2 {
                d = if z < midpoint { tolerance } else { -tolerance };
            }
        } else {
            e = if z < midpoint { x_right - z } else { -(z - x_left) };
            d = GOLDEN * e;
        }
        let u = if d.abs() >= tolerance { z + d } else { z + if d > 0.0 { tolerance } else { -tolerance } };
        state_e = e;
        state_d = d;
        let f_u = f(u);
        if f_u <= f_z {
            if u < z {
                x_upper = z;
            } else {
                x_lower = z;
            }
            v = w;
            f_v = f_w;
            w = z;
            f_w = f_z;
            z = u;
            f_z = f_u;
        } else {
            if u < z {
                x_lower = u;
            } else {
                x_upper = u;
            }
            if f_u <= f_w || w == z {
                v = w;
                f_v = f_w;
                w = u;
                f_w = f_u;
            } else if f_u <= f_v || v == z || v == w {
                v = u;
                f_v = f_u;
            }
        }
        // gsl_min_test_interval
        let min_abs =
            if (x_lower > 0.0 && x_upper > 0.0) || (x_lower < 0.0 && x_upper < 0.0) { x_lower.abs().min(x_upper.abs()) } else { 0.0 };
        if (x_upper - x_lower).abs() < 0.001 + 0.0 * min_abs {
            return Some(z);
        }
    }
    None
}

/// How the output of an astrometric registration is framed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AstroFraming {
    Current,
    /// `-framing=max`: the rotation of the mosaic is the one with the smallest area.
    Max,
    /// The other framings: the mean rotation of the frames.
    Mean,
}

/// What `compute_Hs_from_astrometry` leaves.
#[derive(Debug, Clone)]
pub(crate) struct AstroRegistration {
    /// The matrices of the frames (`None` for the frames left out).
    pub h: Vec<Option<[f64; 9]>>,
    /// The solution of the output frame.
    pub wcsref: TanWcs,
    /// The log lines, in order.
    pub log: Vec<String>,
}

/// `compute_Hs_from_astrometry`: `wcs[i]` is the solution of each frame kept, `size(i)` its size.
pub(crate) fn compute_hs_from_astrometry(
    wcs: &[Option<TanWcs>],
    size: &dyn Fn(usize) -> (usize, usize),
    reference: usize,
    framing: AstroFraming,
) -> Option<AstroRegistration> {
    let mut log = Vec::new();
    let n = wcs.len();
    let centres: Vec<Option<(f64, f64)>> = (0..n)
        .map(|i| {
            wcs[i].as_ref().map(|w| {
                let (rx, ry) = size(i);
                w.centre(rx, ry)
            })
        })
        .collect();
    let (ra0, dec0) = centre_of_gravity(&centres)?;
    let ra0 = if ra0 < 0.0 { ra0 + 360.0 } else { ra0 };
    log.push(format!("Sequence COG - RA:{ra0:7.3} - DEC:{dec0:+7.3}"));
    // get_scales_and_framing and the rotation of each camera
    let r2d = 180.0 / std::f64::consts::PI;
    let mut ks = vec![EYE; n];
    let mut rs = vec![EYE; n];
    let (mut framingref, mut anglecount) = (0.0f64, 0usize);
    for i in 0..n {
        let (Some(w), Some((ra, dec))) = (&wcs[i], centres[i]) else { continue };
        let (rx, ry) = size(i);
        let flipped = if w.flipped() { -1.0 } else { 1.0 };
        let mut k = EYE;
        k[2] = 0.5 * rx as f64 - 0.5;
        k[5] = 0.5 * ry as f64 - 0.5;
        k[0] = -r2d / w.cdelt[0];
        k[4] = flipped * r2d / w.cdelt[1];
        let rotation1 = (flipped * w.pc[1]).atan2(w.pc[0]);
        let rotation2 = (-w.pc[2]).atan2(flipped * w.pc[3]);
        let angle = -0.5 * (rotation1 + rotation2) * r2d;
        ks[i] = k;
        rs[i] = rotation([90.0 - ra, 90.0 - dec, angle]);
        if framing == AstroFraming::Current {
            if i == reference {
                framingref = angle;
                anglecount += 1;
            }
        } else {
            framingref += if angle < -90.0 {
                angle + 180.0
            } else if angle > 90.0 {
                angle - 180.0
            } else {
                angle
            };
            anglecount += 1;
        }
        log.push(format!("Image #{:5} - RA:{ra:7.3} - DEC:{dec:+7.3} - Rotation:{angle:+6.1}", i + 1));
    }
    if anglecount == 0 {
        log.push("No image selected after computing transformations, aborting".into());
        return None;
    }
    framingref /= anglecount as f64;
    if framing == AstroFraming::Max {
        // optimize_max_framing
        let fscale = (0.5 * (ks[reference][0].abs() + ks[reference][4].abs())) as f32;
        let mut kref = EYE;
        kref[0] = f64::from(fscale);
        kref[4] = f64::from(fscale);
        kref[2] = ks[reference][2];
        kref[5] = ks[reference][5];
        let area = |angle: f64| -> f64 {
            let rref = rotation([90.0 - ra0, 90.0 - dec0, angle]);
            let (mut xmin, mut xmax, mut ymin, mut ymax) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
            for i in 0..n {
                if wcs[i].is_none() {
                    continue;
                }
                let r = gemm33(&transpose(&rref), &rs[i]);
                let Some(kinv) = invert3x3(&ks[i]) else { continue };
                let h = gemm33(&gemm33(&kref, &r), &kinv);
                let (rx, ry) = size(i);
                let (x, y, w, hh) = roi_of(&h, rx, ry);
                xmin = xmin.min(x);
                ymin = ymin.min(y);
                xmax = xmax.max(x + w);
                ymax = ymax.max(y + hh);
            }
            f64::from(xmax - xmin) * f64::from(ymax - ymin)
        };
        let start = if framingref < 0.0 { framingref + 180.0 } else { framingref };
        match brent_minimum(&area, start, 0.0, 180.0) {
            Some(best) => {
                framingref = if framingref < 0.0 { best - 180.0 } else { best };
                log.push(format!("Sequence optimal framing: {framingref:.1}"));
            }
            None => log.push(format!("Sequence framing: {framingref:.1}")),
        }
    } else {
        log.push(format!("Sequence framing: {framingref:.1}"));
    }
    let refw = wcs[reference].as_ref()?;
    let (rx_ref, ry_ref) = size(reference);
    let wcsref = if framing == AstroFraming::Current {
        if refw.flipped() {
            let mut h = EYE;
            h[4] = -1.0;
            h[5] = ry_ref as f64;
            refw.reframed(&h)?
        } else {
            refw.clone()
        }
    } else {
        let scale = 0.5 * (refw.cdelt[0].abs() + refw.cdelt[1].abs());
        TanWcs::create(ra0, dec0, scale, framingref, rx_ref, ry_ref)?
    };
    // calcH_from_corners
    let mut h = vec![None; n];
    for i in 0..n {
        let Some(w) = &wcs[i] else { continue };
        let (rx, ry) = size(i);
        let (rxf, ryf) = (rx as f64, ry as f64);
        let mut from = [[0f32; 2]; 4];
        let mut to = [[0f32; 2]; 4];
        for (c, (x, y)) in [(0.0, 0.0), (rxf, 0.0), (rxf, ryf), (0.0, ryf)].into_iter().enumerate() {
            let (ra, dec) = w.pix2wcs(x, y);
            let (xr, yr) = wcsref.wcs2pix(ra, dec);
            from[c] = [(x - 0.5) as f32, (ryf - y - 0.5) as f32];
            to[c] = [(xr - 0.5) as f32, (ry_ref as f64 - yr - 0.5) as f32];
        }
        let found = find_homography(&from, &to, 3.0, 2000, 0.995)?;
        let mut m = [0f64; 9];
        m.copy_from_slice(&found.model[..9]);
        h[i] = Some(m);
    }
    log.push("Astrometric registration computed.".into());
    Some(AstroRegistration { h, wcsref, log })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_projection_goes_and_comes_back() {
        let w = TanWcs::new([540.5, 960.5], [271.12, -24.31], [-0.00111, 0.00111], [0.9999, -0.0129, -0.012, -0.9999]).unwrap();
        let (ra, dec) = w.pix2wcs(100.0, 200.0);
        let (x, y) = w.wcs2pix(ra, dec);
        assert!((x - 100.0).abs() < 1e-8 && (y - 200.0).abs() < 1e-8, "{x} {y}");
        let (ra0, dec0) = w.centre(1080, 1920);
        assert!((ra0 - 271.12).abs() < 1e-10 && (dec0 + 24.31).abs() < 1e-10);
    }

    #[test]
    fn brent_finds_the_bottom_of_a_parabola() {
        let best = brent_minimum(&|x| (x - 40.0) * (x - 40.0), 10.0, 0.0, 180.0).unwrap();
        assert!((best - 40.0).abs() < 0.01, "{best}");
    }

    #[test]
    fn the_mean_of_two_centres_is_between_them() {
        let (ra, dec) = centre_of_gravity(&[Some((10.0, 20.0)), None, Some((12.0, 22.0))]).unwrap();
        assert!((ra - 11.0).abs() < 0.01 && (dec - 21.0).abs() < 0.01);
    }

    #[test]
    fn identical_solutions_give_the_identity() {
        let w = TanWcs::new([50.5, 40.5], [10.0, 20.0], [-0.001, 0.001], [1.0, 0.0, 0.0, 1.0]).unwrap();
        let reg = compute_hs_from_astrometry(&[Some(w.clone()), Some(w)], &|_| (100, 80), 0, AstroFraming::Current).unwrap();
        let h = reg.h[1].unwrap();
        for (a, b) in h.iter().zip(EYE) {
            assert!((a - b).abs() < 1e-3, "{h:?}");
        }
    }
}
