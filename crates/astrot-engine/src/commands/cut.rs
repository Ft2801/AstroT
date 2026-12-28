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
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
//
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::cfmt::fmt_g;
use astrot_core::{Error, Image, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cfa::{self, Bayer};
use super::misc::strtod_prefix;
use super::sequence::load_sequence;
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

// ------------------------------------------------------------------------- the cut

/// What `-layer=` asks for: one channel, the luminance of the three, or the three of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum CutLayer {
    Red,
    Green,
    Blue,
    Luminance,
    Color,
}

/// the engine `cut_struct` (`src/gui/cut.c`, `src/core/command.c` `parse_cut_args`): the two ends of
/// the line, in display coordinates with `y` counted from the top of the image, and the options
/// of `profile` and `seqprofile`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Cut {
    /// Name of the sequence, for `seqprofile`.
    sequence: Option<String>,
    #[serde(default = "minus_one_pair", deserialize_with = "de_pair")]
    from: [f64; 2],
    #[serde(default = "minus_one_pair", deserialize_with = "de_pair")]
    to: [f64; 2],
    tri: bool,
    cfa: bool,
    savedat: bool,
    arcsec: bool,
    /// `-width=`: how many samples are averaged across the line.
    width: f64,
    /// `-spacing=`: how far the two side cuts of `-tri` are.
    spacing: f64,
    #[serde(default, deserialize_with = "de_layer")]
    layer: Option<CutLayer>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_string")]
    filename: Option<String>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_string")]
    title: Option<String>,
}

/// The value both ends of the line start from (`initialize_cut_struct`).
const fn minus_one_pair() -> [f64; 2] {
    [-1.0, -1.0]
}

/// The two ends of the line: the line carries them as `-from=x,y`, the window as one text row.
fn de_pair<'de, D>(d: D) -> std::result::Result<[f64; 2], D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(match v {
        Some(serde_json::Value::String(s)) => read_cut_pair(&s).ok_or_else(|| serde::de::Error::custom(format!("{s} is not a pair")))?,
        Some(serde_json::Value::Array(_)) => {
            serde_json::from_value(v.clone().unwrap_or(serde_json::Value::Null)).map_err(serde::de::Error::custom)?
        }
        _ => minus_one_pair(),
    })
}

/// The layer of a profile: the window says "automatic" with an empty value.
fn de_layer<'de, D>(d: D) -> std::result::Result<Option<CutLayer>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(match v {
        Some(serde_json::Value::String(s)) if !s.is_empty() => {
            Some(serde_json::from_value(serde_json::Value::String(s)).map_err(serde::de::Error::custom)?)
        }
        _ => None,
    })
}

impl Cut {
    /// the engine `initialize_cut_struct`.
    fn new(sequence: Option<&str>) -> Self {
        Self {
            sequence: sequence.map(str::to_string),
            from: [-1.0, -1.0],
            to: [-1.0, -1.0],
            tri: false,
            cfa: false,
            savedat: false,
            arcsec: false,
            width: 1.0,
            spacing: 1.0,
            layer: None,
            filename: None,
            title: None,
        }
    }

    /// the engine `cut_struct_is_valid`: every check it makes, in its order, on an image of `rx` x
    /// `ry` pixels and `nb_layers` channels.
    fn validate(&self, rx: usize, ry: usize, nb_layers: usize) -> Result<()> {
        let vport = vport(self, nb_layers);
        let colour = vport.colour;
        let fail = |m: &str| Error::param("profile", m);
        if self.tri && self.cfa {
            return Err(fail("Error: CFA mode and tri-profile are mutually exclusive."));
        }
        if self.tri && colour {
            return Err(fail("Error: color plot and tri-profile are mutually exclusive."));
        }
        if nb_layers == 1 && colour {
            return Err(fail("Error: mono image is loaded: color mode is unavailable."));
        }
        if nb_layers == 1 && vport.layer > 0 {
            return Err(fail("Error: mono image is loaded: colored layers cannot be specified."));
        }
        if self.cfa && colour {
            return Err(fail("Error: color plot and CFA mode are mutually exclusive."));
        }
        if self.from == self.to {
            return Err(fail("Error: start and finish points are the same."));
        }
        // Only the outer edge is checked: a negative coordinate is not rejected.
        let inside = |p: [f64; 2]| p[0] <= (rx - 1) as f64 && p[1] <= (ry - 1) as f64;
        if !inside(self.from) || !inside(self.to) {
            return Err(fail("Error: profile line endpoint outside image dimensions."));
        }
        if self.spacing != 1.0 && !self.tri {
            return Err(fail("Error: spacing is set but tri-profile mode is not selected."));
        }
        if vport.layer < 0 || vport.layer > nb_layers as i32 {
            return Err(fail("Error: layer out of range."));
        }
        Ok(())
    }

    /// `-cfa` needs a mono image with a Bayer pattern, as `parse_cut_args` checks it.
    fn validate_cfa(&self, img: &Image) -> Result<()> {
        if !self.cfa {
            return Ok(());
        }
        if img.channels() > 1 || cfa::validated_bayer(img).is_none() {
            return Err(Error::param("profile", "Error: CFA mode cannot be used with color images or mono images with no Bayer pattern."));
        }
        Ok(())
    }
}

