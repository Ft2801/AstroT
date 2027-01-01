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

//! `moving_objects`: the asteroids and comets that move over the images of one night. The stars tie
//! every image to the others and to the Gaia catalogue; what is left and moves along a line is an
//! object, whose place and magnitude are measured on every image. The known ones get their name from
//! the SkyBoT service of the IMCCE. `moving_report` writes them for the Minor Planet Center.

use std::path::PathBuf;

use astrot_core::wcs::Wcs;
use astrot_core::{Error, Image, Result};
use astrot_register::psf::PsfStar;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::mpc::{self, Designation, Observer, Place};
use super::sequence_tools::RawParams;
use super::stars::{detect_frame, detect_frame_sigma, sky_position};
use super::timeseries::{Affine, LeftOut, MATCH_STARS, Point, Shown, carry, measure, name_of, read_folder, typical_fwhm, way};
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome, words};

const USAGE: &str = "moving_objects -folder=folder [-ref=0] [-at=file,x,y,file,x,y] ... [-nofind] [-speed=10] [-limit=0] [-obscode=500] [-hours=0] [-out=file.csv]";
const REPORT_USAGE: &str = "moving_report file -observer=name -design=Reflector -aperture=metres [-detector=CMOS] [-obscode=XXX] [-only=1,2] [-name=number:designation] ...";

/// Sources of an image that are not stars, the brightest first, that a line is looked for among.
const MOST_LOOSE: usize = 300;
/// Sources looked for on an image, and the threshold: an asteroid is often one of the faintest.
const MOST_SOURCES: usize = 8000;
const DEPTH: f64 = 0.25;
/// Images each guess of a line is tried on.
const MOST_TRIED: usize = 40;
/// Stars of the catalogue asked for, and the ones of an image measured.
const SKY_STARS: usize = 6000;
const TIE_STARS: usize = 120;
/// The side of the small pictures around an object.
pub const STAMP: usize = 61;
/// Known objects measured, the brightest first.
const MOST_KNOWN: usize = 60;

/// An object on one image.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sighting {
    /// Which of [`Moving::files`].
    pub image: usize,
    pub jd: f64,
    /// In the pixels of its image as it is shown.
    pub x: f64,
    pub y: f64,
    pub ra: f64,
    pub dec: f64,
    pub mag: f64,
    pub mag_err: f64,
    pub snr: f64,
    /// The error of its place, and how far it is from the motion of all, in arcseconds.
    pub err: f64,
    pub off: f64,
    /// Whether it counts: a place on a star, or far from the motion, does not.
    pub good: bool,
}

/// An asteroid or a comet of the images.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Mover {
    /// The name of a known object; empty for an unknown one.
    pub name: String,
    pub kind: String,
    /// The magnitude expected of a known object.
    pub expected: Option<f64>,
    pub mag: f64,
    pub mag_err: f64,
    /// Arcseconds an hour, and from the north through the east in degrees.
    pub motion: f64,
    pub direction: f64,
    /// How far from the place expected, along the right ascension and the declination, in arcseconds.
    pub away: Option<(f64, f64)>,
    pub seen: Vec<Sighting>,
    /// The part of the image around each sighting, [`STAMP`] pixels a side.
    #[serde(skip)]
    pub stamps: Vec<Vec<u8>>,
}

/// How an image is tied to the others and to the sky.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Tied {
    pub file: PathBuf,
    pub jd: f64,
    pub exposure: Option<f64>,
    /// From the reference image to this one.
    pub way: [f64; 6],
    pub fwhm: f64,
    /// Stars of the catalogue it rests on, and how far they are from it, in arcseconds.
    pub stars: usize,
    pub rms: f64,
}

impl Tied {
    /// The place on this image of a point of the reference image.
    pub fn from_reference(&self, p: (f64, f64)) -> (f64, f64) {
        carry(&self.way, p)
    }

    /// The place on the reference image of a point of this one.
    pub fn to_reference(&self, p: (f64, f64)) -> (f64, f64) {
        turned(&self.way).map_or(p, |m| carry(&m, p))
    }
}

/// What the images of a folder hold.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Moving {
    pub images: Vec<Tied>,
    pub reference: usize,
    pub size: (usize, usize),
    /// Arcseconds a pixel.
    pub scale: f64,
    pub movers: Vec<Mover>,
    pub left_out: Vec<(String, String)>,
    /// The known objects of the field that could not be seen: the name and the magnitude.
    pub unseen: Vec<(String, Option<f64>)>,
    /// The archive of the known objects did not answer: a known one can be called unknown.
    pub unasked: bool,
    pub written: Vec<PathBuf>,
}

/// A place on an image, and where it is on another one.
type Pair = (Point, Point);

/// The objects of one image, each with its small picture; none where it was not seen.
type Seen = Vec<Option<(Sighting, Vec<u8>)>>;

/// An object given by hand: two images, by their names, and its place on each.
type Given = [(String, f64, f64); 2];

#[derive(Debug, Clone, Default, PartialEq)]
struct Ask {
    folder: String,
    reference: usize,
    given: Vec<Given>,
    find: bool,
    /// Arcseconds a minute.
    speed: f64,
    limit: f64,
    obscode: String,
    hours: f64,
    out: String,
}

fn ask(args: &[String]) -> Result<Ask> {
    let mut a = Ask { find: true, speed: 10.0, obscode: "500".into(), ..Ask::default() };
    for word in args {
        if word == "-nofind" {
            a.find = false;
            continue;
        }
        let Some((key, value)) = word.split_once('=') else { return Err(words::usage_err(USAGE)) };
        let wrong = || Error::param(key, format!("`{value}` is not a valid value"));
        let number = || value.trim().parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(wrong);
        match key {
            "-folder" => a.folder = value.to_string(),
            "-ref" => a.reference = value.trim().parse().map_err(|_| wrong())?,
            "-speed" => a.speed = number().and_then(|v| if v > 0.0 { Ok(v) } else { Err(wrong()) })?,
            "-limit" => a.limit = number()?,
            "-hours" => a.hours = number().and_then(|v| if v.abs() <= 24.0 { Ok(v) } else { Err(wrong()) })?,
            "-obscode" => a.obscode = super::solar_objects::observatory(value).ok_or_else(wrong)?,
            "-out" => a.out = value.to_string(),
            "-at" => {
                let v: Vec<&str> = value.split(',').map(str::trim).collect();
                let at = |k: usize| v[k].parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(wrong);
                if v.len() != 6 || v[0].is_empty() || v[0] == v[3] {
                    return Err(wrong());
                }
                a.given.push([(v[0].to_string(), at(1)?, at(2)?), (v[3].to_string(), at(4)?, at(5)?)]);
            }
            _ => return Err(words::usage_err(USAGE)),
        }
    }
    if a.folder.is_empty() {
        return Err(words::usage_err(USAGE));
    }
    Ok(a)
}

fn parse(args: &[String]) -> Result<Value> {
    ask(args)?;
    ser(&RawParams { args: args.to_vec() })
}

fn fail(text: impl Into<String>) -> Error {
    Error::param("moving_objects", text.into())
}

/// Points found again by their place: a grid with about one point in each cell.
struct Cells {
    reach: f64,
    cell: f64,
    from: (f64, f64),
    size: (usize, usize),
    /// Where the points of each cell start among `points`.
    start: Vec<u32>,
    points: Vec<u32>,
}

