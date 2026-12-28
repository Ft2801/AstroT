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

//! What the live stacking adds to its running stack: the measure and the limits a frame must
//! meet (`-maxfwhm=`, `-minround=`, `-minstars=`), the weight of a frame against the first one
//! (`-weighted`), the stack of each filter of a mono camera (`-filters`) and their composition
//! in colour (`-palette=`).

use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};

/// One running stack of a session: its files `<base>NNNNN`, `<base>00001` holding the stack.
#[derive(Debug, Clone, Default)]
pub struct LiveStack {
    /// The filter of its frames (`L`, `R`, `G`, `B`, `Ha`, `OIII`, `SII` or the name in the
    /// header), empty for the one stack of a session without `-filters`.
    pub filter: String,
    /// The name of its files: `live_stack_`, or `live_<filter>_stack_`.
    pub base: String,
    /// The number of its next file (starts at 1, the first frame).
    pub index: u32,
    /// Frames in the stack.
    pub count: usize,
    /// The sum of the weights of its frames (the weight of the running stack).
    pub weight: f64,
    /// The statistics of its first frame, the reference of the normalisation.
    pub ref_stats: Option<Vec<astrot_seq::SeqStats>>,
}

impl LiveStack {
    pub(crate) fn new(filter: &str) -> Self {
        let base = if filter.is_empty() { "live_stack_".to_string() } else { format!("live_{}_stack_", file_tag(filter)) };
        Self { filter: filter.to_string(), base, index: 1, ..Self::default() }
    }

    /// The file of the running stack.
    pub(crate) fn stack_file(&self, ext: &str) -> String {
        format!("{}00001{ext}", self.base)
    }
}

/// The name of a filter as it can stand in a file name.
fn file_tag(filter: &str) -> String {
    let tag: String = filter.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    if tag.is_empty() { "none".into() } else { tag }
}

/// The limits a frame must meet to enter the stack; zero switches a limit off.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LiveCull {
    /// Largest mean FWHM of the stars, in pixels.
    pub max_fwhm: f32,
    /// Smallest roundness of the stars (minor over major axis, 1 is round).
    pub min_round: f32,
    /// Fewest stars found.
    pub min_stars: u32,
}

impl LiveCull {
    pub(crate) fn active(&self) -> bool {
        self.max_fwhm > 0.0 || self.min_round > 0.0 || self.min_stars > 0
    }

    /// Why a frame is refused, `None` when it meets every limit.
    pub(crate) fn refusal(&self, m: &LiveFrame) -> Option<String> {
        if self.max_fwhm > 0.0 && m.fwhm > self.max_fwhm {
            return Some(format!("FWHM {:.2} px over {:.2}", m.fwhm, self.max_fwhm));
        }
        if self.min_round > 0.0 && m.roundness < self.min_round {
            return Some(format!("roundness {:.2} under {:.2}", m.roundness, self.min_round));
        }
        if self.min_stars > 0 && m.stars < self.min_stars {
            return Some(format!("{} stars, fewer than {}", m.stars, self.min_stars));
        }
        None
    }
}

/// What happened to a frame of the session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LiveFrameStatus {
    /// In the stack.
    #[default]
    Stacked,
    /// Refused by a quality limit.
    Culled,
    /// The registration failed: not stacked.
    Failed,
}

/// One frame of the session and its measure (from the stars the registration found).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LiveFrame {
    /// Its place in the session, from 1.
    pub number: usize,
    /// Its file name.
    pub file: String,
    /// Its stack (the filter), empty without `-filters`.
    pub filter: String,
    /// Mean FWHM of its stars in pixels, 0 when unknown.
    pub fwhm: f32,
    /// Roundness of its stars, 0 when unknown.
    pub roundness: f32,
    /// Stars found (at most the 200 the registration keeps).
    pub stars: u32,
    /// Background level, in the 0 to 1 range.
    pub background: f32,
    /// Its weight in the stack (1 without `-weighted`), 0 when it was not stacked.
    pub weight: f32,
    pub status: LiveFrameStatus,
    /// Why it was not stacked.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

impl LiveFrame {
    /// The measure of the frame `index` (0 based) of a registered sequence.
    pub(crate) fn measure(&mut self, reg: &astrot_seq::RegParam) {
        self.fwhm = reg.fwhm;
        self.roundness = reg.roundness;
        self.stars = reg.number_of_stars.max(0) as u32;
        self.background = reg.background_lvl;
    }
}