/// the engine `cut_struct.vport` and `.mode`: which samples the series are read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Vport {
    layer: i32,
    colour: bool,
}

/// `parse_cut_args`: the default is the three channels of a colour image and the only one of a
/// mono image, `-layer=` choosing instead.
fn vport(cut: &Cut, nb_layers: usize) -> Vport {
    let mono = Vport { layer: 0, colour: false };
    match cut.layer {
        Some(CutLayer::Red) => Vport { layer: 0, colour: false },
        Some(CutLayer::Green) => Vport { layer: 1, colour: false },
        Some(CutLayer::Blue) => Vport { layer: 2, colour: false },
        Some(CutLayer::Luminance) => Vport { layer: if nb_layers == 1 { 0 } else { 3 }, colour: false },
        Some(CutLayer::Color) => Vport { layer: 0, colour: true },
        None if nb_layers == 1 => mono,
        None => Vport { layer: 3, colour: true },
    }
}

/// the engine `cut_make_title`: the title of the plot, `-title=` or a default one. A title ending in
/// `()` is numbered with the frame of the sequence it belongs to.
fn title(cut: &Cut, frame: Option<(usize, usize)>) -> String {
    let Some(t) = cut.title.as_deref() else {
        return "Intensity Profile".to_string();
    };
    match (t.strip_suffix(')'), frame) {
        (Some(head), Some((i, n))) => format!("{head}({} / {})", i + 1, n),
        _ => t.to_string(),
    }
}

/// the engine `read_cut_pair`: two unsigned integers separated by a comma.
fn read_cut_pair(s: &str) -> Option<[f64; 2]> {
    let (a, b) = s.split_once(',')?;
    let unsigned = |t: &str| {
        let end = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
        let digits = t.get(..end).filter(|d| !d.is_empty())?;
        digits.parse::<u64>().ok().map(|v| v as f64)
    };
    Some([unsigned(a)?, unsigned(b)?])
}

/// `parse_cut_args` from `word[1]` on (`word[2]` for a sequence, whose first argument is its
/// name).
fn parse_cut(args: &[String], sequence: Option<&str>) -> Result<Cut> {
    let mut cut = Cut::new(sequence);
    let bad = |m: &str| Error::param("profile", m);
    for word in args {
        if word.starts_with("-tri") {
            cut.tri = true;
        } else if word.starts_with("-cfa") {
            cut.cfa = true;
        } else if word.starts_with("-savedat") {
            cut.savedat = true;
        } else if word.starts_with("-arcsec") {
            cut.arcsec = true;
        } else if let Some(v) = word.strip_prefix("-width=") {
            cut.width = strtod_prefix(v).ok_or_else(|| bad("Error: could not parse -width value."))?;
        } else if let Some(v) = word.strip_prefix("-spacing=") {
            cut.spacing = strtod_prefix(v).ok_or_else(|| bad("Error: could not parse -spacing value."))?;
        } else if let Some(v) = word.strip_prefix("-layer=") {
            let v = v.to_ascii_lowercase();
            cut.layer = Some(if v.starts_with("red") {
                CutLayer::Red
            } else if v.starts_with("green") {
                CutLayer::Green
            } else if v.starts_with("blue") {
                CutLayer::Blue
            } else if v.starts_with("lum") {
                CutLayer::Luminance
            } else if v.starts_with("col") {
                CutLayer::Color
            } else {
                return Err(bad("Incorrect option follows -layer=, aborting."));
            });
        } else if let Some(v) = word.strip_prefix("-from=") {
            cut.from = read_cut_pair(v).ok_or_else(|| bad("Error: Could not parse -from values."))?;
        } else if let Some(v) = word.strip_prefix("-to=") {
            cut.to = read_cut_pair(v).ok_or_else(|| bad("Error: Could not parse -to values."))?;
        } else if let Some(v) = word.strip_prefix("-filename=") {
            if sequence.is_some() {
                return Err(bad("Error: this option cannot be used for sequences."));
            }
            cut.filename = Some(v.to_string());
            cut.savedat = true;
        } else if let Some(v) = word.strip_prefix("-title=") {
            if !v.is_empty() {
                cut.title = Some(v.to_string());
            }
        } else {
            return Err(bad(&format!("Unknown option: {word}")));
        }
    }
    Ok(cut)
}

// ------------------------------------------------------------------------- sampling

/// the engine `bilinear` (`src/core/arithm.c`): the sample at `x, y` of a `w` x `h` plane, the four
/// around it weighted by their distance, coordinates outside the plane being clamped to its
/// border.
fn bilinear(d: &[f32], w: usize, h: usize, x: f64, y: f64) -> f64 {
    // the engine `bilinear(float *x, int w, int h, float i, float j)`: the position arrives as
    // float and the whole weighting is done in float.
    let (w, h) = (w as i64, h as i64);
    let (fi, fj) = (x as f32, y as f32);
    let (i, j) = (fi as i64, fj as i64);
    let at = |c: i64, r: i64| d[(r.clamp(0, h - 1) * w + c.clamp(0, w - 1)) as usize];
    let (xoff, yoff) = (fi - i as f32, fj - j as f32);
    let v = (at(i, j) * (1.0 - xoff) * (1.0 - yoff))
        + (at(i, j + 1) * (1.0 - xoff) * yoff)
        + (at(i + 1, j) * xoff * (1.0 - yoff))
        + (at(i + 1, j + 1) * xoff * yoff);
    f64::from(v)
}

