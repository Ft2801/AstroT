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
// This file is derived from or incorporates code from RapidRAW
// (https://github.com/CyberTimon/RapidRAW), Copyright (C) Timon Kach,
// licensed under AGPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Image, Result};
use serde::{Deserialize, Serialize};

const LUMA_R: f32 = 0.2126;
const LUMA_G: f32 = 0.7152;
const LUMA_B: f32 = 0.0722;

/// One control point of a tone curve, in TStar's `[0, 255]` coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CurvePoint {
    pub x: f32,
    pub y: f32,
}

/// One HSL band of the eight-band panel; values normalised to `[-1, 1]` (hue in degrees).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct HslAdjustment {
    /// Hue rotation, TStar's panel range is -30..30 degrees.
    pub hue: f32,
    pub saturation: f32,
    pub luminance: f32,
}

/// One zone of the three-way colour grading panel.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct ColorGradeSettings {
    pub hue: f32,
    pub saturation: f32,
    pub luminance: f32,
}

/// Centre hue and full angular width (degrees) of the eight HSL bands (TStar `HSL_RANGES`).
pub const HSL_RANGES: [(f32, f32); 8] =
    [(358.0, 35.0), (25.0, 45.0), (60.0, 40.0), (115.0, 90.0), (180.0, 60.0), (225.0, 60.0), (280.0, 55.0), (330.0, 50.0)];

fn default_luma_curve() -> Vec<CurvePoint> {
    vec![CurvePoint { x: 0.0, y: 0.0 }, CurvePoint { x: 255.0, y: 255.0 }]
}

/// Complete parameter set of the RawEditor pipeline (TStar `RawEditor::Params`).
/// Defaults are the identity transform.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RawEditorParams {
    // Tone
    pub exposure: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub whites: f32,
    pub blacks: f32,
    // Colour
    pub temperature: f32,
    pub tint: f32,
    pub saturation: f32,
    pub vibrance: f32,
    // Colour calibration
    pub red_hue: f32,
    pub green_hue: f32,
    pub blue_hue: f32,
    pub red_sat: f32,
    pub green_sat: f32,
    pub blue_sat: f32,
    pub shadows_tint: f32,
    // HSL panel: eight bands, flat as the dialog and CLI name them
    pub hsl_red_hue: f32,
    pub hsl_red_sat: f32,
    pub hsl_red_lum: f32,
    pub hsl_orange_hue: f32,
    pub hsl_orange_sat: f32,
    pub hsl_orange_lum: f32,
    pub hsl_yellow_hue: f32,
    pub hsl_yellow_sat: f32,
    pub hsl_yellow_lum: f32,
    pub hsl_green_hue: f32,
    pub hsl_green_sat: f32,
    pub hsl_green_lum: f32,
    pub hsl_aqua_hue: f32,
    pub hsl_aqua_sat: f32,
    pub hsl_aqua_lum: f32,
    pub hsl_blue_hue: f32,
    pub hsl_blue_sat: f32,
    pub hsl_blue_lum: f32,
    pub hsl_purple_hue: f32,
    pub hsl_purple_sat: f32,
    pub hsl_purple_lum: f32,
    pub hsl_magenta_hue: f32,
    pub hsl_magenta_sat: f32,
    pub hsl_magenta_lum: f32,
    // Three-way colour grading: one flat group per zone, named as the dialog and CLI do
    pub shadows_hue: f32,
    pub shadows_sat: f32,
    pub shadows_lum: f32,
    pub midtones_hue: f32,
    pub midtones_sat: f32,
    pub midtones_lum: f32,
    pub highlights_hue: f32,
    pub highlights_sat: f32,
    pub highlights_lum: f32,
    pub grading_blending: f32,
    pub grading_balance: f32,
    // Detail
    pub sharpness: f32,
    pub clarity: f32,
    pub structure: f32,
    pub dehaze: f32,
    /// Reserved by TStar: accepted and recorded, not applied.
    pub luma_nr: f32,
    /// Reserved by TStar: accepted and recorded, not applied.
    pub color_nr: f32,
    // Chromatic aberration
    pub ca_red_cyan: f32,
    pub ca_blue_yellow: f32,
    // Vignette
    pub vignette_amount: f32,
    pub vignette_midpoint: f32,
    pub vignette_roundness: f32,
    pub vignette_feather: f32,
    // Grain
    pub grain_amount: f32,
    pub grain_size: f32,
    pub grain_roughness: f32,
    // Tone curves
    #[serde(deserialize_with = "de_curve")]
    pub luma_curve: Vec<CurvePoint>,
    #[serde(deserialize_with = "de_curve")]
    pub red_curve: Vec<CurvePoint>,
    #[serde(deserialize_with = "de_curve")]
    pub green_curve: Vec<CurvePoint>,
    #[serde(deserialize_with = "de_curve")]
    pub blue_curve: Vec<CurvePoint>,
}

impl Default for RawEditorParams {
    fn default() -> Self {
        Self {
            exposure: 0.0,
            brightness: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            whites: 0.0,
            blacks: 0.0,
            temperature: 0.0,
            tint: 0.0,
            saturation: 0.0,
            vibrance: 0.0,
            red_hue: 0.0,
            green_hue: 0.0,
            blue_hue: 0.0,
            red_sat: 0.0,
            green_sat: 0.0,
            blue_sat: 0.0,
            shadows_tint: 0.0,
            hsl_red_hue: 0.0,
            hsl_red_sat: 0.0,
            hsl_red_lum: 0.0,
            hsl_orange_hue: 0.0,
            hsl_orange_sat: 0.0,
            hsl_orange_lum: 0.0,
            hsl_yellow_hue: 0.0,
            hsl_yellow_sat: 0.0,
            hsl_yellow_lum: 0.0,
            hsl_green_hue: 0.0,
            hsl_green_sat: 0.0,
            hsl_green_lum: 0.0,
            hsl_aqua_hue: 0.0,
            hsl_aqua_sat: 0.0,
            hsl_aqua_lum: 0.0,
            hsl_blue_hue: 0.0,
            hsl_blue_sat: 0.0,
            hsl_blue_lum: 0.0,
            hsl_purple_hue: 0.0,
            hsl_purple_sat: 0.0,
            hsl_purple_lum: 0.0,
            hsl_magenta_hue: 0.0,
            hsl_magenta_sat: 0.0,
            hsl_magenta_lum: 0.0,
            shadows_hue: 0.0,
            shadows_sat: 0.0,
            shadows_lum: 0.0,
            midtones_hue: 0.0,
            midtones_sat: 0.0,
            midtones_lum: 0.0,
            highlights_hue: 0.0,
            highlights_sat: 0.0,
            highlights_lum: 0.0,
            grading_blending: 1.0,
            grading_balance: 0.0,
            sharpness: 0.0,
            clarity: 0.0,
            structure: 0.0,
            dehaze: 0.0,
            luma_nr: 0.0,
            color_nr: 0.0,
            ca_red_cyan: 0.0,
            ca_blue_yellow: 0.0,
            vignette_amount: 0.0,
            vignette_midpoint: 0.5,
            vignette_roundness: 0.0,
            vignette_feather: 0.5,
            grain_amount: 0.0,
            grain_size: 1.0,
            grain_roughness: 0.5,
            luma_curve: default_luma_curve(),
            red_curve: default_luma_curve(),
            green_curve: default_luma_curve(),
            blue_curve: default_luma_curve(),
        }
    }
}