/// The weight of a frame against the first one of the session: a frame whose stars are twice as
/// wide (weighted FWHM, which grows when stars are lost) counts a quarter. Bounded to 1/20..20
/// so that one odd measure cannot take over the stack.
pub(crate) fn quality_weight(ref_wfwhm: f32, wfwhm: f32) -> f64 {
    if !(ref_wfwhm > 0.0 && wfwhm > 0.0) {
        return 1.0;
    }
    let r = f64::from(ref_wfwhm) / f64::from(wfwhm);
    (r * r).clamp(0.05, 20.0)
}

/// The name of the filter in a FILTER header: the usual spellings of the broadband and
/// narrowband filters become `L`, `R`, `G`, `B`, `Ha`, `OIII`, `SII`; no header is `L`; any
/// other name is kept as it is written.
pub fn filter_key(header: Option<&str>) -> String {
    let raw = header.map(str::trim).unwrap_or_default();
    let flat: String = raw.chars().filter(|c| !matches!(c, ' ' | '-' | '_' | '\'')).collect::<String>().to_ascii_lowercase();
    match flat.as_str() {
        "" | "l" | "lum" | "lumi" | "luminance" | "clear" | "c" | "none" => "L".into(),
        "r" | "red" | "rd" => "R".into(),
        "g" | "green" | "grn" => "G".into(),
        "b" | "blue" | "bl" => "B".into(),
        "h" | "ha" | "halpha" | "hα" | "h3nm" | "ha3nm" | "ha7nm" => "Ha".into(),
        "o" | "o3" | "oiii" | "o33nm" | "oiii3nm" | "oiii7nm" => "OIII".into(),
        "s" | "s2" | "sii" | "s23nm" | "sii3nm" | "sii7nm" => "SII".into(),
        _ => raw.to_string(),
    }
}

/// How the stacks of the filters become one colour image.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LivePalette {
    /// Chosen from the filters there are: with SII red (Ha+SII)/2, green (SII+OIII)/2, blue
    /// OIII; with red, green or blue filters those three, OIII added to green and blue; with L
    /// and Ha or OIII, L mixed with Ha in red and with OIII in green and blue; with Ha and OIII
    /// red Ha, green and blue OIII; one filter alone stays grey. A luminance stack that the
    /// colours do not use gives the brightness of the colour image (LRGB).
    #[default]
    Natural,
    /// Red SII, green Ha, blue OIII.
    Sho,
    /// Red Ha, green and blue OIII.
    Hoo,
}

impl LivePalette {
    pub(crate) fn parse(v: &str) -> Result<Self> {
        match v.to_ascii_lowercase().as_str() {
            "natural" => Ok(Self::Natural),
            "sho" => Ok(Self::Sho),
            "hoo" => Ok(Self::Hoo),
            _ => Err(Error::param("start_ls", format!("unknown palette {v} (natural, sho, hoo)"))),
        }
    }
}

/// A stack brought to the level of the others: its background (median) and its noise (MAD) are
/// matched linearly to `(median, mad)`, so filters of very different brightness show together.
/// Pixels without data (zero) stay zero.
fn matched(plane: &[f32], to: (f64, f64)) -> Vec<f32> {
    let samples = astrot_stats::finite_samples(plane, true);
    let med = astrot_stats::median(&samples).unwrap_or(0.0);
    let mad = astrot_stats::mad(&samples, med).unwrap_or(0.0);
    let gain = if mad > 0.0 { to.1 / mad } else { 1.0 };
    crate::parx::map_collect(
        plane,
        |&v| if v == 0.0 || !v.is_finite() { 0.0 } else { (((f64::from(v) - med) * gain + to.0).max(0.0)) as f32 },
    )
}

/// The colours `r`, `g`, `b` with the brightness of the luminance stack `l`: every pixel is scaled
/// so that the mean of its three channels is the luminance; a pixel without colour takes it grey.
fn with_luminance(l: &[f32], r: Vec<f32>, g: Vec<f32>, b: Vec<f32>) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let px: Vec<[f32; 3]> = crate::parx::map_collect(&(0..l.len()).collect::<Vec<_>>()[..], |&i| {
        let mean = (r[i] + g[i] + b[i]) / 3.0;
        if mean > 1e-9 {
            let k = l[i] / mean;
            [r[i] * k, g[i] * k, b[i] * k]
        } else {
            [l[i]; 3]
        }
    });
    (px.iter().map(|p| p[0]).collect(), px.iter().map(|p| p[1]).collect(), px.iter().map(|p| p[2]).collect())
}