/// the engine `nointerp`: `num` samples taken across the line, the halves of `num` on either side,
/// each the whole sample nearest to the point; a sample outside the plane is Not A Number, as
/// in the engine.
#[allow(clippy::too_many_arguments)]
fn nointerp(d: &[f32], w: usize, h: usize, x: f64, y: f64, num: f64, dx: f64, dy: f64) -> f64 {
    let hw = ((num - 1.0) / 2.0) as i64;
    let (ix, iy, idx, idy) = (x as i64, y as i64, dx as i64, dy as i64);
    let (w1, h1) = (w as i64 - 1, h as i64 - 1);
    let mut sum = 0.0;
    for k in -hw..=hw {
        let (cx, cy) = (ix + k * idy, iy + k * idx);
        // `nointerpf`: the sample, or NAN outside of the plane.
        sum += if cx < 0 || cx > w1 || cy < 0 || cy > h1 { f64::NAN } else { f64::from(d[(cy as usize) * w + cx as usize]) };
    }
    sum / num
}

/// the engine `interp`: the same samples read by bilinear interpolation.
#[allow(clippy::too_many_arguments)]
fn interp(d: &[f32], w: usize, h: usize, x: f64, y: f64, num: f64, dx: f64, dy: f64) -> f64 {
    let hw = ((num - 1.0) / 2.0) as i64;
    let mut sum = 0.0;
    for k in -hw..=hw {
        let kx = k as f64;
        sum += bilinear(d, w, h, x + kx * dy, y + kx * dx);
    }
    sum / num
}

/// One sample of the profile: interpolated, or not when the line is horizontal or vertical.
fn read(d: &[f32], w: usize, h: usize, x: f64, y: f64, walk: &Walk, num: f64) -> f64 {
    if walk.hv { nointerp(d, w, h, x, y, num, walk.sx, walk.sy) } else { interp(d, w, h, x, y, num, walk.sx, walk.sy) }
}

/// the engine `get_conversion_factor`: the arcseconds of one pixel, from the focal length, the pixel
/// size and the binning of the header; `None` when they do not allow it.
fn conversion_factor(img: &Image) -> Option<f64> {
    let first = |keys: &[&str]| keys.iter().find_map(|k| img.meta.get_f64(k));
    let focal = first(&["FOCALLEN", "FOCAL"]).unwrap_or(-999.0);
    let px = first(&["XPIXSZ", "XPIXELSZ", "PIXSIZE1", "PIXSIZEX", "XPIXSIZE"]).unwrap_or(-999.0);
    let py = first(&["YPIXSZ", "YPIXELSZ", "PIXSIZE2", "PIXSIZEY", "YPIXSIZE"]).unwrap_or(-999.0);
    if focal <= 0.0 || px <= 0.0 || py != px {
        return None;
    }
    let bin = match first(&["XBINNING", "BINX"]) {
        Some(b) if b <= 0.0 => 1.0,
        Some(b) => b,
        None => f64::from(i32::MAX),
    };
    Some(((3600.0 * 180.0) / std::f64::consts::PI) / 1.0e3 * px / focal * bin)
}

/// What the engine's three cut functions share: the walk along the line, in memory coordinates.
struct Walk {
    /// `nbr_points`: the length of the line in whole pixels.
    n: usize,
    /// `point_spacing`: the distance between two samples, pixels or arcseconds.
    spacing: f64,
    /// `point_spacing_x` and `point_spacing_y`.
    sx: f64,
    sy: f64,
    /// `hv`: the line is horizontal or vertical, so its samples are read as they are.
    hv: bool,
    startx: f64,
    starty: f64,
}

impl Walk {
    /// The opening of `cut_profile`, `tri_cut` and `cfa_cut`, on an image of `rx` x `ry` pixels.
    fn new(cut: &Cut, ry: usize, scale: Option<f64>) -> Result<Self> {
        // The ends of the line are display coordinates, `y` counted from the top.
        let starty = (ry - 1) as f64 - cut.from[1];
        let endy = (ry - 1) as f64 - cut.to[1];
        let (dx, dy) = (cut.to[0] - cut.from[0], endy - starty);
        let length = dx.hypot(dy);
        if length < 1.0 {
            return Err(Error::param("profile", "Error: the line is shorter than one pixel."));
        }
        let n = length as usize;
        let mut spacing = length / n as f64;
        if cut.arcsec
            && let Some(f) = scale
        {
            spacing *= f;
        }
        let (sx, sy) = (dx / n as f64, dy / n as f64);
        let hv = sx == 1.0 || sy == 1.0 || sx == -1.0 || sy == -1.0;
        Ok(Self { n, spacing, sx, sy, hv, startx: cut.from[0], starty })
    }

