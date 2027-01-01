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

//! `light_curve -folder=`: the light curve of a star over the images of a folder, which need not be
//! registered. The stars are chosen on one image; the others are matched to it by their stars, every
//! chosen star is centred and measured in a fixed aperture, and the target is compared with the sum
//! of the comparison stars. A check star, measured in the same way, tells how good the curve is.

use std::path::{Path, PathBuf};

use astrot_core::{Error, Image, Result, SampleFormat};
use astrot_register::atpmatch::{MatchOutcome, Transformation, star_match_and_checks};
use astrot_register::photometry::{PhotConfig, get_photometry_data};
use astrot_register::psf::{Matrix, Profile, PsfStar};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::aavso_batch::{AavsoRow, airmass, filter_to_aavso, format_extended, obs_jd};
use super::cfa::{self, Samples};
use super::stars::{PsfBox, detect_frame, interpolate_nongreen, is_cfa, layer_samples, partial_frame, phot_set_for_image};
use crate::frames::{FrameKind, read_frame};
use crate::{Engine, Outcome, words};

/// Stars looked for in an image to match it to the others.
pub(super) const MATCH_STARS: usize = 500;
/// Stars of the reference image given to the window.
pub(super) const FIELD_STARS: usize = 1500;
/// Comparison stars `-refat=auto` starts from.
const AUTO_STARS: usize = 8;
/// Pairs of stars an image needs to be matched.
const MIN_PAIRS: i32 = 5;
/// The part of the images a comparison star must be measured on.
const COVERAGE: f64 = 0.8;

const USAGE: &str = "light_curve -folder=folder {-at=x,y | -wcs=ra,dec} {-refat=x,y[,mag] | -refwcs=ra,dec[,mag] | -refat=auto} ... [-check=x,y | -checkwcs=ra,dec] [-channel=] [-ref=1] [-aperture=0] [-inner=0] [-outer=0] [-out=file] [-name=] [-filter=] [-aavso=observer] [-list]";

/// What a star of the curve is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Target,
    Comparison,
    Check,
}

/// A star of the reference image, in the pixels of the image as it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FieldStar {
    pub x: f64,
    pub y: f64,
    /// Instrumental magnitude.
    pub mag: f64,
    pub saturated: bool,
}

/// A star of the curve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeriesStar {
    pub role: Role,
    pub x: f64,
    pub y: f64,
    /// The magnitude given for a comparison star.
    pub given: Option<f64>,
    /// Images it was measured on.
    pub frames: usize,
    /// Scatter of its magnitude against the other comparison stars.
    pub scatter: Option<f64>,
    /// Whether the curve rests on it.
    pub used: bool,
}

/// One image of the curve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeriesPoint {
    pub file: String,
    /// Julian date (UTC) of the middle of the exposure.
    pub jd: f64,
    /// The same time as seen from the Sun, when the place of the star in the sky is known.
    pub hjd: Option<f64>,
    pub airmass: Option<f64>,
    pub fwhm: f64,
    pub mag: f64,
    pub err: f64,
    pub check: Option<f64>,
}

/// The images of a folder and the curve measured on them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Series {
    /// The images in the order of their time.
    pub files: Vec<PathBuf>,
    /// The image the stars are chosen on.
    pub reference: usize,
    pub size: (usize, usize),
    pub fwhm: f64,
    /// Aperture, inner and outer radius of the sky ring.
    pub radii: [f64; 3],
    pub filter: String,
    pub object: String,
    /// First and last time.
    pub span: (f64, f64),
    pub field: Vec<FieldStar>,
    pub stars: Vec<SeriesStar>,
    pub points: Vec<SeriesPoint>,
    /// The files left out, each with the reason.
    pub left_out: Vec<(String, String)>,
    /// Whether the magnitudes are the ones of the comparison stars rather than a difference.
    pub calibrated: bool,
    /// The files written.
    pub written: Vec<PathBuf>,
}

/// Where a star is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Place {
    Pixel(f64, f64),
    Sky(f64, f64),
}

/// The words of the line.
#[derive(Debug, Clone, Default, PartialEq)]
struct Ask {
    folder: String,
    stars: Vec<(Role, Place, Option<f64>)>,
    auto: bool,
    channel: Option<usize>,
    reference: usize,
    radii: [f64; 3],
    out: String,
    name: String,
    filter: String,
    aavso: Option<String>,
    list: bool,
}

impl Ask {
    fn parse(args: &[String]) -> Result<Ask> {
        let mut a = Ask { reference: 1, ..Ask::default() };
        for word in args {
            let Some((key, value)) = word.split_once('=') else {
                if word == "-list" {
                    a.list = true;
                    continue;
                }
                return Err(words::usage_err(USAGE));
            };
            let wrong = || Error::param(key, format!("`{value}` is not a valid value"));
            let number = || value.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).ok_or_else(wrong);
            let count = || value.trim().parse::<usize>().map_err(|_| wrong());
            match key {
                "-folder" => a.folder = value.to_string(),
                "-refat" if value.eq_ignore_ascii_case("auto") => a.auto = true,
                "-at" | "-refat" | "-check" | "-wcs" | "-refwcs" | "-checkwcs" => {
                    let v: Vec<f64> = value
                        .split(',')
                        .map(|v| v.trim().parse::<f64>().ok().filter(|v| v.is_finite()))
                        .collect::<Option<_>>()
                        .ok_or_else(wrong)?;
                    let role = match key {
                        "-at" | "-wcs" => Role::Target,
                        "-refat" | "-refwcs" => Role::Comparison,
                        _ => Role::Check,
                    };
                    let most = if role == Role::Comparison { 3 } else { 2 };
                    if v.len() < 2 || v.len() > most {
                        return Err(wrong());
                    }
                    if role != Role::Comparison && a.stars.iter().any(|s| s.0 == role) {
                        return Err(Error::param(key, "only one star can be given"));
                    }
                    let place = if key.ends_with("wcs") { Place::Sky(v[0], v[1]) } else { Place::Pixel(v[0], v[1]) };
                    a.stars.push((role, place, v.get(2).copied()));
                }
                "-channel" => a.channel = Some(count()?),
                "-ref" => a.reference = count()?.max(1),
                "-aperture" => a.radii[0] = number()?,
                "-inner" => a.radii[1] = number()?,
                "-outer" => a.radii[2] = number()?,
                "-out" => a.out = value.to_string(),
                "-name" => a.name = value.trim().to_string(),
                "-filter" => a.filter = value.trim().to_string(),
                "-aavso" => a.aavso = Some(value.trim().to_string()),
                _ => return Err(words::usage_err(USAGE)),
            }
        }
        if a.folder.is_empty() {
            return Err(words::usage_err(USAGE));
        }
        if !a.list {
            let has = |r: Role| a.stars.iter().any(|s| s.0 == r);
            if !has(Role::Target) {
                return Err(Error::param("light_curve", "the star to measure is missing: give it with -at= or -wcs="));
            }
            if !has(Role::Comparison) && !a.auto {
                return Err(Error::param("light_curve", "no comparison star: give them with -refat= or -refwcs=, or use -refat=auto"));
            }
            if a.aavso.is_some() {
                if a.name.is_empty() {
                    return Err(Error::param("-aavso", "the report needs the name of the star: give it with -name="));
                }
                if !a.stars.iter().any(|s| s.0 == Role::Comparison && s.2.is_some()) {
                    return Err(Error::param("-aavso", "the report needs the magnitude of at least one comparison star: -refat=x,y,mag"));
                }
            }
        }
        Ok(a)
    }
}

