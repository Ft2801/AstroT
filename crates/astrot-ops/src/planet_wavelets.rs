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

//! Planetary Wavelets: the sharpening of a planetary stack in one pass, with the controls of the
//! planetary processing tools. The levels come first (`(v + offset) * gain`, then `gamma`), the
//! colour channels are aligned on green, then every channel goes through one filter in the
//! frequency domain, the product of:
//!
//! - the noise prefilter (0 to 4 pixels);
//! - the Wiener deconvolution (strength 0 to 6, the PSF size scaling the frequencies);
//! - the high-frequency wavelets (size and strength) and the low-frequency ones;
//! - the noise reduction (N1, X1 or X2 and its amount).
//!
//! Every response is a table of 32 radial frequencies from 0 to 0.5 cycles per pixel, measured on
//! the reference planetary processing by changing one control at a time, so that the same
//! settings give the same filter.
//!
//! The X1 noise reduction is adaptive: it takes away only the fine variations that are weak. Where
//! the detail it would remove is strong (the edge of a crater, the limb, a belt), the sharpened
//! value is kept; where it is weak (the grain on a smooth disc), the smoothed one.

use astrot_core::{Error, Image, Result};

use crate::fft::{Complex, fft2, ifft2};

/// The noise reduction mode: `N1` the lightest, `X1` the adaptive smoothing, `X2` the strongest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoiseMode {
    N1,
    X1,
    X2,
}

/// The settings of [`apply`].
#[derive(Debug, Clone, PartialEq)]
pub struct PlanetWavelets {
    /// Pedestal added first, in the unit of 16-bit data (0 to 65535).
    pub offset: f64,
    pub gain: f64,
    pub gamma: f64,
    /// Align the red and the blue channel on the green one.
    pub align_rgb: bool,
    /// Noise prefilter, in pixels (0 to 4; 0: off).
    pub prefilter: f64,
    /// Strength of the Wiener deconvolution (0 to 6; 0: off).
    pub wiener: f64,
    /// Size of the point spread function of the deconvolution, in pixels.
    pub psf: f64,
    pub hf_size: f64,
    pub hf_strength: f64,
    pub lf_size: f64,
    pub lf_strength: f64,
    pub noise_mode: NoiseMode,
    /// Amount of the noise reduction (0: off).
    pub noise: f64,
    /// Gain of the red, green and blue channel.
    pub rgb: [f64; 3],
}

impl Default for PlanetWavelets {
    fn default() -> Self {
        Self {
            offset: 0.0,
            gain: 1.0,
            gamma: 1.0,
            align_rgb: true,
            prefilter: 0.0,
            wiener: 0.0,
            psf: 1.0,
            hf_size: 8.0,
            // A gentle sharpening: stronger settings ring at the limb and are left to the user.
            hf_strength: 10.0,
            lf_size: 12.0,
            lf_strength: 0.0,
            noise_mode: NoiseMode::X1,
            noise: 3.0,
            rgb: [1.0, 1.0, 1.0],
        }
    }
}