impl Cells {
    /// `reach` is the farthest a point is looked for.
    fn new(reach: f64, points: impl Iterator<Item = (f64, f64)>) -> Cells {
        let of: Vec<(f64, f64)> = points.collect();
        let span = |v: &dyn Fn(&(f64, f64)) -> f64| {
            let finite = of.iter().map(v).filter(|v| v.is_finite());
            finite.fold((f64::INFINITY, f64::NEG_INFINITY), |s, v| (s.0.min(v), s.1.max(v)))
        };
        let (x, y) = (span(&|p| p.0), span(&|p| p.1));
        let (w, h) = ((x.1 - x.0).max(0.0), (y.1 - y.0).max(0.0));
        let cell = (w.max(reach) * h.max(reach) / of.len().max(1) as f64).sqrt().max(reach);
        let mut c = Cells { reach, cell, from: (x.0, y.0), size: (0, 0), start: vec![0], points: Vec::new() };
        if !w.is_finite() || !h.is_finite() {
            return c;
        }
        c.size = ((w / cell) as usize + 1, (h / cell) as usize + 1);
        let own = |p: &(f64, f64)| {
            let (i, j) = (((p.0 - x.0) / cell) as usize, ((p.1 - y.0) / cell) as usize);
            (p.0.is_finite() && p.1.is_finite()).then(|| j.min(c.size.1 - 1) * c.size.0 + i.min(c.size.0 - 1))
        };
        let mut start = vec![0u32; c.size.0 * c.size.1 + 1];
        for k in of.iter().filter_map(own) {
            start[k + 1] += 1;
        }
        for k in 1..start.len() {
            start[k] += start[k - 1];
        }
        let (mut next, mut points) = (start.clone(), vec![0u32; start[start.len() - 1] as usize]);
        for (i, k) in of.iter().enumerate().filter_map(|(i, p)| Some((i, own(p)?))) {
            points[next[k] as usize] = i as u32;
            next[k] += 1;
        }
        (c.start, c.points) = (start, points);
        c
    }

    /// All the points within the reach of `p`, and some more.
    fn around(&self, p: (f64, f64)) -> impl Iterator<Item = usize> + '_ {
        let cells = |v: f64, from: f64, n: usize| {
            let (a, b) = ((v - self.reach - from) / self.cell, (v + self.reach - from) / self.cell);
            // a border falls in the last cell
            if b >= 0.0 && a <= n as f64 { (a.max(0.0) as usize).min(n - 1)..(b as usize + 1).min(n) } else { 0..0 }
        };
        let (columns, rows) = (cells(p.0, self.from.0, self.size.0), cells(p.1, self.from.1, self.size.1));
        rows.flat_map(move |j| {
            let row = j * self.size.0;
            let on =
                if columns.is_empty() { 0..0 } else { self.start[row + columns.start] as usize..self.start[row + columns.end] as usize };
            self.points[on].iter().map(|i| *i as usize)
        })
    }

    /// The nearest point within the reach, and its distance.
    fn nearest(&self, p: (f64, f64), of: impl Fn(usize) -> (f64, f64)) -> Option<(usize, f64)> {
        self.around(p)
            .map(|i| (i, (of(i).0 - p.0).hypot(of(i).1 - p.1)))
            .filter(|v| v.1 <= self.reach)
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
    }

    /// Whether a point is within the reach.
    fn any(&self, p: (f64, f64), of: impl Fn(usize) -> (f64, f64)) -> bool {
        self.around(p).any(|i| (of(i).0 - p.0).hypot(of(i).1 - p.1) <= self.reach)
    }
}

fn turned(m: &Affine) -> Option<Affine> {
    let det = m[0] * m[4] - m[1] * m[3];
    if det.abs() < 1e-9 {
        return None;
    }
    let (a, b, c, d) = (m[4] / det, -m[1] / det, -m[3] / det, m[0] / det);
    Some([a, b, -(a * m[2] + b * m[5]), c, d, -(c * m[2] + d * m[5])])
}

/// The way from the pixels of an image to the ones its solution has for the same sky: polynomials,
/// which also take what is left of the distortion.
#[derive(Debug, Clone, Default)]
struct Bend {
    degree: usize,
    centre: (f64, f64),
    unit: f64,
    x: Vec<f64>,
    y: Vec<f64>,
}

impl Bend {
    fn terms(&self, (x, y): (f64, f64)) -> Vec<f64> {
        let (u, v) = ((x - self.centre.0) / self.unit, (y - self.centre.1) / self.unit);
        (0..=self.degree).flat_map(|n| (0..=n).map(move |k| u.powi((n - k) as i32) * v.powi(k as i32))).collect()
    }

    fn at(&self, p: (f64, f64)) -> (f64, f64) {
        let t = self.terms(p);
        let sum = |c: &[f64]| c.iter().zip(&t).map(|(c, t)| c * t).sum::<f64>();
        (p.0 + sum(&self.x), p.1 + sum(&self.y))
    }

    /// Fitted to the pairs, the far ones left out; with the distance of the ones kept.
    fn new(pairs: &[Pair], size: (usize, usize)) -> Option<(Bend, f64, Vec<bool>)> {
        let mut kept = vec![true; pairs.len()];
        let mut found = None;
        for _ in 0..8 {
            let n = kept.iter().filter(|k| **k).count();
            let degree = match n {
                0..=3 => return None,
                4..=19 => 1,
                20..=59 => 2,
                _ => 3,
            };
            let (w, h) = (size.0 as f64, size.1 as f64);
            let mut b = Bend { degree, centre: (w / 2.0, h / 2.0), unit: w.max(h) / 2.0, ..Bend::default() };
            let m = (degree + 1) * (degree + 2) / 2;
            let (mut a, mut bx, mut by) = (vec![0.0; m * m], vec![0.0; m], vec![0.0; m]);
            for (p, q) in pairs.iter().zip(&kept).filter(|v| *v.1).map(|v| v.0) {
                let t = b.terms(*p);
                for j in 0..m {
                    bx[j] += t[j] * (q.0 - p.0);
                    by[j] += t[j] * (q.1 - p.1);
                    for k in 0..=j {
                        a[j * m + k] += t[j] * t[k];
                    }
                }
            }
            b.x = super::period::solve(&mut a.clone(), &bx, m)?;
            b.y = super::period::solve(&mut a, &by, m)?;
            let off = |v: &Pair| {
                let p = b.at(v.0);
                (p.0 - v.1.0).hypot(p.1 - v.1.1)
            };
            let far: Vec<f64> = pairs.iter().map(off).collect();
            let mut sorted: Vec<f64> = far.iter().zip(&kept).filter(|v| *v.1).map(|v| *v.0).collect();
            sorted.sort_by(f64::total_cmp);
            let limit = (3.0 * sorted[sorted.len() / 2]).max(0.05);
            let rms = (sorted.iter().map(|v| v * v).sum::<f64>() / n as f64).sqrt();
            let next: Vec<bool> = far.iter().zip(&kept).map(|(f, k)| *k && *f <= limit).collect();
            let same = next == kept;
            found = Some((b, rms, kept));
            if same || next.iter().filter(|k| **k).count() < 4 {
                break;
            }
            kept = next;
        }
        found
    }
}

/// A star of the catalogue, at the place of the reference image its solution gives.
#[derive(Debug, Clone, Copy)]
struct SkyStar {
    x: f64,
    y: f64,
    mag: f64,
}

/// A source of an image, in the pixels of the reference image.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Source {
    x: f64,
    y: f64,
    mag: f64,
}

/// An image tied to the sky.
struct Frame {
    tied: Tied,
    way: Affine,
    bend: Bend,
    /// What makes a magnitude of Gaia of the instrumental one, and its error.
    zero: (f64, f64),
    sources: Vec<Source>,
    /// The faintest magnitude a star was found at.
    faint: f64,
}

/// Aperture, inner and outer radius of the sky ring.
fn radii(fwhm: f64) -> [f64; 3] {
    [(1.5 * fwhm).max(2.5), (3.5 * fwhm).max(8.0), (6.0 * fwhm).max(14.0)]
}

fn middle(mut v: Vec<f64>) -> Option<f64> {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied()
}

