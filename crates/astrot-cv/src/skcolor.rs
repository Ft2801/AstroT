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
// This file reproduces the behaviour of scikit-image (hosted at
// https://github.com/scikit-image/scikit-image), which is licensed under BSD-3-Clause.
// Original copyright (C) 2009-2025 the scikit-image team.
// -----------------------------------------------------------------------------

//! `skimage.color.rgb2lab` and `lab2rgb` (D65, 2 degrees) of a float32 image as scikit-image
//! computes them: float32 arrays, the C runtime's `powf` and `cbrtf`, the 3 x 3 products through
//! OpenBLAS (`fma(b, m2, fma(g, m1, r * m0))`), the white point of `lab2xyz` in double.

use crate::fops::fma;

const XYZ_FROM_RGB: [[f64; 3]; 3] = [[0.412453, 0.35758, 0.180423], [0.212671, 0.71516, 0.072169], [0.019334, 0.119193, 0.950227]];
const RGB_FROM_XYZ: [[f64; 3]; 3] = [
    [3.2404813432005266, -1.5371515162713183, -0.4985363261688878],
    [-0.9692549499965682, 1.8759900014898907, 0.04155592655829284],
    [0.055646639135177166, -0.20404133836651123, 1.0573110696453443],
];
const WHITE: [f64; 3] = [0.95047, 1.0, 1.08883];

fn mat(m: &[[f64; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    let row = |k: &[f64; 3]| fma(v[2], k[2] as f32, fma(v[1], k[1] as f32, v[0] * k[0] as f32));
    [row(&m[0]), row(&m[1]), row(&m[2])]
}

/// One pixel of `rgb2lab`.
pub fn rgb2lab(r: f32, g: f32, b: f32) -> [f32; 3] {
    let lin = |c: f32| if c > 0.04045 { ((c + 0.055) / 1.055).powf(2.4) } else { c / 12.92 };
    let xyz = mat(&XYZ_FROM_RGB, [lin(r), lin(g), lin(b)]);
    let f = |c: f32, k: usize| {
        let v = c / WHITE[k] as f32;
        if v > 0.008856 { v.cbrt() } else { 7.787 * v + (16.0f64 / 116.0) as f32 }
    };
    let (x, y, z) = (f(xyz[0], 0), f(xyz[1], 1), f(xyz[2], 2));
    [(116.0 * y) - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

/// One pixel of `lab2rgb`, clipped to `[0, 1]`.
pub fn lab2rgb(l: f32, a: f32, b: f32) -> [f32; 3] {
    let y = (l + 16.0) / 116.0;
    let x = (a / 500.0) + y;
    let mut z = y - (b / 200.0);
    if z < 0.0 {
        z = 0.0;
    }
    let f = |c: f32, k: usize| {
        let v = if c > 0.206_896_6 { c.powf(3.0) } else { (c - (16.0f64 / 116.0) as f32) / 7.787 };
        (f64::from(v) * WHITE[k]) as f32
    };
    let xyz = [f(x, 0), f(y, 1), f(z, 2)];
    let rgb = mat(&RGB_FROM_XYZ, xyz);
    let e = (1.0f64 / 2.4) as f32;
    rgb.map(|c| {
        let v = if c > 0.003_130_8 { 1.055 * c.powf(e) - 0.055 } else { c * 12.92 };
        v.clamp(0.0, 1.0)
    })
}
