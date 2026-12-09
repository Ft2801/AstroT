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
// This file incorporates the probabilistic Hough transform and the masks that
// Pipeline takes from OpenCV 4.5.3 (hosted at https://github.com/opencv/opencv),
// licensed under Apache-2.0.  Original copyright (C) 2000-2021 Intel
// Corporation, NVIDIA Corporation, Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

use std::fmt::Write as _;
use std::io::Write as _;

use astrot_core::wcs::Wcs;
use astrot_core::{Error, Result};
use astrot_cv::hough::hough_lines_p;
use astrot_cv::streakmask::create_streak_masks;
use astrot_register::{FinderParams, PhotConfig};
use astrot_stats::imstats::{self, Depth, ImStats, STATS_BASIC};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cfa;
use super::gps::{fits_date, parse_fits_date_secs, rolling_shutter_stamp};
use super::stars::{layer_samples, phot_set_for_image};
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::words;
use crate::{Engine, Outcome};

/// `KSIGMA_INITIAL_FACTOR`: the first threshold, in noise sigmas, is this many times the minimum.
const KSIGMA_INITIAL_FACTOR: f32 = 3.1;
/// `KSIGMA_MINIMAL_VALUE`: the smallest threshold of the normal mode.
const KSIGMA_MINIMAL_VALUE: f32 = 2.4;
/// `MAX_KSIGMA_IDX`: the exponent of the fall of the threshold stops here, then the length falls.
const MAX_KSIGMA_IDX: i32 = 10;
/// `BORDER_SZ`: segments closer than this to an edge are not trails.
const BORDER_SZ: i32 = 8;
/// `ANGLES_EPSILON`: two segments closer than this in angle may be one.
const ANGLES_EPSILON: f32 = 10.0;
/// `POS_EPSILON`: how close in pixels two segments may be and still be one.
const POS_EPSILON: i32 = 20;
/// The share of pixels above the threshold past which the frame is too bright to be understood.
const MAX_ABOVE_PERCENT: f64 = 16.0;
/// How many stars `catmag_mono_worker`-like photometry wants before the streak one is trusted.
const MIN_SKY: usize = 5;

// ------------------------------------------------------------------------------- the track

/// `struct track` of `opencv/tracks.h`: a segment the transform found, in display coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Track {
    pub start: (i32, i32),
    pub end: (i32, i32),
    /// The angle with the x axis, in degrees, in `[-90, 90]` as `atan(dy / dx)` gives it.
    pub angle: f32,
    /// 99.9 when no photometry was asked for or it failed, as the engine leaves it.
    pub mag: f32,
    pub mag_err: f32,
    pub mag_is_absolute: bool,
    pub mag_is_accurate: bool,
    pub snr: f32,
}

impl Track {
    fn new(start: (i32, i32), end: (i32, i32)) -> Self {
        Self {
            start,
            end,
            angle: Segment::new(start.0, start.1, end.0, end.1).to_degrees(),
            mag: 99.9,
            mag_err: 0.0,
            mag_is_absolute: false,
            mag_is_accurate: false,
            snr: 0.0,
        }
    }

    /// The length of the segment, in pixels.
    fn length(&self) -> f64 {
        let (dx, dy) = (f64::from(self.end.0 - self.start.0), f64::from(self.end.1 - self.start.1));
        (dx * dx + dy * dy).sqrt()
    }
}

/// `struct segment` of `opencv/tracks.cpp`: the angle is recomputed from the ends, never assigned.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Segment {
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
}

impl Segment {
    fn new(x1: i32, y1: i32, x2: i32, y2: i32) -> Self {
        Self { x1, y1, x2, y2 }
    }

    /// `theta = atan(dy / dx)`: the reference only needs the half turn `[-pi/2, pi/2]`.
    fn angle(&self) -> f64 {
        let dx = f64::from(self.x1 - self.x2);
        let dy = f64::from(self.y1 - self.y2);
        (dy / dx).atan()
    }

    fn to_degrees(self) -> f32 {
        (self.angle() / std::f64::consts::PI * 180.0) as f32
    }

    fn start(&self) -> (i32, i32) {
        (self.x1, self.y1)
    }

    fn end(&self) -> (i32, i32) {
        (self.x2, self.y2)
    }
}

/// The signed area of the triangle `a b c`, and its sign only.
fn orientation(a: (i32, i32), b: (i32, i32), c: (i32, i32)) -> i32 {
    let area = (b.1 - a.1) * (c.0 - b.0) - (b.0 - a.0) * (c.1 - b.1);
    match area.cmp(&0) {
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
        std::cmp::Ordering::Less => -1,
    }
}

/// `onSegment(a, b, c)`: the point `b` of a segment whose ends are `a` and `c` is inside the
/// bounding box of the two.
fn on_segment(a: (i32, i32), b: (i32, i32), c: (i32, i32)) -> bool {
    b.0 <= a.0.max(c.0) && b.0 >= a.0.min(c.0) && b.1 <= a.1.max(c.1) && b.1 >= a.1.min(c.1)
}

/// `segments_intersect`, with the cases of collinearity of the reference.
fn segments_intersect(s1: &Segment, s2: &Segment) -> bool {
    let (a, b, c, d) = (s1.start(), s1.end(), s2.start(), s2.end());
    let (abc, abd, cda, cdb) = (orientation(a, b, c), orientation(a, b, d), orientation(c, d, a), orientation(c, d, b));
    if abc != abd && cda != cdb {
        return true;
    }
    (abc == 0 && on_segment(a, c, b))
        || (abd == 0 && on_segment(a, d, b))
        || (cda == 0 && on_segment(c, a, d))
        || (cdb == 0 && on_segment(c, b, d))
}

/// `segments_have_similar_angles`: a segment and its opposite are the same angle.
fn segments_have_similar_angles(s1: &Segment, s2: &Segment) -> bool {
    let (a1, a2) = (s1.to_degrees(), s2.to_degrees());
    if a1 < 0.0 {
        return (a1 - a2).abs() <= ANGLES_EPSILON || (a1 + 180.0 - a2).abs() <= ANGLES_EPSILON;
    }
    (a1 - a2).abs() <= ANGLES_EPSILON || (a1 - 180.0 - a2).abs() <= ANGLES_EPSILON
}

/// `segments_share_an_end`: the two segments start or end within `POS_EPSILON` of each other.
fn segments_share_an_end(s1: &Segment, s2: &Segment) -> bool {
    let near = |p: (i32, i32), q: (i32, i32)| (p.0 - q.0).abs() <= POS_EPSILON && (p.1 - q.1).abs() <= POS_EPSILON;
    near((s1.x1, s1.y1), (s2.x1, s2.y1))
        || near((s1.x2, s1.y2), (s2.x2, s2.y2))
        || near((s1.x1, s1.y1), (s2.x2, s2.y2))
        || near((s1.x2, s1.y2), (s2.x1, s2.y1))
}