// The measured responses at the 32 frequencies `(i + 0.5) / 64` cycles per pixel: the extra gain
// per unit of strength of each wavelet size, the factor of each noise reduction, Wiener and
// prefilter setting.
/// HF_3
const HF_3: [f32; 32] = [
    6.1969e-05, 0.0011466, 0.003382, 0.0066709, 0.01102, 0.016393, 0.022723, 0.029981, 0.038085, 0.046955, 0.056543, 0.066762, 0.077468,
    0.088736, 0.10027, 0.11206, 0.12385, 0.13623, 0.14728, 0.15845, 0.16989, 0.18046, 0.19138, 0.20176, 0.20965, 0.21984, 0.23079, 0.23834,
    0.24412, 0.25948, 0.24767, 0.30014,
];
/// HF_5
const HF_5: [f32; 32] = [
    0.00011545, 0.0019863, 0.005827, 0.011489, 0.018963, 0.028165, 0.03897, 0.051309, 0.065014, 0.07995, 0.096024, 0.11295, 0.13077,
    0.14906, 0.1679, 0.18703, 0.2061, 0.22459, 0.24344, 0.26068, 0.27813, 0.2949, 0.3095, 0.32458, 0.33921, 0.35599, 0.36577, 0.37806,
    0.38837, 0.4011, 0.39632, 0.45049,
];
/// HF_8
const HF_8: [f32; 32] = [
    0.00021875, 0.0036283, 0.010627, 0.020839, 0.034265, 0.050587, 0.069571, 0.090829, 0.11411, 0.13902, 0.16517, 0.19227, 0.21964,
    0.24739, 0.27507, 0.30193, 0.3277, 0.35219, 0.37481, 0.39529, 0.4149, 0.43261, 0.4484, 0.46767, 0.48064, 0.4944, 0.50866, 0.52105,
    0.53016, 0.54236, 0.54306, 0.56923,
];
/// HF_12
const HF_12: [f32; 32] = [
    0.00028301, 0.0077615, 0.022379, 0.043339, 0.070084, 0.10182, 0.13715, 0.17513, 0.2149, 0.25542, 0.29553, 0.3356, 0.3733, 0.40916,
    0.44333, 0.47507, 0.50346, 0.52745, 0.54617, 0.55375, 0.55892, 0.55124, 0.54436, 0.54184, 0.54827, 0.54644, 0.55968, 0.56, 0.58027,
    0.58591, 0.57869, 0.5936,
];
/// HF_20
const HF_20: [f32; 32] = [
    -0.0037524, 0.023407, 0.073538, 0.14014, 0.21184, 0.28658, 0.34934, 0.40348, 0.44407, 0.47645, 0.50441, 0.52594, 0.5519, 0.56996,
    0.60037, 0.62688, 0.6296, 0.69088, 0.71038, 0.70239, 0.71973, 0.65522, 0.58534, 0.60971, 0.60103, 0.52172, 0.54334, 0.53587, 0.51197,
    0.48869, 0.60391, 0.55099,
];
/// HF_30
const HF_30: [f32; 32] = [
    -0.012534, 0.11942, 0.27155, 0.35714, 0.38897, 0.41876, 0.41867, 0.43779, 0.44102, 0.45308, 0.46176, 0.46017, 0.49221, 0.49139,
    0.51033, 0.52941, 0.49413, 0.52601, 0.54581, 0.48915, 0.50612, 0.58922, 0.47457, 0.51663, 0.51393, 0.49803, 0.49185, 0.47944, 0.51373,
    0.50111, 0.48854, 0.524,
];
/// LF_6
const LF_6: [f32; 32] = [
    0.0012511, 0.018085, 0.044401, 0.06852, 0.085437, 0.094279, 0.098178, 0.099468, 0.099842, 0.099863, 0.099952, 0.1, 0.099913, 0.099913,
    0.09968, 0.099714, 0.099643, 0.099339, 0.099168, 0.099084, 0.098777, 0.098748, 0.0985, 0.09847, 0.099026, 0.098616, 0.099246, 0.099506,
    0.10001, 0.098565, 0.099104, 0.099932,
];
/// LF_12
const LF_12: [f32; 32] = [
    0.003035, 0.040037, 0.077464, 0.093812, 0.098745, 0.099984, 0.10054, 0.10063, 0.10088, 0.10101, 0.10119, 0.10097, 0.10096, 0.10041,
    0.099941, 0.099089, 0.099384, 0.09869, 0.097054, 0.097272, 0.097769, 0.096673, 0.097842, 0.098946, 0.098203, 0.099825, 0.098213,
    0.10101, 0.099698, 0.097972, 0.09887, 0.099376,
];
/// LF_20
const LF_20: [f32; 32] = [
    0.011714, 0.084961, 0.095865, 0.096537, 0.098305, 0.09977, 0.10043, 0.10046, 0.10153, 0.10178, 0.10227, 0.10237, 0.10266, 0.10275,
    0.10272, 0.10216, 0.10249, 0.10114, 0.1005, 0.10047, 0.099141, 0.099758, 0.096552, 0.098588, 0.10002, 0.099221, 0.099405, 0.097251,
    0.10123, 0.097471, 0.096485, 0.098519,
];
/// WIENER_78
const WIENER_78: [f32; 32] = [
    0.94212, 0.96301, 1.0072, 1.0738, 1.1644, 1.28, 1.415, 1.5611, 1.7025, 1.8235, 1.9095, 1.9607, 1.9764, 1.9676, 1.933, 1.8624, 1.7352,
    1.5319, 1.2129, 0.75467, 0.24116, -0.24655, -0.56787, -0.74885, -0.81463, -0.80719, -0.73475, -0.63293, -0.53826, -0.3951, -0.35219,
    0.020507,
];
/// WIENER_75
const WIENER_75: [f32; 32] = [
    0.97094, 0.99392, 1.0429, 1.1179, 1.2219, 1.3593, 1.5277, 1.7238, 1.935, 2.1456, 2.3332, 2.4894, 2.603, 2.6846, 2.7347, 2.7449, 2.6845,
    2.5136, 2.1183, 1.4024, 0.45797, -0.51061, -1.1638, -1.5157, -1.616, -1.591, -1.4399, -1.267, -1.0628, -0.79241, -0.68669, 0.040293,
];
/// WIENER_70
const WIENER_70: [f32; 32] = [
    0.99179, 1.0163, 1.0689, 1.1503, 1.2649, 1.4196, 1.6161, 1.8566, 2.1351, 2.4417, 2.7526, 3.0547, 3.3276, 3.5814, 3.8258, 4.0739,
    4.3103, 4.5091, 4.424, 3.5963, 1.585, -1.259, -3.3575, -4.2751, -4.4435, -4.2954, -3.9411, -3.5325, -3.0948, -2.3615, -2.1222, 0.13347,
];
/// PREFILTER_1PX
const PREFILTER_1PX: [f32; 32] = [
    0.99886, 0.98069, 0.94413, 0.89131, 0.82635, 0.7511, 0.6705, 0.58671, 0.50306, 0.42346, 0.34914, 0.28294, 0.22354, 0.17313, 0.12955,
    0.092114, 0.06034, 0.032935, 0.0093326, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.00049266,
];
/// NR_X1_1
const NR_X1_1: [f32; 32] = [
    0.9999, 0.99939, 0.99843, 0.99781, 0.99569, 0.99574, 0.99792, 1.0, 1.005, 1.0029, 1.0147, 0.99938, 0.96592, 0.97446, 0.93753, 0.91988,
    0.90912, 0.90234, 0.89584, 0.86707, 0.85965, 0.86918, 0.85353, 0.85412, 0.83838, 0.81749, 0.83462, 0.83246, 0.81013, 0.79018, 0.77606,
    0.74291,
];
/// NR_X1_3
const NR_X1_3: [f32; 32] = [
    0.99958, 0.99663, 0.9922, 0.98439, 0.97391, 0.96757, 0.9747, 0.98096, 0.98902, 1.0006, 0.9979, 0.92847, 0.81392, 0.7795, 0.77654,
    0.62756, 0.62264, 0.56604, 0.59726, 0.50469, 0.53262, 0.48124, 0.42221, 0.47374, 0.44396, 0.48083, 0.47817, 0.49172, 0.46206, 0.44774,
    0.46586, 0.44477,
];
/// NR_X1_8
const NR_X1_8: [f32; 32] = [
    0.99833, 0.98228, 0.95941, 0.91698, 0.85964, 0.81532, 0.82506, 0.83339, 0.88127, 0.92901, 0.87044, 0.66018, 0.50675, 0.42979, 0.45573,
    0.26321, 0.27818, 0.32329, 0.34349, 0.34, 0.35142, 0.32468, 0.30415, 0.32736, 0.33438, 0.32056, 0.32638, 0.32646, 0.27743, 0.28461,
    0.2864, 0.28152,
];
/// NR_N1_3
const NR_N1_3: [f32; 32] = [
    0.99981, 0.99793, 0.99349, 0.98701, 0.9781, 0.96729, 0.95449, 0.9399, 0.92347, 0.90544, 0.88603, 0.86535, 0.8434, 0.82132, 0.79777,
    0.77452, 0.75031, 0.72503, 0.70104, 0.67678, 0.65619, 0.63088, 0.60532, 0.58707, 0.56359, 0.54867, 0.52407, 0.51844, 0.49255, 0.4771,
    0.47816, 0.41074,
];
/// NR_X2_3
const NR_X2_3: [f32; 32] = [
    0.99909, 0.99009, 0.97273, 0.94493, 0.90816, 0.86996, 0.84235, 0.81206, 0.78948, 0.76752, 0.71476, 0.59815, 0.49565, 0.42199, 0.38842,
    0.25476, 0.21727, 0.17535, 0.1708, 0.1231, 0.1118, 0.074363, 0.042626, 0.059118, 0.040882, 0.04801, 0.041808, 0.041871, 0.031588,
    0.030003, 0.031043, 0.020062,
];

