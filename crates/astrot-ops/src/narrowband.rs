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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};

/// Hue of Ha 656 nm in degrees.
pub const HUE_HA: f64 = 4.0;
/// Hue of SII 672 nm in degrees.
pub const HUE_SII: f64 = 0.0;
/// Hue of OIII 496/501 nm in degrees.
pub const HUE_OIII: f64 = 156.0;

/// One narrowband layer: its colour, its weight and its levels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
/// The values are the doubles of the dialog: NumPy combines them in double and rounds each
/// combination once to single precision where it meets the pixels.
pub struct NbLayer {
    pub hue: f64,
    pub amount: f64,
    pub saturation: f64,
    pub black: f64,
    pub mid: f64,
    pub white: f64,
}

impl Default for NbLayer {
    fn default() -> Self {
        Self { hue: HUE_HA, amount: 1.0, saturation: 1.0, black: 0.0, mid: 0.5, white: 1.0 }
    }
}

impl NbLayer {
    /// A layer of the given hue with the defaults of the dialog for everything else.
    pub fn with_hue(hue: f64) -> Self {
        Self { hue, ..Self::default() }
    }

    /// `_apply_nb_screen`: the levels of the layer, its colour and its screen blend.
    pub fn apply(&self, out: &mut Image, mono: &Image) -> Result<()> {
        if !out.is_rgb() {
            return Err(Error::param("nb_integration", "The broadband frame must have three channels"));
        }
        if self.amount < 1e-4 {
            return Ok(());
        }
        if !(0.0..=360.0).contains(&self.hue) || !self.saturation.is_finite() || !self.amount.is_finite() {
            return Err(Error::param(
                "nb_integration",
                "The hue, the amount and the saturation of a layer must be finite numbers, the hue within 0 and 360",
            ));
        }
        let plane = mono_plane(mono);
        let (w, h) = (out.width(), out.height());
        let mut levelled: Vec<f32> = plane.into_iter().map(|m| self.levels(m)).collect();
        // A layer of another size is resampled after its levels (`cv2.resize`, INTER_AREA).
        if (mono.width(), mono.height()) != (w, h) {
            levelled = astrot_cv::fops::resize_area_any(&levelled, mono.width(), mono.height(), w, h);
        }
        let Some([pr, pg, pb]) = out.rgb_planes_mut() else {
            return Err(Error::param("nb_integration", "The broadband frame must have three channels"));
        };
        crate::parx::each_mut_enum3(
            &mut pr[..levelled.len()],
            &mut pg[..levelled.len()],
            &mut pb[..levelled.len()],
            |i, pr_at, pg_at, pb_at| {
                let m = levelled[i];
                let [cr, cg, cb] = colorize(m, self.hue);
                let (cr, cg, cb) = if self.saturation < 0.9999 {
                    let (s, rest) = (self.saturation as f32, (1.0 - self.saturation) as f32);
                    ((cr * s + m * rest).clamp(0.0, 1.0), (cg * s + m * rest).clamp(0.0, 1.0), (cb * s + m * rest).clamp(0.0, 1.0))
                } else {
                    (cr, cg, cb)
                };
                let amount = self.amount as f32;
                let cr = (cr * amount).clamp(0.0, 1.0);
                let cg = (cg * amount).clamp(0.0, 1.0);
                let cb = (cb * amount).clamp(0.0, 1.0);
                (*pr_at) = screen(*pr_at, cr);
                (*pg_at) = screen(*pg_at, cg);
                (*pb_at) = screen(*pb_at, cb);
            },
        );
        Ok(())
    }

    /// The levels of the dialog: `(m - black) / (white - black)` through the midtone curve.
    ///
    /// The identity is left alone, as the reference does, so a layer at the default levels
    /// keeps every value it was given.
    pub fn levels(&self, m: f32) -> f32 {
        if self.black <= 0.0 && (self.mid - 0.5).abs() <= 1e-4 && self.white >= 1.0 {
            return m.clamp(0.0, 1.0);
        }
        let mut white = self.white;
        if white <= self.black + 1e-8 {
            white = self.black + 1e-8;
        }
        let t = ((m - self.black as f32) / (white - self.black) as f32).clamp(0.0, 1.0);
        mtf_vect(t, self.mid)
    }
}