/// Checks the words of a line that starts with `-folder=`.
pub(super) fn check(args: &[String]) -> Result<()> {
    Ask::parse(args).map(|_| ())
}

pub(super) fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The header of an image, as far as the curve needs it.
pub(super) struct Shown {
    pub path: PathBuf,
    pub jd: f64,
    pub size: (usize, usize),
    pub filter: String,
    pub object: String,
}

/// How much a file is preferred when the same exposure is there more than once: calibrated, then as
/// taken, then registered, whose pixels are interpolated.
fn preference(name: &str) -> usize {
    ["pp_", "bkg_pp_", "", "r_"].iter().position(|p| !p.is_empty() && name.starts_with(p)).unwrap_or(2)
}

/// The images of the folder `root` in the order of their time, and the ones left out.
pub(super) fn read_folder(root: &Path, command: &str) -> Result<(Vec<Shown>, LeftOut)> {
    let mut paths: Vec<PathBuf> =
        astrot_core::disk::entries(root).into_iter().filter(|p| p.is_file() && crate::frames::is_frame(p)).collect();
    paths.sort_by(|a, b| astrot_seq::convert::natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
    if paths.is_empty() {
        return Err(Error::param(command, format!("no FITS, XISF, TIFF or RAW image in {}", root.display())));
    }
    let read = astrot_seq::parallel::map_ordered(&paths, astrot_seq::parallel::max_threads(), |p| -> std::result::Result<Shown, String> {
        let f = read_frame(p, root).map_err(|e| e.to_string())?;
        if f.kind.is_some_and(|k| k != FrameKind::Light) {
            return Err("a calibration frame".into());
        }
        if f.master {
            return Err("a stack of several images".into());
        }
        let (meta, _, _) = astrot_io::read_header(p).map_err(|e| e.to_string())?;
        let jd = obs_jd(&meta).ok_or("no DATE-OBS in the header")?;
        Ok(Shown { path: p.clone(), jd, size: f.shot.size, filter: f.shot.filter, object: f.object })
    });
    let mut left_out = Vec::new();
    let mut frames = Vec::new();
    for (p, r) in paths.iter().zip(read) {
        match r {
            Ok(s) => frames.push(s),
            Err(why) => left_out.push((name_of(p), why)),
        }
    }
    let rank = |s: &Shown| preference(&name_of(&s.path).to_lowercase());
    frames.sort_by(|a, b| a.jd.total_cmp(&b.jd).then_with(|| rank(a).cmp(&rank(b))));
    let mut kept: Vec<Shown> = Vec::with_capacity(frames.len());
    for f in frames {
        // a hundredth of a second: the same exposure saved again
        if kept.last().is_some_and(|k| (f.jd - k.jd).abs() * 86400.0 < 0.01) {
            left_out.push((name_of(&f.path), "the same exposure as another file".into()));
        } else {
            kept.push(f);
        }
    }
    Ok((kept, left_out))
}

/// The distance of the marks of an axis of length `span`: 1, 2 or 5 of a decimal place, and the
/// decimals its numbers need.
pub fn axis_step(span: f64, marks: f64) -> (f64, usize) {
    let raw = (span / marks).max(1e-12);
    let ten = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].into_iter().map(|k| k * ten).find(|s| *s >= raw * 0.999).unwrap_or(10.0 * ten);
    (step, (-(step * 1.0001).log10().floor()).max(0.0) as usize)
}

/// A point, and where the same star is on another image.
pub(super) type Point = (f64, f64);
pub(super) type Pair = (Point, Point);

/// The files left out, each with the reason.
pub(super) type LeftOut = Vec<(String, String)>;

/// The transformation `[a b c; d e f]` from the first point of each pair to the second.
pub(super) type Affine = [f64; 6];

pub(super) fn carry(m: &Affine, (x, y): (f64, f64)) -> (f64, f64) {
    (m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5])
}

/// Least squares: a full affine transformation with many pairs, rotation, scale and shift with few.
pub(super) fn fit(pairs: &[Pair]) -> Option<Affine> {
    let n = pairs.len() as f64;
    if pairs.len() < 3 {
        return None;
    }
    let sum = |f: &dyn Fn(&Pair) -> f64| pairs.iter().map(f).sum::<f64>();
    let (px, py, qx, qy) = (sum(&|p| p.0.0) / n, sum(&|p| p.0.1) / n, sum(&|p| p.1.0) / n, sum(&|p| p.1.1) / n);
    let (xx, xy, yy) = (sum(&|p| (p.0.0 - px).powi(2)), sum(&|p| (p.0.0 - px) * (p.0.1 - py)), sum(&|p| (p.0.1 - py).powi(2)));
    let (ux, uy) = (sum(&|p| (p.1.0 - qx) * (p.0.0 - px)), sum(&|p| (p.1.0 - qx) * (p.0.1 - py)));
    let (vx, vy) = (sum(&|p| (p.1.1 - qy) * (p.0.0 - px)), sum(&|p| (p.1.1 - qy) * (p.0.1 - py)));
    let det = xx * yy - xy * xy;
    let (a, b, d, e) = if pairs.len() >= 12 && det > 1e-3 * xx * yy {
        ((ux * yy - uy * xy) / det, (uy * xx - ux * xy) / det, (vx * yy - vy * xy) / det, (vy * xx - vx * xy) / det)
    } else {
        // a mirrored image cannot come from the same telescope: only a turn is looked for
        let s = xx + yy;
        if s <= 0.0 {
            return None;
        }
        let (c, t) = ((ux + vy) / s, (vx - uy) / s);
        (c, -t, t, c)
    };
    Some([a, b, qx - a * px - b * py, d, e, qy - d * px - e * py])
}