/// A table read at `f` cycles per pixel: linear between the 32 frequencies, flat beyond the last
/// one, and below the first one linear down to `zero` at the zero frequency (no extra gain for the
/// wavelets, no smoothing for the noise reduction), so that the largest scales, the whole disc of
/// a big planet, keep their brightness.
fn at_to(t: &[f32; 32], f: f64, zero: f64) -> f64 {
    let x = f * 64.0 - 0.5;
    if x < 0.0 {
        let a = (f * 128.0).clamp(0.0, 1.0);
        return zero * (1.0 - a) + f64::from(t[0]) * a;
    }
    let x = x.min(31.0);
    let i = (x.floor() as usize).min(30);
    let a = x - i as f64;
    f64::from(t[i]) * (1.0 - a) + f64::from(t[i + 1]) * a
}

/// A table read at `f`, flat below the first frequency.
fn at(t: &[f32; 32], f: f64) -> f64 {
    at_to(t, f, f64::from(t[0]))
}

/// The value at `f` of the tables measured at the knots `x` of a control, linear between them;
/// below the first knot the first table is scaled down to nothing at 0.
fn between(knots: &[(f64, &[f32; 32])], x: f64, f: f64, zero: f64) -> f64 {
    let (x0, t0) = knots[0];
    if x <= x0 {
        return at_to(t0, f, zero) * (x / x0).max(0.0);
    }
    for w in knots.windows(2) {
        let ((xa, ta), (xb, tb)) = (w[0], w[1]);
        if x <= xb {
            let a = (x - xa) / (xb - xa);
            return at_to(ta, f, zero) * (1.0 - a) + at_to(tb, f, zero) * a;
        }
    }
    at_to(knots[knots.len() - 1].1, f, zero)
}