/// `is_projection_close`: `s2a` projected on `s1` falls inside it and within `POS_EPSILON`.
fn is_projection_close(s1: &Segment, s2a: (i32, i32), s2b: (i32, i32)) -> bool {
    let s1x = s1.x2 - s1.x1;
    let s1y = s1.y2 - s1.y1;
    let s2x = s2b.0 - s2a.0;
    let s2y = s2b.1 - s2a.1;
    let denom = s1x * s2x + s1y * s2y;
    if denom == 0 {
        return false;
    }
    let t = f64::from(s2x * (s2a.0 - s1.x1) + s2y * (s2a.1 - s1.y1)) / f64::from(denom);
    if !(0.0..=1.0).contains(&t) {
        return false;
    }
    let qx = (f64::from(s1.x1) + f64::from(s1x) * t + 0.5) as i32;
    let qy = (f64::from(s1.y1) + f64::from(s1y) * t + 0.5) as i32;
    let dist = f64::from((s2a.0 - qx) * (s2a.0 - qx) + (s2a.1 - qy) * (s2a.1 - qy)).sqrt();
    dist <= f64::from(POS_EPSILON)
}

/// `check_distance_by_projection`: the two segments are close enough along their direction.
fn check_distance_by_projection(s1: &Segment, s2: &Segment) -> bool {
    is_projection_close(s1, s2.start(), s2.end())
        || is_projection_close(s1, s2.end(), s2.start())
        || is_projection_close(s2, s1.end(), s1.start())
        || is_projection_close(s2, s1.start(), s1.end())
}

/// `struct rectangle` grown around a segment, in the convention of `Rectangle::Rectangle`.
#[derive(Debug, Clone, Copy)]
struct GrownRect {
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
}

impl GrownRect {
    fn new(s: &Segment, amount: i32) -> Self {
        let (x1, y1, x2, y2) = (s.x1, s.y1, s.x2, s.y2);
        let (rx1, ry1, rx2, ry2) = if x1 <= x2 {
            if y1 <= y2 {
                (x1 - amount, y1 - amount, x2 + amount, y2 + amount)
            } else {
                (x1 - amount, y1 + amount, x2 + amount, y2 - amount)
            }
        } else if y1 <= y2 {
            (x1 + amount, y1 - amount, x2 - amount, y2 + amount)
        } else {
            (x1 + amount, y1 + amount, x2 - amount, y2 - amount)
        };
        Self { x1: rx1, y1: ry1, x2: rx2, y2: ry2 }
    }

    fn point_is_inside(&self, p: (i32, i32)) -> bool {
        if self.x1 <= self.x2 {
            if self.y1 <= self.y2 {
                p.0 >= self.x1 && p.0 <= self.x2 && p.1 >= self.y1 && p.1 <= self.y2
            } else {
                p.0 >= self.x1 && p.0 <= self.x2 && p.1 <= self.y1 && p.1 >= self.y2
            }
        } else if self.y1 <= self.y2 {
            p.0 <= self.x1 && p.0 >= self.x2 && p.1 >= self.y1 && p.1 <= self.y2
        } else {
            p.0 <= self.x1 && p.0 >= self.x2 && p.1 <= self.y1 && p.1 >= self.y2
        }
    }
}

/// `segments_are_closely_colinear`: one end of a segment is inside the grown box of the other and
/// the segments project on each other within `POS_EPSILON`.
fn segments_are_closely_colinear(s1: &Segment, s2: &Segment) -> bool {
    let gs1 = GrownRect::new(s1, POS_EPSILON);
    let gs2 = GrownRect::new(s2, POS_EPSILON);
    if gs1.point_is_inside(s2.start()) || gs1.point_is_inside(s2.end()) || gs2.point_is_inside(s1.start()) || gs2.point_is_inside(s1.end())
    {
        return check_distance_by_projection(s1, s2);
    }
    false
}

/// `merge_two_segments`: `segments[i]` becomes the segment joining the two, `j` is dropped.
fn merge_two_segments(segments: &mut [Segment], i: usize, j: usize) {
    let (s1, s2) = (segments[i], segments[j]);
    let (newx1, newx2) = if s1.x1 < s1.x2 {
        (s1.x1.min(s2.x1).min(s2.x2), s1.x2.max(s2.x1).max(s2.x2))
    } else {
        (s1.x1.max(s2.x1).max(s2.x2), s1.x2.min(s2.x1).min(s2.x2))
    };
    let (newy1, newy2) = if s1.y1 < s1.y2 {
        (s1.y1.min(s2.y1).min(s2.y2), s1.y2.max(s2.y1).max(s2.y2))
    } else {
        (s1.y1.max(s2.y1).max(s2.y2), s1.y2.min(s2.y1).min(s2.y2))
    };
    segments[i] = Segment::new(newx1, newy1, newx2, newy2);
}

/// `remove_duplicate_segments`: the segments that share a piece of the same line become one, and
/// the loop restarts until nothing merges any more, as the reference does.
fn remove_duplicate_segments(segments: &mut Vec<Segment>) {
    let mut nb_lines = segments.len();
    loop {
        let mut kept = vec![true; nb_lines];
        let mut tmpsegments = segments.clone();
        for i in 0..nb_lines {
            for j in (i + 1)..nb_lines {
                if !kept[j] {
                    continue;
                }
                if segments_have_similar_angles(&segments[i], &segments[j])
                    && (segments_share_an_end(&segments[i], &segments[j])
                        || segments_intersect(&segments[i], &segments[j])
                        || segments_are_closely_colinear(&segments[i], &segments[j]))
                {
                    merge_two_segments(&mut tmpsegments, i, j);
                    if !kept[i] {
                        kept[i] = true;
                        kept[j] = false;
                    } else {
                        kept[j] = false;
                    }
                }
            }
        }
        let mut j = 0;
        for i in 0..nb_lines {
            if kept[i] {
                segments[j] = tmpsegments[i];
                j += 1;
            }
        }
        let new_size = j;
        segments.truncate(new_size);
        if new_size == nb_lines {
            return;
        }
        nb_lines = new_size;
    }
}

/// `remove_segments_on_the_sides`: a segment touching the border is not a trail, it is the frame.
fn remove_segments_on_the_sides(lines: &mut Vec<[i32; 4]>, rx: usize, ry: usize) {
    let (rx, ry) = (rx as i32, ry as i32);
    lines.retain(|l| {
        let [x1, y1, x2, y2] = *l;
        x1 > BORDER_SZ
            && x2 > BORDER_SZ
            && x1 < rx - BORDER_SZ - 1
            && x2 < rx - BORDER_SZ - 1
            && y1 > BORDER_SZ
            && y2 > BORDER_SZ
            && y1 < ry - BORDER_SZ - 1
            && y2 < ry - BORDER_SZ - 1
    });
}

// ------------------------------------------------------------------------- the detector

/// `struct streak_detector` of `algos/line_detection.h`.
#[derive(Debug, Clone)]
pub(crate) struct Detector {
    /// Negative for unset.
    pub min_allowed_length: i32,
    /// Negative for unset.
    pub min_allowed_ksigma: f32,
    /// Expected segment length, `<= 0` for the default of five hundred pixels.
    pub initial_length: i32,
    /// Linear thresholds from the saturated pixels of the frame, and a box three times larger
    /// for the flux.
    pub bright_streak: bool,
    pub max_allowed_segments: i32,
    pub enough_segments: i32,
    /// `false` on the recursive confirmation, which must not confirm again.
    pub can_recurse: bool,
    pub compute_flux: bool,
    /// The width of the trail, for the masks of the photometry.
    pub fwhm: f32,
}