impl RawEditorParams {
    /// Read the eight HSL bands in TStar order: red, orange, yellow, green, aqua, blue, purple, magenta.
    pub fn hsl_bands(&self) -> [HslAdjustment; 8] {
        [
            HslAdjustment { hue: self.hsl_red_hue, saturation: self.hsl_red_sat, luminance: self.hsl_red_lum },
            HslAdjustment { hue: self.hsl_orange_hue, saturation: self.hsl_orange_sat, luminance: self.hsl_orange_lum },
            HslAdjustment { hue: self.hsl_yellow_hue, saturation: self.hsl_yellow_sat, luminance: self.hsl_yellow_lum },
            HslAdjustment { hue: self.hsl_green_hue, saturation: self.hsl_green_sat, luminance: self.hsl_green_lum },
            HslAdjustment { hue: self.hsl_aqua_hue, saturation: self.hsl_aqua_sat, luminance: self.hsl_aqua_lum },
            HslAdjustment { hue: self.hsl_blue_hue, saturation: self.hsl_blue_sat, luminance: self.hsl_blue_lum },
            HslAdjustment { hue: self.hsl_purple_hue, saturation: self.hsl_purple_sat, luminance: self.hsl_purple_lum },
            HslAdjustment { hue: self.hsl_magenta_hue, saturation: self.hsl_magenta_sat, luminance: self.hsl_magenta_lum },
        ]
    }

    /// Set one component of one HSL band (`component`: 0 hue, 1 saturation, 2 luminance).
    pub fn set_hsl(&mut self, band: usize, component: usize, value: f32) -> bool {
        let slot = match (band, component) {
            (0, 0) => &mut self.hsl_red_hue,
            (0, 1) => &mut self.hsl_red_sat,
            (0, 2) => &mut self.hsl_red_lum,
            (1, 0) => &mut self.hsl_orange_hue,
            (1, 1) => &mut self.hsl_orange_sat,
            (1, 2) => &mut self.hsl_orange_lum,
            (2, 0) => &mut self.hsl_yellow_hue,
            (2, 1) => &mut self.hsl_yellow_sat,
            (2, 2) => &mut self.hsl_yellow_lum,
            (3, 0) => &mut self.hsl_green_hue,
            (3, 1) => &mut self.hsl_green_sat,
            (3, 2) => &mut self.hsl_green_lum,
            (4, 0) => &mut self.hsl_aqua_hue,
            (4, 1) => &mut self.hsl_aqua_sat,
            (4, 2) => &mut self.hsl_aqua_lum,
            (5, 0) => &mut self.hsl_blue_hue,
            (5, 1) => &mut self.hsl_blue_sat,
            (5, 2) => &mut self.hsl_blue_lum,
            (6, 0) => &mut self.hsl_purple_hue,
            (6, 1) => &mut self.hsl_purple_sat,
            (6, 2) => &mut self.hsl_purple_lum,
            (7, 0) => &mut self.hsl_magenta_hue,
            (7, 1) => &mut self.hsl_magenta_sat,
            (7, 2) => &mut self.hsl_magenta_lum,
            _ => return false,
        };
        *slot = value;
        true
    }
}

impl RawEditorParams {
    /// TStar `Params::isIdentity`: true when the pipeline would not change a pixel.
    /// The hue of the colour grading zones is deliberately not part of the test, as in
    /// TStar, because it alone changes nothing.
    pub fn is_identity(&self) -> bool {
        if self.exposure != 0.0 || self.brightness != 0.0 || self.contrast != 0.0 {
            return false;
        }
        if self.highlights != 0.0 || self.shadows != 0.0 || self.whites != 0.0 || self.blacks != 0.0 {
            return false;
        }
        if self.temperature != 0.0 || self.tint != 0.0 || self.saturation != 0.0 || self.vibrance != 0.0 {
            return false;
        }
        if self.sharpness != 0.0 || self.clarity != 0.0 || self.structure != 0.0 || self.dehaze != 0.0 {
            return false;
        }
        if self.ca_red_cyan != 0.0 || self.ca_blue_yellow != 0.0 {
            return false;
        }
        // AstroT deviation from TStar: TStar marked these "reserved" and excluded them from
        // isIdentity because its dialog had no sliders; AstroT wires the real RapidRAW
        // algorithm, so a non-zero NR amount is not an identity transform.
        if self.luma_nr != 0.0 || self.color_nr != 0.0 {
            return false;
        }
        if self.red_hue != 0.0 || self.green_hue != 0.0 || self.blue_hue != 0.0 {
            return false;
        }
        if self.red_sat != 0.0 || self.green_sat != 0.0 || self.blue_sat != 0.0 {
            return false;
        }
        if self.shadows_tint != 0.0 {
            return false;
        }
        if self.vignette_amount != 0.0 || self.grain_amount != 0.0 {
            return false;
        }
        if self.hsl_bands().iter().any(|h| h.hue != 0.0 || h.saturation != 0.0 || h.luminance != 0.0) {
            return false;
        }
        if self.shadows_sat != 0.0 || self.shadows_lum != 0.0 {
            return false;
        }
        if self.midtones_sat != 0.0 || self.midtones_lum != 0.0 {
            return false;
        }
        if self.highlights_sat != 0.0 || self.highlights_lum != 0.0 {
            return false;
        }
        is_default_curve(&self.luma_curve)
            && is_default_curve(&self.red_curve)
            && is_default_curve(&self.green_curve)
            && is_default_curve(&self.blue_curve)
    }
}

/// TStar `Processor::isDefaultCurve`: exactly two points at `(0, 0)` and `(255, 255)`.
pub fn is_default_curve(points: &[CurvePoint]) -> bool {
    if points.len() != 2 {
        return false;
    }
    points[0].x.abs() < 0.1 && points[0].y.abs() < 0.1 && (points[1].x - 255.0).abs() < 0.1 && (points[1].y - 255.0).abs() < 0.1
}

/// Accept either the canonical array of `{x, y}` points or the dialog's `x,y,x,y` text.
fn de_curve<'de, D>(d: D) -> std::result::Result<Vec<CurvePoint>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error as _;
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Repr {
        Points(Vec<CurvePoint>),
        Text(String),
    }
    match Repr::deserialize(d)? {
        Repr::Points(p) => Ok(p),
        Repr::Text(s) => {
            let mut vals = Vec::new();
            for tok in s.split(',') {
                let tok = tok.trim();
                if tok.is_empty() {
                    continue;
                }
                let v: f32 = tok.parse().map_err(|_| D::Error::custom(format!("{tok} is not a number")))?;
                vals.push(v);
            }
            if vals.len() < 4 || vals.len() % 2 != 0 {
                return Err(D::Error::custom("a curve needs at least two x,y control points"));
            }
            let mut out = Vec::with_capacity(vals.len() / 2);
            for pair in vals.chunks_exact(2) {
                out.push(CurvePoint { x: pair[0], y: pair[1] });
            }
            Ok(out)
        }
    }
}

#[inline]
fn get_luma(r: f32, g: f32, b: f32) -> f32 {
    r * LUMA_R + g * LUMA_G + b * LUMA_B
}

/// GLSL `smoothstep` as TStar defines it (no clamp of the edges, so reversed edges work).
#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Linear RGB to HSV; hue in `[0, 360)`, saturation and value in `[0, 1]`.
fn rgb_to_hsv(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let c_max = r.max(g).max(b);
    let c_min = r.min(g).min(b);
    let delta = c_max - c_min;
    let mut h = 0.0f32;
    if delta > 0.0 {
        if c_max == r {
            h = 60.0 * ((g - b) / delta % 6.0);
        } else if c_max == g {
            h = 60.0 * (((b - r) / delta) + 2.0);
        } else {
            h = 60.0 * (((r - g) / delta) + 4.0);
        }
    }
    if h < 0.0 {
        h += 360.0;
    }
    let s = if c_max > 0.0 { delta / c_max } else { 0.0 };
    (h, s, c_max)
}