/// The factor of the Wiener deconvolution at `f` cycles per pixel. Unlike the other parts it is
/// not 1 at the zero frequency: the deconvolution dims the whole image a little (by 6 percent at
/// strength 1), as the reference processing does.
fn wiener_gain(p: &PlanetWavelets, f: f64) -> f64 {
    if p.wiener <= 0.0 {
        return 1.0;
    }
    // Strength 1, 2.5 and 5 were measured; the PSF size scales the frequencies.
    let fw = f * p.psf.max(0.1);
    let w = p.wiener;
    if w <= 1.0 {
        1.0 + (at(&WIENER_78, fw) - 1.0) * w
    } else if w <= 2.5 {
        let a = (w - 1.0) / 1.5;
        at(&WIENER_78, fw) * (1.0 - a) + at(&WIENER_75, fw) * a
    } else {
        let a = (w - 2.5) / 2.5;
        at(&WIENER_75, fw) * (1.0 - a) + at(&WIENER_70, fw) * a
    }
}

/// The whole response of the settings at `f` cycles per pixel.
pub fn response(p: &PlanetWavelets, f: f64) -> f64 {
    let mut g = 1.0;
    if p.prefilter > 0.0 {
        // A Gaussian: the logarithm of its response grows with the square of its size.
        g *= at_to(&PREFILTER_1PX, f, 1.0).max(1e-6).powf(p.prefilter * p.prefilter);
    }
    g *= wiener_gain(p, f);
    if p.hf_strength > 0.0 {
        let h = between(&[(3.0, &HF_3), (5.0, &HF_5), (8.0, &HF_8), (12.0, &HF_12), (20.0, &HF_20), (30.0, &HF_30)], p.hf_size, f, 0.0);
        g *= 1.0 + p.hf_strength * h;
    }
    if p.lf_strength > 0.0 {
        let l = between(&[(6.0, &LF_6), (12.0, &LF_12), (20.0, &LF_20)], p.lf_size, f, 0.0);
        g *= 1.0 + p.lf_strength * l;
    }
    if p.noise > 0.0 {
        g *= match p.noise_mode {
            NoiseMode::X1 if p.noise <= 1.0 => 1.0 + (at_to(&NR_X1_1, f, 1.0) - 1.0) * p.noise,
            NoiseMode::X1 if p.noise <= 8.0 => between(&[(1.0, &NR_X1_1), (3.0, &NR_X1_3), (8.0, &NR_X1_8)], p.noise, f, 1.0),
            NoiseMode::X1 => at_to(&NR_X1_8, f, 1.0).max(1e-3).powf(p.noise / 8.0),
            NoiseMode::N1 => at_to(&NR_N1_3, f, 1.0).max(1e-3).powf(p.noise / 3.0),
            NoiseMode::X2 => at_to(&NR_X2_3, f, 1.0).max(1e-3).powf(p.noise / 3.0),
        };
    }
    g
}