    /// The abscissa of sample `i`.
    fn x(&self, i: usize) -> f64 {
        i as f64 * self.spacing
    }

    /// The point of sample `i`.
    fn point(&self, i: usize) -> (f64, f64) {
        let k = i as f64;
        (self.startx + self.sx * k, self.starty + self.sy * k)
    }

    /// the engine's label of the abscissae.
    fn xlabel(&self, cut: &Cut, scale: Option<f64>) -> &'static str {
        if cut.arcsec && scale.is_some() { "Distance along cut / arcsec" } else { "Distance along cut / px" }
    }
}

// ------------------------------------------------------------------------- the profile

/// One series of the plot, the engine `splxydata`.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Series {
    label: String,
    y: Vec<f64>,
}

/// the engine `plot_data` reduced to the series of a cut.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Profile {
    title: String,
    xlabel: &'static str,
    x: Vec<f64>,
    series: Vec<Series>,
}

impl Profile {
    /// the engine `plot_save_dat`: `#x` and the labels on the first line, then one line per
    /// sample, the numbers with `%.6g` and the spaces replaced in the labels by underscores.
    fn dat(&self) -> String {
        let mut out = String::from("#x");
        for s in &self.series {
            out.push(' ');
            out.push_str(&s.label.replace(' ', "_"));
        }
        for (i, x) in self.x.iter().enumerate() {
            out.push('\n');
            out.push_str(&fmt_g(*x));
            for s in &self.series {
                out.push(' ');
                out.push_str(&fmt_g(s.y[i]));
            }
        }
        out
    }
}

fn plane(img: &Image, c: usize) -> Result<&[f32]> {
    img.plane(c).ok_or_else(|| Error::param("profile", format!("no channel {c} in the image")))
}

/// the engine `cut_profile`: the intensity along the line, in the channel `-layer=` asks for, in the
/// three of them, or in the luminance of the three.
fn cut_profile(img: &Image, cut: &Cut) -> Result<Profile> {
    let (rx, ry) = (img.width(), img.height());
    let nb = img.channels();
    let vport = vport(cut, nb);
    let scale = conversion_factor(img);
    let walk = Walk::new(cut, ry, scale)?;
    let p0 = plane(img, 0)?;
    let (p1, p2) = if nb > 1 { (Some(plane(img, 1)?), Some(plane(img, 2)?)) } else { (None, None) };
    let mut x = Vec::with_capacity(walk.n);
    let mut r = Vec::with_capacity(walk.n);
    let mut g = Vec::with_capacity(if nb > 1 { walk.n } else { 0 });
    let mut b = Vec::with_capacity(if nb > 1 { walk.n } else { 0 });
    for i in 0..walk.n {
        x.push(walk.x(i));
        let (px, py) = walk.point(i);
        r.push(read(p0, rx, ry, px, py, &walk, cut.width));
        if let (Some(p1), Some(p2)) = (p1, p2) {
            g.push(read(p1, rx, ry, px, py, &walk, cut.width));
            b.push(read(p2, rx, ry, px, py, &walk, cut.width));
        }
    }
    let series = if vport.colour {
        vec![Series { label: "R".into(), y: r }, Series { label: "G".into(), y: g }, Series { label: "B".into(), y: b }]
    } else if nb == 1 {
        vec![Series { label: "Mono".into(), y: r }]
    } else {
        let (label, y) = match vport.layer {
            0 => ("R", r),
            1 => ("G", g),
            2 => ("B", b),
            _ => {
                let lum = r.iter().zip(&g).zip(&b).map(|((a, bb), c)| (a + bb + c) / 3.0).collect();
                ("L", lum)
            }
        };
        vec![Series { label: label.into(), y }]
    };
    Ok(Profile { title: title(cut, None), xlabel: walk.xlabel(cut, scale), x, series })
}

/// the engine `tri_cut`: the cut, and one on either side of it, `-spacing=` pixels away.
fn tri_cut(img: &Image, cut: &Cut) -> Result<Profile> {
    let (rx, ry) = (img.width(), img.height());
    let nb = img.channels();
    let vport = vport(cut, nb);
    let scale = conversion_factor(img);
    let walk = Walk::new(cut, ry, scale)?;
    // `redvport`: the channel the cut is read from, the first one for the luminance.
    let channel = if vport.layer < 3 { vport.layer as usize } else { 0 };
    let single = matches!(vport.layer, 0..=2);
    let p = plane(img, channel)?;
    let (p1, p2) = if nb > 1 && !single { (Some(plane(img, 1)?), Some(plane(img, 2)?)) } else { (None, None) };
    let base = if nb == 3 {
        match vport.layer {
            0 => "R",
            1 => "G",
            2 => "B",
            _ => "L",
        }
    } else {
        "Mono"
    };
    let step = cut.spacing as i64;
    let mut series = Vec::with_capacity(3);
    for offset in -1..=1 {
        let k = offset as f64;
        let (ox, oy) = (walk.startx - k * walk.sy * cut.spacing, walk.starty + k * walk.sx * cut.spacing);
        let mut y = Vec::with_capacity(walk.n);
        for i in 0..walk.n {
            let (px, py) = (ox + walk.sx * i as f64, oy + walk.sy * i as f64);
            let mut v = read(p, rx, ry, px, py, &walk, cut.width);
            if let (Some(p1), Some(p2)) = (p1, p2) {
                v += read(p1, rx, ry, px, py, &walk, cut.width);
                v += read(p2, rx, ry, px, py, &walk, cut.width);
            }
            // the engine divides the three channels by three whether they were summed or not.
            if nb == 3 {
                v /= 3.0;
            }
            y.push(v);
        }
        let label = match offset {
            -1 => format!("{base}(-{step}px)"),
            0 => base.to_string(),
            _ => format!("{base}(+{step}px)"),
        };
        series.push(Series { label, y });
    }
    let x: Vec<f64> = crate::parx::collect_range(walk.n, |i| walk.x(i));
    Ok(Profile { title: title(cut, None), xlabel: walk.xlabel(cut, scale), x, series })
}