/// Ties an image to the catalogue, by the stars found on it.
fn tie(
    e: &Engine,
    img: &Image,
    layer: usize,
    stars: &[PsfStar],
    way: Affine,
    fwhm: f64,
    sky: &[SkyStar],
) -> std::result::Result<(Bend, f64, usize, (f64, f64)), String> {
    let size = (img.width(), img.height());
    let few = || "too few stars of the catalogue in it".to_string();
    // the stars of the catalogue near the ones of the image, first loosely
    let reach = (2.0 * fwhm).max(6.0);
    let cells = Cells::new(reach, stars.iter().map(|s| (s.xpos, s.ypos)));
    let mut pairs = Vec::new();
    for s in sky {
        if let Some((i, _)) = cells.nearest(carry(&way, (s.x, s.y)), |i| (stars[i].xpos, stars[i].ypos)) {
            pairs.push(((stars[i].xpos, stars[i].ypos), (s.x, s.y), s.mag, stars[i].has_saturated));
        }
    }
    let places: Vec<Pair> = pairs.iter().map(|p| (p.0, p.1)).collect();
    let (_, _, kept) = Bend::new(&places, size).ok_or_else(few)?;
    let mut keep = kept.into_iter();
    pairs.retain(|_| keep.next().unwrap_or(false));
    // then the centre and the light of the brightest that are not saturated, as an object is measured
    let mut good = Vec::new();
    let r = radii(fwhm);
    for (at, to, mag, saturated) in pairs {
        if good.len() == TIE_STARS {
            break;
        }
        if saturated {
            continue;
        }
        if let (found, Ok(f)) = measure(e, img, layer, at, fwhm, r).map_err(|e| e.to_string())?
            && f.flux > 0.0
        {
            good.push((found, to, mag, -2.5 * f.flux.log10()));
        }
    }
    let of: Vec<_> = good.iter().map(|g| (g.0, g.1)).collect();
    let (bend, rms, kept) = Bend::new(&of, size).ok_or_else(few)?;
    let n = kept.iter().filter(|k| **k).count();
    let zeros: Vec<f64> = good.iter().zip(&kept).filter(|v| *v.1).map(|v| v.0.2 - v.0.3).collect();
    let zero = middle(zeros.clone()).ok_or_else(few)?;
    let spread = super::timeseries::scatter(&zeros).unwrap_or(0.0) / (zeros.len() as f64).sqrt();
    Ok((bend, rms, n, (zero, spread)))
}

/// Something that moves along a line on the reference image.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Line {
    /// The place at time 0, and the motion in pixels a day.
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    hits: usize,
}

impl Line {
    fn at(&self, t: f64) -> (f64, f64) {
        (self.x + self.vx * t, self.y + self.vy * t)
    }

    fn through((t, x, y): (f64, f64, f64), (s, p, q): (f64, f64, f64)) -> Line {
        let (vx, vy) = ((p - x) / (s - t), (q - y) / (s - t));
        Line { x: x - vx * t, y: y - vy * t, vx, vy, hits: 0 }
    }
}

/// The sources of each image that are not at the same place on others: no star.
fn loose(images: &[&[Source]], near: f64) -> Vec<Vec<Source>> {
    let cells: Vec<Cells> = crate::parx::tasks(images, |v| Cells::new(near, v.iter().map(|s| (s.x, s.y))));
    let enough = ((0.4 * images.len() as f64).ceil() as usize).max(2);
    let every: Vec<usize> = (0..images.len()).collect();
    crate::parx::tasks(&every, |&i| {
        let fixed = |s: &Source| {
            let again = (0..images.len()).filter(|j| *j != i && cells[*j].any((s.x, s.y), |k| (images[*j][k].x, images[*j][k].y)));
            again.take(enough).count() == enough
        };
        let mut left: Vec<Source> = images[i].iter().filter(|s| !fixed(s)).copied().collect();
        left.sort_by(|a, b| a.mag.total_cmp(&b.mag));
        left.truncate(MOST_LOOSE);
        left
    })
}

/// The lines along which the loose sources move.
fn lines(times: &[f64], images: &[Vec<Source>], near: f64, fastest: f64, least: f64) -> Vec<Line> {
    let n = images.len();
    if n < 4 {
        return Vec::new();
    }
    let cells: Vec<Cells> = images.iter().map(|v| Cells::new(near, v.iter().map(|s| (s.x, s.y)))).collect();
    let need = ((0.6 * n as f64).ceil() as usize).max(4);
    let hits = |l: &Line, mag: f64, of: &[usize]| -> Vec<(usize, usize)> {
        of.iter()
            .filter_map(|&k| {
                let p = l.at(times[k]);
                let at = |i: usize| (images[k][i].x, images[k][i].y);
                cells[k]
                    .around(p)
                    .map(|i| (i, (at(i).0 - p.0).hypot(at(i).1 - p.1)))
                    .filter(|(i, d)| *d <= near && (images[k][*i].mag - mag).abs() < 1.0)
                    .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
                    .map(|(i, _)| (k, i))
            })
            .collect()
    };
    let every: Vec<usize> = (0..n).collect();
    // whether `least` of the images `of` have it, given up as soon as they cannot
    let seen = |l: &Line, mag: f64, of: &[usize], least: usize| -> bool {
        let mut missing = 0;
        of.iter().all(|&k| {
            let p = l.at(times[k]);
            let on = |i: usize| {
                let s = &images[k][i];
                (s.mag - mag).abs() < 1.0 && (s.x - p.0).hypot(s.y - p.1) <= near
            };
            missing += usize::from(!cells[k].around(p).any(on));
            of.len() - missing >= least
        })
    };
    // a few images of the first part against a few of the last one
    let pick = |from: usize, to: usize| -> Vec<usize> {
        let mut v: Vec<usize> = (0..3).map(|k| from + (to - from) * k / 2).collect();
        v.dedup();
        v
    };
    let (early, late) = (pick(0, (n - 1) / 4), pick(n - 1 - (n - 1) / 4, n - 1));
    let tried: Vec<usize> = (0..n.min(MOST_TRIED)).map(|k| k * n / n.min(MOST_TRIED)).collect();
    let part = ((0.55 * tried.len() as f64).ceil() as usize).max(3);
    let mut seeds = Vec::new();
    for &i in &early {
        for &j in late.iter().filter(|j| times[**j] > times[i]) {
            seeds.extend((0..images[i].len()).map(|a| (i, j, a)));
        }
    }
    let found = crate::parx::tasks(&seeds, |&(i, j, a)| {
        let (s, dt) = (images[i][a], times[j] - times[i]);
        let mut out = Vec::new();
        for o in &images[j] {
            let d = (o.x - s.x).hypot(o.y - s.y);
            if d < least || d > fastest * dt || (o.mag - s.mag).abs() > 1.0 {
                continue;
            }
            let mut l = Line::through((times[i], s.x, s.y), (times[j], o.x, o.y));
            let mag = (s.mag + o.mag) / 2.0;
            if !seen(&l, mag, &tried, part) {
                continue;
            }
            // the line of all its places, twice
            let mut on = Vec::new();
            for _ in 0..2 {
                on = hits(&l, mag, &every);
                let points: Vec<(f64, f64, f64)> = on.iter().map(|(k, i)| (times[*k], images[*k][*i].x, images[*k][*i].y)).collect();
                match straight(&points) {
                    Some(now) => l = now,
                    None => break,
                }
            }
            l.hits = on.len();
            if l.hits >= need {
                out.push(l);
            }
        }
        out
    });
    let mut all: Vec<Line> = found.into_iter().flatten().collect();
    all.sort_by(|a, b| b.hits.cmp(&a.hits).then(a.x.total_cmp(&b.x)).then(a.y.total_cmp(&b.y)));
    // the same object found from other pairs of images
    let ends = [times[0], times[n - 1]];
    let same = |a: &Line, b: &Line| ends.iter().all(|t| (a.at(*t).0 - b.at(*t).0).hypot(a.at(*t).1 - b.at(*t).1) < 3.0 * near);
    let mut out: Vec<Line> = Vec::new();
    for l in all {
        if !out.iter().any(|o| same(o, &l)) {
            out.push(l);
        }
    }
    out
}

/// The line nearest to the points (time and place).
fn straight(points: &[(f64, f64, f64)]) -> Option<Line> {
    let n = points.len() as f64;
    let mean = |f: &dyn Fn(&(f64, f64, f64)) -> f64| points.iter().map(f).sum::<f64>() / n;
    let (t, x, y) = (mean(&|p| p.0), mean(&|p| p.1), mean(&|p| p.2));
    let tt: f64 = points.iter().map(|p| (p.0 - t).powi(2)).sum();
    if points.len() < 2 || tt <= 0.0 {
        return None;
    }
    let vx = points.iter().map(|p| (p.0 - t) * (p.1 - x)).sum::<f64>() / tt;
    let vy = points.iter().map(|p| (p.0 - t) * (p.2 - y)).sum::<f64>() / tt;
    Some(Line { x: x - vx * t, y: y - vy * t, vx, vy, hits: points.len() })
}