/// The colour image of the stacks of the filters (`(filter, mono stack)`), with `palette`.
/// A single stack, or filters the palette has no place for, give the stack itself.
pub fn compose(stacks: &[(String, Image)], palette: LivePalette) -> Result<Image> {
    let Some((_, first)) = stacks.first() else { return Err(Error::param("livestack", "no stack to compose")) };
    let (w, h) = (first.width(), first.height());
    if stacks.iter().any(|(_, s)| s.width() != w || s.height() != h || s.channels() != 1) {
        return Err(Error::param("livestack", "the stacks of the filters differ in size"));
    }
    // the common level: the mean background and noise of the stacks
    let levels: Vec<(f64, f64)> = stacks
        .iter()
        .map(|(_, s)| {
            let samples = astrot_stats::finite_samples(s.data(), true);
            let med = astrot_stats::median(&samples).unwrap_or(0.0);
            (med, astrot_stats::mad(&samples, med).unwrap_or(0.0))
        })
        .collect();
    let n = levels.len() as f64;
    let to = (levels.iter().map(|l| l.0).sum::<f64>() / n, levels.iter().map(|l| l.1).sum::<f64>() / n);
    let get = |key: &str| stacks.iter().find(|(k, _)| k == key).map(|(_, s)| matched(s.data(), to));
    let (l, r, g, b, ha, o, s) = (get("L"), get("R"), get("G"), get("B"), get("Ha"), get("OIII"), get("SII"));
    let zero = || vec![0.0f32; w * h];
    let mean2 = |a: &Option<Vec<f32>>, c: &Option<Vec<f32>>| match (a, c) {
        (Some(a), Some(c)) => crate::parx::map_collect(&a.iter().zip(c).collect::<Vec<_>>()[..], |(x, y)| (*x + *y) * 0.5),
        (Some(a), None) | (None, Some(a)) => a.clone(),
        (None, None) => zero(),
    };
    let plus = |a: &Option<Vec<f32>>, c: &Option<Vec<f32>>| match (a, c) {
        (Some(a), Some(c)) => crate::parx::map_collect(&a.iter().zip(c).collect::<Vec<_>>()[..], |(x, y)| *x + *y),
        (Some(a), None) | (None, Some(a)) => a.clone(),
        (None, None) => zero(),
    };
    let or_zero = |a: &Option<Vec<f32>>| a.clone().unwrap_or_else(zero);
    // the second value: the composition already holds the luminance stack
    let rgb: Option<([Vec<f32>; 3], bool)> = match palette {
        LivePalette::Sho if ha.is_some() || o.is_some() || s.is_some() => Some(([or_zero(&s), or_zero(&ha), or_zero(&o)], false)),
        LivePalette::Hoo if ha.is_some() || o.is_some() => Some(([or_zero(&ha), or_zero(&o), or_zero(&o)], false)),
        LivePalette::Natural if s.is_some() => Some(([mean2(&ha, &s), mean2(&s, &o), or_zero(&o)], false)),
        LivePalette::Natural if r.is_some() || g.is_some() || b.is_some() => Some(([or_zero(&r), plus(&g, &o), plus(&b, &o)], false)),
        LivePalette::Natural if l.is_some() && (ha.is_some() || o.is_some()) => {
            let lo = if o.is_some() { mean2(&l, &o) } else { or_zero(&l) };
            Some(([mean2(&l, &ha), lo.clone(), lo], true))
        }
        LivePalette::Natural if ha.is_some() && o.is_some() => Some(([or_zero(&ha), or_zero(&o), or_zero(&o)], false)),
        _ => None,
    };
    let mut out = match rgb {
        Some(([r, g, b], has_l)) => {
            let (r, g, b) = match (&l, has_l) {
                (Some(l), false) => with_luminance(l, r, g, b),
                _ => (r, g, b),
            };
            Image::from_planar(w, h, 3, [r, g, b].concat())?
        }
        // one filter, or filters no palette uses: the luminance, else the first stack
        None => Image::from_planar(w, h, 1, l.unwrap_or_else(|| first.data().to_vec()))?,
    };
    out.meta = first.meta.clone();
    out.meta.remove("FILTER");
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_filter_names_are_recognised() {
        for (h, k) in [
            (Some("Ha"), "Ha"),
            (Some("H-Alpha"), "Ha"),
            (Some(" oiii "), "OIII"),
            (Some("O3"), "OIII"),
            (Some("S-II"), "SII"),
            (Some("Red"), "R"),
            (Some("grn"), "G"),
            (Some("Blue"), "B"),
            (Some("Luminance"), "L"),
            (None, "L"),
            (Some("UV/IR Cut"), "UV/IR Cut"),
        ] {
            assert_eq!(filter_key(h), k, "{h:?}");
        }
        assert_eq!(LiveStack::new("UV/IR Cut").base, "live_UV_IR_Cut_stack_");
        assert_eq!(LiveStack::new("").base, "live_stack_");
    }

    #[test]
    fn the_weight_follows_the_square_of_the_sharpness() {
        assert!((quality_weight(3.0, 3.0) - 1.0).abs() < 1e-12);
        assert!((quality_weight(3.0, 6.0) - 0.25).abs() < 1e-12);
        assert!((quality_weight(3.0, 300.0) - 0.05).abs() < 1e-12);
        assert!((quality_weight(0.0, 3.0) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn the_limits_refuse_the_bad_frames_only() {
        let cull = LiveCull { max_fwhm: 5.0, min_round: 0.6, min_stars: 20 };
        let good = LiveFrame { fwhm: 3.0, roundness: 0.8, stars: 80, ..LiveFrame::default() };
        assert!(cull.refusal(&good).is_none());
        assert!(cull.refusal(&LiveFrame { fwhm: 7.0, ..good.clone() }).is_some_and(|r| r.contains("FWHM")));
        assert!(cull.refusal(&LiveFrame { roundness: 0.4, ..good.clone() }).is_some_and(|r| r.contains("roundness")));
        assert!(cull.refusal(&LiveFrame { stars: 5, ..good.clone() }).is_some_and(|r| r.contains("stars")));
        assert!(!LiveCull::default().active() && cull.active());
    }

    fn plane(v: f32, signal: f32) -> Image {
        let data = (0..64).map(|i| v + if i % 9 == 0 { signal } else { (i % 3) as f32 * 0.001 }).collect();
        Image::from_planar(8, 8, 1, data).unwrap()
    }

    #[test]
    fn the_filters_are_composed_on_one_level() {
        // Ha ten times brighter than OIII: after the match both have the same background
        let stacks = vec![("Ha".to_string(), plane(0.2, 0.5)), ("OIII".to_string(), plane(0.02, 0.05))];
        let hoo = compose(&stacks, LivePalette::Natural).unwrap();
        assert_eq!(hoo.channels(), 3);
        let (r, g, b) = (hoo.plane(0).unwrap(), hoo.plane(1).unwrap(), hoo.plane(2).unwrap());
        assert_eq!(g, b);
        let med = |p: &[f32]| astrot_stats::median(p).unwrap();
        assert!((med(r) - med(g)).abs() < 1e-3, "{} {}", med(r), med(g));
        // with SII the natural palette mixes the three
        let mut three = stacks.clone();
        three.push(("SII".to_string(), plane(0.05, 0.1)));
        let sho = compose(&three, LivePalette::Natural).unwrap();
        assert_eq!(sho.channels(), 3);
        // the direct SHO palette leaves red empty while there is no SII
        let sho = compose(&stacks, LivePalette::Sho).unwrap();
        assert!(sho.plane(0).unwrap().iter().all(|v| *v == 0.0));
        // one filter stays a mono image
        let one = compose(&stacks[..1], LivePalette::Natural).unwrap();
        assert_eq!(one.channels(), 1);
        // broadband filters with OIII: green and blue get it
        let rgb = vec![("R".to_string(), plane(0.1, 0.2)), ("G".to_string(), plane(0.1, 0.2)), ("B".to_string(), plane(0.1, 0.2))];
        assert_eq!(compose(&rgb, LivePalette::Natural).unwrap().channels(), 3);
        // L with Ha: both reach the image, Ha in red
        let lha = vec![("L".to_string(), plane(0.1, 0.2)), ("Ha".to_string(), plane(0.1, 0.6))];
        let img = compose(&lha, LivePalette::Natural).unwrap();
        assert_eq!(img.channels(), 3);
        let (r, g) = (img.plane(0).unwrap(), img.plane(1).unwrap());
        assert!(r[0] > g[0], "Ha brightens red: {} {}", r[0], g[0]);
        // L with R, G and B: the luminance gives the brightness of each pixel
        let mut lrgb = rgb.clone();
        lrgb.push(("L".to_string(), plane(0.1, 0.4)));
        let img = compose(&lrgb, LivePalette::Natural).unwrap();
        let mean = |img: &Image, i: usize| (img.plane(0).unwrap()[i] + img.plane(1).unwrap()[i] + img.plane(2).unwrap()[i]) / 3.0;
        let plain = compose(&rgb, LivePalette::Natural).unwrap();
        // pixel 0 is a star: the sharper L star makes it brighter than the colours alone
        assert!(mean(&img, 0) > mean(&plain, 0) * 1.2, "{} {}", mean(&img, 0), mean(&plain, 0));
    }
}