impl Default for Detector {
    fn default() -> Self {
        Self {
            min_allowed_length: -1,
            min_allowed_ksigma: -1.0,
            initial_length: 60,
            bright_streak: false,
            max_allowed_segments: 5,
            enough_segments: 1,
            can_recurse: true,
            compute_flux: true,
            fwhm: 3.0,
        }
    }
}

/// The frame the detector works on: the layer of the image as the engine samples hold it (row 0 at the
/// bottom, integer layers in their integers), with the photometry settings of the session.
pub(crate) struct Frame<'a> {
    plane: &'a [f32],
    width: usize,
    height: usize,
    depth: Depth,
    pset: &'a PhotConfig,
    /// `com.magOffset`, which makes a magnitude absolute.
    mag_offset: f64,
    /// The statistics of the plane: the threshold loop asks for them at every step, and the
    /// plane does not change, so they are measured once.
    stats: std::sync::OnceLock<Option<ImStats>>,
}

impl Frame<'_> {
    /// The statistics of `STATS_BASIC` on the working plane.
    fn stats(&self) -> Option<ImStats> {
        *self.stats.get_or_init(|| imstats::stats_float(self.plane, self.width, self.height, STATS_BASIC, None, Depth::Float, 1))
    }
}

/// `ksigma_f(x, initial, minimal)`: the exponential fall of the threshold of the normal mode.
fn ksigma_f(x: i32, initial: f32, minimal: f32) -> f32 {
    if x >= MAX_KSIGMA_IDX {
        return minimal;
    }
    minimal + (initial - minimal) * (-0.50f32 * x as f32).exp()
}

/// What a threshold computed from the statistics of the frame is worth.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Threshold {
    /// The threshold to use.
    Value(f32),
    /// Above the brightest pixel: nothing can pass it, the next iteration lowers the level.
    AboveMax,
    /// Below the level the mode allows: statistics or configuration error, the loop ends.
    BelowLevel,
}

/// `compute_linear_threshold` of the bright mode: the threshold starts at the saturated value and
/// falls by two thirds at each step, and `ksigma` is only reported.
fn compute_linear_threshold(frame: &Frame<'_>, iteration: i32, min_allowed_ksigma: f32, messages: &mut Vec<String>) -> (Threshold, f32) {
    let Some(stat) = frame.stats() else {
        messages.push("Error: statistics computation failed.".into());
        return (Threshold::BelowLevel, 0.0);
    };
    let factor = 0.66f32.powi(iteration);
    let max = match frame.depth {
        Depth::Byte => 254.0f32,
        Depth::Float => 0.99f32,
        Depth::Ushort => 65000.0f32,
    };
    let threshold = max * factor;
    let ksigma = (f64::from(threshold) - stat.median) / stat.bgnoise;
    if f64::from(threshold) > stat.max {
        return (Threshold::AboveMax, ksigma as f32);
    }
    if f64::from(threshold) < stat.median + f64::from(min_allowed_ksigma) * stat.bgnoise {
        messages.push(format!("Detection threshold {threshold:.6} is lower than {min_allowed_ksigma:.2} ksigma."));
        return (Threshold::BelowLevel, ksigma as f32);
    }
    (Threshold::Value(threshold), ksigma as f32)
}

/// `compute_knoise_threshold`: `median + knoise * bgnoise`, checked against the median and the
/// maximum of the frame.
fn compute_knoise_threshold(frame: &Frame<'_>, knoise: f32, messages: &mut Vec<String>) -> Threshold {
    let Some(stat) = frame.stats() else {
        messages.push("Error: statistics computation failed.".into());
        return Threshold::BelowLevel;
    };
    let threshold = (stat.median + f64::from(knoise) * stat.bgnoise) as f32;
    if f64::from(threshold) > stat.max {
        return Threshold::AboveMax;
    }
    if f64::from(threshold) < stat.median {
        messages.push(format!("Detection threshold {threshold:.6} is lower than median value {:.6}.", stat.median));
        return Threshold::BelowLevel;
    }
    Threshold::Value(threshold)
}

/// Why `cv_hough_lines` found nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoughFailure {
    /// More than a sixth of the frame is above the threshold: the threshold is not a threshold.
    TooManyPixels,
}

/// `cvHoughLines(fit, layer, threshvalue, minlen, &tracks)` on the working plane: the binary frame
/// of the pixels above the threshold, the probabilistic Hough transform, the segments touching the
/// border and the duplicates taken out.
fn cv_hough_lines(frame: &Frame<'_>, threshvalue: f32, minlen: i32) -> std::result::Result<Vec<Track>, HoughFailure> {
    let (w, h) = (frame.width, frame.height);
    let nbpixels = w * h;
    let mut binary = vec![0u8; nbpixels];
    let mut above = 0usize;
    // integer layers compare against the truncated threshold, as a WORD cast gives it.
    let cut = if frame.depth == Depth::Float { threshvalue } else { f32::from(threshvalue.max(0.0) as u16) };
    for (i, px) in frame.plane.iter().enumerate().take(nbpixels) {
        if *px > cut {
            above += 1;
            binary[i] = 255;
        }
    }
    let percent = 100.0 * above as f64 / nbpixels as f64;
    if percent > MAX_ABOVE_PERCENT {
        return Err(HoughFailure::TooManyPixels);
    }

    let mut lines = hough_lines_p(&binary, w, h, 1.0, std::f64::consts::PI / 540.0, minlen, minlen, POS_EPSILON);
    remove_segments_on_the_sides(&mut lines, w, h);
    // the rows of the transform are the rows of the engine memory, flip them to display coordinates.
    let mut segments: Vec<Segment> =
        crate::parx::map_collect(&lines[..], |v| Segment::new(v[0], h as i32 - v[1] - 1, v[2], h as i32 - v[3] - 1));
    remove_duplicate_segments(&mut segments);
    Ok(crate::parx::map_collect(&segments[..], |s| Track::new(s.start(), s.end())))
}