/// The plane moved by `(dx, dy)` (bilinear, edges clamped): `out(x, y) = v(x - dx, y - dy)`.
fn shift(v: &[f32], w: usize, h: usize, dx: f64, dy: f64) -> Vec<f32> {
    let mut out = vec![0f32; w * h];
    crate::parx::chunks_mut_enum(&mut out[..], w, |y, row| {
        let sy = (y as f64 - dy).clamp(0.0, (h - 1) as f64);
        let (y0, fy) = (sy.floor() as usize, (sy - sy.floor()) as f32);
        let y1 = (y0 + 1).min(h - 1);
        for (x, o) in row.iter_mut().enumerate() {
            let sx = (x as f64 - dx).clamp(0.0, (w - 1) as f64);
            let (x0, fx) = (sx.floor() as usize, (sx - sx.floor()) as f32);
            let x1 = (x0 + 1).min(w - 1);
            let top = v[y0 * w + x0] * (1.0 - fx) + v[y0 * w + x1] * fx;
            let bottom = v[y1 * w + x0] * (1.0 - fx) + v[y1 * w + x1] * fx;
            *o = top * (1.0 - fy) + bottom * fy;
        }
    });
    out
}

/// The spectrum of one plane mirrored on its right and bottom side, so that the transform sees no
/// jump at the edges of the frame (a jump there would ring along the borders).
fn spectrum(v: &[f32], w: usize, h: usize) -> Vec<Complex> {
    let (pw, ph) = (2 * w, 2 * h);
    let mut data = vec![Complex::default(); pw * ph];
    crate::parx::chunks_mut_enum(&mut data[..], pw, |y, row| {
        let sy = if y < h { y } else { 2 * h - 1 - y };
        for (x, c) in row.iter_mut().enumerate() {
            let sx = if x < w { x } else { 2 * w - 1 - x };
            *c = Complex::new(f64::from(v[sy * w + sx]), 0.0);
        }
    });
    fft2(&mut data, pw, ph);
    data
}