/// The part of the image around a place, stretched from its own sky; the pixels outside are black.
fn stamp(img: &Image, layer: usize, (x, y): (f64, f64)) -> Vec<u8> {
    let half = STAMP as i64 / 2;
    let (w, h) = (img.width() as i64, img.height() as i64);
    let (cx, cy) = (x.floor() as i64, y.floor() as i64);
    let plane = img.plane(layer).unwrap_or_default();
    let mosaic = super::stars::is_cfa(img);
    let at = |px: i64, py: i64| -> Option<f32> {
        (px >= 0 && py >= 0 && px < w && py < h).then(|| plane.get((py * w + px) as usize).copied()).flatten().filter(|v| v.is_finite())
    };
    // the rows of an image go up
    let up = !img.meta.display_top_down;
    let mut v = Vec::with_capacity(STAMP * STAMP);
    for r in 0..STAMP as i64 {
        for c in 0..STAMP as i64 {
            let (px, py) = (cx - half + c, cy - half + r);
            let py = if up { h - 1 - py } else { py };
            // the colours of a mosaic together
            let one = if mosaic {
                let four: Vec<f32> = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().filter_map(|(a, b)| at(px + a, py + b)).collect();
                (!four.is_empty()).then(|| four.iter().sum::<f32>() / four.len() as f32)
            } else {
                at(px, py)
            };
            v.push(one);
        }
    }
    let known: Vec<f64> = v.iter().flatten().map(|v| f64::from(*v)).collect();
    let sky = middle(known.clone()).unwrap_or(0.0);
    let noise = super::timeseries::scatter(&known).unwrap_or(0.0).max(1e-7);
    v.iter().map(|v| v.map_or(0, |v| (((f64::from(v) - sky) / noise + 2.5) / 14.0 * 255.0).clamp(0.0, 255.0) as u8)).collect()
}

/// An object to measure: its line on the reference image, and what is known of it.
struct Wanted {
    line: Line,
    known: Option<usize>,
    /// Given by hand: it stays whatever is found.
    given: bool,
}

/// The images of one night around the reference one.
fn one_night(frames: Vec<Shown>, chosen: usize, left_out: &mut LeftOut) -> (Vec<Shown>, usize) {
    let (mut first, mut last) = (chosen, chosen);
    // more than eight hours without an image: another night
    while first > 0 && frames[first].jd - frames[first - 1].jd < 0.33 {
        first -= 1;
    }
    while last + 1 < frames.len() && frames[last + 1].jd - frames[last].jd < 0.33 {
        last += 1;
    }
    let (size, path) = (frames[chosen].size, frames[chosen].path.clone());
    let mut kept = Vec::new();
    for (i, f) in frames.into_iter().enumerate() {
        if i < first || i > last {
            left_out.push((name_of(&f.path), "another night".into()));
        } else if f.size != size && f.path != path {
            left_out.push((name_of(&f.path), "another size".into()));
        } else {
            kept.push(f);
        }
    }
    let at = kept.iter().position(|f| f.path == path).unwrap_or(0);
    (kept, at)
}

/// The reference image, with its solution: from the header, or found now.
fn solved(e: &mut Engine, path: &std::path::Path, log: &mut Vec<String>) -> Result<(Image, Wcs)> {
    let img = astrot_io::load(path)?;
    if let Some(w) = Wcs::from_meta(&img.meta) {
        return Ok((img, w));
    }
    log.push(format!("{} is not plate solved: solving it first...", name_of(path)));
    astrot_core::live::flush(log);
    let (before, name) = (e.image.replace(img), e.image_path.replace(path.to_path_buf()));
    let done = super::native_solve::exec(e, &json!({}));
    let img = std::mem::replace(&mut e.image, before);
    e.image_path = name;
    log.extend(
        done.map_err(|err| fail(format!("the reference image could not be plate solved: solve it with Plate Solving and save it. {err}")))?
            .messages,
    );
    let img = img.ok_or_else(|| fail("the reference image could not be plate solved"))?;
    let w = Wcs::from_meta(&img.meta).ok_or_else(|| fail("the reference image could not be plate solved"))?;
    Ok((img, w))
}

/// The place on the reference image of a point of the sky.
fn on_image(wcs: &Wcs, height: usize, ra: f64, dec: f64) -> Option<(f64, f64)> {
    let [x, y] = wcs.world_to_pixel(ra, dec)?;
    Some((x - 0.5, height as f64 - (y - 0.5)))
}

/// Everything about the objects but their names, from the images.
struct Night<'a> {
    e: &'a Engine,
    files: &'a [Shown],
    layer: usize,
    size: (usize, usize),
    wcs: &'a Wcs,
    scale: f64,
    sky: &'a [SkyStar],
    middle: f64,
}

impl Night<'_> {
    fn load(&self, i: usize) -> std::result::Result<Image, String> {
        let img = astrot_io::load(&self.files[i].path).map_err(|e| e.to_string())?;
        if (img.width(), img.height()) != self.size || img.channels() <= self.layer {
            return Err("another size".into());
        }
        Ok(img)
    }

    fn frame(&self, i: usize, reference: &[PsfStar], own: bool) -> std::result::Result<Frame, String> {
        let img = self.load(i)?;
        let stars = detect_frame_sigma(self.e, &img, self.layer, MOST_SOURCES, None, Some(DEPTH)).map_err(|e| e.to_string())?.stars;
        let fwhm = typical_fwhm(&stars);
        if fwhm <= 0.0 {
            return Err("too few stars".into());
        }
        let m = if own { [1.0, 0.0, 0.0, 0.0, 1.0, 0.0] } else { way(reference, &stars[..stars.len().min(MATCH_STARS)])? };
        let back = turned(&m).ok_or("its stars do not match the ones of the reference image")?;
        let (bend, rms, count, zero) = tie(self.e, &img, self.layer, &stars, m, fwhm, self.sky)?;
        let sources: Vec<Source> = stars
            .iter()
            .map(|s| {
                let (x, y) = carry(&back, (s.xpos, s.ypos));
                Source { x, y, mag: s.mag + zero.0 }
            })
            .collect();
        let mut mags: Vec<f64> = sources.iter().map(|s| s.mag).collect();
        mags.sort_by(f64::total_cmp);
        let exposure = ["EXPTIME", "EXPOSURE"].iter().find_map(|k| img.meta.get_f64(k)).filter(|v| *v > 0.0);
        Ok(Frame {
            tied: Tied {
                file: self.files[i].path.clone(),
                jd: self.files[i].jd,
                exposure,
                way: m,
                fwhm,
                stars: count,
                rms: rms * self.scale,
            },
            way: m,
            bend,
            zero,
            sources,
            faint: mags.get(mags.len() * 95 / 100).copied().unwrap_or(0.0),
        })
    }

    /// The objects on one image, each with its small picture.
    fn sightings(&self, at: usize, file: usize, f: &Frame, wanted: &[Wanted]) -> std::result::Result<Seen, String> {
        let img = self.load(file)?;
        let r = radii(f.tied.fwhm);
        let t = f.tied.jd - self.middle;
        let mut out = Vec::new();
        for o in wanted {
            let place = o.line.at(t);
            let p = carry(&f.way, place);
            let (found, light) = measure(self.e, &img, self.layer, p, f.tied.fwhm, r).map_err(|e| e.to_string())?;
            let Some(light) = light.ok().filter(|l| l.flux > 0.0 && l.err > 0.0) else {
                out.push(None);
                continue;
            };
            let (wx, wy) = f.bend.at(found);
            let Some((ra, dec)) = sky_position(self.wcs, wx, wy, self.size.1) else {
                out.push(None);
                continue;
            };
            let snr = light.flux / light.err;
            // a star under it changes both its place and its light
            let mag = f.zero.0 - 2.5 * light.flux.log10();
            let clear = !self.sky.iter().any(|s| (s.x - wx).hypot(s.y - wy) < r[0] + f.tied.fwhm && s.mag < mag + 2.5);
            let own = f.tied.fwhm / 2.355 / snr * self.scale;
            let tied = f.tied.rms / (f.tied.stars as f64).sqrt();
            let s = Sighting {
                image: at,
                jd: f.tied.jd,
                x: found.0,
                y: found.1,
                ra,
                dec,
                mag,
                mag_err: (1.0857 / snr).hypot(f.zero.1),
                snr,
                err: own.hypot(tied),
                off: 0.0,
                good: clear && snr >= 3.0,
            };
            out.push(Some((s, stamp(&img, self.layer, p))));
        }
        Ok(out)
    }
}