/// `detect_streaks(fit, layer, conf, nb_threads)`: the trails of the plane, or nothing.
///
/// The threshold falls from `3.1` times the minimum to the minimum itself in `MAX_KSIGMA_IDX`
/// steps, then the segment length falls polynomialy and the loop starts again, until a length
/// below the minimum ends it. The best solution found is the one with the most trails.
pub(crate) fn detect_streaks(frame: &Frame<'_>, conf: &mut Detector, messages: &mut Vec<String>) -> Option<Vec<Track>> {
    if conf.initial_length > 0 && conf.min_allowed_length > 0 && conf.initial_length < conf.min_allowed_length {
        messages.push("Line detection configuration invalid: min length too high".into());
        return None;
    }
    let mut min_length = if conf.initial_length <= 0 { 500 } else { conf.initial_length };
    let mut ks_idx = 0i32;
    let mut min_allowed_length = conf.min_allowed_length;
    let mut min_allowed_ksigma = conf.min_allowed_ksigma;
    if min_allowed_length <= 0 {
        min_allowed_length = 25.max(round_to_int(frame.width as f64 * 0.005));
    }
    if min_allowed_ksigma <= 0.0 {
        min_allowed_ksigma = if conf.bright_streak { 3.0 } else { KSIGMA_MINIMAL_VALUE };
    }
    let initial_ksigma = KSIGMA_INITIAL_FACTOR * min_allowed_ksigma;
    let mut result: Option<Vec<Track>> = None;
    let mut previous_threshold = 0u16;

    loop {
        if ks_idx > MAX_KSIGMA_IDX {
            let factor = if min_length > 500 {
                0.4
            } else if min_length < 40 {
                0.90
            } else {
                let l = f64::from(min_length);
                0.9628319 - l * 1.504368e-4 - (l * l) * 5.654642e-6 + (l * l * l) * 8.208338e-9
            };
            let new_min_length = round_to_int(factor * f64::from(min_length));
            // The searched length has to shrink. The factor is polynomial, and above the range
            // the detector is meant for it grows past one: a length that does not shrink would
            // run the same configuration again, forever.
            if new_min_length >= min_length {
                break;
            }
            if new_min_length < min_allowed_length && min_length != min_allowed_length {
                min_length = min_allowed_length;
            } else {
                min_length = new_min_length;
            }
            ks_idx = 0;
        }
        if min_length < min_allowed_length {
            if result.is_none() && conf.can_recurse {
                messages.push(format!("No detected line segment within length limits ({min_allowed_length})"));
            }
            break;
        }

        let (ksigma, outcome);
        if conf.bright_streak {
            let (o, k) = compute_linear_threshold(frame, ks_idx, min_allowed_ksigma, messages);
            ks_idx += 1;
            ksigma = k;
            outcome = o;
        } else {
            ksigma = ksigma_f(ks_idx, initial_ksigma, min_allowed_ksigma);
            ks_idx += 1;
            outcome = compute_knoise_threshold(frame, ksigma, messages);
        }
        let threshold = match outcome {
            Threshold::Value(t) => t,
            // nothing can be above the brightest pixel: the next iteration lowers the level.
            Threshold::AboveMax => continue,
            Threshold::BelowLevel => break,
        };

        if frame.depth != Depth::Float {
            // do not run the same detection twice when the integer threshold does not change.
            let current = threshold.max(0.0) as u16;
            if previous_threshold == current {
                continue;
            }
            previous_threshold = current;
        }

        let mut tracks = match cv_hough_lines(frame, threshold, min_length) {
            Ok(t) => t,
            Err(HoughFailure::TooManyPixels) => {
                min_allowed_ksigma = ksigma;
                if ks_idx == 1 {
                    messages.push("The number of pixels above the provided threshold is too high for this image, cannot process".into());
                    break;
                }
                continue;
            }
        };
        if tracks.len() as i32 > conf.max_allowed_segments {
            if result.is_none() {
                messages.push(format!("Too many segments detected ({})", tracks.len()));
            }
            break;
        }
        if !tracks.is_empty() {
            let mut nbtracks = tracks.len();
            confirm_streaks(&mut tracks, &mut nbtracks, frame, conf, ksigma, messages);
            if nbtracks == 0 {
                break;
            }
            tracks.truncate(nbtracks);
            if result.as_ref().is_none_or(|r| nbtracks > r.len()) {
                result = Some(tracks.clone());
            }
            if nbtracks as i32 >= conf.enough_segments {
                if nbtracks < 5 && conf.can_recurse {
                    for t in &tracks {
                        messages.push(format!(
                            "Track found at ({},{}) -> ({},{}), length {}, angle {:.1}°",
                            t.start.0,
                            t.start.1,
                            t.end.0,
                            t.end.1,
                            t.length() as i32,
                            t.angle
                        ));
                    }
                }
                break;
            }
        }
    }
    result
}

/// `round_to_int(x)` (`src/core/proto.h`): the nearest integer, halves away from zero.
fn round_to_int(x: f64) -> i32 {
    x.round() as i32
}

/// `force_area_in_image`: the box, moved and shrunk until it is inside the frame.
fn force_area_in_image(rx: usize, ry: usize, a: (i64, i64, i64, i64)) -> (i64, i64, i64, i64) {
    let (mut x, mut y, mut w, mut h) = a;
    if x < 0 {
        x = 0;
    }
    if y < 0 {
        y = 0;
    }
    if w > rx as i64 {
        w = rx as i64;
    }
    if h > ry as i64 {
        h = ry as i64;
    }
    if x + w > rx as i64 {
        x = rx as i64 - w;
    }
    if y + h > ry as i64 {
        y = ry as i64 - h;
    }
    (x, y, w, h)
}

/// `extract_region_from_fits` for the working plane: the box is in display coordinates and the
/// rows come back in the engine memory order, which is the order of `y` growing.
fn crop_plane(plane: &[f32], w: usize, h: usize, area: (i64, i64, i64, i64)) -> (Vec<f32>, usize, usize) {
    let (x, y, aw, ah) = area;
    let (aw, ah) = (aw.max(0) as usize, ah.max(0) as usize);
    let ystart = (h as i64 - y - ah as i64).max(0) as usize;
    let mut out = vec![0.0f32; aw * ah];
    crate::parx::chunks_mut_enum(&mut (out)[..], aw, |row, row_out| {
        if row >= ah {
            return;
        }
        let src = ystart + row;
        if src >= h {
            return;
        }
        for col in 0..aw {
            let sx = x as usize + col;
            if sx >= w {
                continue;
            }
            row_out[col] = plane[src * w + sx];
        }
    });
    (out, aw, ah)
}

/// `confirm_streaks`: every candidate goes through a detection in the box around it, with the
/// weakest threshold of the run (`ksigma * 0.48`); only the confirmed ones stay.
#[allow(clippy::too_many_arguments)] // the tracks, the frame and the live detector share the run
fn confirm_streaks(
    tracks: &mut [Track],
    nbtracks: &mut usize,
    frame: &Frame<'_>,
    conf: &mut Detector,
    ksigma: f32,
    messages: &mut Vec<String>,
) {
    if !conf.can_recurse {
        return;
    }
    let mut conf2 = conf.clone();
    conf2.can_recurse = false;
    conf2.enough_segments = 1;
    conf2.min_allowed_ksigma = ksigma * 0.48;
    // Every candidate is confirmed by a search of its own box, on its own copy of the settings:
    // the candidates run on every core, and the results and the messages keep their order.
    use rayon::prelude::*;
    let found: Vec<(Option<Track>, Vec<String>)> = tracks[..*nbtracks]
        .par_iter()
        .map(|track| {
            crate::parx::simd(|| {
                let mut conf = conf2.clone();
                let mut notes = Vec::new();
                let confirmed = confirm_streak(track, frame, &mut conf, &mut notes);
                (confirmed, notes)
            })
        })
        .collect();
    let mut j = 0;
    for (confirmed, notes) in found {
        messages.extend(notes);
        let Some(confirmed) = confirmed else { continue };
        tracks[j] = confirmed;
        j += 1;
    }
    *nbtracks = j;
}