/// The gains of the settings on the mirrored frame of `w` x `h`, on the quarter `x <= w`,
/// `y <= h` of the spectrum (`w + 1` per row): the frequency of a column past the middle is minus
/// the one of its mirror column, so both have the same radius and the same gain. The zero
/// frequency keeps the Wiener factor alone.
fn gains(p: &PlanetWavelets, w: usize, h: usize) -> Vec<f64> {
    let (pw, ph) = (2 * w, 2 * h);
    let mut g = vec![0f64; (w + 1) * (h + 1)];
    let dc = wiener_gain(p, 0.0);
    crate::parx::chunks_mut_enum(&mut g[..], w + 1, |y, row| {
        let fy = y as f64 / ph as f64;
        for (x, v) in row.iter_mut().enumerate() {
            let fx = x as f64 / pw as f64;
            *v = if x == 0 && y == 0 { dc } else { response(p, (fx * fx + fy * fy).sqrt()) };
        }
    });
    g
}

/// A spectrum of [`spectrum`] multiplied by the gains of [`gains`] and brought back to the
/// `w` x `h` plane; with `sharp`, also the plane those other gains give. The plane is real and the
/// gains are even, so each result is real: the second one travels in the imaginary part of the
/// same transform, which costs neither time nor memory.
fn filtered(mut data: Vec<Complex>, g: &[f64], sharp: Option<&[f64]>, w: usize, h: usize) -> (Vec<f32>, Option<Vec<f32>>) {
    let (pw, ph) = (2 * w, 2 * h);
    crate::parx::chunks_mut_enum(&mut data[..], pw, |y, row| {
        let gy = if y <= h { y } else { ph - y };
        let line = gy * (w + 1)..(gy + 1) * (w + 1);
        let (g, sharp) = (&g[line.clone()], sharp.map(|s| &s[line]));
        for (x, c) in row.iter_mut().enumerate() {
            let at = if x <= w { x } else { pw - x };
            let (k, i) = (g[at], sharp.map_or(0.0, |s| s[at]));
            *c = Complex::new(c.re * k - c.im * i, c.im * k + c.re * i);
        }
    });
    ifft2(&mut data, pw, ph);
    let part = |of: fn(&Complex) -> f64| {
        let mut out = vec![0f32; w * h];
        crate::parx::chunks_mut_enum(&mut out[..], w, |y, row| {
            row.iter_mut().zip(&data[y * pw..]).for_each(|(o, c)| *o = of(c) as f32);
        });
        out
    };
    (part(|c| c.re), sharp.map(|_| part(|c| c.im)))
}