/// the engine `cfa_cut`: the cut in each of the four Bayer sub-images, whose pixels are half as
/// wide, so the ends of the line are halved too.
fn cfa_cut(img: &Image, cut: &Cut) -> Result<Profile> {
    let pattern =
        cfa::validated_bayer(img).ok_or_else(|| Error::param("profile", "Error: failed to read CFA pattern or invalid found."))?;
    let subs = cfa::split_cfa(img)?;
    let half = Cut {
        from: [(cut.from[0] / 2.0).trunc(), (cut.from[1] / 2.0).trunc()],
        to: [(cut.to[0] / 2.0).trunc(), (cut.to[1] / 2.0).trunc()],
        ..cut.clone()
    };
    let (rx, ry) = (img.width() / 2, img.height() / 2);
    let scale = conversion_factor(img);
    let walk = Walk::new(&half, ry, scale)?;
    let mut series = Vec::with_capacity(4);
    let mut green = 0;
    for (j, sub) in subs.iter().enumerate() {
        let p = plane(sub, 0)?;
        let y: Vec<f64> = (0..walk.n)
            .map(|i| {
                let (px, py) = walk.point(i);
                read(p, rx, ry, px, py, &walk, 1.0)
            })
            .collect();
        let label = match Bayer::name(pattern).as_bytes().get(j) {
            Some(b'R') => "Red".to_string(),
            Some(b'G') => {
                green += 1;
                format!("Green{green}")
            }
            Some(b'B') => "Blue".to_string(),
            _ => "Error".to_string(),
        };
        series.push(Series { label, y });
    }
    let x: Vec<f64> = crate::parx::collect_range(walk.n, |i| walk.x(i));
    Ok(Profile { title: title(cut, None), xlabel: walk.xlabel(cut, scale), x, series })
}

/// The cut the engine's `cut_image_hook` runs on one image.
fn profile_of(img: &Image, cut: &Cut) -> Result<Profile> {
    if cut.cfa {
        cfa_cut(img, cut)
    } else if cut.tri {
        tri_cut(img, cut)
    } else {
        cut_profile(img, cut)
    }
}

// ------------------------------------------------------------------------- commands

/// the engine `build_profile_filenames` without the timestamp: `profile_` and the name of the image,
/// `-filename=` choosing it instead.
fn dat_name(cut: &Cut, stem: &str) -> String {
    let mut name = cut.filename.clone().unwrap_or_else(|| format!("profile_{stem}.dat"));
    if !name.ends_with(".dat") {
        name.push_str(".dat");
    }
    name
}

/// The image the file is named after: its whole name, extension included (`light.fit`).
fn base_name(path: &std::path::Path) -> String {
    path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "image".to_string())
}

/// The frame of a sequence the file is named after: its canonical name (`light_00001`).
fn frame_name(path: &std::path::Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "image".to_string())
}

fn parse_profile(args: &[String]) -> Result<Value> {
    ser(&parse_cut(args, None)?)
}

fn parse_seqprofile(args: &[String]) -> Result<Value> {
    let (name, rest) = args
        .split_first()
        .ok_or_else(|| Error::param("seqprofile", "Sequence name is required as first argument (use '.' for current sequence)"))?;
    ser(&parse_cut(rest, Some(name))?)
}

fn exec_profile(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let cut: Cut = de(v)?;
    let img = e.image()?;
    let (rx, ry, nb) = (img.width(), img.height(), img.channels());
    cut.validate(rx, ry, nb)?;
    cut.validate_cfa(img)?;
    let profile = profile_of(img, &cut)?;
    let mut out =
        Outcome { messages: vec![format!("{}: {} samples, abscissae in {}", profile.title, profile.x.len(), profile.xlabel)], data: None };
    if cut.savedat {
        let name = dat_name(&cut, e.image_path.as_deref().map(base_name).unwrap_or_default().as_str());
        let path = e.cwd.join(&name);
        astrot_core::textfile::write(&path, &profile.dat()).map_err(|err| Error::io(&path, err))?;
        out.messages.push(format!("{name} has been saved."));
        out.data = Some(json!({ "profile": profile, "file": name }));
    } else {
        out.data = Some(json!({ "profile": profile }));
    }
    Ok(out)
}