/// HSV to linear RGB; hue in `[0, 360)`.
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (f32, f32, f32) {
    let c = v * s;
    let x = c * (1.0 - (h / 60.0 % 2.0 - 1.0).abs());
    let m = v - c;
    let (rp, gp, bp) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    (rp + m, gp + m, bp + m)
}

/// Deterministic hash noise (TStar `Processor::hashNoise`, GLSL hash pattern).
pub fn hash_noise(x: f32, y: f32) -> f32 {
    let mut p3x = (x * 0.1031).abs() % 1.0;
    let mut p3y = (y * 0.1031).abs() % 1.0;
    let mut p3z = p3x;
    let dot = p3x * (p3y + 33.33) + p3y * (p3z + 33.33) + p3z * (p3x + 33.33);
    p3x = (p3x + dot).abs() % 1.0;
    p3y = (p3y + dot).abs() % 1.0;
    p3z = (p3z + dot).abs() % 1.0;
    ((p3x + p3y) * p3z).abs() % 1.0
}

/// Quintic-interpolated gradient noise in `[-1, 1]` (TStar `Processor::gradientNoise`).
pub fn gradient_noise(px: f32, py: f32) -> f32 {
    let ix = px.floor();
    let iy = py.floor();
    let fx = px - ix;
    let fy = py - iy;
    let ux = fx * fx * fx * (fx * (fx * 6.0 - 15.0) + 10.0);
    let uy = fy * fy * fy * (fy * (fy * 6.0 - 15.0) + 10.0);
    let h = |ax: f32, ay: f32| -> f32 { ((ax * 12.9898 + ay * 78.233).sin() * 43758.545).abs() % 1.0 };
    let n00 = h(ix, iy);
    let n10 = h(ix + 1.0, iy);
    let n01 = h(ix, iy + 1.0);
    let n11 = h(ix + 1.0, iy + 1.0);
    let nx0 = n00 + ux * (n10 - n00);
    let nx1 = n01 + ux * (n11 - n01);
    (nx0 + uy * (nx1 - nx0)) * 2.0 - 1.0
}

// ----------------------------------------------------------------------------- blur

/// TStar `Processor::computeBlurredLuma`: three H+V box passes of the luminance plane.
fn blurred_luma(img: &Image, radius: usize) -> Vec<f32> {
    let (w, h, ch) = (img.width(), img.height(), img.channels());
    let np = w * h;
    let d = img.data();
    let mut luma = vec![0.0f32; np];
    crate::parx::each_mut_enum(&mut luma[..np], |i, luma_at| {
        (*luma_at) = if ch >= 3 { get_luma(d[i], d[np + i], d[2 * np + i]) } else { d[i] };
    });
    let mut temp = vec![0.0f32; np];
    for _ in 0..3 {
        box_blur_h(&luma, &mut temp, w, h, radius);
        box_blur_v(&temp, &mut luma, w, h, radius);
    }
    luma
}

fn box_blur_h(src: &[f32], dst: &mut [f32], w: usize, h: usize, radius: usize) {
    if w == 0 || h == 0 {
        return;
    }
    crate::parx::chunks_mut_enum(&mut dst[..w * h], w, |y, drow| {
        let srow = &src[y * w..(y + 1) * w];
        let mut sum = 0.0f32;
        let mut count = 0usize;
        let mut x = 0usize;
        while x <= radius && x < w {
            sum += srow[x];
            count += 1;
            x += 1;
        }
        for x in 0..w {
            drow[x] = sum / count as f32;
            let right = x + radius + 1;
            if right < w {
                sum += srow[right];
                count += 1;
            }
            if x >= radius {
                sum -= srow[x - radius];
                count -= 1;
            }
        }
    });
}

fn box_blur_v(src: &[f32], dst: &mut [f32], w: usize, h: usize, radius: usize) {
    if w == 0 || h == 0 {
        return;
    }
    if w * h < crate::parx::MIN_LEN {
        crate::parx::simd(|| {
            for x in 0..w {
                let mut sum = 0.0f32;
                let mut count = 0usize;
                let mut y = 0usize;
                while y <= radius && y < h {
                    sum += src[y * w + x];
                    count += 1;
                    y += 1;
                }
                for y in 0..h {
                    dst[y * w + x] = sum / count as f32;
                    let bottom = y + radius + 1;
                    if bottom < h {
                        sum += src[bottom * w + x];
                        count += 1;
                    }
                    if y >= radius {
                        sum -= src[(y - radius) * w + x];
                        count -= 1;
                    }
                }
            }
        });
        return;
    }
    let mut col_out = vec![0.0f32; w * h];
    crate::parx::chunks_mut_enum(&mut col_out, h, |x, col| {
        let mut sum = 0.0f32;
        let mut count = 0usize;
        let mut y = 0usize;
        while y <= radius && y < h {
            sum += src[y * w + x];
            count += 1;
            y += 1;
        }
        for y in 0..h {
            col[y] = sum / count as f32;
            let bottom = y + radius + 1;
            if bottom < h {
                sum += src[bottom * w + x];
                count += 1;
            }
            if y >= radius {
                sum -= src[(y - radius) * w + x];
                count -= 1;
            }
        }
    });
    crate::parx::chunks_mut_enum(&mut dst[..w * h], w, |y, drow| {
        for x in 0..w {
            drow[x] = col_out[x * h + y];
        }
    });
}

// ----------------------------------------------------------------------------- per-pixel

fn apply_linear_exposure(r: &mut f32, g: &mut f32, b: &mut f32, exposure: f32) {
    if exposure == 0.0 {
        return;
    }
    let mult = astrot_stats::platform::powf(2.0f32, exposure);
    *r *= mult;
    *g *= mult;
    *b *= mult;
}

fn apply_filmic_exposure(r: &mut f32, g: &mut f32, b: &mut f32, brightness: f32) {
    if brightness == 0.0 {
        return;
    }
    const RATIONAL_CURVE_MIX: f32 = 0.95;
    const MIDTONE_STRENGTH: f32 = 1.2;
    let orig_luma = get_luma(*r, *g, *b);
    if orig_luma.abs() < 0.00001 {
        return;
    }
    let direct_adj = brightness * (1.0 - RATIONAL_CURVE_MIX);
    let rational_adj = brightness * RATIONAL_CURVE_MIX;
    let scale = astrot_stats::platform::powf(2.0f32, direct_adj);
    let k = astrot_stats::platform::powf(2.0f32, -rational_adj * MIDTONE_STRENGTH);
    let luma_abs = orig_luma.abs();
    let luma_floor = luma_abs.floor();
    let luma_fract = luma_abs - luma_floor;
    let shaped_fract = luma_fract / (luma_fract + (1.0 - luma_fract) * k);
    let shaped_luma = luma_floor + shaped_fract;
    let sign = if orig_luma >= 0.0 { 1.0 } else { -1.0 };
    let new_luma = sign * shaped_luma * scale;
    let total_luma_scale = new_luma / orig_luma;
    let mut chroma_scale = total_luma_scale.abs().powf(0.8);
    if total_luma_scale < 0.0 {
        chroma_scale = -chroma_scale;
    }
    *r = new_luma + (*r - orig_luma) * chroma_scale;
    *g = new_luma + (*g - orig_luma) * chroma_scale;
    *b = new_luma + (*b - orig_luma) * chroma_scale;
}