/// The motion of the places over the sky: their middle, the arcseconds an hour, and how far each is
/// from it. The path bends over the hours, and with enough places that is followed too.
fn motion(seen: &mut [Sighting]) -> Option<(Point, Point, f64)> {
    let first = seen.iter().find(|s| s.good)?;
    let (ra0, dec0) = (first.ra, first.dec);
    let cos = dec0.to_radians().cos().max(1e-6);
    let t0 = seen.iter().filter(|s| s.good).map(|s| s.jd).sum::<f64>() / seen.iter().filter(|s| s.good).count() as f64;
    let flat = |s: &Sighting| {
        let d = (s.ra - ra0 + 540.0).rem_euclid(360.0) - 180.0;
        ((s.jd - t0) * 24.0, d * cos * 3600.0, (s.dec - dec0) * 3600.0)
    };
    let mut answer = None;
    for _ in 0..6 {
        let points: Vec<(f64, f64, f64)> = seen.iter().filter(|s| s.good).map(flat).collect();
        let span = points.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max) - points.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let m = match points.len() {
            0 | 1 => return None,
            n if n >= 8 && span > 1.0 => 3,
            _ => 2,
        };
        let (mut a, mut bx, mut by) = (vec![0.0; m * m], vec![0.0; m], vec![0.0; m]);
        for (t, x, y) in &points {
            for j in 0..m {
                bx[j] += t.powi(j as i32) * x;
                by[j] += t.powi(j as i32) * y;
                for k in 0..=j {
                    a[j * m + k] += t.powi((j + k) as i32);
                }
            }
        }
        let (cx, cy) = (super::period::solve(&mut a.clone(), &bx, m)?, super::period::solve(&mut a, &by, m)?);
        let of = |c: &[f64], t: f64| c.iter().rev().fold(0.0, |s, c| s * t + c);
        for s in seen.iter_mut() {
            let (t, x, y) = flat(s);
            s.off = (x - of(&cx, t)).hypot(y - of(&cy, t));
        }
        let place = ((ra0 + cx[0] / 3600.0 / cos).rem_euclid(360.0), dec0 + cy[0] / 3600.0);
        answer = Some((place, (cx[1], cy[1]), t0));
        // one place too far from the others goes, the worst first
        let typical = middle(seen.iter().filter(|s| s.good).map(|s| s.off).collect())?;
        let worst = seen.iter_mut().filter(|s| s.good).max_by(|a, b| a.off.total_cmp(&b.off))?;
        let limit = (4.0 * typical).max(4.0 * worst.err).max(0.3);
        if points.len() <= 3 || worst.off <= limit {
            break;
        }
        worst.good = false;
    }
    answer
}

impl Moving {
    fn csv(&self) -> String {
        let mut out = String::from("object,name,file,jd,time,ra,dec,magnitude,magnitude_error,snr,off_arcsec,used\n");
        for (k, m) in self.movers.iter().enumerate() {
            for s in &m.seen {
                out += &format!(
                    "{},\"{}\",\"{}\",{:.6},{},{:.6},{:.6},{:.3},{:.3},{:.1},{:.2},{}\n",
                    k + 1,
                    m.name.replace('"', "\"\""),
                    name_of(&self.images[s.image].file).replace('"', "\"\""),
                    s.jd,
                    mpc::iso(s.jd),
                    s.ra,
                    s.dec,
                    s.mag,
                    s.mag_err,
                    s.snr,
                    s.off,
                    u8::from(s.good)
                );
            }
        }
        out
    }
}