/// `confirm_streak`: the second detection on the box of the candidate. A trail that covers the
/// whole frame is confirmed without looking, and a bright one too.
fn confirm_streak(track: &Track, frame: &Frame<'_>, conf: &mut Detector, messages: &mut Vec<String>) -> Option<Track> {
    let (sx, sy) = track.start;
    let (ex, ey) = track.end;
    let middle_x = f64::from(sx + ex) * 0.5;
    let middle_y = f64::from(sy + ey) * 0.5;
    let length = track.length();
    let box_half_sz = length * 1.5;
    if conf.bright_streak || (frame.width as f64 <= 2.0 * box_half_sz && frame.height as f64 <= 2.0 * box_half_sz) {
        let mut confirmed = *track;
        if conf.compute_flux {
            let fwhm = if conf.bright_streak { 5.0 * conf.fwhm } else { conf.fwhm };
            streak_photometry(frame, track, &mut confirmed, fwhm, messages);
        }
        return Some(confirmed);
    }
    let surroundings = force_area_in_image(
        frame.width,
        frame.height,
        ((middle_x - box_half_sz) as i64, (middle_y - box_half_sz) as i64, (2.0 * box_half_sz) as i64, (2.0 * box_half_sz) as i64),
    );
    let (plane, w, h) = crop_plane(frame.plane, frame.width, frame.height, surroundings);
    let sub = Frame {
        plane: &plane,
        width: w,
        height: h,
        depth: frame.depth,
        pset: frame.pset,
        mag_offset: frame.mag_offset,
        stats: Default::default(),
    };
    conf.initial_length = round_to_int(length);
    conf.min_allowed_length = 25.max(round_to_int(length * 0.65));
    let found = detect_streaks(&sub, conf, messages);
    let found = found.filter(|f| !f.is_empty())?;
    // the photometry of the trail found in the box, written on the track found in the frame.
    let mut confirmed = *track;
    if conf.compute_flux {
        streak_photometry(&sub, &found[0], &mut confirmed, conf.fwhm, messages);
    }
    Some(confirmed)
}

/// `streak_photometry`: the flux of the trail, summed over the band the masks cut, minus the
/// background of the ring around it, and the magnitude that comes out of it.
fn streak_photometry(frame: &Frame<'_>, track: &Track, result: &mut Track, fwhm: f32, messages: &mut Vec<String>) {
    let (aperture, background_mask) =
        create_streak_masks(frame.width, frame.height, track.start.0, track.start.1, track.end.0, track.end.1, fwhm);
    let invnorm = match frame.depth {
        Depth::Byte => 1.0 / 255.0,
        Depth::Ushort => 1.0 / 65535.0,
        Depth::Float => 1.0,
    };
    let mut flux = 0.0f64;
    let mut background: Vec<f64> = Vec::new();
    let mut ap_count = 0usize;
    let mut saturated = false;
    for (i, px) in frame.plane.iter().enumerate() {
        if aperture[i] != 0 {
            flux += f64::from(*px) * invnorm;
            ap_count += 1;
            if f64::from(*px) >= frame.pset.maxval {
                saturated = true;
            }
        } else if background_mask[i] != 0 {
            background.push(f64::from(*px) * invnorm);
        }
    }
    if background.len() < MIN_SKY {
        messages.push(format!("failed to compute flux for streak ({} background samples)", background.len()));
        return;
    }
    let samples = background.len();
    let Ok((sky, stdev)) = astrot_register::photometry::robustmean(&background) else {
        messages.push(format!("failed to compute flux for streak ({samples} background samples)"));
        return;
    };
    flux -= sky * ap_count as f64;
    if flux < 0.0 {
        messages.push("Error in flux computation (negative)".into());
        return;
    }
    if frame.depth != Depth::Float {
        flux *= if frame.depth == Depth::Byte { 255.0 } else { 65535.0 };
    }
    let mag = -2.5 * flux.log10();
    let skyvar = stdev * stdev;
    let sigsq = skyvar / samples as f64;
    let err1 = ap_count as f64 * skyvar;
    let err2 = flux / frame.pset.gain;
    let err3 = sigsq * (ap_count * ap_count) as f64;
    let noise = (err1 + err2 + err3).sqrt();
    let snr = 10.0 * (flux / noise).log10();
    let mag_err = (1.0857 * noise / flux).min(9.999);
    let corrected = mag + frame.mag_offset;
    messages.push(format!(
        "streak mag{}: {mag:.3} ({corrected:.3} corrected) +/- {mag_err:.3}, (flux {flux} from {ap_count} pixels)",
        if saturated { " (saturated)" } else { "" }
    ));
    result.mag = corrected as f32;
    result.mag_err = mag_err as f32;
    result.mag_is_absolute = frame.mag_offset != 0.0;
    result.mag_is_accurate = !saturated;
    result.snr = snr as f32;
}

// ------------------------------------------------------------------ the star removal of ssr

/// `ssr_internal`: the disc of every star, grown by the noise of the frame, set to
/// `median + knoise * bgnoise`.
#[allow(clippy::too_many_arguments)] // the plane, its raster, the depth and the detector settings
fn ssr_internal(
    plane: &mut [f32],
    w: usize,
    h: usize,
    depth: Depth,
    stars: &[astrot_register::PsfStar],
    median: f64,
    bgnoise: f64,
    pixvalue: f64,
) -> usize {
    let mut pixels_written = 0;
    let pixval = if depth == Depth::Float { pixvalue as f32 } else { pixvalue.round().clamp(0.0, 65535.0) as f32 };
    for star in stars {
        let radius = astrot_register::star_radius(star, bgnoise, median + bgnoise);
        let ymin = 0.max(round_to_int(star.ypos - radius - 1.0));
        let ymax = (h as i32 - 1).min(round_to_int(star.ypos + radius));
        let xmin = 0.max(round_to_int(star.xpos - radius - 1.0));
        let xmax = (w as i32 - 1).min(round_to_int(star.xpos + radius));
        for y in ymin..=ymax {
            let dy = star.ypos - f64::from(y) - 0.5;
            // the stars are given in display coordinates, the plane holds the engine's rows.
            let row = h as i32 - 1 - y;
            if row < 0 || row >= h as i32 {
                continue;
            }
            for x in xmin..=xmax {
                let dx = star.xpos - f64::from(x) - 0.5;
                if (dx * dx + dy * dy).sqrt() > radius {
                    continue;
                }
                plane[row as usize * w + x as usize] = pixval;
                pixels_written += 1;
            }
        }
    }
    pixels_written
}

/// `simple_star_removal(fit, layer, knoise, &fwhm, sf)`: the stars of the plane taken out, and
/// the mean FWHM of the ones that were found.
///
/// The value written is `median + knoise * bgnoise`, negative noise coefficient and all, so the
/// cores of the stars do not vote in the Hough transform.
pub(crate) fn simple_star_removal(
    plane: &mut [f32],
    width: usize,
    height: usize,
    depth: Depth,
    finder: &FinderParams,
    messages: &mut Vec<String>,
) -> f32 {
    let Some(stats) = imstats::stats_float(plane, width, height, STATS_BASIC, None, Depth::Float, 1) else {
        messages.push("Error: statistics computation failed.".into());
        return 0.0;
    };
    let pixvalue = stats.median + -0.1 * stats.bgnoise;
    let layer = astrot_register::Layer {
        data: plane,
        width,
        height,
        mono: true,
        ushort: depth != Depth::Float,
        byte: depth == Depth::Byte,
        median: stats.median,
        bgnoise: stats.bgnoise,
        max: stats.max,
        norm_value: stats.norm_value,
    };
    let found = astrot_register::find_stars(&layer, 0, finder, None);
    if found.stars.is_empty() {
        messages.push("No star found".into());
        return 0.0;
    }
    let nb = found.stars.len();
    let written = ssr_internal(plane, width, height, depth, &found.stars, stats.median, stats.bgnoise, pixvalue);
    messages.push(format!("Erased {nb} stars ({written} pixels written)."));
    found.stars.iter().map(|s| s.fwhmx as f32).sum::<f32>() / nb as f32
}