fn get_shadow_mult(luma: f32, sh: f32) -> f32 {
    if sh == 0.0 {
        return 1.0;
    }
    let safe_luma = luma.max(0.0001);
    const LIMIT: f32 = 0.38;
    if safe_luma < LIMIT {
        let x = safe_luma / LIMIT;
        let mask = (1.0 - x).powf(1.35);
        let factor = astrot_stats::platform::powf(2.0f32, sh * 1.25).clamp(0.2, 4.5);
        (1.0 - mask) + mask * factor
    } else {
        1.0
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_tonal_adjustments(
    r: &mut f32,
    g: &mut f32,
    b: &mut f32,
    blurred_luma_in: f32,
    contrast: f32,
    shadows: f32,
    whites: f32,
    blacks: f32,
) {
    let mut blurred_luma = blurred_luma_in;
    if whites != 0.0 {
        let white_level = 1.0 - whites * 0.25;
        let w_mult = 1.0 / white_level.max(0.01);
        *r *= w_mult;
        *g *= w_mult;
        *b *= w_mult;
        blurred_luma *= w_mult;
    }
    if blacks != 0.0 {
        let black_point_shift = -blacks * 0.12;
        let apply_black_point = |val: f32| -> f32 {
            if black_point_shift > 0.0 {
                ((val - black_point_shift) / (1.0 - black_point_shift)).max(0.0)
            } else {
                val * (1.0 + black_point_shift) - black_point_shift
            }
        };
        *r = apply_black_point(*r);
        *g = apply_black_point(*g);
        *b = apply_black_point(*b);
        blurred_luma = apply_black_point(blurred_luma);
    }
    let pixel_luma = get_luma(r.max(0.0), g.max(0.0), b.max(0.0));
    let safe_pixel_luma = pixel_luma.max(0.0001);
    let safe_blurred_luma = blurred_luma.max(0.0001);
    let perc_pixel = safe_pixel_luma.sqrt();
    let perc_blurred = safe_blurred_luma.sqrt();
    let edge_diff = (perc_pixel - perc_blurred).abs();
    let halo_prot = smoothstep(0.05, 0.25, edge_diff);
    if shadows != 0.0 {
        let spatial_mult = get_shadow_mult(safe_blurred_luma, shadows);
        let pixel_mult = get_shadow_mult(safe_pixel_luma, shadows);
        let final_mult = spatial_mult + halo_prot * (pixel_mult - spatial_mult);
        *r *= final_mult;
        *g *= final_mult;
        *b *= final_mult;
    }
    if contrast != 0.0 {
        let safe_r = r.max(0.0);
        let safe_g = g.max(0.0);
        let safe_b = b.max(0.0);
        const GAMMA: f32 = 2.2;
        let p_r = safe_r.powf(1.0 / GAMMA).clamp(0.0, 1.0);
        let p_g = safe_g.powf(1.0 / GAMMA).clamp(0.0, 1.0);
        let p_b = safe_b.powf(1.0 / GAMMA).clamp(0.0, 1.0);
        let strength = astrot_stats::platform::powf(2.0f32, contrast * 1.25);
        let curve_channel =
            |p: f32| -> f32 { if p < 0.5 { 0.5 * (2.0 * p).powf(strength) } else { 1.0 - 0.5 * (2.0 * (1.0 - p)).powf(strength) } };
        let c_r = curve_channel(p_r).powf(GAMMA);
        let c_g = curve_channel(p_g).powf(GAMMA);
        let c_b = curve_channel(p_b).powf(GAMMA);
        let m_r = smoothstep(1.0, 1.01, safe_r);
        let m_g = smoothstep(1.0, 1.01, safe_g);
        let m_b = smoothstep(1.0, 1.01, safe_b);
        *r = c_r + m_r * (*r - c_r);
        *g = c_g + m_g * (*g - c_g);
        *b = c_b + m_b * (*b - c_b);
    }
}

fn apply_highlights(r: &mut f32, g: &mut f32, b: &mut f32, highlights: f32) {
    if highlights == 0.0 {
        return;
    }
    let pixel_luma = get_luma(r.max(0.0), g.max(0.0), b.max(0.0));
    let safe_pixel_luma = pixel_luma.max(0.0001);
    let mask_input = (safe_pixel_luma * 1.5).tanh();
    let hl_mask = smoothstep(0.3, 0.95, mask_input);
    if hl_mask < 0.001 {
        return;
    }
    let luma = pixel_luma;
    let (adj_r, adj_g, adj_b);
    if highlights < 0.0 {
        let new_luma = if luma <= 1.0 {
            let gamma = 1.0 - highlights * 1.75;
            luma.powf(gamma)
        } else {
            let excess = luma - 1.0;
            let comp_str = -highlights * 6.0;
            let comp_excess = excess / (1.0 + excess * comp_str);
            1.0 + comp_excess
        };
        let ratio = new_luma / luma.max(0.0001);
        let mut ar = *r * ratio;
        let mut ag = *g * ratio;
        let mut ab = *b * ratio;
        let desat_amt = smoothstep(1.0, 10.0, luma);
        ar += desat_amt * (new_luma - ar);
        ag += desat_amt * (new_luma - ag);
        ab += desat_amt * (new_luma - ab);
        adj_r = ar;
        adj_g = ag;
        adj_b = ab;
    } else {
        let factor = astrot_stats::platform::powf(2.0f32, highlights * 1.75);
        adj_r = *r * factor;
        adj_g = *g * factor;
        adj_b = *b * factor;
    }
    *r += hl_mask * (adj_r - *r);
    *g += hl_mask * (adj_g - *g);
    *b += hl_mask * (adj_b - *b);
}

fn apply_white_balance(r: &mut f32, g: &mut f32, b: &mut f32, temp: f32, tnt: f32) {
    if temp == 0.0 && tnt == 0.0 {
        return;
    }
    let t_r = 1.0 + temp * 0.20;
    let t_g = 1.0 + temp * 0.05;
    let t_b = 1.0 - temp * 0.20;
    let tn_r = 1.0 + tnt * 0.25;
    let tn_g = 1.0 - tnt * 0.25;
    let tn_b = 1.0 + tnt * 0.25;
    *r *= t_r * tn_r;
    *g *= t_g * tn_g;
    *b *= t_b * tn_b;
}

#[allow(clippy::too_many_arguments)]
fn apply_color_calibration(
    r: &mut f32,
    g: &mut f32,
    b: &mut f32,
    red_hue: f32,
    green_hue: f32,
    blue_hue: f32,
    red_sat: f32,
    green_sat: f32,
    blue_sat: f32,
    shadows_tint: f32,
) {
    if red_hue == 0.0 && green_hue == 0.0 && blue_hue == 0.0 && red_sat == 0.0 && green_sat == 0.0 && blue_sat == 0.0 && shadows_tint == 0.0
    {
        return;
    }
    let (mut orig_r, mut orig_g, mut orig_b) = (*r, *g, *b);
    if red_hue != 0.0 {
        let amount = red_hue.abs().clamp(0.0, 1.0);
        let sign = if red_hue < 0.0 { -1.0 } else { 1.0 };
        *r = orig_r * (1.0 - amount * 0.30) + orig_g * amount * 0.30 * sign;
        *g = orig_g * (1.0 + amount * 0.15 * sign);
        *b = orig_b * (1.0 - amount * 0.15 * sign);
        orig_r = *r;
        orig_g = *g;
        orig_b = *b;
    }
    if green_hue != 0.0 {
        let amount = green_hue.abs().clamp(0.0, 1.0);
        let sign = if green_hue < 0.0 { -1.0 } else { 1.0 };
        *r = orig_r * (1.0 - amount * 0.15 * sign);
        *g = orig_g * (1.0 - amount * 0.30) + orig_b * amount * 0.30 * sign;
        *b = orig_b * (1.0 + amount * 0.15 * sign);
        orig_r = *r;
        orig_g = *g;
        orig_b = *b;
    }
    if blue_hue != 0.0 {
        let amount = blue_hue.abs().clamp(0.0, 1.0);
        let sign = if blue_hue < 0.0 { -1.0 } else { 1.0 };
        *r = orig_r * (1.0 + amount * 0.15 * sign);
        *g = orig_g * (1.0 - amount * 0.15 * sign);
        *b = orig_b * (1.0 - amount * 0.30) + orig_r * amount * 0.30 * sign;
    }
    let luma = get_luma(*r, *g, *b);
    if red_sat != 0.0 {
        *r = luma + (*r - luma) * (1.0 + red_sat);
    }
    if green_sat != 0.0 {
        *g = luma + (*g - luma) * (1.0 + green_sat);
    }
    if blue_sat != 0.0 {
        *b = luma + (*b - luma) * (1.0 + blue_sat);
    }
    if shadows_tint != 0.0 {
        let pix_luma = get_luma(*r, *g, *b);
        let shadow_mask = smoothstep(0.3, 0.0, pix_luma);
        let tint_r = shadows_tint * 0.15;
        let tint_b = -shadows_tint * 0.15;
        *r += tint_r * shadow_mask;
        *b += tint_b * shadow_mask;
    }
}

fn apply_creative_color(r: &mut f32, g: &mut f32, b: &mut f32, sat: f32, vib: f32) {
    let mut luma = get_luma(*r, *g, *b);
    if sat != 0.0 {
        *r = luma + (*r - luma) * (1.0 + sat);
        *g = luma + (*g - luma) * (1.0 + sat);
        *b = luma + (*b - luma) * (1.0 + sat);
    }
    if vib == 0.0 {
        return;
    }
    let c_max = r.max(*g).max(*b);
    let c_min = r.min(*g).min(*b);
    let delta = c_max - c_min;
    if delta < 0.02 {
        return;
    }
    let current_sat = delta / c_max.max(0.001);
    luma = get_luma(*r, *g, *b);
    if vib > 0.0 {
        let sat_mask = 1.0 - smoothstep(0.4, 0.9, current_sat);
        let (h2, _s2, _v2) = rgb_to_hsv(*r, *g, *b);
        let skin_center = 25.0f32;
        let hue_dist = (h2 - skin_center).abs().min(360.0 - (h2 - skin_center).abs());
        let is_skin = smoothstep(35.0, 10.0, hue_dist);
        let skin_dampen = 1.0 - is_skin * 0.6;
        let amount = vib * sat_mask * skin_dampen * 3.0;
        *r = luma + (*r - luma) * (1.0 + amount);
        *g = luma + (*g - luma) * (1.0 + amount);
        *b = luma + (*b - luma) * (1.0 + amount);
    } else {
        let desat_mask = 1.0 - smoothstep(0.2, 0.8, current_sat);
        let amount = vib * desat_mask;
        *r = luma + (*r - luma) * (1.0 + amount);
        *g = luma + (*g - luma) * (1.0 + amount);
        *b = luma + (*b - luma) * (1.0 + amount);
    }
}

fn get_raw_hsl_influence(hue: f32, center: f32, width: f32) -> f32 {
    let dist = (hue - center).abs().min(360.0 - (hue - center).abs());
    const SHARPNESS: f32 = 1.5;
    let falloff = dist / (width * 0.5);
    (-SHARPNESS * falloff * falloff).exp()
}

fn apply_hsl_panel(r: &mut f32, g: &mut f32, b: &mut f32, hsl: &[HslAdjustment; 8]) {
    if (*r - *g).abs() < 0.001 && (*g - *b).abs() < 0.001 {
        return;
    }
    let (h, s, v) = rgb_to_hsv(*r, *g, *b);
    let orig_luma = get_luma(*r, *g, *b);
    let sat_mask = smoothstep(0.05, 0.20, s);
    let lum_weight = smoothstep(0.0, 1.0, s);
    if sat_mask < 0.001 && lum_weight < 0.001 {
        return;
    }
    let mut raw = [0.0f32; 8];
    let mut total = 0.0f32;
    for i in 0..8 {
        raw[i] = get_raw_hsl_influence(h, HSL_RANGES[i].0, HSL_RANGES[i].1);
        total += raw[i];
    }
    if total < 0.0001 {
        return;
    }
    let mut total_hue_shift = 0.0f32;
    let mut total_sat_mult = 0.0f32;
    let mut total_lum_adj = 0.0f32;
    for i in 0..8 {
        let norm = raw[i] / total;
        let hue_sat_infl = norm * sat_mask;
        let luma_infl = norm * lum_weight;
        total_hue_shift += hsl[i].hue * 2.0 * hue_sat_infl;
        total_sat_mult += hsl[i].saturation * hue_sat_infl;
        total_lum_adj += hsl[i].luminance * luma_infl;
    }
    if s * (1.0 + total_sat_mult) < 0.0001 {
        let final_luma = orig_luma * (1.0 + total_lum_adj);
        *r = final_luma;
        *g = final_luma;
        *b = final_luma;
        return;
    }
    let new_h = (h + total_hue_shift + 360.0) % 360.0;
    let new_s = (s * (1.0 + total_sat_mult)).clamp(0.0, 1.0);
    let (nr, ng, nb) = hsv_to_rgb(new_h, new_s, v);
    *r = nr;
    *g = ng;
    *b = nb;
    let new_luma = get_luma(*r, *g, *b);
    let target_luma = orig_luma * (1.0 + total_lum_adj);
    if new_luma > 0.0001 {
        let ratio = target_luma / new_luma;
        *r *= ratio;
        *g *= ratio;
        *b *= ratio;
    } else {
        let v2 = target_luma.max(0.0);
        *r = v2;
        *g = v2;
        *b = v2;
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_color_grading(
    r: &mut f32,
    g: &mut f32,
    b: &mut f32,
    shadows: &ColorGradeSettings,
    midtones: &ColorGradeSettings,
    highlights: &ColorGradeSettings,
    blending: f32,
    balance: f32,
) {
    let luma = get_luma(r.max(0.0), g.max(0.0), b.max(0.0));
    const BASE_SHADOW_CROSSOVER: f32 = 0.1;
    const BASE_HIGH_CROSSOVER: f32 = 0.5;
    const BALANCE_RANGE: f32 = 0.5;
    let shadow_crossover = BASE_SHADOW_CROSSOVER + (-balance).max(0.0) * BALANCE_RANGE;
    let high_crossover = BASE_HIGH_CROSSOVER - balance.max(0.0) * BALANCE_RANGE;
    let feather = 0.2 * blending;
    let final_shadow_crossover = shadow_crossover.min(high_crossover - 0.01);
    let shadow_mask = 1.0 - smoothstep(final_shadow_crossover - feather, final_shadow_crossover + feather, luma);
    let high_mask = smoothstep(high_crossover - feather, high_crossover + feather, luma);
    let mid_mask = (1.0 - shadow_mask - high_mask).max(0.0);
    let apply_tint = |grade: &ColorGradeSettings, mask: f32, sat_str: f32, lum_str: f32, r: &mut f32, g: &mut f32, b: &mut f32| {
        if grade.saturation > 0.001 {
            let (t_r, t_g, t_b) = hsv_to_rgb(grade.hue, 1.0, 1.0);
            *r += (t_r - 0.5) * grade.saturation * mask * sat_str;
            *g += (t_g - 0.5) * grade.saturation * mask * sat_str;
            *b += (t_b - 0.5) * grade.saturation * mask * sat_str;
        }
        *r += grade.luminance * mask * lum_str;
        *g += grade.luminance * mask * lum_str;
        *b += grade.luminance * mask * lum_str;
    };
    apply_tint(shadows, shadow_mask, 0.3, 0.5, r, g, b);
    apply_tint(midtones, mid_mask, 0.6, 0.8, r, g, b);
    apply_tint(highlights, high_mask, 0.8, 1.0, r, g, b);
}

fn apply_dehaze(r: &mut f32, g: &mut f32, b: &mut f32, amount: f32) {
    if amount == 0.0 {
        return;
    }
    const A_R: f32 = 0.95;
    const A_G: f32 = 0.97;
    const A_B: f32 = 1.0;
    if amount > 0.0 {
        let dark = r.min(*g).min(*b);
        let trans_est = 1.0 - dark;
        let t = (1.0 - amount * trans_est).max(0.1);
        let rec_r = (*r - A_R) / t + A_R;
        let rec_g = (*g - A_G) / t + A_G;
        let rec_b = (*b - A_B) / t + A_B;
        *r += amount * (rec_r - *r);
        *g += amount * (rec_g - *g);
        *b += amount * (rec_b - *b);
        *r = 0.5 + (*r - 0.5) * (1.0 + amount * 0.15);
        *g = 0.5 + (*g - 0.5) * (1.0 + amount * 0.15);
        *b = 0.5 + (*b - 0.5) * (1.0 + amount * 0.15);
        let luma = get_luma(*r, *g, *b);
        *r = luma + (*r - luma) * (1.0 + amount * 0.1);
        *g = luma + (*g - luma) * (1.0 + amount * 0.1);
        *b = luma + (*b - luma) * (1.0 + amount * 0.1);
    } else {
        let aa = amount.abs() * 0.7;
        *r += aa * (A_R - *r);
        *g += aa * (A_G - *g);
        *b += aa * (A_B - *b);
    }
}

fn apply_local_contrast(r: &mut f32, g: &mut f32, b: &mut f32, blurred_luma: f32, amount: f32, mode: u8, is_raw: bool) {
    if amount == 0.0 {
        return;
    }
    let center_luma = get_luma(*r, *g, *b);
    let shadow_threshold = if is_raw { 0.1 } else { 0.03 };
    let shadow_prot = smoothstep(0.0, shadow_threshold, center_luma);
    let hl_prot = 1.0 - smoothstep(0.9, 1.0, center_luma);
    let mid_mask = shadow_prot * hl_prot;
    if mid_mask < 0.001 {
        return;
    }
    // TStar calls applyLocalContrast with the same blurred value in all three channels and
    // recombines it with the Rec.709 weights, which is not the identity in single precision.
    let blurred_luma = get_luma(blurred_luma, blurred_luma, blurred_luma);
    let safe_center = center_luma.max(0.0001);
    let safe_blurred = blurred_luma.max(0.0001);
    let (final_r, final_g, final_b);
    if amount < 0.0 {
        let proj = safe_blurred / safe_center;
        let b_r = *r * proj;
        let b_g = *g * proj;
        let b_b = *b * proj;
        let mut ba = -amount;
        if mode == 0 {
            ba *= 0.5;
        }
        final_r = *r + ba * (b_r - *r);
        final_g = *g + ba * (b_g - *g);
        final_b = *b + ba * (b_b - *b);
    } else {
        let log_ratio = (safe_center / safe_blurred).log2();
        let mut eff_amount = amount;
        if mode == 0 {
            let edge_mag = log_ratio.abs();
            let norm_edge = (edge_mag / 3.0).clamp(0.0, 1.0);
            let edge_damp = 1.0 - norm_edge.sqrt();
            eff_amount = amount * edge_damp * 0.8;
        }
        let contrast_factor = astrot_stats::platform::powf(2.0f32, log_ratio * eff_amount);
        final_r = *r * contrast_factor;
        final_g = *g * contrast_factor;
        final_b = *b * contrast_factor;
    }
    *r += mid_mask * (final_r - *r);
    *g += mid_mask * (final_g - *g);
    *b += mid_mask * (final_b - *b);
}

// ----------------------------------------------------------------------------- curves

fn interpolate_cubic_hermite(x: f32, p1: &CurvePoint, p2: &CurvePoint, m1: f32, m2: f32) -> f32 {
    let dx = p2.x - p1.x;
    if dx <= 0.0 {
        return p1.y;
    }
    let t = (x - p1.x) / dx;
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    h00 * p1.y + h10 * m1 * dx + h01 * p2.y + h11 * m2 * dx
}

/// TStar `Processor::applyCurve`: piecewise cubic Hermite with Fritsch-Carlson tangents.
pub fn apply_curve(val: f32, points: &[CurvePoint]) -> f32 {
    let count = points.len();
    if count < 2 {
        return val;
    }
    let x = val * 255.0;
    if x <= points[0].x {
        return points[0].y / 255.0;
    }
    if x >= points[count - 1].x {
        return points[count - 1].y / 255.0;
    }
    for i in 0..count - 1 {
        let p1 = points[i];
        let p2 = points[i + 1];
        if x <= p2.x {
            let i0 = i.saturating_sub(1);
            let i3 = (i + 2).min(count - 1);
            let p0 = points[i0];
            let p3 = points[i3];
            let delta_before = (p1.y - p0.y) / (p1.x - p0.x).max(0.001);
            let delta_current = (p2.y - p1.y) / (p2.x - p1.x).max(0.001);
            let delta_after = (p3.y - p2.y) / (p3.x - p2.x).max(0.001);
            let mut tangent_p1;
            let mut tangent_p2;
            if i == 0 {
                tangent_p1 = delta_current;
            } else {
                tangent_p1 = if delta_before * delta_current <= 0.0 { 0.0 } else { (delta_before + delta_current) / 2.0 };
            }
            if i + 1 == count - 1 {
                tangent_p2 = delta_current;
            } else {
                tangent_p2 = if delta_current * delta_after <= 0.0 { 0.0 } else { (delta_current + delta_after) / 2.0 };
            }
            if delta_current != 0.0 {
                let alpha = tangent_p1 / delta_current;
                let beta = tangent_p2 / delta_current;
                if alpha * alpha + beta * beta > 9.0 {
                    let tau = 3.0 / (alpha * alpha + beta * beta).sqrt();
                    tangent_p1 *= tau;
                    tangent_p2 *= tau;
                }
            }
            let result_y = interpolate_cubic_hermite(x, &p1, &p2, tangent_p1, tangent_p2);
            return (result_y / 255.0).clamp(0.0, 1.0);
        }
    }
    points[count - 1].y / 255.0
}

fn apply_all_curves(
    r: &mut f32,
    g: &mut f32,
    b: &mut f32,
    luma: &[CurvePoint],
    red: &[CurvePoint],
    green: &[CurvePoint],
    blue: &[CurvePoint],
) {
    let red_def = is_default_curve(red);
    let green_def = is_default_curve(green);
    let blue_def = is_default_curve(blue);
    let rgb_active = !red_def || !green_def || !blue_def;
    if rgb_active {
        let g_r = apply_curve(*r, red);
        let g_g = apply_curve(*g, green);
        let g_b = apply_curve(*b, blue);
        let luma_initial = get_luma(*r, *g, *b);
        let luma_target = apply_curve(luma_initial, luma);
        let luma_graded = get_luma(g_r, g_g, g_b);
        if luma_graded > 0.001 {
            let ratio = luma_target / luma_graded;
            *r = g_r * ratio;
            *g = g_g * ratio;
            *b = g_b * ratio;
        } else {
            *r = luma_target;
            *g = luma_target;
            *b = luma_target;
        }
        let max_comp = r.max(*g).max(*b);
        if max_comp > 1.0 {
            *r /= max_comp;
            *g /= max_comp;
            *b /= max_comp;
        }
    } else {
        *r = apply_curve(*r, luma);
        *g = apply_curve(*g, luma);
        *b = apply_curve(*b, luma);
    }
}

// ----------------------------------------------------------------------------- effects

#[allow(clippy::too_many_arguments)]
fn apply_vignette(
    r: &mut f32,
    g: &mut f32,
    b: &mut f32,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    amount: f32,
    midpoint: f32,
    roundness: f32,
    feather: f32,
) {
    if amount == 0.0 {
        return;
    }
    let aspect = h as f32 / w as f32;
    let uv_x = (x as f32 / w as f32 - 0.5) * 2.0;
    let uv_y = (y as f32 / h as f32 - 0.5) * 2.0;
    let v_round = 1.0 - roundness;
    let uv_rx = if uv_x >= 0.0 { 1.0 } else { -1.0 } * uv_x.abs().powf(v_round);
    let uv_ry = if uv_y >= 0.0 { 1.0 } else { -1.0 } * uv_y.abs().powf(v_round);
    let d = (uv_rx * uv_rx + uv_ry * uv_ry * aspect * aspect).sqrt() * 0.5;
    let v_feather = feather * 0.5;
    let mask = smoothstep(midpoint - v_feather, midpoint + v_feather, d);
    if amount < 0.0 {
        let mult = 1.0 + amount * mask;
        *r *= mult;
        *g *= mult;
        *b *= mult;
    } else {
        *r += amount * mask * (1.0 - *r);
        *g += amount * mask * (1.0 - *g);
        *b += amount * mask * (1.0 - *b);
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_grain(r: &mut f32, g: &mut f32, b: &mut f32, x: usize, y: usize, amount: f32, size: f32, roughness: f32, scale: f32) {
    if amount <= 0.0 {
        return;
    }
    let luma = get_luma(*r, *g, *b).max(0.0);
    let luma_mask = smoothstep(0.0, 0.15, luma) * (1.0 - smoothstep(0.6, 1.0, luma));
    let freq = (1.0 / size.max(0.1)) / scale;
    let base_x = x as f32 * freq;
    let base_y = y as f32 * freq;
    let rough_x = x as f32 * freq * 0.6 + 5.2;
    let rough_y = y as f32 * freq * 0.6 + 1.3;
    let noise_base = gradient_noise(base_x, base_y);
    let noise_rough = gradient_noise(rough_x, rough_y);
    let noise = noise_base + roughness * (noise_rough - noise_base);
    let grain_val = noise * amount * 0.5 * luma_mask;
    *r += grain_val;
    *g += grain_val;
    *b += grain_val;
}

/// TStar `Processor::applyChromaticAberration`: radial red and blue channel shift.
fn apply_chromatic_aberration(data: &mut [f32], np: usize, w: usize, h: usize, ca_rc: f32, ca_by: f32) {
    if ca_rc.abs() < 0.000001 && ca_by.abs() < 0.000001 {
        return;
    }
    let orig = data.to_vec();
    let cx = w as f32 / 2.0;
    let cy = h as f32 / 2.0;
    let (r_plane, rest) = data.split_at_mut(np);
    let (g_plane, b_rest) = rest.split_at_mut(np);
    let b_plane = &mut b_rest[..np];
    crate::parx::chunks_mut_enum3(r_plane, g_plane, b_plane, w, |y, r_row, g_row, b_row| {
        let dy = y as f32 - cy;
        let row_base = y * w;
        for x in 0..w {
            let dx = x as f32 - cx;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < 0.001 {
                continue;
            }
            let dir_x = dx / dist;
            let dir_y = dy / dist;
            let red_shift_x = dir_x * dist * ca_rc;
            let red_shift_y = dir_y * dist * ca_rc;
            let rx = ((x as f32 - red_shift_x).round() as i64).clamp(0, w as i64 - 1) as usize;
            let ry = ((y as f32 - red_shift_y).round() as i64).clamp(0, h as i64 - 1) as usize;
            let blue_shift_x = dir_x * dist * ca_by;
            let blue_shift_y = dir_y * dist * ca_by;
            let bx = ((x as f32 - blue_shift_x).round() as i64).clamp(0, w as i64 - 1) as usize;
            let by = ((y as f32 - blue_shift_y).round() as i64).clamp(0, h as i64 - 1) as usize;
            r_row[x] = orig[ry * w + rx];
            g_row[x] = orig[np + row_base + x];
            b_row[x] = orig[2 * np + by * w + bx];
        }
    });
}

// ----------------------------------------------------------------------------- pipeline

/// Apply the full TStar RawEditor pipeline in place.
pub fn apply(img: &mut Image, p: &RawEditorParams) -> Result<()> {
    if p.is_identity() {
        return Ok(());
    }
    let (w, h, ch) = (img.width(), img.height(), img.channels());
    let np = w * h;
    let needs_blur = p.contrast != 0.0
        || p.shadows != 0.0
        || p.blacks != 0.0
        || p.highlights != 0.0
        || p.sharpness != 0.0
        || p.clarity != 0.0
        || p.structure != 0.0;
    const REF_DIM: f32 = 1080.0;
    let scale = ((w.min(h)) as f32 / REF_DIM).max(0.1);
    let mut tonal_blurred = Vec::new();
    let mut sharpness_blurred = Vec::new();
    let mut clarity_blurred = Vec::new();
    let mut structure_blurred = Vec::new();
    if needs_blur {
        let tonal_radius = ((20.0 * scale) as usize).max(2);
        tonal_blurred = blurred_luma(img, tonal_radius);
        if p.sharpness != 0.0 {
            let r = ((3.0 * scale) as usize).max(1);
            sharpness_blurred = blurred_luma(img, r);
        }
        if p.clarity != 0.0 {
            let r = ((30.0 * scale) as usize).max(2);
            clarity_blurred = blurred_luma(img, r);
        }
        if p.structure != 0.0 {
            let r = ((5.0 * scale) as usize).max(1);
            structure_blurred = blurred_luma(img, r);
        }
    }
    if ch >= 3 {
        let d = img.data_mut();
        apply_chromatic_aberration(d, np, w, h, p.ca_red_cyan, p.ca_blue_yellow);
    }
    // RapidRAW noise reduction: first spatial edit stage, applied to the pre-edit frame
    // (the function snapshots the buffer internally exactly as the GPU shader taps the
    // unchanged input texture). Full resolution: RapidRAW preview scale = 1.0.
    if p.luma_nr.abs() >= 0.001 || p.color_nr.abs() >= 0.001 {
        crate::raw_editor_nr::apply_noise_reduction(img.data_mut(), w, h, ch, p.luma_nr, p.color_nr, 1.0);
    }
    let hsl_bands = p.hsl_bands();
    let needs_hsl = hsl_bands.iter().any(|b| b.hue != 0.0 || b.saturation != 0.0 || b.luminance != 0.0);
    let needs_cg = p.shadows_sat != 0.0
        || p.shadows_lum != 0.0
        || p.midtones_sat != 0.0
        || p.midtones_lum != 0.0
        || p.highlights_sat != 0.0
        || p.highlights_lum != 0.0;
    let needs_curves = !is_default_curve(&p.luma_curve)
        || !is_default_curve(&p.red_curve)
        || !is_default_curve(&p.green_curve)
        || !is_default_curve(&p.blue_curve);
    let d = img.data_mut();
    let process_pixel = |i: usize, mut r: f32, mut g: f32, mut b: f32| -> (f32, f32, f32) {
        let y = i / w;
        let x = i % w;
        apply_linear_exposure(&mut r, &mut g, &mut b, p.exposure);
        apply_white_balance(&mut r, &mut g, &mut b, p.temperature, p.tint);
        apply_filmic_exposure(&mut r, &mut g, &mut b, p.brightness);
        apply_dehaze(&mut r, &mut g, &mut b, p.dehaze);
        if p.contrast != 0.0 || p.shadows != 0.0 || p.whites != 0.0 || p.blacks != 0.0 {
            let blurred = if tonal_blurred.is_empty() { get_luma(r, g, b) } else { tonal_blurred[i] };
            apply_tonal_adjustments(&mut r, &mut g, &mut b, blurred, p.contrast, p.shadows, p.whites, p.blacks);
        }
        if p.highlights != 0.0 {
            apply_highlights(&mut r, &mut g, &mut b, p.highlights);
        }
        apply_color_calibration(
            &mut r,
            &mut g,
            &mut b,
            p.red_hue,
            p.green_hue,
            p.blue_hue,
            p.red_sat,
            p.green_sat,
            p.blue_sat,
            p.shadows_tint,
        );
        if needs_hsl {
            apply_hsl_panel(&mut r, &mut g, &mut b, &hsl_bands);
        }
        if needs_cg {
            apply_color_grading(
                &mut r,
                &mut g,
                &mut b,
                &ColorGradeSettings { hue: p.shadows_hue, saturation: p.shadows_sat, luminance: p.shadows_lum },
                &ColorGradeSettings { hue: p.midtones_hue, saturation: p.midtones_sat, luminance: p.midtones_lum },
                &ColorGradeSettings { hue: p.highlights_hue, saturation: p.highlights_sat, luminance: p.highlights_lum },
                p.grading_blending,
                p.grading_balance,
            );
        }
        apply_creative_color(&mut r, &mut g, &mut b, p.saturation, p.vibrance);
        if p.sharpness != 0.0 && !sharpness_blurred.is_empty() {
            let bl = sharpness_blurred[i];
            apply_local_contrast(&mut r, &mut g, &mut b, bl, p.sharpness * 2.5, 0, true);
        }
        if p.clarity != 0.0 && !clarity_blurred.is_empty() {
            let bl = clarity_blurred[i];
            apply_local_contrast(&mut r, &mut g, &mut b, bl, p.clarity * 0.5, 1, true);
        }
        if p.structure != 0.0 && !structure_blurred.is_empty() {
            let bl = structure_blurred[i];
            apply_local_contrast(&mut r, &mut g, &mut b, bl, p.structure * 0.5, 1, true);
        }
        r = linear_to_srgb(r);
        g = linear_to_srgb(g);
        b = linear_to_srgb(b);
        if needs_curves {
            apply_all_curves(&mut r, &mut g, &mut b, &p.luma_curve, &p.red_curve, &p.green_curve, &p.blue_curve);
        }
        apply_vignette(
            &mut r,
            &mut g,
            &mut b,
            x,
            y,
            w,
            h,
            p.vignette_amount,
            p.vignette_midpoint,
            p.vignette_roundness,
            p.vignette_feather,
        );
        apply_grain(&mut r, &mut g, &mut b, x, y, p.grain_amount, p.grain_size, p.grain_roughness, scale);
        r = srgb_to_linear(r).clamp(0.0, 1.0);
        g = srgb_to_linear(g).clamp(0.0, 1.0);
        b = srgb_to_linear(b).clamp(0.0, 1.0);
        (r, g, b)
    };
    if ch >= 3 {
        let (r_plane, rest) = d.split_at_mut(np);
        let (g_plane, b_rest) = rest.split_at_mut(np);
        let b_plane = &mut b_rest[..np];
        crate::parx::each_mut_enum3(r_plane, g_plane, b_plane, |i, r_out, g_out, b_out| {
            let (r, g, b) = process_pixel(i, *r_out, *g_out, *b_out);
            *r_out = r;
            *g_out = g;
            *b_out = b;
        });
    } else {
        crate::parx::each_mut_enum(&mut d[..np], |i, v_out| {
            let v = *v_out;
            let (r, g, b) = process_pixel(i, v, v, v);
            *v_out = get_luma(r, g, b);
        });
    }
    Ok(())
}

#[inline]
fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn ramp(w: usize, h: usize, ch: usize) -> Image {
        let np = w * h;
        let mut d = vec![0.0f32; np * ch];
        for i in 0..np {
            let v = (i as f32 + 0.5) / np as f32;
            for c in 0..ch {
                d[c * np + i] = (v * (c as f32 * 0.3 + 1.0)).min(1.0);
            }
        }
        Image::from_planar(w, h, ch, d).unwrap()
    }

    #[test]
    fn identity_leaves_pixels_untouched() {
        let mut img = ramp(7, 5, 3);
        let before = img.data().to_vec();
        apply(&mut img, &RawEditorParams::default()).unwrap();
        assert_eq!(img.data(), before.as_slice());
    }

    #[test]
    fn exposure_is_a_power_of_two() {
        let mut img = Image::from_planar(1, 1, 3, vec![0.1, 0.2, 0.4]).unwrap();
        let p = RawEditorParams { exposure: 1.0, ..Default::default() };
        apply(&mut img, &p).unwrap();
        // The pipeline ends in sRGB and back; the ratio in linear light must stay 2.
        let ratio = img.data()[0] / 0.1;
        assert!((ratio - 2.0).abs() < 2e-3, "ratio {ratio}");
    }

    #[test]
    fn curves_are_monotone_and_bounded() {
        let curve = vec![
            CurvePoint { x: 0.0, y: 0.0 },
            CurvePoint { x: 64.0, y: 40.0 },
            CurvePoint { x: 192.0, y: 210.0 },
            CurvePoint { x: 255.0, y: 255.0 },
        ];
        let mut prev = -1.0f32;
        for i in 0..=100 {
            let v = apply_curve(i as f32 / 100.0, &curve);
            assert!((0.0..=1.0).contains(&v));
            assert!(v >= prev - 1e-6);
            prev = v;
        }
        assert!((apply_curve(0.5, &curve) - 0.5).abs() < 0.12);
    }

    #[test]
    fn mono_pipeline_keeps_a_single_channel() {
        let mut img = Image::from_planar(3, 2, 1, vec![0.05, 0.2, 0.4, 0.6, 0.8, 0.95]).unwrap();
        let p = RawEditorParams { contrast: 0.4, shadows: 0.3, ..Default::default() };
        apply(&mut img, &p).unwrap();
        assert_eq!(img.channels(), 1);
        assert_eq!(img.data().len(), 6);
        assert!(img.data().iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn grain_is_deterministic_and_vignette_darkens_corners() {
        let p = RawEditorParams { grain_amount: 0.5, vignette_amount: -0.6, ..Default::default() };
        let mut a = Image::filled(9, 9, 3, 0.5).unwrap();
        let mut b = Image::filled(9, 9, 3, 0.5).unwrap();
        apply(&mut a, &p).unwrap();
        apply(&mut b, &p).unwrap();
        assert_eq!(a.data(), b.data());
        let corner = a.get(0, 0, 0).unwrap();
        let centre = a.get(4, 4, 0).unwrap();
        assert!(corner < centre, "corner {corner} centre {centre}");
    }

    #[test]
    fn hsl_band_only_touches_its_hue() {
        let mut img = Image::from_planar(1, 1, 3, vec![0.8, 0.1, 0.1]).unwrap();
        let p = RawEditorParams { hsl_orange_lum: -1.0, ..RawEditorParams::default() };
        apply(&mut img, &p).unwrap();
        let red_before = 0.8f32;
        // The red pixel (hue 0) is outside the orange band, so it must stay near its value.
        let after = img.data()[0];
        assert!((after - red_before).abs() < 0.25, "after {after}");
    }

    #[test]
    fn invalid_sizes_are_rejected_by_the_image_type() {
        assert!(Image::new(0, 4, 3).is_err());
    }
}