/// The way from the reference image to another one, from the stars the two have in common.
pub(super) fn way(reference: &[PsfStar], stars: &[PsfStar]) -> std::result::Result<Affine, String> {
    let kind = Transformation::Similarity;
    if stars.len() < kind.min_stars() {
        return Err("too few stars".into());
    }
    let MatchOutcome::Matched { pairs, .. } = star_match_and_checks(reference, stars, kind, MIN_PAIRS, 0) else {
        return Err("its stars do not match the ones of the reference image".into());
    };
    let mut points: Vec<Pair> = pairs
        .iter()
        .filter_map(|(i, r)| {
            let (s, r) = (stars.get(usize::try_from(*i).ok()?)?, reference.get(usize::try_from(*r).ok()?)?);
            Some(((r.xpos, r.ypos), (s.xpos, s.ypos)))
        })
        .collect();
    let mut m = None;
    for _ in 0..3 {
        let Some(now) = fit(&points) else { break };
        m = Some(now);
        let off = |p: &Pair| {
            let (x, y) = carry(&now, p.0);
            (x - p.1.0).hypot(y - p.1.1)
        };
        let mut res: Vec<f64> = points.iter().map(off).collect();
        res.sort_by(f64::total_cmp);
        let limit = (3.0 * res[res.len() / 2]).max(0.5);
        let before = points.len();
        points.retain(|p| off(p) <= limit);
        if points.len() == before {
            break;
        }
    }
    m.ok_or_else(|| "its stars do not match the ones of the reference image".to_string())
}

/// The photometry of one star on one image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Flux {
    pub flux: f64,
    pub err: f64,
}

/// The centre of the light near `(x, y)` of the box; the point itself when there is no star there.
fn centre(z: &Matrix, x: f64, y: f64, fwhm: f64) -> (f64, f64) {
    let mut all: Vec<f64> = z.data.iter().copied().filter(|v| v.is_finite()).collect();
    if all.is_empty() {
        return (x, y);
    }
    all.sort_by(f64::total_cmp);
    let sky = all[all.len() / 2];
    let r = (1.2 * fwhm).max(2.5);
    let (mut cx, mut cy) = (x, y);
    for _ in 0..12 {
        let (mut s, mut sx, mut sy) = (0.0, 0.0, 0.0);
        for row in 0..z.rows {
            for col in 0..z.cols {
                let (px, py) = (col as f64 + 0.5, row as f64 + 0.5);
                if (px - cx).hypot(py - cy) <= r {
                    let v = (z.get(row, col) - sky).max(0.0);
                    s += v;
                    sx += v * px;
                    sy += v * py;
                }
            }
        }
        if s <= 0.0 {
            return (x, y);
        }
        let (nx, ny) = (sx / s, sy / s);
        let moved = (nx - cx).hypot(ny - cy);
        (cx, cy) = (nx, ny);
        if moved < 0.005 {
            break;
        }
    }
    if (cx - x).hypot(cy - y) <= fwhm.max(3.0) { (cx, cy) } else { (x, y) }
}