// ----------------------------------------------------------------------------- the command

/// Canonical parameters of `detect_streaks`.
#[derive(Debug, Serialize, Deserialize)]
struct StreaksParams {
    /// The length of the segments to look for, zero for the default.
    length: i64,
    /// The target saturates the frame instead of being faint over the background.
    bright: bool,
}

const STREAKS_USAGE: &str = "detect_streaks [-bright] [length]";

/// `process_detect_streaks`: `-bright` and the initial length, in any order.
fn parse_detect_streaks(args: &[String]) -> Result<Value> {
    let mut p = StreaksParams { length: 0, bright: false };
    for a in args {
        if a == "-bright" {
            p.bright = true;
        } else if !a.starts_with('-') {
            p.length =
                words::uint(a, "length").map_err(|_| Error::param("detect_streaks", format!("Invalid argument to {a}, aborting.")))? as i64;
            // The dialog offers 0 to 255 pixels: a longer segment is not a satellite trail, and
            // the detector would spend its whole budget on a length a frame cannot hold.
            if p.length > 255 {
                return Err(Error::param("length", format!("Invalid length {a}: the trail length is 0 to 255 pixels")));
            }
        } else {
            return Err(Error::param("detect_streaks", format!("Invalid argument {a}, aborting.")));
        }
    }
    ser(&p)
}

/// `detect_streaks`: the trails of the loaded frame, their photometry and the `.streaks` CSV.
fn exec_detect_streaks(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: StreaksParams = de(v)?;
    let mut messages = Vec::new();
    let img = e.image()?;
    let layer = if img.channels() >= 3 { 1 } else { 0 };
    let (mut plane, _) = layer_samples(img, layer);
    let depth = cfa::plan_depth(img);
    let pset = phot_set_for_image(e, img);
    let mag_offset = e.photometry.offset;
    let (width, height) = (img.width(), img.height());

    // the detection runs on the frame without its stars, and the width of those stars is the
    // width of the trail the masks will cut.
    let finder = e.starfinder;
    let mut fwhm = 3.0f32;
    let erased = simple_star_removal(&mut plane, width, height, depth, &finder, &mut messages);
    if erased > 0.0 {
        fwhm = erased;
    }
    let frame = Frame { plane: &plane, width, height, depth, pset: &pset, mag_offset, stats: Default::default() };

    let mut conf = Detector {
        min_allowed_length: p.length as i32 / 2,
        initial_length: p.length as i32,
        bright_streak: p.bright,
        compute_flux: true,
        fwhm,
        ..Detector::default()
    };
    let tracks = detect_streaks(&frame, &mut conf, &mut messages).unwrap_or_default();
    if tracks.is_empty() {
        messages.push("No satellite detected".into());
        return Ok(Outcome { messages, data: Some(json!({ "streaks": 0, "list": [] })) });
    }
    messages.push(format!("Found {} trail(s)", tracks.len()));
    // The segments in image coordinates (top-down, as the overlay and the tool window draw them):
    // the transform works in display coordinates, whose y grows upwards, so it is flipped here.
    let list: Vec<Value> = tracks
        .iter()
        .map(|t| {
            json!({
                "x1": t.start.0, "y1": height as i32 - 1 - t.start.1,
                "x2": t.end.0, "y2": height as i32 - 1 - t.end.1,
                "angle": t.angle, "length": t.length(), "mag": t.mag, "snr": t.snr,
            })
        })
        .collect();

    let Some(wcs) = Wcs::from_meta(&img.meta) else {
        messages.push("The image was not plate solved, the results will not be saved".into());
        return Ok(Outcome { messages, data: Some(json!({ "streaks": tracks.len(), "list": list })) });
    };
    let date_obs = img.meta.get_str("DATE-OBS").and_then(parse_fits_date_secs);
    // `detect_streaks` of the engine (streaks.c): the exposure from EXPSTART / EXPEND when both are
    // there, otherwise EXPTIME, whose DATE-OBS may come from the GPS (`GPS-DATE`).
    let (expstart, expend) = (img.meta.get_f64("EXPSTART").unwrap_or(0.0), img.meta.get_f64("EXPEND").unwrap_or(0.0));
    let from_times = expstart > 0.0 && expend > 0.0;
    let exposure = if from_times { (expend - expstart) * 86_400.0 } else { img.meta.exposure().unwrap_or(0.0) };
    let date_from_gps = !from_times && img.meta.card("GPS-DATE").and_then(|c| c.value.as_bool()).unwrap_or(false);
    let Some(date_obs) = date_obs else {
        messages.push("The image has no DATE-OBS, the results will not be saved".into());
        return Ok(Outcome { messages, data: Some(json!({ "streaks": tracks.len(), "list": list })) });
    };
    let centre = wcs.pixel_to_world([width as f64 * 0.5, height as f64 * 0.5]);

    let mut csv = String::new();
    csv.push_str(
        "# T,image,target,angle (deg),start_ra (deg),start_dec (deg),start_date,mid_ra (deg),mid_dec (deg),mid_date,end_ra (deg),end_dec (deg),end_date,image center ra (deg),image center dec (deg),streak start x (px),streak start y (px),streak end x (px),streak end y (px),magnitude,mag_error,mag_is_reliable,mag_is_absolute,snr,mid_time is GPS\n",
    );
    let [center_ra, center_dec] = centre.unwrap_or([0.0, 0.0]);
    let start_date = fits_date(date_obs);
    let middle_date = fits_date(date_obs + exposure * 0.5);
    let end_date = fits_date(date_obs + exposure);
    let mut written = 0;
    for (i, t) in tracks.iter().enumerate() {
        let Some(start) = sky_of(&wcs, t.start, height) else { continue };
        let Some(end) = sky_of(&wcs, t.end, height) else { continue };
        let middle = ((f64::from(t.start.0) + f64::from(t.end.0)) * 0.5, (f64::from(t.start.1) + f64::from(t.end.1)) * 0.5);
        let Some(mid) = sky_of(&wcs, (middle.0 as i32, middle.1 as i32), height) else { continue };
        // The middle of the exposure at the row of the middle of the trail, from the QHY GPS
        // headers of a rolling shutter frame when they are there and locked.
        let gps_mid = rolling_shutter_stamp(img, middle.1.round() as i64, "middle", &mut Vec::new()).ok();
        let is_gps = gps_mid.is_some() || date_from_gps;
        let middle_date = gps_mid.map_or_else(|| middle_date.clone(), fits_date);
        let _ = writeln!(
            csv,
            "T,{},{},{:.6},{:.6},{:.6},{}Z,{:.6},{:.6},{}Z,{:.6},{:.6},{}Z,{:.6},{:.6},{},{},{},{},{:.6},{:.6},{},{},{:.6},{}",
            i,
            i,
            t.angle,
            start[0],
            start[1],
            start_date,
            mid[0],
            mid[1],
            middle_date,
            end[0],
            end[1],
            end_date,
            center_ra,
            center_dec,
            t.start.0,
            t.start.1,
            t.end.0,
            t.end.1,
            t.mag,
            t.mag_err,
            u8::from(t.mag_is_accurate),
            u8::from(t.mag_is_absolute),
            t.snr,
            u8::from(is_gps)
        );
        written += 1;
    }
    if written == 0 {
        messages.push("The trails are outside the projection, the results will not be saved".into());
        return Ok(Outcome { messages, data: Some(json!({ "streaks": tracks.len(), "list": list })) });
    }
    let path = streak_csv_path(e);
    match std::fs::File::create(&path).and_then(|mut f| f.write_all(csv.as_bytes())) {
        Ok(()) => messages.push(format!("Saving results to {}", path.display())),
        Err(err) => messages.push(format!("Could not save the result CSV file {}: {err}", path.display())),
    }
    Ok(Outcome { messages, data: Some(json!({ "streaks": tracks.len(), "list": list, "file": path.display().to_string() })) })
}