fn exec_seqprofile(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let cut: Cut = de(v)?;
    let name = cut
        .sequence
        .as_deref()
        .ok_or_else(|| Error::param("seqprofile", "Sequence name is required as first argument (use '.' for current sequence)"))?;
    let seq = load_sequence(e, name)?;
    let (rx, ry, nb) = (seq.rx as usize, seq.ry as usize, seq.nb_layers.max(0) as usize);
    cut.validate(rx, ry, nb)?;
    let n = seq.number.max(0) as usize;
    let selnum = n;
    let mut out = Outcome::default();
    let mut frames = Vec::new();
    let mut files = Vec::new();
    for i in (0..n).filter(|&i| i < seq.imgparam.len() && seq.imgparam[i].incl) {
        let path =
            seq.image_path(i).ok_or_else(|| Error::param("seqprofile", format!("image {} of sequence {} not found", i + 1, seq.name)))?;
        let img = seq.load_image(i)?;
        let profile = Profile { title: title(&cut, Some((i, selnum))), ..profile_of(&img, &cut)? };
        let mut entry = json!({ "image": i, "profile": &profile });
        if cut.savedat {
            // the frames kept in one file are told apart by their number
            let stem = match seq.seq_type {
                astrot_seq::SeqType::Regular => frame_name(&path),
                _ => format!("{}_{:05}", frame_name(&path), i + 1),
            };
            let name = dat_name(&cut, &stem);
            let dest = e.cwd.join(&name);
            astrot_core::textfile::write(&dest, &profile.dat()).map_err(|err| Error::io(&dest, err))?;
            files.push(name.clone());
            if let Value::Object(m) = &mut entry {
                m.insert("file".into(), Value::String(name));
            }
        }
        frames.push(entry);
    }
    out.messages.push(format!("Intensity profile: {} images of sequence {}", frames.len(), seq.name));
    out.data = Some(json!({ "sequence": seq.name, "frames": frames, "files": files }));
    Ok(out)
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            name: "profile",
            aliases: &[],
            usage: "profile -from=x,y -to=x,y [-tri] [-cfa] [-savedat] [-arcsec] [-width=] [-spacing=] [-layer=red|green|blue|lum|col] [-filename=] [-title=]",
            summary: "Intensity profile of the image along a line between two points",
            origins: &[Origin::Engine],
            needs_image: true,
            records_history: false,
            parse: parse_profile,
            exec: exec_profile,
            params: &[],
        },
        CommandSpec {
            name: "seqprofile",
            aliases: &[],
            usage: "seqprofile sequencename -from=x,y -to=x,y [-tri] [-cfa] [-savedat] [-arcsec] [-width=] [-spacing=] [-layer=red|green|blue|lum|col] [-title=]",
            summary: "Intensity profile of every image of a sequence along a line",
            origins: &[Origin::Engine],
            needs_image: false,
            records_history: false,
            parse: parse_seqprofile,
            exec: exec_seqprofile,
            params: &[],
        },
    ]
}