/// Apply the settings to `img`, every channel; the result is clipped to `[0, 1]`.
pub fn apply(img: &mut Image, p: &PlanetWavelets) -> Result<()> {
    let (w, h, cn) = (img.width(), img.height(), img.channels());
    if w < 4 || h < 4 {
        return Err(Error::param("planet_wavelets", "the image is too small"));
    }
    let offset = (p.offset / 65535.0) as f32;
    let (gain, inv_gamma) = (p.gain as f32, (1.0 / p.gamma.max(0.05)) as f32);
    let mut planes: Vec<Vec<f32>> = (0..cn)
        .map(|c| {
            let src = img.plane(c).unwrap_or(&[]);
            crate::parx::map_collect(src, |&v| {
                let x = ((v + offset) * gain).max(0.0);
                if inv_gamma == 1.0 { x } else { x.powf(inv_gamma) }
            })
        })
        .collect();
    if p.align_rgb && cn == 3 {
        let green = planes[1].clone();
        for c in [0usize, 2] {
            let (dx, dy, _) = astrot_cv::phasecorr::phase_correlate(&green, &planes[c], w, h, None);
            if dx.abs() < 8.0 && dy.abs() < 8.0 {
                planes[c] = shift(&planes[c], w, h, dx, dy);
            }
        }
    }
    // One forward transform per plane serves both filters of the adaptive noise reduction, and
    // the gains of each filter are computed once for all the planes.
    let adaptive = p.noise_mode == NoiseMode::X1 && p.noise > 0.0;
    let g = gains(p, w, h);
    let g_sharp = adaptive.then(|| gains(&PlanetWavelets { noise: 0.0, ..p.clone() }, w, h));
    let mut out: Vec<Vec<f32>> = Vec::with_capacity(cn);
    let mut removed: Vec<Vec<f32>> = Vec::new();
    for plane in &mut planes {
        // the plane has given its spectrum: its memory goes back before the transforms
        let spec = spectrum(&std::mem::take(plane), w, h);
        let (smooth, full) = filtered(spec, &g, g_sharp.as_deref(), w, h);
        if let Some(mut detail) = full {
            // The sharpened plane without the noise reduction, and the detail it takes away.
            crate::parx::each_mut_enum(&mut detail[..], |i, v| *v -= smooth[i]);
            removed.push(detail);
        }
        out.push(smooth);
    }
    if adaptive {
        // The local strength of that detail (all channels together, over about 1.5 pixels) against
        // the threshold, which grows with the amount: 0.008 at 3.
        let mut energy = vec![0f32; w * h];
        crate::parx::each_mut_enum(&mut energy[..], |i, e| {
            *e = removed.iter().map(|d| d[i] * d[i]).sum::<f32>() / cn as f32;
        });
        let mut local = vec![0f32; w * h];
        astrot_cv::smooth::gaussian_blur_32f(&energy, &mut local, w, h, 1.5);
        let t2 = ((0.008 * p.noise / 3.0) as f32).powi(2);
        for (smooth, d) in out.iter_mut().zip(&removed) {
            crate::parx::each_mut_enum(&mut smooth[..], |i, v| {
                let keep = 1.0 - (-local[i].max(0.0) / t2).exp();
                *v += keep * d[i];
            });
        }
    }
    drop(removed);
    for (c, plane) in out.iter_mut().enumerate() {
        let k = p.rgb.get(c).copied().unwrap_or(1.0) as f32;
        crate::parx::each_mut(&mut plane[..], |x| *x = (*x * k).clamp(0.0, 1.0));
    }
    let data = out.concat();
    *img = img.with_data(w, h, cn, data)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn neutral() -> PlanetWavelets {
        PlanetWavelets { align_rgb: false, hf_strength: 0.0, noise: 0.0, ..PlanetWavelets::default() }
    }

    #[test]
    fn neutral_settings_leave_the_image_as_it_is() {
        let data: Vec<f32> = (0..32 * 24).map(|i| ((i * 37) % 100) as f32 / 100.0).collect();
        let mut img = Image::from_planar(32, 24, 1, data.clone()).unwrap();
        assert!(apply(&mut img, &neutral()).is_ok());
        assert!(img.data().iter().zip(&data).all(|(a, b)| (a - b).abs() < 1e-4));
    }

    #[test]
    fn the_responses_follow_the_measured_tables() {
        // The high band of size 8 and strength 50 raises the finest detail about 28 times.
        let p = PlanetWavelets { hf_size: 8.0, hf_strength: 50.0, noise: 0.0, ..PlanetWavelets::default() };
        assert!((response(&p, 0.49) - 28.6).abs() < 1.0, "{}", response(&p, 0.49));
        assert!((response(&p, 0.0) - 1.0).abs() < 0.05);
        // The noise reduction lowers the fine end, the Wiener filter raises the middle.
        let nr = PlanetWavelets { hf_strength: 0.0, noise: 3.0, ..PlanetWavelets::default() };
        assert!(response(&nr, 0.45) < 0.6);
        let wi = PlanetWavelets { hf_strength: 0.0, noise: 0.0, wiener: 5.0, ..PlanetWavelets::default() };
        assert!(response(&wi, 0.25) > 3.0);
    }

    #[test]
    fn the_offset_is_a_pedestal() {
        let mut img = Image::filled(16, 16, 1, 0.1).unwrap();
        let p = PlanetWavelets { offset: 6553.5, ..neutral() };
        assert!(apply(&mut img, &p).is_ok());
        assert!(img.data().iter().all(|v| (v - 0.2).abs() < 1e-3));
    }
}