/// The display to FITS conversion then `pix2wcs`: the sky position of a track end, which
/// the transform gives in display coordinates.
fn sky_of(wcs: &Wcs, p: (i32, i32), height: usize) -> Option<[f64; 2]> {
    let fx = f64::from(p.0);
    let fy = height as f64 - f64::from(p.1) - 1.0;
    wcs.pixel_to_world([fx + 1.0, fy + 1.0])
}

/// `replace_ext(get_image_filename_no_ext(NULL, -1), ".streaks")`: the CSV sits next to the frame.
fn streak_csv_path(e: &Engine) -> std::path::PathBuf {
    let base = match &e.image_path {
        Some(p) => p.clone(),
        None => std::path::PathBuf::from("image"),
    };
    base.with_extension("streaks")
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        name: "detect_streaks",
        aliases: &[],
        usage: STREAKS_USAGE,
        summary: "Pipeline detect_streaks: the satellite trails of the frame, their photometry and the .streaks CSV",
        origins: &[Origin::Engine],
        needs_image: true,
        records_history: true,
        parse: parse_detect_streaks,
        exec: exec_detect_streaks,
        params: &[],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_core::Image;

    fn engine() -> Engine {
        Engine::new()
    }

    /// A frame with a background, its noise and the trails given as `(x1, y1, x2, y2, value)` in
    /// display coordinates, grown by the same little generator every time.
    fn frame_with(width: usize, height: usize, streaks: &[(i32, i32, i32, i32, f32)]) -> Image {
        let mut img = Image::filled(width, height, 1, 0.05).expect("the frame");
        let mut seed = 12345u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as f32 / 65536.0 - 0.5
        };
        for y in 0..height {
            for x in 0..width {
                let v = 0.05 + 0.0004 * rnd();
                img.set(x, y, 0, v);
            }
        }
        for (x1, y1, x2, y2, value) in streaks {
            let (dx, dy) = ((x2 - x1).abs(), -(y2 - y1).abs());
            let (sx, sy) = (if x1 < x2 { 1 } else { -1 }, if y1 < y2 { 1 } else { -1 });
            let (mut x, mut y, mut err) = (*x1, *y1, dx + dy);
            loop {
                for oy in -1..=1 {
                    for ox in -1..=1 {
                        let (px, py) = (x + ox, y + oy);
                        if px >= 0 && py >= 0 && px < width as i32 && py < height as i32 {
                            img.set(px as usize, py as usize, 0, *value);
                        }
                    }
                }
                if x == *x2 && y == *y2 {
                    break;
                }
                let e2 = 2 * err;
                if e2 >= dy {
                    err += dy;
                    x += sx;
                }
                if e2 <= dx {
                    err += dx;
                    y += sy;
                }
            }
        }
        img
    }

    fn detector(compute_flux: bool) -> Detector {
        Detector { initial_length: 60, min_allowed_length: 30, compute_flux, fwhm: 3.0, ..Detector::default() }
    }

    fn pset() -> PhotConfig {
        PhotConfig { maxval: 65535.0, gain: 1.0, ..PhotConfig::default() }
    }

    /// A length outside the range of the dialog is refused instead of making the detector walk a
    /// segment the frame cannot hold.
    #[test]
    fn a_trail_length_above_the_dialog_range_is_refused() {
        let mut e = engine();
        e.image = Some(frame_with(64, 64, &[]));
        let err = e.exec_line("detect_streaks 100000").expect_err("the length is refused");
        assert!(err.to_string().contains("0 to 255"), "{err}");
        assert!(e.exec_line("detect_streaks 120").is_ok(), "a length of the range runs");
    }

    /// The search shrinks the segment length at every outer step and ends when it can no longer
    /// shrink: the run of a frame without any trail is bounded and returns no track.
    #[test]
    fn the_length_search_of_an_empty_frame_terminates() {
        let img = frame_with(96, 96, &[]);
        let (plane, _) = layer_samples(&img, 0);
        let pset = pset();
        let frame = Frame {
            plane: &plane,
            width: img.width(),
            height: img.height(),
            depth: cfa::plan_depth(&img),
            pset: &pset,
            mag_offset: 0.0,
            stats: Default::default(),
        };
        let mut conf = Detector { initial_length: 120, min_allowed_length: 60, ..Detector::default() };
        let mut messages = Vec::new();
        let found = detect_streaks(&frame, &mut conf, &mut messages).unwrap_or_default();
        assert!(found.is_empty(), "{found:?}");
    }

    /// The trail of the synthetic frame is found, at the row it was drawn on, with no photometry
    /// asked for.
    #[test]
    fn a_synthetic_trail_is_found_where_it_was_drawn() {
        let img = frame_with(400, 300, &[(60, 150, 340, 150, 0.9)]);
        let (plane, _) = layer_samples(&img, 0);
        let ps = pset();
        let frame =
            Frame { plane: &plane, width: 400, height: 300, depth: Depth::Float, pset: &ps, mag_offset: 0.0, stats: Default::default() };
        let mut messages = Vec::new();
        let tracks = detect_streaks(&frame, &mut detector(false), &mut messages).expect("a trail");
        assert_eq!(tracks.len(), 1, "{messages:?}");
        let t = tracks[0];
        assert!((t.start.1 - 150).abs() <= 2 && (t.end.1 - 150).abs() <= 2, "{t:?}");
        assert!(t.angle.abs() < 5.0, "{t:?}");
        assert!(t.length() > 200.0, "{t:?}");
    }

    /// A frame with nothing in it gives nothing, and the reason is the length limit.
    #[test]
    fn an_empty_frame_has_no_trail() {
        let img = frame_with(300, 300, &[]);
        let (plane, _) = layer_samples(&img, 0);
        let ps = pset();
        let frame =
            Frame { plane: &plane, width: 300, height: 300, depth: Depth::Float, pset: &ps, mag_offset: 0.0, stats: Default::default() };
        let mut messages = Vec::new();
        assert!(detect_streaks(&frame, &mut detector(false), &mut messages).is_none());
        assert!(!messages.is_empty());
    }

    /// A frame that is above the threshold everywhere is refused instead of being transformed.
    #[test]
    fn a_frame_above_the_threshold_everywhere_is_refused() {
        let img = Image::filled(120, 120, 1, 0.9).expect("the frame");
        let (plane, _) = layer_samples(&img, 0);
        let ps = pset();
        let frame =
            Frame { plane: &plane, width: 120, height: 120, depth: Depth::Float, pset: &ps, mag_offset: 0.0, stats: Default::default() };
        assert_eq!(cv_hough_lines(&frame, 0.5, 10), Err(HoughFailure::TooManyPixels));
    }

    /// A segment that touches the border is the frame, not a trail.
    #[test]
    fn the_segments_on_the_sides_are_dropped() {
        let mut lines = vec![[20, 20, 200, 20], [2, 20, 200, 20], [20, 20, 200, 297]];
        remove_segments_on_the_sides(&mut lines, 300, 300);
        assert_eq!(lines, vec![[20, 20, 200, 20]]);
    }

    /// Two collinear segments that share an end are one, and the merged one covers both.
    #[test]
    fn two_collinear_segments_become_one() {
        let mut segments = vec![Segment::new(100, 100, 200, 100), Segment::new(199, 100, 300, 100)];
        remove_duplicate_segments(&mut segments);
        assert_eq!(segments.len(), 1, "{segments:?}");
        assert_eq!((segments[0].x1.min(segments[0].x2), segments[0].x1.max(segments[0].x2)), (100, 300));
    }

    /// The two ends of a segment at right angle are not merged, whatever their distance.
    #[test]
    fn perpendicular_segments_are_not_merged() {
        let mut segments = vec![Segment::new(100, 100, 200, 100), Segment::new(150, 90, 150, 130)];
        remove_duplicate_segments(&mut segments);
        assert_eq!(segments.len(), 2, "{segments:?}");
    }

    /// The stars are erased on the row the display coordinate points at, which is what the row
    /// table of the reference does.
    #[test]
    fn the_stars_are_erased_on_their_display_row() {
        let (w, h) = (40, 40);
        let mut plane = vec![0.5f32; w * h];
        let star = astrot_register::PsfStar {
            profile: astrot_register::Profile::Gaussian,
            b: 0.0,
            a: 10.0,
            x0: 0.5,
            y0: 0.5,
            beta: 2.5,
            sx: 1.0,
            sy: 1.0,
            fwhmx: 2.0,
            fwhmy: 2.0,
            angle: 0.0,
            mag: 0.0,
            rmse: 0.0,
            xpos: 20.0,
            ypos: 10.0,
            layer: 0,
            sat: 65535.0,
            r: 5,
            has_saturated: false,
            fwhmx_arcsec: 0.0,
            fwhmy_arcsec: 0.0,
            ra: 0.0,
            dec: 0.0,
        };
        let written = ssr_internal(&mut plane, w, h, Depth::Float, &[star], 0.5, 0.0, 0.0);
        assert!(written > 0);
        // display y = 10 is plane row 29.
        assert_eq!(plane[10 * w + 20], 0.5, "the mirrored row must not be touched");
        assert_eq!(plane[29 * w + 20], 0.0);
    }

    /// The statistics of the frame are the ones of the plane, so the threshold of the normal mode
    /// sits above the median by the noise it asks.
    #[test]
    fn the_threshold_follows_the_noise_of_the_frame() {
        let img = frame_with(200, 200, &[]);
        let (plane, _) = layer_samples(&img, 0);
        let ps = pset();
        let frame =
            Frame { plane: &plane, width: 200, height: 200, depth: Depth::Float, pset: &ps, mag_offset: 0.0, stats: Default::default() };
        let mut messages = Vec::new();
        let stats = frame.stats().expect("stats");
        let Threshold::Value(t) = compute_knoise_threshold(&frame, 0.5, &mut messages) else {
            panic!("a threshold: {messages:?}");
        };
        assert!((f64::from(t) - (stats.median + 0.5 * stats.bgnoise)).abs() < 1e-4);
        assert_eq!(compute_knoise_threshold(&frame, 1.0e9, &mut messages), Threshold::AboveMax);
        assert_eq!(compute_knoise_threshold(&frame, -1.0e9, &mut messages), Threshold::BelowLevel, "below the median");
        assert!(messages.iter().any(|m| m.starts_with("Detection threshold")), "{messages:?}");
    }

    /// The fall of the threshold is exponential and reaches the minimum at the last index.
    #[test]
    fn the_threshold_falls_to_the_minimum() {
        let initial = KSIGMA_INITIAL_FACTOR * KSIGMA_MINIMAL_VALUE;
        assert!((ksigma_f(0, initial, KSIGMA_MINIMAL_VALUE) - initial).abs() < 1e-6);
        assert_eq!(ksigma_f(MAX_KSIGMA_IDX, initial, KSIGMA_MINIMAL_VALUE), KSIGMA_MINIMAL_VALUE);
        let a = ksigma_f(1, initial, KSIGMA_MINIMAL_VALUE);
        let b = ksigma_f(2, initial, KSIGMA_MINIMAL_VALUE);
        assert!(a > b && b > KSIGMA_MINIMAL_VALUE);
    }

    /// `-bright` and the length are read in any order, and anything else is refused.
    #[test]
    fn the_command_follows_the_reference_arguments() {
        let p: StreaksParams = de(&parse_detect_streaks(&["-bright".into()]).expect("bright")).expect("params");
        assert!(p.bright && p.length == 0);
        let p: StreaksParams = de(&parse_detect_streaks(&["120".into(), "-bright".into()]).expect("both")).expect("params");
        assert!(p.bright && p.length == 120);
        let p: StreaksParams = de(&parse_detect_streaks(&[]).expect("nothing")).expect("params");
        assert!(!p.bright && p.length == 0);
        assert!(parse_detect_streaks(&["-out=x.csv".into()]).is_err());
        assert!(parse_detect_streaks(&["abc".into()]).is_err());
    }

    /// The photometry of a trail gives a magnitude and its error, and the offset of the session
    /// makes it absolute.
    #[test]
    fn the_photometry_of_a_trail_gives_a_magnitude() {
        let img = frame_with(400, 300, &[(60, 150, 340, 150, 0.9)]);
        let (plane, _) = layer_samples(&img, 0);
        let ps = PhotConfig { maxval: 1.0, gain: 1.0, ..PhotConfig::default() };
        let frame =
            Frame { plane: &plane, width: 400, height: 300, depth: Depth::Float, pset: &ps, mag_offset: 12.5, stats: Default::default() };
        let track = Track::new((60, 150), (340, 150));
        let mut result = track;
        let mut messages = Vec::new();
        streak_photometry(&frame, &track, &mut result, 3.0, &mut messages);
        assert!(result.mag < 99.9, "{messages:?} {result:?}");
        assert!(result.mag_is_absolute);
        assert!(result.mag_err > 0.0 && result.mag_err < 9.999, "{result:?}");
        assert!(messages.iter().any(|m| m.starts_with("streak mag")), "{messages:?}");
    }

    /// The trails are written next to the frame, with the extension of the reference.
    #[test]
    fn the_csv_is_named_after_the_frame() {
        let mut e = engine();
        e.image_path = Some(std::path::PathBuf::from("/tmp/m31.fit"));
        assert_eq!(streak_csv_path(&e).to_string_lossy(), "/tmp/m31.streaks");
    }
}