/// `_mtf_vect` of `histogram_transform_pro`: the midtone transfer function of the levels bars
/// of the reference, with its degenerate midtones and its exact midpoint.
///
/// `m` is a Python float: `2m - 1` and `m - 1` are rounded once to single precision, and
/// `np.isclose(x, m, atol=1e-6)` compares `|x - m|` in single precision with `1e-6 + 1e-5 |m|`.
pub fn mtf_vect(x: f32, m: f64) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if m <= 0.0 {
        return 0.0;
    }
    if m >= 1.0 {
        return 1.0;
    }
    let mf = m as f32;
    let mut y = if x <= 0.0 {
        0.0
    } else if x >= 1.0 {
        1.0
    } else {
        let denom = (2.0 * m - 1.0) as f32 * x - mf;
        if denom.abs() > 1e-10 { (((m - 1.0) as f32 * x) / denom).clamp(0.0, 1.0) } else { 0.0 }
    };
    if (x - mf).abs() <= (1e-6 + 1e-5 * m.abs()) as f32 || x == mf {
        y = 0.5;
    }
    y
}

/// `_ensure_mono`: the grey plane of a frame, the television luminance for a colour one.
pub fn mono_plane(img: &Image) -> Vec<f32> {
    let n = img.pixel_count();
    let mut out = Vec::with_capacity(n);
    if img.channels() >= 3 {
        let planes: Vec<&[f32]> = (0..3).filter_map(|c| img.plane(c)).collect();
        if planes.len() == 3 {
            #[allow(clippy::needless_range_loop)]
            for i in 0..n {
                let r = planes[0][i].clamp(0.0, 1.0);
                let g = planes[1][i].clamp(0.0, 1.0);
                let b = planes[2][i].clamp(0.0, 1.0);
                out.push(0.2989 * r + 0.5870 * g + 0.1140 * b);
            }
            let _ = &planes;
        }
    } else if let Some(p) = img.plane(0) {
        out.extend(p.iter().map(|v| v.clamp(0.0, 1.0)));
    }
    out
}

/// `_colorize`: the value coloured with the hue of the layer, full value and saturation.
pub fn colorize(v: f32, hue_deg: f64) -> [f32; 3] {
    let h = hue_deg.rem_euclid(360.0);
    let sector = (h / 60.0) as i32;
    let hi = sector % 6;
    let f = h / 60.0 - f64::from(sector);
    let p = 0.0_f32;
    let q = v * (1.0 - f) as f32;
    let t = v * f as f32;
    let rgb = match hi {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    };
    [rgb[0].clamp(0.0, 1.0), rgb[1].clamp(0.0, 1.0), rgb[2].clamp(0.0, 1.0)]
}

/// `_screen`: the light of the two layers adds, never past white.
pub fn screen(a: f32, b: f32) -> f32 {
    (a + b - a * b).clamp(0.0, 1.0)
}