// ------------------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;
    use astrot_core::CardValue;

    /// A `w` x `h` image of `c` channels whose samples are `f(x, y, c)`.
    fn synth(w: usize, h: usize, c: usize, f: impl Fn(usize, usize, usize) -> f32) -> Image {
        let mut data = Vec::with_capacity(w * h * c);
        for ch in 0..c {
            for y in 0..h {
                for x in 0..w {
                    data.push(f(x, y, ch));
                }
            }
        }
        Image::from_planar(w, h, c, data).expect("image")
    }

    fn words(args: &[&str]) -> Vec<String> {
        args.iter().map(|s| (*s).to_string()).collect()
    }

    /// `profile` reads the rows of its window: the two ends of the line, the options and the
    /// layer, whose empty value means "the automatic one".
    #[test]
    fn profile_reads_the_rows_of_its_window() {
        let mut e = Engine::new();
        e.image = Some(synth(32, 32, 1, |x, _, _| x as f32 / 31.0));
        let v = json!({
            "from": "2,10", "to": "29,10", "tri": false, "cfa": false, "arcsec": false,
            "width": 1.0, "spacing": 1.0, "layer": "", "savedat": false, "filename": "", "title": ""
        });
        let out = e.exec_json("profile", &v).expect("the rows of the window run the command");
        assert!(out.messages[0].contains("27 samples"), "{:?}", out.messages);
        // The layer row with a name reaches the same parser of the line.
        let mut layer = v.clone();
        layer["layer"] = json!("luminance");
        let out = e.exec_json("profile", &layer).expect("the named layer runs");
        assert!(out.messages[0].contains("samples"), "{:?}", out.messages);
        let mut bad = v.clone();
        // A text with a word that is no number (the separators ',' ';' and spaces all split).
        bad["from"] = json!("1;x");
        let err = e.exec_json("profile", &bad).expect_err("a line that is not a pair");
        assert!(format!("{err}").contains("is not a pair"), "{err}");
    }

    #[test]
    fn a_horizontal_cut_reads_the_samples_it_walks_over() {
        // Row 10 of a ramp: every sample is its own column.
        let img = synth(32, 32, 1, |x, _, _| x as f32);
        let cut = parse_cut(&words(&["-from=0,10", "-to=31,10"]), None).expect("parsed");
        let p = cut_profile(&img, &cut).expect("profile");
        assert_eq!(p.x.len(), 31);
        assert_eq!(p.series.len(), 1);
        assert_eq!(p.series[0].label, "Mono");
        // `to` is display row 10, so memory row 21.
        for (i, y) in p.series[0].y.iter().enumerate() {
            assert!((y - i as f64).abs() < 1e-9, "{i} {y}");
        }
        assert_eq!(p.xlabel, "Distance along cut / px");
    }

    #[test]
    fn a_diagonal_cut_interpolates() {
        let img = synth(16, 16, 1, |x, y, _| (x + y) as f32);
        let cut = parse_cut(&words(&["-from=0,0", "-to=15,15"]), None).expect("parsed");
        let p = cut_profile(&img, &cut).expect("profile");
        // The line goes from the bottom left corner to the top right one, where the sample is
        // the sum of the two coordinates, fifteen all along.
        assert_eq!(p.x.len(), 21);
        for (i, y) in p.series[0].y.iter().enumerate() {
            assert!((y - 15.0).abs() < 0.2, "{i} {y}");
        }
    }

    #[test]
    fn a_colour_image_gives_three_series_or_one() {
        let img = synth(16, 16, 3, |_, _, c| c as f32);
        let cut = parse_cut(&words(&["-from=0,0", "-to=15,0"]), None).expect("parsed");
        let p = cut_profile(&img, &cut).expect("profile");
        let labels: Vec<&str> = p.series.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, vec!["R", "G", "B"]);
        assert!(p.series[2].y.iter().all(|v| (*v - 2.0).abs() < 1e-9));

        let cut = parse_cut(&words(&["-from=0,0", "-to=15,0", "-layer=lum"]), None).expect("parsed");
        let p = cut_profile(&img, &cut).expect("profile");
        assert_eq!(p.series.len(), 1);
        assert_eq!(p.series[0].label, "L");
        assert!(p.series[0].y.iter().all(|v| (*v - 1.0).abs() < 1e-9));
    }

    #[test]
    fn the_width_averages_across_the_line() {
        // Three rows: 0, 10 and 20, so the average over the width of three is the middle one.
        let img = synth(8, 8, 1, |_, y, _| (y * 10) as f32);
        let cut = parse_cut(&words(&["-from=0,4", "-to=7,4", "-width=3"]), None).expect("parsed");
        let p = cut_profile(&img, &cut).expect("profile");
        // Rows 2, 3 and 4 of the ramp: their average is the one in the middle.
        assert!(p.series[0].y.iter().all(|v| (*v - 30.0).abs() < 1e-9), "{:?}", p.series[0].y);
    }

    #[test]
    fn the_tri_cut_adds_a_cut_on_either_side() {
        let img = synth(16, 16, 1, |_, y, _| y as f32);
        // Display row 8 is memory row 7: the side cuts are four rows on either side of it.
        let cut = parse_cut(&words(&["-from=0,8", "-to=15,8", "-tri", "-spacing=4"]), None).expect("parsed");
        let p = tri_cut(&img, &cut).expect("profile");
        let labels: Vec<&str> = p.series.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, vec!["Mono(-4px)", "Mono", "Mono(+4px)"]);
        assert!(p.series[1].y.iter().all(|v| (*v - 7.0).abs() < 1e-9), "{:?}", p.series[1].y);
        assert!(p.series[0].y.iter().all(|v| (*v - 3.0).abs() < 1e-9), "{:?}", p.series[0].y);
        assert!(p.series[2].y.iter().all(|v| (*v - 11.0).abs() < 1e-9), "{:?}", p.series[2].y);
    }

    #[test]
    fn the_abscissae_are_arcseconds_when_the_header_allows_it() {
        let mut img = synth(64, 64, 1, |_, _, _| 1.0);
        img.meta.set("FOCALLEN", CardValue::Real(1000.0), "");
        img.meta.set("XPIXSZ", CardValue::Real(5.0), "");
        img.meta.set("YPIXSZ", CardValue::Real(5.0), "");
        img.meta.set("XBINNING", CardValue::Real(1.0), "");
        let cut = parse_cut(&words(&["-from=0,0", "-to=63,0", "-arcsec"]), None).expect("parsed");
        let p = cut_profile(&img, &cut).expect("profile");
        assert_eq!(p.xlabel, "Distance along cut / arcsec");
        // 5 microns at 1000 mm: one pixel is 1.031 arcseconds.
        let step = p.x[1];
        assert!((step - 1.031_324_031_235_815_6).abs() < 1e-9, "{step}");
    }

    #[test]
    fn what_the_command_refuses() {
        let img = synth(16, 16, 1, |_, _, _| 1.0);
        let bad = |args: &[&str]| {
            let cut = parse_cut(&words(args), None).expect("parsed");
            cut.validate(16, 16, 1).err().map(|e| e.to_string())
        };
        assert!(bad(&["-from=0,0", "-to=0,0"]).expect("same ends").contains("start and finish points are the same"));
        assert!(bad(&["-from=0,0", "-to=16,0"]).expect("outside").contains("endpoint outside image dimensions"));
        assert!(bad(&["-from=0,0", "-to=15,0", "-spacing=3"]).expect("spacing").contains("spacing is set but tri-profile"));
        assert!(bad(&["-from=0,0", "-to=15,0", "-layer=green"]).expect("green").contains("colored layers cannot"));
        assert!(bad(&["-from=0,0", "-to=15,0", "-tri", "-cfa"]).expect("both").contains("mutually exclusive"));
        // A `-layer=` out of the engine's list is refused while parsing.
        assert!(parse_cut(&words(&["-layer=pink"]), None).is_err());
        assert!(parse_cut(&words(&["-from=zero,0"]), None).is_err());
        let _ = img;
    }

    #[test]
    fn the_dat_file_is_what_plan_writes() {
        let img = synth(4, 4, 1, |_, _, _| 0.5);
        let cut = parse_cut(&words(&["-from=0,0", "-to=3,0"]), None).expect("parsed");
        let p = cut_profile(&img, &cut).expect("profile");
        assert_eq!(p.dat(), "#x Mono\n0 0.5\n1 0.5\n2 0.5");
    }

    #[test]
    fn the_title_numbers_the_frames_of_a_sequence() {
        let cut = parse_cut(&words(&["-from=0,0", "-to=3,0", "-title=my profile()"]), None).expect("parsed");
        // the engine drops the closing bracket of the placeholder only, so the opening one stays.
        assert_eq!(title(&cut, Some((2, 5))), "my profile((3 / 5)");
        assert_eq!(title(&cut, None), "my profile()");
        let plain = parse_cut(&words(&["-from=0,0", "-to=3,0"]), None).expect("parsed");
        assert_eq!(title(&plain, None), "Intensity Profile");
    }

    #[test]
    fn the_cfa_cut_reads_the_four_bayer_sub_images() {
        // A Bayer mosaic whose four filters hold 0, 1, 2 and 3: the first row of a cell is the
        // pair of samples at the even rows, the second one the pair at the odd rows.
        let mut img = synth(16, 16, 1, |x, y, _| ((y % 2) * 2 + (x % 2)) as f32);
        img.meta.set("BAYERPAT", CardValue::Str("RGGB".into()), "");
        let cut = parse_cut(&words(&["-from=0,0", "-to=15,0", "-cfa"]), None).expect("parsed");
        cut.validate_cfa(&img).expect("a bayer image");
        let p = cfa_cut(&img, &cut).expect("profile");
        let labels: Vec<&str> = p.series.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, vec!["Red", "Green1", "Green2", "Blue"]);
        for (k, s) in p.series.iter().enumerate() {
            assert_eq!(s.y.len(), 7);
            assert!(s.y.iter().all(|v| (*v - k as f64).abs() < 1e-9), "{} {s:?}", s.label);
        }
    }

    #[test]
    fn the_profile_of_every_frame_of_a_sequence() {
        let dir = std::env::temp_dir().join(format!("astrot_seqprofile_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        for i in 0..3 {
            let mut img = Image::new(32, 32, 1).expect("image");
            let v = 0.1 + 0.1 * i as f32;
            for s in img.planes_mut().next().expect("the plane").iter_mut() {
                *s = v;
            }
            let path = dir.join(format!("cut_{i:05}.fit"));
            astrot_fits::write_image(&path, &img, astrot_core::SampleFormat::U16).expect("the frame");
        }
        astrot_seq::create_one_regular_seq(&dir, "cut_", ".fit").expect("the sequence").expect("three frames");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let out = e.exec_line("seqprofile cut_ -from=0,0 -to=31,0 -savedat").expect("run");
        let data = out.data.as_ref().expect("the data");
        let frames = data["frames"].as_array().expect("the frames");
        assert_eq!(frames.len(), 3);
        for (i, f) in frames.iter().enumerate() {
            assert_eq!(f["image"], i);
            let v = f["profile"]["series"][0]["y"][0].as_f64().expect("a sample");
            assert!((v - (0.1 + 0.1 * i as f64)).abs() < 0.01, "{i} {v}");
            assert_eq!(f["file"].as_str(), Some(format!("profile_cut_{i:05}.dat").as_str()));
            assert!(dir.join(format!("profile_cut_{i:05}.dat")).is_file());
        }
        assert!(out.messages.iter().any(|m| m.contains("3 images of sequence cut_")), "{:?}", out.messages);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_engine_runs_the_profile_and_saves_it() {
        let dir = std::env::temp_dir().join(format!("astrot_cut_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let mut e = Engine::new();
        e.cwd = dir.clone();
        let img = synth(32, 32, 1, |x, _, _| x as f32);
        e.image = Some(img);
        e.image_path = Some(dir.join("light.fit"));
        let out = e.exec_line("profile -from=0,0 -to=31,0 -savedat").expect("run");
        assert_eq!(out.data.as_ref().and_then(|d| d["file"].as_str()), Some("profile_light.fit.dat"));
        let text = std::fs::read_to_string(dir.join("profile_light.fit.dat")).expect("file");
        assert!(text.starts_with(&format!("#x Mono{}0 0", astrot_core::textfile::EOL)), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