/// A star in the form the aperture photometry takes it.
fn star_at(x0: f64, y0: f64, fwhm: f64) -> PsfStar {
    PsfStar {
        profile: Profile::Gaussian,
        b: 0.0,
        a: 0.0,
        x0,
        y0,
        beta: 0.0,
        sx: 0.0,
        sy: 0.0,
        fwhmx: fwhm,
        fwhmy: fwhm,
        angle: 0.0,
        mag: 0.0,
        rmse: 0.0,
        xpos: x0,
        ypos: y0,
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

/// Measures the star near `(x, y)`, in the pixels of the image as it is shown. The place found and
/// the flux, or why there is none.
pub(super) fn measure(
    e: &Engine,
    img: &Image,
    layer: usize,
    (x, y): (f64, f64),
    fwhm: f64,
    radii: [f64; 3],
) -> Result<(Point, std::result::Result<Flux, &'static str>)> {
    let half = (radii[2] + fwhm.max(3.0)).ceil() as i64 + 2;
    let area = PsfBox { x: x.floor() as i64 - half, y: y.floor() as i64 - half, w: 2 * half + 1, h: 2 * half + 1 };
    if area.x < 0 || area.y < 0 || area.x + area.w > img.width() as i64 || area.y + area.h > img.height() as i64 {
        return Ok(((x, y), Err("outside the image or too close to its border")));
    }
    let mut part = partial_frame(img, layer, area)?;
    if is_cfa(&part)
        && let Some(b) = cfa::validated_bayer(&part)
    {
        // the green pixels of a colour camera, as the rest of the photometry does
        let (mut data, ushort) = layer_samples(&part, 0);
        interpolate_nongreen(&mut data, part.width(), part.height(), b.compiled(), ushort);
        part = super::stars::image_from_layer(&part, &data, ushort)?;
        part.meta.remove("BAYERPAT");
    }
    let set = PhotConfig { aperture: radii[0], inner: radii[1], outer: radii[2], force_radius: true, ..phot_set_for_image(e, &part) };
    let data = match cfa::plan_plane(&part, 0) {
        Samples::Words(v) => v.into_iter().map(f64::from).collect(),
        Samples::Floats(v) => v.into_iter().map(f64::from).collect(),
    };
    let z = Matrix { rows: part.height(), cols: part.width(), data };
    // the rows of the box go up
    let (bx, by) = (x - area.x as f64, (area.y + area.h) as f64 - y);
    let (cx, cy) = centre(&z, bx, by, fwhm);
    let found = (cx + area.x as f64, (area.y + area.h) as f64 - cy);
    let (phot, _, _) = get_photometry_data(&z, &star_at(cx, cy, fwhm), &set);
    Ok((
        found,
        match phot {
            Some(p) if p.valid && p.s_mag < 9.0 => {
                let flux = 10f64.powf(-0.4 * p.mag);
                Ok(Flux { flux, err: flux * p.s_mag / 1.0857 })
            }
            Some(p) if p.s_mag < 9.0 => Err("saturated"),
            _ => Err("too faint"),
        },
    ))
}

/// The middle FWHM of the stars.
pub(super) fn typical_fwhm(stars: &[PsfStar]) -> f64 {
    let mut v: Vec<f64> = stars.iter().filter(|s| !s.has_saturated).map(|s| (s.fwhmx + s.fwhmy) / 2.0).filter(|v| *v > 0.0).collect();
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// Robust scatter of a series: the median of the distances from the median, as a sigma.
pub(super) fn scatter(v: &[f64]) -> Option<f64> {
    if v.len() < 3 {
        return None;
    }
    let middle = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.0
    };
    let m = middle(v.to_vec());
    Some(1.4826 * middle(v.iter().map(|x| (x - m).abs()).collect()))
}

/// The comparison stars that suit the target: as bright as it, alone, not saturated and not at the
/// border.
fn choose(field: &[FieldStar], taken: &[(f64, f64)], size: (usize, usize), radii: [f64; 3]) -> Vec<(f64, f64)> {
    let near = |s: &FieldStar, x: f64, y: f64| (s.x - x).hypot(s.y - y);
    let Some(target) = taken.first().and_then(|(x, y)| field.iter().min_by(|a, b| near(a, *x, *y).total_cmp(&near(b, *x, *y)))) else {
        return Vec::new();
    };
    // the image moves during the night: stars well inside stay in every frame
    let border = radii[2] + 0.05 * size.0.min(size.1) as f64;
    let mut good: Vec<&FieldStar> = field
        .iter()
        .filter(|s| {
            !s.saturated
                && s.x > border
                && s.y > border
                && s.x < size.0 as f64 - border
                && s.y < size.1 as f64 - border
                && taken.iter().all(|(x, y)| near(s, *x, *y) > 2.0 * radii[2])
                && !field.iter().any(|o| *o != **s && near(o, s.x, s.y) < radii[2] + radii[0] && o.mag < s.mag + 4.0)
        })
        .collect();
    // a brighter star adds less noise than a fainter one
    let far = |s: &FieldStar| {
        let d = s.mag - target.mag;
        if d > 0.0 { 2.0 * d } else { -d }
    };
    good.sort_by(|a, b| far(a).total_cmp(&far(b)).then(a.x.total_cmp(&b.x)));
    good.iter().take(AUTO_STARS).map(|s| (s.x, s.y)).collect()
}

/// What one image gave: its FWHM, its airmass and the flux of every star.
struct Measured {
    fwhm: f64,
    airmass: Option<f64>,
    fluxes: Vec<Option<Flux>>,
    /// Why the target could not be measured.
    target: Option<&'static str>,
}

/// The curve from the fluxes: which comparison stars hold, and the points.
fn curve(s: &mut Series, frames: &[(usize, f64, Measured)], auto: bool, log: &mut Vec<String>) -> Result<()> {
    let n = frames.len();
    let refs: Vec<usize> = (0..s.stars.len()).filter(|&i| s.stars[i].role == Role::Comparison).collect();
    for (i, star) in s.stars.iter_mut().enumerate() {
        star.frames = frames.iter().filter(|f| f.2.fluxes[i].is_some()).count();
    }
    let label = |i: usize| format!("C{}", refs.iter().position(|r| *r == i).map_or(0, |p| p + 1));
    let mut used: Vec<usize> = Vec::new();
    for &i in &refs {
        if s.stars[i].frames > 0 && s.stars[i].frames as f64 >= COVERAGE * n as f64 {
            used.push(i);
        } else {
            log.push(format!("Warning: comparison star {} was measured on {} of {n} images and is not used", label(i), s.stars[i].frames));
        }
    }
    // a star chosen by itself that is missing somewhere would cost that image
    let whole: Vec<usize> = used.iter().copied().filter(|&i| s.stars[i].frames == n).collect();
    if auto && whole.len() >= 3 {
        used = whole;
    }
    // the magnitude of star `i` against the sum of `against`, on the images that have them all
    let against = |i: usize, against: &[usize]| -> Vec<f64> {
        frames
            .iter()
            .filter_map(|f| {
                let own = f.2.fluxes[i]?.flux;
                let sum: Option<f64> = against.iter().map(|&r| f.2.fluxes[r].map(|v| v.flux)).sum();
                Some(-2.5 * (own / sum?).log10())
            })
            .collect()
    };
    loop {
        let each: Vec<Option<f64>> = used
            .iter()
            .map(|&i| {
                let others: Vec<usize> = used.iter().copied().filter(|r| *r != i).collect();
                if others.is_empty() { None } else { scatter(&against(i, &others)) }
            })
            .collect();
        for (&i, v) in used.iter().zip(&each) {
            s.stars[i].scatter = *v;
        }
        if !auto || used.len() <= 3 {
            break;
        }
        let mut sorted: Vec<f64> = each.iter().flatten().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let (Some(middle), Some(worst)) = (sorted.get(sorted.len() / 2), sorted.last()) else { break };
        // an unsteady star chosen by itself is dropped, and the others are compared again
        let Some(at) = each.iter().position(|v| v == &Some(*worst)).filter(|_| *worst > 2.0 * middle && *worst > 0.003) else { break };
        log.push(format!("Comparison star {} varies more than the others ({worst:.4} mag) and is not used", label(used[at])));
        used.remove(at);
    }
    if used.is_empty() {
        return Err(Error::param("light_curve", "no comparison star could be measured on enough images"));
    }
    for &i in &used {
        s.stars[i].used = true;
    }
    if used.len() == 1 {
        log.push("Only one comparison star is used: with more of them the curve is more reliable".into());
    }
    // the zero: the given magnitudes, or the mean flux of the comparison stars
    let share = |i: usize| {
        let mut v: Vec<f64> = frames
            .iter()
            .filter_map(|f| {
                let sum: Option<f64> = used.iter().map(|&r| f.2.fluxes[r].map(|v| v.flux)).sum();
                Some(f.2.fluxes[i]?.flux / sum?)
            })
            .collect();
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(0.0)
    };
    let known: Vec<(usize, f64)> = used.iter().filter_map(|&i| Some((i, s.stars[i].given?))).collect();
    let part: f64 = known.iter().map(|(i, _)| share(*i)).sum();
    s.calibrated = !known.is_empty() && part > 0.0;
    let zero = if s.calibrated {
        -2.5 * known.iter().map(|(_, m)| 10f64.powf(-0.4 * m)).sum::<f64>().log10() + 2.5 * part.log10()
    } else {
        -2.5 * (used.len() as f64).log10()
    };
    let target = s.stars.iter().position(|v| v.role == Role::Target).unwrap_or(0);
    let check = s.stars.iter().position(|v| v.role == Role::Check);
    for (at, jd, m) in frames {
        let file = name_of(&s.files[*at]);
        let Some(own) = m.fluxes[target] else {
            s.left_out.push((file, format!("the star is {}", m.target.unwrap_or("too faint"))));
            continue;
        };
        let all: Option<Vec<Flux>> = used.iter().map(|&r| m.fluxes[r]).collect();
        let Some(all) = all else {
            s.left_out.push((file, "a comparison star could not be measured".into()));
            continue;
        };
        let sum: f64 = all.iter().map(|f| f.flux).sum();
        let var: f64 = all.iter().map(|f| f.err * f.err).sum();
        let of = |f: Flux| -2.5 * (f.flux / sum).log10() + zero;
        s.points.push(SeriesPoint {
            file,
            jd: *jd,
            hjd: None,
            airmass: m.airmass,
            fwhm: m.fwhm,
            mag: of(own),
            err: 1.0857 * ((own.err / own.flux).powi(2) + var / (sum * sum)).sqrt(),
            check: check.and_then(|c| m.fluxes[c]).map(of),
        });
    }
    if s.points.is_empty() {
        return Err(Error::param("light_curve", "the star could not be measured on any image with its comparison stars"));
    }
    if let Some(c) = check {
        s.stars[c].scatter = scatter(&s.points.iter().filter_map(|p| p.check).collect::<Vec<_>>());
        s.stars[c].used = true;
    }
    s.stars[target].scatter = scatter(&s.points.iter().map(|p| p.mag).collect::<Vec<_>>());
    s.stars[target].used = true;
    Ok(())
}

impl Series {
    /// Brightest and faintest magnitude of the curve.
    pub fn range(&self) -> Option<(f64, f64)> {
        let mags = || self.points.iter().map(|p| p.mag);
        (!self.points.is_empty()).then(|| (mags().fold(f64::INFINITY, f64::min), mags().fold(f64::NEG_INFINITY, f64::max)))
    }

    fn check_star(&self) -> Option<&SeriesStar> {
        self.stars.iter().find(|s| s.role == Role::Check)
    }

    /// The table of the points.
    fn csv(&self) -> String {
        let mut out = format!("file,jd,hjd,airmass,fwhm,{},error,check\n", if self.calibrated { "magnitude" } else { "difference" });
        let num = |v: Option<f64>, d: usize| v.map(|v| format!("{v:.d$}")).unwrap_or_default();
        for p in &self.points {
            out += &format!(
                "\"{}\",{:.6},{},{},{:.2},{:.5},{:.5},{}\n",
                p.file.replace('"', "\"\""),
                p.jd,
                num(p.hjd, 6),
                num(p.airmass, 4),
                p.fwhm,
                p.mag,
                p.err,
                num(p.check, 5)
            );
        }
        out
    }

    /// The three columns the sites of transits and variable stars take.
    fn dat(&self) -> String {
        let mut out = format!("# JD_UT {} err\n", if self.calibrated { "mag" } else { "V-C" });
        for p in &self.points {
            out += &format!("{:.6} {:.5} {:.5}\n", p.jd, p.mag, p.err);
        }
        out
    }

    fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        let kind = if self.calibrated { "magnitude" } else { "difference from the comparison stars" };
        if let Some((low, high)) = self.range() {
            let hours = (self.points[self.points.len() - 1].jd - self.points[0].jd) * 24.0;
            out.push(format!("Light curve: {} points over {hours:.2} hours", self.points.len()));
            out.push(format!("Star: {kind} from {low:.4} to {high:.4}, amplitude {:.4}", high - low));
        }
        let mut errs: Vec<f64> = self.points.iter().map(|p| p.err).collect();
        errs.sort_by(f64::total_cmp);
        if let Some(e) = errs.get(errs.len() / 2) {
            out.push(format!("Error of a point: {e:.4} mag"));
        }
        if let Some(v) = self.check_star().and_then(|s| s.scatter) {
            out.push(format!("Scatter of the check star: {v:.4} mag"));
        }
        out
    }
}

/// `light_curve -folder=`.
#[allow(clippy::too_many_lines)]
pub(super) fn exec(e: &mut Engine, args: &[String]) -> Result<Outcome> {
    let ask = Ask::parse(args)?;
    let root = e.resolve(&ask.folder);
    if !root.is_dir() {
        return Err(Error::param("light_curve", format!("{} is not a folder", root.display())));
    }
    let mut log: Vec<String> = Vec::new();
    let (frames, left_out) = read_folder(&root, "light_curve")?;
    let tell = |left: &[(String, String)], log: &mut Vec<String>| {
        for (file, why) in left {
            log.push(format!("Left out {file}: {why}"));
        }
    };
    let Some(first) = frames.get(ask.reference - 1) else {
        tell(&left_out, &mut log);
        astrot_core::live::flush(&mut log);
        return Err(match frames.len() {
            0 => Error::param("light_curve", "none of these images can be used"),
            n => Error::param("-ref", format!("there are {n} images")),
        });
    };
    let (size, filter, object) = (first.size, first.filter.clone(), first.object.clone());
    let chosen = first.path.clone();
    let mut s = Series { size, filter, object, left_out, ..Series::default() };
    let mut times = Vec::new();
    for f in frames {
        if f.path != chosen && f.size != size {
            s.left_out.push((name_of(&f.path), "another size".into()));
        } else if f.filter != s.filter {
            s.left_out.push((name_of(&f.path), format!("another filter ({})", f.filter)));
        } else {
            if f.path == chosen {
                s.reference = s.files.len();
            }
            times.push(f.jd);
            s.files.push(f.path);
        }
    }
    s.span = (times[0], times[times.len() - 1]);

    let img = astrot_io::load(&chosen)?;
    s.size = (img.width(), img.height());
    let layer = ask.channel.unwrap_or(usize::from(img.channels() > 1));
    if layer >= img.channels() {
        return Err(Error::param("-channel", format!("the images have {} channels", img.channels())));
    }
    let stars = detect_frame(e, &img, layer, FIELD_STARS, None)?.stars;
    s.fwhm = typical_fwhm(&stars);
    if stars.len() < Transformation::Similarity.min_stars() || s.fwhm <= 0.0 {
        return Err(Error::param("light_curve", format!("too few stars in {}: choose another image with -ref=", name_of(&chosen))));
    }
    s.field = stars.iter().map(|p| FieldStar { x: p.xpos, y: p.ypos, mag: p.mag, saturated: p.has_saturated }).collect();
    let own = [(1.7 * s.fwhm).max(3.0), (3.5 * s.fwhm).max(8.0), (6.0 * s.fwhm).max(14.0)];
    for (r, (given, own)) in s.radii.iter_mut().zip(ask.radii.iter().zip(own)) {
        *r = if *given > 0.0 { *given } else { own };
    }
    let [ap, inner, outer] = s.radii;
    if ap >= inner || inner >= outer {
        return Err(Error::param(
            "light_curve",
            format!("the radii must grow: aperture {ap:.1}, inside of the ring {inner:.1}, outside {outer:.1} pixels"),
        ));
    }
    log.push(format!("{} images, reference {}, FWHM {:.2} pixels", s.files.len(), name_of(&chosen), s.fwhm));
    log.push(format!("Aperture {ap:.1} pixels, sky ring from {inner:.1} to {outer:.1}"));
    if ask.list {
        tell(&s.left_out, &mut log);
        let data = json!({"images": s.files.len(), "fwhm": s.fwhm, "stars": s.field.len()});
        e.series = Some(s);
        return Ok(Outcome { messages: log, data: Some(data) });
    }

    // the stars asked for, centred on the reference image
    let wcs = astrot_core::wcs::Wcs::from_meta(&img.meta);
    let place = |p: Place| -> Result<(f64, f64)> {
        match p {
            Place::Pixel(x, y) => Ok((x, y)),
            Place::Sky(ra, dec) => {
                let wcs = wcs.as_ref().ok_or_else(|| {
                    Error::param("light_curve", format!("{} is not plate solved: give the stars in pixels", name_of(&chosen)))
                })?;
                let [fx, fy] =
                    wcs.world_to_pixel(ra, dec).ok_or_else(|| Error::param("light_curve", "the coordinates are not in the image"))?;
                Ok((fx - 0.5, s.size.1 as f64 - (fy - 0.5)))
            }
        }
    };
    let mut wanted: Vec<(Role, (f64, f64), Option<f64>)> = Vec::new();
    for role in [Role::Target, Role::Check, Role::Comparison] {
        for (_, p, mag) in ask.stars.iter().filter(|v| v.0 == role) {
            wanted.push((role, place(*p)?, *mag));
        }
    }
    if ask.auto {
        let taken: Vec<(f64, f64)> = wanted.iter().map(|w| w.1).collect();
        let found = choose(&s.field, &taken, s.size, s.radii);
        if found.is_empty() && !wanted.iter().any(|w| w.0 == Role::Comparison) {
            return Err(Error::param("light_curve", "no star of the image suits as a comparison: choose them by hand"));
        }
        wanted.extend(found.into_iter().map(|p| (Role::Comparison, p, None)));
    }
    let mut count = 0;
    for (role, p, given) in wanted {
        let (at, flux) = measure(e, &img, layer, p, s.fwhm, s.radii)?;
        let what = match role {
            Role::Target => "Star".to_string(),
            Role::Check => "Check star".to_string(),
            Role::Comparison => {
                count += 1;
                format!("Comparison star C{count}")
            }
        };
        match flux {
            Err(why) if role == Role::Target => {
                return Err(Error::param("light_curve", format!("the star at {:.1}, {:.1} is {why}", p.0, p.1)));
            }
            Err(why) => log.push(format!("Warning: {what} at {:.1}, {:.1} is {why}", p.0, p.1)),
            Ok(_) => log.push(format!("{what} at {:.1}, {:.1}", at.0, at.1)),
        }
        s.stars.push(SeriesStar { role, x: at.0, y: at.1, given, frames: 0, scatter: None, used: false });
    }
    let sky = wcs.as_ref().and_then(|w| {
        let t = &s.stars[0];
        super::stars::sky_position(w, t.x, t.y, s.size.1)
    });
    let sky = sky.or_else(|| {
        let deg = |key: &str| img.meta.get_f64(key);
        Some((deg("RA")?, deg("DEC")?))
    });
    drop(img);
    astrot_core::live::flush(&mut log);

    // every image on its own
    let (w, h) = s.size;
    let layers = if layer == 0 { 1 } else { 3 };
    let workers = astrot_seq::parallel::parallel_images(4 * astrot_seq::parallel::image_mb(w, h, layers, 4), s.files.len());
    let progress = astrot_seq::parallel::Progress::new("Light curve", s.files.len());
    let (engine, series, reference) = (&*e, &s, &stars[..stars.len().min(MATCH_STARS)]);
    let every: Vec<usize> = (0..s.files.len()).collect();
    let read = astrot_seq::parallel::map_ordered(&every, workers, |&i| -> std::result::Result<Measured, String> {
        let path = &series.files[i];
        let one = || -> std::result::Result<Measured, String> {
            let img = astrot_io::load(path).map_err(|e| e.to_string())?;
            if (img.width(), img.height()) != series.size || img.channels() <= layer {
                return Err("another size".into());
            }
            let (m, fwhm) = if i == series.reference {
                ([1.0, 0.0, 0.0, 0.0, 1.0, 0.0], series.fwhm)
            } else {
                let found = detect_frame(engine, &img, layer, MATCH_STARS, None).map_err(|e| e.to_string())?.stars;
                (way(reference, &found)?, typical_fwhm(&found))
            };
            let mut out = Measured { fwhm, airmass: None, fluxes: Vec::new(), target: None };
            for (k, star) in series.stars.iter().enumerate() {
                let at = carry(&m, (star.x, star.y));
                let (_, flux) = measure(engine, &img, layer, at, fwhm, series.radii).map_err(|e| e.to_string())?;
                if k == 0 {
                    out.target = flux.err();
                }
                out.fluxes.push(flux.ok());
            }
            let (ra, dec) = sky.unwrap_or((f64::NAN, f64::NAN));
            out.airmass = airmass(&img.meta, ra, dec);
            Ok(out)
        };
        let out = one();
        progress.image_done(i, &name_of(path));
        out
    });
    let mut measured = Vec::new();
    for (i, r) in read.into_iter().enumerate() {
        match r {
            Ok(m) => measured.push((i, times[i], m)),
            Err(why) => s.left_out.push((name_of(&s.files[i]), why)),
        }
    }
    curve(&mut s, &measured, ask.auto, &mut log)?;
    if let Some((ra, dec)) = sky {
        for p in &mut s.points {
            p.hjd = Some(super::period::heliocentric(p.jd, ra, dec));
        }
    }
    log.extend(s.lines());
    tell(&s.left_out, &mut log);

    // the files
    let base = if ask.out.is_empty() { root.join("light_curve") } else { astrot_core::paths::without_extension(e.resolve(&ask.out)) };
    if let Some(dir) = base.parent() {
        std::fs::create_dir_all(dir).map_err(|err| Error::io(dir, err))?;
    }
    let file = |ext: &str| PathBuf::from(format!("{}{ext}", base.display()));
    for (ext, text) in [(".csv", s.csv()), (".dat", s.dat())] {
        let path = file(ext);
        astrot_core::textfile::write(&path, &text).map_err(|err| Error::io(&path, err))?;
        s.written.push(path);
    }
    let points: Vec<super::lightcurve::LcPoint> =
        s.points.iter().map(|p| super::lightcurve::LcPoint { date: p.jd, mag: p.mag, err: p.err }).collect();
    let checks: Vec<(f64, f64)> = s.points.iter().filter_map(|p| Some((p.jd, p.check?))).collect();
    let plot = super::lightcurve::light_curve_png(&points, &checks, 1200, 800, false)?;
    let path = file(".png");
    astrot_io::save(&path, &plot, &astrot_io::SaveOptions { sample: SampleFormat::U8, ..Default::default() })?;
    s.written.push(path);
    if let Some(observer) = &ask.aavso {
        let band = if ask.filter.is_empty() {
            let guess = filter_to_aavso(&s.filter).0;
            let colour = layers == 3 || super::stars::is_cfa_header(&astrot_io::read_header(&chosen)?.0, 1);
            guess.map(str::to_string).or_else(|| colour.then(|| "TG".to_string())).ok_or_else(|| {
                Error::param("-aavso", "the filter is not known from the images: give its AAVSO code with -filter=, as V or CV")
            })?
        } else {
            ask.filter.clone()
        };
        let (ra, dec) = sky.unwrap_or((f64::NAN, f64::NAN));
        let rows: Vec<AavsoRow> = s
            .points
            .iter()
            .map(|p| AavsoRow {
                name: ask.name.clone(),
                date_jd: p.jd,
                mag: p.mag,
                filt: band.clone(),
                merr: Some(p.err),
                kname: if p.check.is_some() { "check".into() } else { "na".into() },
                kmag: p.check,
                amass: p.airmass,
                ra,
                dec,
            })
            .collect();
        let path = file("_aavso.txt");
        let text = format_extended(&rows, observer)?;
        astrot_core::textfile::write(&path, &text).map_err(|err| Error::io(&path, err))?;
        s.written.push(path);
    }
    log.extend(s.written.iter().map(|p| format!("{} has been saved.", p.display())));
    let data = json!({
        "points": s.points.len(),
        "left_out": s.left_out.len(),
        "file": file(".dat"),
        "plot": file(".png"),
        "check_scatter": s.check_star().and_then(|c| c.scatter),
    });
    e.series = Some(s);
    Ok(Outcome { messages: log, data: Some(data) })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::CardValue;

    const W: usize = 260;
    const H: usize = 200;

    /// A pseudo random number between 0 and 1.
    fn next(seed: &mut u64) -> f64 {
        *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (*seed >> 33) as f64 / (1u64 << 31) as f64
    }

    /// The stars of the field, as shown: the first is the one that varies.
    fn field() -> Vec<(f64, f64, f64)> {
        let mut seed = 7;
        let mut out = vec![(130.3, 96.7, 0.30), (70.2, 60.4, 0.35), (190.8, 140.1, 0.28), (80.6, 150.3, 0.25), (185.5, 50.9, 0.32)];
        while out.len() < 26 {
            let s = (15.0 + next(&mut seed) * 230.0, 15.0 + next(&mut seed) * 170.0, 0.03 + next(&mut seed) * 0.1);
            if out.iter().all(|o| (o.0 - s.0).hypot(o.1 - s.1) > 17.0) {
                out.push(s);
            }
        }
        out
    }

    /// The field turned by `angle` and moved by `shift`, with the first star fainter by `drop` mag.
    fn image(k: usize, angle: f64, shift: (f64, f64), drop: f64, clear: f64, top_down: bool) -> Image {
        let mut data = vec![0f32; W * H];
        let mut seed = 1000 + k as u64;
        for v in &mut data {
            *v = (0.05 + 0.0008 * (next(&mut seed) + next(&mut seed) - 1.0)) as f32;
        }
        let (c, s) = (angle.cos(), angle.sin());
        for (i, (x, y, a)) in field().into_iter().enumerate() {
            let (dx, dy) = (x - 130.0, y - 100.0);
            let (px, py) = (130.0 + c * dx - s * dy + shift.0, 100.0 + s * dx + c * dy + shift.1);
            let a = a * clear * if i == 0 { 10f64.powf(-0.4 * drop) } else { 1.0 };
            for row in (py - 9.0).max(0.0) as usize..((py + 9.0) as usize).min(H) {
                for col in (px - 9.0).max(0.0) as usize..((px + 9.0) as usize).min(W) {
                    let d = (col as f64 + 0.5 - px).powi(2) + (row as f64 + 0.5 - py).powi(2);
                    let at = if top_down { row } else { H - 1 - row };
                    data[at * W + col] += (a * (-d / (2.0 * 1.4 * 1.4)).exp()) as f32;
                }
            }
        }
        let mut img = Image::from_planar(W, H, 1, data).unwrap();
        img.meta.display_top_down = top_down;
        let date = format!("2026-12-30T{:02}:{:02}:00", 20 + k / 6, 10 * (k % 6));
        img.meta.set("DATE-OBS", CardValue::Str(date), "");
        img.meta.set("EXPTIME", CardValue::Real(60.0), "");
        img.meta.set("FILTER", CardValue::Str("V".into()), "");
        img
    }

    const DROPS: [f64; 10] = [0.0, 0.0, 0.02, 0.06, 0.1, 0.1, 0.07, 0.03, 0.0, 0.0];

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astrot-series-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (k, drop) in DROPS.iter().enumerate() {
            // the mount drifts, and turns the field over halfway
            let turn = if k < 5 { 0.004 * k as f64 } else { std::f64::consts::PI + 0.01 };
            let img = image(k, turn, (1.3 * k as f64, -0.8 * k as f64), *drop, 1.0 - 0.02 * k as f64, k % 2 == 0);
            astrot_io::save_as_shown(dir.join(format!("star_{k:02}.fit")), &img, &astrot_io::SaveOptions::default()).unwrap();
        }
        dir
    }

    fn engine(dir: &Path) -> Engine {
        Engine { cwd: dir.to_path_buf(), ..Engine::default() }
    }

    #[test]
    fn the_dip_of_a_star_is_found_on_images_that_move_and_turn() {
        let dir = folder("dip");
        let mut e = engine(&dir);
        e.exec_line("light_curve -folder=. -list").unwrap();
        let s = e.series.clone().unwrap();
        assert_eq!(s.files.len(), DROPS.len());
        assert!(s.field.iter().any(|f| (f.x - 130.3).hypot(f.y - 96.7) < 0.3), "the places are the ones of the image as shown");
        let line = "light_curve -folder=. -at=131,96 -refat=70,60,11.0 -refat=191,140 -refat=80,150 -check=185,51 -name=X -aavso=OBS";
        e.exec_line(line).unwrap();
        let s = e.series.clone().unwrap();
        assert_eq!((s.points.len(), s.left_out.len()), (DROPS.len(), 0), "{:?}", s.left_out);
        assert!(s.calibrated);
        for (p, drop) in s.points.iter().zip(DROPS) {
            assert!((p.mag - s.points[0].mag - drop).abs() < 0.01, "{} {} {drop}", p.file, p.mag);
            assert!((p.check.unwrap() - s.points[0].check.unwrap()).abs() < 0.01);
            assert!(p.err > 0.0 && p.err < 0.02);
        }
        // the star of magnitude 11.0 has a peak of 0.35, the target of 0.30
        assert!((s.points[0].mag - 11.167).abs() < 0.02, "{}", s.points[0].mag);
        // the middle of an exposure of a minute
        assert!((s.points[0].jd - (2_461_405.333_333 + 30.0 / 86400.0)).abs() < 1e-5, "{}", s.points[0].jd);
        let report = std::fs::read_to_string(dir.join("light_curve_aavso.txt")).unwrap();
        assert!(report.contains("#OBSCODE=OBS") && report.contains("\nX,") && !report.contains("NaN"), "{report}");
        for f in ["light_curve.csv", "light_curve.dat", "light_curve.png"] {
            assert!(dir.join(f).is_file(), "{f}");
        }
        // the plot saved in the folder is not an image of the series, and a second run gives the same
        let first = std::fs::read(dir.join("light_curve.csv")).unwrap();
        e.exec_line(line).unwrap();
        assert_eq!(first, std::fs::read(dir.join("light_curve.csv")).unwrap());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_comparison_stars_are_chosen_and_the_unsteady_ones_dropped() {
        let dir = folder("auto");
        // an exposure saved twice, a dark and a file cut short
        std::fs::copy(dir.join("star_03.fit"), dir.join("copy.fit")).unwrap();
        let mut dark = image(3, 0.0, (0.0, 0.0), 0.0, 0.0, true);
        dark.meta.set("IMAGETYP", CardValue::Str("Dark Frame".into()), "");
        astrot_io::save(dir.join("dark.fit"), &dark, &astrot_io::SaveOptions::default()).unwrap();
        let mut e = engine(&dir);
        e.exec_line("light_curve -folder=. -at=130.3,96.7 -refat=auto").unwrap();
        let s = e.series.clone().unwrap();
        assert_eq!((s.points.len(), s.left_out.len()), (DROPS.len(), 2), "{:?}", s.left_out);
        assert!(!s.calibrated && s.stars.iter().filter(|v| v.role == Role::Comparison && v.used).count() >= 3);
        for (p, drop) in s.points.iter().zip(DROPS) {
            assert!((p.mag - s.points[0].mag - drop).abs() < 0.015, "{} {} {drop}", p.file, p.mag);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_wrong_line_is_an_error() {
        let ask = |line: &str| Ask::parse(&line.split(' ').map(str::to_string).collect::<Vec<_>>());
        assert!(ask("-folder=a -list").is_ok());
        assert!(ask("-folder=a -at=1,2 -refat=3,4 -refat=5,6,12.1 -check=7,8").is_ok());
        for wrong in [
            "-folder=a",
            "-folder=a -at=1,2",
            "-folder=a -at=1 -refat=auto",
            "-folder=a -at=1,2 -at=3,4 -refat=auto",
            "-folder=a -at=1,2 -refat=auto -aperture=x",
            "-folder=a -at=1,2 -refat=auto -wrong=1",
            "-folder=a -at=1,2 -refat=3,4 -aavso=A -name=X",
            "-folder=a -at=1,2,3 -refat=3,4",
        ] {
            assert!(ask(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_marks_of_an_axis_are_round() {
        assert_eq!(axis_step(0.1, 8.0), (0.02, 2));
        assert_eq!(axis_step(10.0, 8.0), (2.0, 0));
    }
}