/// The integration itself: the base frame and the layers in the order they are composited.
pub fn integrate(rgb: &Image, layers: &[(Image, NbLayer)]) -> Result<Image> {
    if !rgb.is_rgb() {
        return Err(Error::param("nb_integration", "The broadband frame must have three channels"));
    }
    let mut out = rgb.clone();
    for (mono, layer) in layers {
        layer.apply(&mut out, mono)?;
    }
    out.clamp01();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: usize, h: usize, value: f32) -> Image {
        Image::filled(w, h, 1, value).expect("the frame")
    }

    #[test]
    fn the_hues_are_the_ones_of_the_reference() {
        assert_eq!(colorize(0.5, HUE_SII), [0.5, 0.0, 0.0]);
        // Ha is 4 degrees, a hair into the second sector of the spectrum.
        let ha = colorize(0.5, HUE_HA);
        assert!((ha[0] - 0.5).abs() < 1e-6, "{ha:?}");
        assert!(ha[1] > 0.02 && ha[1] < 0.05, "{ha:?}");
        assert_eq!(ha[2], 0.0);
        // OIII is 156 degrees, a cyan green.
        let oiii = colorize(0.5, HUE_OIII);
        assert!(oiii[1] > 0.4 && oiii[0] < 0.2, "{oiii:?}");
    }

    #[test]
    fn a_grey_plane_is_the_television_luminance() {
        let mut img = Image::new(1, 1, 3).expect("the frame");
        let _ = img.set(0, 0, 0, 0.2);
        let _ = img.set(0, 0, 1, 0.4);
        let _ = img.set(0, 0, 2, 0.6);
        let m = mono_plane(&img);
        let expected = 0.2989 * 0.2 + 0.5870 * 0.4 + 0.1140 * 0.6;
        assert!((m[0] - expected).abs() < 1e-6, "{} vs {}", m[0], expected);
    }

    #[test]
    fn the_screen_blend_only_brightens() {
        assert!((screen(0.0, 0.5) - 0.5).abs() < 1e-7);
        assert!((screen(0.5, 0.5) - 0.75).abs() < 1e-7);
        assert!((screen(1.0, 0.3) - 1.0).abs() < 1e-7);
        assert!((screen(0.2, 0.4) - (0.2 + 0.4 - 0.08)).abs() < 1e-7);
    }

    #[test]
    fn the_levels_are_the_identity_at_the_defaults() {
        let layer = NbLayer::default();
        assert!((layer.levels(0.37) - 0.37).abs() < 1e-7);
        let darker = NbLayer { black: 0.1, mid: 0.5, white: 0.9, ..NbLayer::default() };
        assert!((darker.levels(0.1) - 0.0).abs() < 1e-6);
        assert!((darker.levels(0.9) - 1.0).abs() < 1e-6);
        let midtone = NbLayer { black: 0.0, mid: 0.25, white: 1.0, ..NbLayer::default() };
        assert!(midtone.levels(0.5) > 0.5);
    }

    #[test]
    fn the_levelled_screen_matches_the_reference_numbers() {
        // The three values `_apply_nb_screen` of the reference returns for a 0.1 grey frame
        // and a 0.4 layer at hue 4, amount 0.5, saturation 0.5 and levels 0.1/0.4/0.9.
        let layer = NbLayer { hue: 4.0, amount: 0.5, saturation: 0.5, black: 0.1, mid: 0.4, white: 0.9 };
        let levelled = layer.levels(0.4);
        assert!((levelled - 0.4736842).abs() < 1e-6, "{levelled}");
        let [cr, cg, cb] = colorize(levelled, layer.hue);
        let blend = |c: f32| {
            let v = (c * layer.saturation as f32 + levelled * (1.0 - layer.saturation) as f32).clamp(0.0, 1.0);
            screen(0.1, (v * layer.amount as f32).clamp(0.0, 1.0))
        };
        assert!((blend(cr) - 0.3131579).abs() < 1e-6, "{}", blend(cr));
        assert!((blend(cg) - 0.2136842).abs() < 1e-6, "{}", blend(cg));
        assert!((blend(cb) - 0.2065789).abs() < 1e-6, "{}", blend(cb));
        // The same numbers the reference gives at the default levels, hue 156 and amount 1.
        let layer = NbLayer { hue: 156.0, ..NbLayer::default() };
        let l = layer.levels(0.4);
        let [r, g, b] = colorize(l, layer.hue);
        assert!((screen(0.1, r) - 0.1).abs() < 1e-7);
        assert!((screen(0.1, g) - 0.46).abs() < 1e-6);
        assert!((screen(0.1, b) - 0.316).abs() < 1e-6);
    }

    #[test]
    fn a_layer_brightens_the_frame_with_its_colour() {
        let rgb = Image::filled(4, 3, 3, 0.1).expect("the frame");
        let layer = NbLayer { hue: HUE_OIII, ..NbLayer::default() };
        let out = integrate(&rgb, &[(frame(4, 3, 0.5), layer)]).expect("the integration");
        let green = out.get(1, 1, 1).expect("a sample");
        let red = out.get(1, 1, 0).expect("a sample");
        assert!(green > red, "{green} vs {red}");
        assert!(green <= 1.0);
    }

    #[test]
    fn a_black_layer_changes_nothing_and_another_size_is_resampled() {
        let rgb = Image::filled(4, 3, 3, 0.2).expect("the frame");
        let out = integrate(&rgb, &[(frame(4, 3, 0.0), NbLayer::default())]).expect("the integration");
        for c in 0..3 {
            assert!((out.get(2, 2, c).expect("a sample") - 0.2).abs() < 1e-7);
        }
        // A layer of another size is brought to the size of the colour frame, as the dialog does.
        let out = integrate(&rgb, &[(frame(2, 3, 0.5), NbLayer::default())]).expect("the integration");
        assert_eq!((out.width(), out.height()), (4, 3));
        assert!(out.get(3, 2, 0).expect("a sample") > 0.2);
        let mono_base = Image::filled(4, 3, 1, 0.2).expect("the frame");
        assert!(integrate(&mono_base, &[]).is_err());
    }
}