/// `moving_objects`.
#[allow(clippy::too_many_lines)]
fn exec(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: RawParams = de(v)?;
    let a = ask(&p.args)?;
    let root = e.resolve(&a.folder);
    if !root.is_dir() {
        return Err(fail(format!("{} is not a folder", root.display())));
    }
    e.require_online("moving_objects")?;
    let mut log = Vec::new();
    let (frames, mut left_out) = read_folder(&root, "moving_objects")?;
    if frames.is_empty() {
        log.extend(left_out.iter().map(|(file, why)| format!("Left out {file}: {why}")));
        astrot_core::live::flush(&mut log);
        return Err(fail("none of these images can be used"));
    }
    if a.reference > frames.len() {
        return Err(Error::param("-ref", format!("there are {} images", frames.len())));
    }
    // the one asked for, one that is plate solved already, or the middle one
    let half = frames.len() / 2;
    let chosen = if a.reference > 0 {
        a.reference - 1
    } else {
        let is_solved = |i: usize| astrot_io::read_header(&frames[i].path).is_ok_and(|h| Wcs::from_meta(&h.0).is_some());
        let mut order: Vec<usize> = (0..frames.len()).collect();
        order.sort_by_key(|i| i.abs_diff(half));
        order.into_iter().take(12).find(|i| is_solved(*i)).unwrap_or(half)
    };
    let (mut files, reference) = one_night(frames, chosen, &mut left_out);
    for f in &mut files {
        f.jd += a.hours / 24.0;
    }
    if files.len() < 3 {
        return Err(fail(format!("three images of one night are needed at least, and there are {}", files.len())));
    }
    if let Some(g) = a.given.iter().flatten().find(|g| !files.iter().any(|f| name_of(&f.path) == g.0)) {
        return Err(Error::param("-at", format!("there is no image {} among the ones used", g.0)));
    }
    let (img, wcs) = solved(e, &files[reference].path, &mut log)?;
    let size = (img.width(), img.height());
    let layer = usize::from(img.channels() > 1);
    let scale = wcs.pixel_scale()[0];
    let stars = detect_frame(e, &img, layer, MATCH_STARS, None)?.stars;
    log.push(format!("{} images, reference {}, {scale:.3} arcsec/px", files.len(), name_of(&files[reference].path)));

    // the stars of the catalogue at the time of the images
    let (w, h) = (size.0 as f64, size.1 as f64);
    let [ra, dec] =
        wcs.pixel_to_world([w / 2.0 + 0.5, h / 2.0 + 0.5]).ok_or_else(|| fail("the solution of the reference image is not valid"))?;
    let radius = w.hypot(h) / 2.0 * scale / 3600.0 * 1.02;
    let span = (files[0].jd, files[files.len() - 1].jd);
    let mid = (span.0 + span.1) / 2.0;
    // the known objects are asked for while the images are read
    let (when, code) = (format!("{mid:.6}"), a.obscode.clone());
    let asked = astrot_net::later(move || astrot_net::skybot_cone_search(ra, dec, radius, &when, &code));
    let limit = super::seq_platesolve::limit_magnitude(ra, dec, 2.0 * radius, SKY_STARS);
    let table = astrot_net::table("gaia").ok_or_else(|| fail("no Gaia table"))?;
    log.push(format!("Reading the stars of Gaia DR3 down to magnitude {limit:.1}..."));
    astrot_core::live::flush(&mut log);
    let rows = super::catalogue::stars_of_cone(e.online, table, [ra, dec], radius, limit, SKY_STARS)
        .map_err(|err| fail(format!("the stars of the Gaia catalogue could not be read: {err}")))?;
    let years = super::catalogue::proper_motion_years(&img.meta, table.epoch_jd());
    drop(img);
    let sky: Vec<SkyStar> = rows
        .iter()
        .filter_map(|r| {
            let (ra, dec) = r.moved(years);
            let (x, y) = on_image(&wcs, size.1, ra, dec)?;
            (x > -100.0 && y > -100.0 && x < w + 100.0 && y < h + 100.0).then_some(SkyStar { x, y, mag: r.mag? })
        })
        .collect();

    // every image: its stars, and the ties to the reference and to the sky
    let night = Night { e: &*e, files: &files, layer, size, wcs: &wcs, scale, sky: &sky, middle: mid };
    let layers = if layer == 0 { 1 } else { 3 };
    let workers = astrot_seq::parallel::parallel_images(4 * astrot_seq::parallel::image_mb(size.0, size.1, layers, 4), files.len());
    let every: Vec<usize> = (0..files.len()).collect();
    let progress = astrot_seq::parallel::Progress::new("Stars of the images", files.len());
    let read = astrot_seq::parallel::map_ordered(&every, workers, |&i| {
        let r = night.frame(i, &stars, i == reference);
        progress.image_done(i, &name_of(&files[i].path));
        r
    });
    let mut tied: Vec<(usize, Frame)> = Vec::new();
    for (i, r) in read.into_iter().enumerate() {
        match r {
            Ok(f) => tied.push((i, f)),
            Err(why) if i == reference => return Err(fail(format!("the reference image cannot be used: {why}"))),
            Err(why) => left_out.push((name_of(&files[i].path), why)),
        }
    }
    for (file, why) in &left_out {
        log.push(format!("Left out {file}: {why}"));
    }
    if tied.len() < 3 {
        astrot_core::live::flush(&mut log);
        return Err(fail(format!("three images of one night are needed at least, and {} can be used", tied.len())));
    }
    let worst = tied.iter().map(|f| f.1.tied.rms).fold(0.0, f64::max);
    log.push(format!("The stars are within {worst:.2} arcsec of the catalogue"));
    astrot_core::live::flush(&mut log);

    // what moves
    let times: Vec<f64> = tied.iter().map(|f| f.1.tied.jd - mid).collect();
    let fwhm = middle(tied.iter().map(|f| f.1.tied.fwhm).collect()).unwrap_or(3.0);
    let near = (0.5 * fwhm).max(1.2);
    let mut wanted: Vec<Wanted> = Vec::new();
    for g in &a.given {
        let place = |(name, x, y): &(String, f64, f64)| {
            let f = tied.iter().find(|f| name_of(&f.1.tied.file) == *name);
            let f = f.ok_or_else(|| Error::param("-at", format!("{name} was left out")))?;
            let (x, y) = f.1.tied.to_reference((*x, *y));
            Ok::<_, Error>((f.1.tied.jd - mid, x, y))
        };
        wanted.push(Wanted { line: Line::through(place(&g[0])?, place(&g[1])?), known: None, given: true });
    }
    if a.find {
        if tied.len() < 4 {
            log.push("Warning: four images are needed to find what moves; with three, give the object with -at=".into());
        }
        let own: Vec<&[Source]> = tied.iter().map(|f| f.1.sources.as_slice()).collect();
        let mut free = loose(&own, near);
        let cells = Cells::new(near, sky.iter().map(|s| (s.x, s.y)));
        for (v, f) in free.iter_mut().zip(&tied) {
            v.retain(|s| {
                let p = f.1.bend.at(carry(&f.1.way, (s.x, s.y)));
                cells.nearest(p, |i| (sky[i].x, sky[i].y)).is_none()
            });
        }
        let found = lines(&times, &free, near, a.speed * 1440.0 / scale, (1.5 * fwhm).max(3.0));
        for l in found {
            // a faulty pixel stays where it is while the stars move
            let travel = |p: &dyn Fn(usize) -> (f64, f64)| (p(0).0 - p(tied.len() - 1).0).hypot(p(0).1 - p(tied.len() - 1).1);
            let on_sky = travel(&|k| l.at(times[k]));
            let on_chip = travel(&|k| carry(&tied[k].1.way, l.at(times[k])));
            if on_chip < 1.5 && on_sky > 2.0 * on_chip {
                continue;
            }
            wanted.push(Wanted { line: l, known: None, given: false });
        }
        log.push(format!("{} moving objects found", wanted.len() - a.given.len()));
    }

    // the known ones
    let faint = middle(tied.iter().map(|f| f.1.faint).collect()).unwrap_or(20.0);
    let limit = if a.limit > 0.0 { a.limit } else { faint + 0.3 };
    let mut unasked = false;
    let mut known = match asked.wait() {
        Ok(v) => v,
        Err(err) => {
            unasked = true;
            log.push(format!("Warning: the known objects could not be asked for: {err}"));
            Vec::new()
        }
    };
    known.retain(|o| o.mag.is_none_or(|m| m <= limit + 1.5));
    known.sort_by(|a, b| a.mag.unwrap_or(99.0).total_cmp(&b.mag.unwrap_or(99.0)).then_with(|| a.name.cmp(&b.name)));
    let line_of = |o: &astrot_net::SkyObject| -> Option<Line> {
        // its places an hour before and after
        let cos = o.dec.to_radians().cos().max(1e-6);
        let at = |s: f64| on_image(&wcs, size.1, o.ra + s * o.motion.0 / 3600.0 / cos, o.dec + s * o.motion.1 / 3600.0);
        let (p, q) = (at(-1.0)?, at(1.0)?);
        Some(Line::through((-1.0 / 24.0, p.0, p.1), (1.0 / 24.0, q.0, q.1)))
    };
    let far = 20.0 / scale;
    let mut taken = vec![false; known.len()];
    let expected: Vec<Option<Line>> = known.iter().map(line_of).collect();
    for m in &mut wanted {
        let best = expected
            .iter()
            .enumerate()
            .filter(|(k, _)| !taken[*k])
            .filter_map(|(k, l)| {
                let l = l.as_ref()?;
                let d = (l.x - m.line.x).hypot(l.y - m.line.y);
                let dv = (l.vx - m.line.vx).hypot(l.vy - m.line.vy);
                let slack = (3.0 * near / (span.1 - span.0).max(1e-3)).max(0.2 * l.vx.hypot(l.vy));
                (d < far && dv < slack).then_some((k, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((k, _)) = best {
            taken[k] = true;
            m.known = Some(k);
        }
    }
    let inside = |l: &Line| (0.0..w).contains(&l.x) && (0.0..h).contains(&l.y);
    for (k, l) in expected.iter().enumerate() {
        if let Some(l) = l.filter(|l| !taken[k] && inside(l) && known[k].mag.is_none_or(|m| m <= limit))
            && wanted.iter().filter(|w| w.known.is_some()).count() < MOST_KNOWN
        {
            wanted.push(Wanted { line: l, known: Some(k), given: false });
        }
    }

    // the measures
    let mut s = Moving { size, scale, left_out, unasked, ..Moving::default() };
    s.reference = tied.iter().position(|f| f.0 == reference).unwrap_or(0);
    s.images = tied.iter().map(|f| f.1.tied.clone()).collect();
    if !wanted.is_empty() {
        astrot_core::live::flush(&mut log);
        let progress = astrot_seq::parallel::Progress::new("Moving objects", tied.len());
        let all: Vec<usize> = (0..tied.len()).collect();
        let measured = astrot_seq::parallel::map_ordered(&all, workers, |&k| {
            let r = night.sightings(k, tied[k].0, &tied[k].1, &wanted);
            progress.image_done(k, &name_of(&tied[k].1.tied.file));
            r
        });
        let measured: Vec<_> = measured.into_iter().collect::<std::result::Result<_, String>>().map_err(fail)?;
        for (k, o) in wanted.iter().enumerate() {
            let (mut seen, stamps): (Vec<Sighting>, Vec<Vec<u8>>) = measured.iter().filter_map(|f| f[k].clone()).unzip();
            let of = o.known.map(|k| &known[k]);
            let told = motion(&mut seen);
            let good: Vec<&Sighting> = seen.iter().filter(|s| s.good).collect();
            let offs = middle(good.iter().map(|s| s.off).collect()).unwrap_or(f64::MAX);
            // noise under an expected place does not move with it
            let enough = good.len() >= 3 && good.len() as f64 >= 0.4 * tied.len() as f64 && offs < 0.6 * near * scale;
            let (Some((place, rate, at)), true) = (told, if o.given { good.len() >= 2 } else { enough }) else {
                match of {
                    Some(b) => s.unseen.push((super::solar_objects::full_name(b), b.mag)),
                    None if o.given => log.push("Warning: the object given by hand could not be measured".into()),
                    None => {}
                }
                continue;
            };
            let mags: Vec<f64> = good.iter().map(|s| s.mag).collect();
            let mag = middle(mags.clone()).unwrap_or(0.0);
            let single = middle(good.iter().map(|s| s.mag_err).collect()).unwrap_or(0.0);
            let spread = super::timeseries::scatter(&mags).unwrap_or(single).max(single) / (mags.len() as f64).sqrt();
            let away = of.map(|b| {
                let hours = (at - mid) * 24.0;
                let cos = b.dec.to_radians().cos().max(1e-6);
                let d = (place.0 - b.ra + 540.0).rem_euclid(360.0) - 180.0;
                (d * cos * 3600.0 - b.motion.0 * hours, (place.1 - b.dec) * 3600.0 - b.motion.1 * hours)
            });
            s.movers.push(Mover {
                name: of.map(super::solar_objects::full_name).unwrap_or_default(),
                kind: of.map_or("", |b| super::solar_objects::kind_of(&b.class)).to_string(),
                expected: of.and_then(|b| b.mag),
                mag,
                mag_err: spread,
                motion: rate.0.hypot(rate.1),
                direction: rate.0.atan2(rate.1).to_degrees().rem_euclid(360.0),
                away,
                seen,
                stamps,
            });
        }
    }
    s.movers.sort_by(|a, b| a.mag.total_cmp(&b.mag));
    log.push(format!("Objects measured: {}", s.movers.len()));
    for (k, m) in s.movers.iter().enumerate() {
        let name = if m.name.is_empty() { "unknown" } else { m.name.as_str() };
        let good = m.seen.iter().filter(|s| s.good).count();
        let mut line = format!("  {}  {name}  G {:.2}  {:.1}\"/h towards {:.0}\u{b0}  {good} images", k + 1, m.mag, m.motion, m.direction);
        if let Some((x, y)) = m.away {
            line += &format!("  O-C {x:+.2}\" {y:+.2}\"");
        }
        log.push(line);
    }
    if !s.unseen.is_empty() {
        let names: Vec<&str> = s.unseen.iter().map(|u| u.0.as_str()).collect();
        log.push(format!("Known but not seen: {}", names.join(", ")));
    }
    // all of them late or early by the same time: the clock
    let late: Vec<f64> = s
        .movers
        .iter()
        .filter_map(|m| {
            let (x, y) = m.away?;
            let (sin, cos) = m.direction.to_radians().sin_cos();
            (m.motion > 1.0).then_some((x * sin + y * cos) / m.motion * 60.0)
        })
        .collect();
    if late.len() >= 2
        && let Some(minutes) = middle(late.clone())
        && minutes.abs() > 2.0
        && late.iter().all(|l| (l - minutes).abs() < 0.3 * minutes.abs())
    {
        log.push(format!("Warning: every object is {minutes:+.0} minutes along its way: check the clock of the images"));
    }
    if !a.out.is_empty() {
        let path = e.resolve(&a.out);
        astrot_core::textfile::write(&path, &s.csv()).map_err(|err| Error::io(&path, err))?;
        log.push(format!("{} has been saved.", path.display()));
        s.written.push(path);
    }
    let data =
        json!({ "images": s.images.len(), "objects": s.movers.len(), "unknown": s.movers.iter().filter(|m| m.name.is_empty()).count() });
    e.moving = Some(s);
    Ok(Outcome { messages: log, data: Some(data) })
}

/// The words of `moving_report`.
#[derive(Debug, Clone, Default)]
struct Told {
    file: String,
    who: Observer,
    only: Vec<usize>,
    names: Vec<(usize, Designation)>,
}

fn told(args: &[String]) -> Result<Told> {
    let mut t = Told::default();
    t.who.code = "XXX".into();
    t.who.detector = "CMO".into();
    for word in args {
        if !word.starts_with('-') {
            if !t.file.is_empty() {
                return Err(words::usage_err(REPORT_USAGE));
            }
            t.file = word.clone();
            continue;
        }
        let Some((key, value)) = word.split_once('=') else { return Err(words::usage_err(REPORT_USAGE)) };
        let wrong = || Error::param(key, format!("`{value}` is not a valid value"));
        let number = |v: &str| v.trim().parse::<usize>().ok().filter(|n| *n > 0).ok_or_else(wrong);
        match key {
            "-obscode" => t.who.code = super::solar_objects::observatory(value).ok_or_else(wrong)?,
            "-observer" => t.who.name = value.trim().to_string(),
            "-design" => t.who.design = value.trim().to_string(),
            "-aperture" => t.who.aperture = value.trim().to_string(),
            "-detector" => {
                t.who.detector = match value.trim().to_ascii_uppercase().as_str() {
                    "CMOS" | "CMO" => "CMO".into(),
                    "CCD" => "CCD".into(),
                    _ => return Err(wrong()),
                }
            }
            "-only" => t.only = value.split(',').map(number).collect::<Result<_>>()?,
            "-name" => {
                let (n, name) = value.split_once(':').ok_or_else(wrong)?;
                let name = Designation::of(name).ok_or_else(|| {
                    Error::param("-name", format!("`{name}` is neither a designation nor a name of up to 7 letters and digits"))
                })?;
                t.names.push((number(n)?, name));
            }
            _ => return Err(words::usage_err(REPORT_USAGE)),
        }
    }
    if t.file.is_empty() {
        return Err(words::usage_err(REPORT_USAGE));
    }
    t.who.check()?;
    Ok(t)
}

fn parse_report(args: &[String]) -> Result<Value> {
    told(args)?;
    ser(&RawParams { args: args.to_vec() })
}

/// The places of the objects of the report.
fn places(s: &Moving, t: &Told) -> Result<Vec<Place>> {
    let mut out = Vec::new();
    let wrong = |n: usize| Error::param("moving_report", format!("there is no object {n}: there are {}", s.movers.len()));
    if let Some(n) = t.only.iter().chain(t.names.iter().map(|n| &n.0)).find(|n| **n > s.movers.len()) {
        return Err(wrong(*n));
    }
    for (k, m) in s.movers.iter().enumerate() {
        if !t.only.is_empty() && !t.only.contains(&(k + 1)) {
            continue;
        }
        let object = t.names.iter().find(|n| n.0 == k + 1).map(|n| n.1.clone()).or_else(|| Designation::of(&m.name)).ok_or_else(|| {
            Error::param("moving_report", format!("object {} has no designation: give it one of up to 7 letters and digits", k + 1))
        })?;
        for o in m.seen.iter().filter(|o| o.good) {
            let i = &s.images[o.image];
            let e = o.err;
            out.push(Place {
                object: object.clone(),
                jd: o.jd,
                ra: o.ra,
                dec: o.dec,
                error: (e, e),
                mag: Some((o.mag, o.mag_err)),
                snr: o.snr,
                seeing: i.fwhm * s.scale,
                exposure: i.exposure,
                stars: i.stars,
            });
        }
    }
    if out.is_empty() {
        return Err(Error::param("moving_report", "no object to report"));
    }
    Ok(out)
}

fn exec_report(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: RawParams = de(v)?;
    let t = told(&p.args)?;
    let s = e.moving.as_ref().ok_or_else(|| Error::param("moving_report", "find the objects first with moving_objects"))?;
    let places = places(s, &t)?;
    let base = astrot_core::paths::without_extension(e.resolve(&t.file));
    let mut written = Vec::new();
    let mut save = |ending: &str, text: &str| -> Result<()> {
        let path = PathBuf::from(format!("{}.{ending}", base.display()));
        astrot_core::textfile::write(&path, text).map_err(|err| Error::io(&path, err))?;
        written.push(path);
        Ok(())
    };
    save("psv", &mpc::ades(&t.who, &places))?;
    let mut messages = vec![format!("{} places in the report", places.len())];
    match mpc::lines80(&t.who, &places) {
        Some(text) => save("txt", &text)?,
        None => {
            messages.push("The lines of 80 characters have no room for a code of four characters: only the ADES report is written".into())
        }
    }
    messages.extend(written.iter().map(|p| format!("{} has been saved.", p.display())));
    if let Some(s) = e.moving.as_mut() {
        s.written = written;
    }
    Ok(Outcome { messages, data: Some(json!({ "places": places.len() })) })
}

pub(super) fn specs() -> Vec<CommandSpec> {
    let spec = |name, aliases, usage, summary, parse, exec| CommandSpec {
        name,
        aliases,
        usage,
        summary,
        origins: &[Origin::Application],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    };
    vec![
        spec(
            "moving_objects",
            &["asteroid_search"],
            USAGE,
            "Finds the asteroids and comets that move over the images of a folder taken in one night, registered or not, and measures their place and their Gaia magnitude on every image. `-at=` gives one by hand with its place on two images, in the pixels of each as it is shown; `-speed=` is the fastest motion looked for, in arcseconds a minute; `-limit=` the magnitude down to which the known objects are looked for, 0 taking it from the images; `-hours=` is added to the time of the images",
            parse as fn(&[String]) -> Result<Value>,
            exec as fn(&mut Engine, &Value) -> Result<Outcome>,
        ),
        spec(
            "moving_report",
            &[],
            REPORT_USAGE,
            "Writes the objects measured by `moving_objects` for the Minor Planet Center: the ADES report (`.psv`) and the lines of 80 characters (`.txt`). `-obscode=` is the code of the observatory, XXX without one; `-name=` gives an object a designation, or a name of your own of up to 7 letters and digits",
            parse_report,
            exec_report,
        ),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_finds_the_point_a_plain_search_finds() {
        let mut seed = 11u64;
        let mut next = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as f64 / (1u64 << 31) as f64
        };
        let points: Vec<(f64, f64)> = (0..400).map(|_| (next() * 90.0 - 20.0, next() * 40.0)).collect();
        for (reach, count) in [(0.5, 400), (3.0, 400), (30.0, 400), (2.0, 1), (2.0, 0)] {
            let cells = Cells::new(reach, points[..count].iter().copied());
            for _ in 0..500 {
                let p = (next() * 120.0 - 40.0, next() * 60.0 - 10.0);
                let far = |i: usize| (points[i].0 - p.0).hypot(points[i].1 - p.1);
                let plain = (0..count).filter(|i| far(*i) <= reach).min_by(|a, b| far(*a).total_cmp(&far(*b)));
                assert_eq!(cells.nearest(p, |i| points[i]).map(|v| v.0), plain, "{reach} {count} {p:?}");
                assert_eq!(cells.any(p, |i| points[i]), plain.is_some());
            }
        }
    }

    struct Dice(u64);

    impl Dice {
        fn roll(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) as f64 / (1u64 << 31) as f64
        }
    }

    #[test]
    fn a_line_is_found_among_stars_and_noise() {
        let mut dice = Dice(3);
        let fixed: Vec<Source> =
            (0..400).map(|_| Source { x: 4000.0 * dice.roll(), y: 3000.0 * dice.roll(), mag: 12.0 + 6.0 * dice.roll() }).collect();
        for n in [4, 5, 24] {
            let times: Vec<f64> = (0..n).map(|k| (f64::from(k) / f64::from(n - 1) - 0.5) * 0.1).collect();
            let images: Vec<Vec<Source>> = times
                .iter()
                .enumerate()
                .map(|(k, t)| {
                    let mut v: Vec<Source> = fixed.iter().map(|s| Source { x: s.x + 0.4 * dice.roll(), ..*s }).collect();
                    v.extend((0..40).map(|_| Source { x: 4000.0 * dice.roll(), y: 3000.0 * dice.roll(), mag: 17.5 }));
                    // missing on one image of the longer series
                    if n < 6 || k != 3 {
                        v.push(Source { x: 2000.0 + 600.0 * t + 0.3 * dice.roll(), y: 1500.0 - 250.0 * t, mag: 17.0 });
                    }
                    v
                })
                .collect();
            let found = lines(&times, &loose(&images.iter().map(Vec::as_slice).collect::<Vec<_>>(), 1.5), 1.5, 20_000.0, 5.0);
            assert_eq!(found.len(), 1, "{n}: {found:?}");
            assert!((found[0].x - 2000.15).abs() < 0.5 && (found[0].vx - 600.0).abs() < 8.0 && (found[0].vy + 250.0).abs() < 8.0);
        }
    }

    #[test]
    fn the_bend_follows_the_distortion_and_leaves_out_the_strays() {
        let mut dice = Dice(8);
        let truth = |(x, y): (f64, f64)| {
            let (u, v) = ((x - 1000.0) / 1000.0, (y - 750.0) / 1000.0);
            (x + 2.0 + 1.5 * u * (u * u + v * v), y - 1.0 + 1.5 * v * (u * u + v * v))
        };
        let mut pairs: Vec<_> = (0..90)
            .map(|_| {
                let p = (2000.0 * dice.roll(), 1500.0 * dice.roll());
                (p, truth(p))
            })
            .collect();
        pairs[7].1.0 += 5.0;
        let (b, rms, kept) = Bend::new(&pairs, (2000, 1500)).unwrap();
        let p = b.at((300.0, 1200.0));
        let q = truth((300.0, 1200.0));
        assert!((p.0 - q.0).hypot(p.1 - q.1) < 1e-3 && rms < 1e-3 && !kept[7], "{p:?} {q:?} {rms}");
        assert!(Bend::new(&pairs[..3], (2000, 1500)).is_none());
    }

    #[test]
    fn the_motion_drops_a_place_that_is_not_on_it() {
        let mut seen: Vec<Sighting> = (0..12)
            .map(|k| {
                let t = f64::from(k) * 0.25;
                Sighting {
                    jd: 2_461_000.5 + t / 24.0,
                    ra: 359.9999 + 36.0 * t / 3600.0,
                    dec: -9.0 * t / 3600.0,
                    err: 0.05,
                    good: true,
                    ..Sighting::default()
                }
            })
            .collect();
        seen[5].dec += 3.0 / 3600.0;
        let (_, rate, _) = motion(&mut seen).unwrap();
        assert!((rate.0 - 36.0).abs() < 0.01 && (rate.1 + 9.0).abs() < 0.01, "{rate:?}");
        assert!(!seen[5].good && (seen[5].off - 3.0).abs() < 0.01 && seen.iter().filter(|s| s.good).count() == 11);
    }

    #[test]
    fn the_images_of_another_night_are_left_out() {
        let one =
            |k: usize, jd: f64| Shown { path: format!("{k}.fit").into(), jd, size: (10, 10), filter: String::new(), object: String::new() };
        let mut out = Vec::new();
        let (kept, at) = one_night(vec![one(0, 0.0), one(1, 1.0), one(2, 1.1), one(3, 2.0)], 2, &mut out);
        assert_eq!((kept.len(), at, out.len()), (2, 1, 2));
    }

    #[test]
    fn the_words_are_checked_and_the_report_written() {
        let mut e = Engine::new();
        for wrong in
            ["", " -folder=x -at=1,2,3", " -folder=x -at=a.fit,2,3,a.fit,5,6", " -folder=x -speed=0", " -folder=x -hours=99", " -what=1"]
        {
            assert!(e.exec_line(&format!("moving_objects{wrong}")).is_err(), "{wrong}");
        }
        let base = "moving_report r \"-observer=A. B\" -design=Reflector -aperture=0.2";
        assert!(e.exec_line("moving_report r").is_err());
        assert!(e.exec_line(&format!("{base} -detector=film")).is_err());
        assert!(e.exec_line(base).unwrap_err().to_string().contains("moving_objects"));
        let dir = std::env::temp_dir().join(format!("astrot_moving_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        e.cwd = dir.clone();
        let seen = vec![Sighting {
            jd: 2_461_000.5,
            ra: 10.0,
            dec: 5.0,
            mag: 17.0,
            mag_err: 0.1,
            snr: 10.0,
            err: 0.1,
            good: true,
            ..Sighting::default()
        }];
        let known = Mover { name: "(78543) 2002 RK119".into(), seen: seen.clone(), ..Mover::default() };
        let images = vec![Tied { fwhm: 3.0, stars: 50, ..Tied::default() }];
        e.moving = Some(Moving { movers: vec![known, Mover { seen, ..Mover::default() }], images, scale: 1.0, ..Moving::default() });
        assert!(e.exec_line(base).unwrap_err().to_string().contains("object 2 has no designation"));
        assert!(e.exec_line(&format!("{base} -only=3")).is_err());
        e.exec_line(&format!("{base} -name=2:FT001")).unwrap();
        let text = std::fs::read_to_string(dir.join("r.psv")).unwrap();
        assert!(text.contains("\n78543||") && text.contains("\n||FT001|CMO|XXX|"), "{text}");
        assert_eq!(std::fs::read_to_string(dir.join("r.txt")).unwrap().lines().filter(|l| l.len() == 80).count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
