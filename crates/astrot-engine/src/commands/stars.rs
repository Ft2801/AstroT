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
use astrot_core::{Error, Image, Rect, Result};
use astrot_register::{FinderParams, Layer, PhotConfig, Photometry, Profile, PsfError, PsfStar};
use astrot_stats::imstats::{Depth, STATS_BASIC};
use astrot_stats::robust::round_to_int;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::cfa::{self, Samples};
use super::sequence::load_sequence;
use super::settings::{pref_bool, pref_value};
use super::statistics::image_statistics;
use super::{de, engine_to_tstar, no_args, ser};
use crate::registry::{CommandSpec, Origin};
use crate::words;
use crate::{Engine, Outcome, PhotometrySet, Selection};
use astrot_seq::Sequence;

// ------------------------------------------------------------------------- findstar

#[derive(Debug, Serialize, Deserialize)]
struct FindstarParams {
    #[serde(default)]
    out: Option<String>,
    #[serde(default)]
    layer: Option<usize>,
    #[serde(default)]
    maxstars: usize,
}

/// `g_ascii_strtoull(s, &end, 10)` into an int: `None` when no digit is read.
fn strtoull_prefix(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    Some(digits.parse::<i64>().unwrap_or(i64::MAX))
}

/// `measure_image_FWHM(fit, channel)`: the stars of the layer through `peaker` (two hundred
/// at most) and the 15 % trimmed mean of their FWHM, zero when none is found.
pub(super) fn measure_image_fwhm(e: &Engine, img: &Image, layer: usize) -> Result<f32> {
    Ok(measure_image_fwhm_stars(e, img, layer)?.0)
}

/// `measure_image_FWHM(fit, channel, &nb_stars)`: the same trimmed mean, with the number of stars
/// it was computed from.
pub(super) fn measure_image_fwhm_stars(e: &Engine, img: &Image, layer: usize) -> Result<(f32, usize)> {
    let layer = layer.min(img.channels().saturating_sub(1));
    let (data, ushort) = layer_samples(img, layer);
    let (st, _) = image_statistics(img, layer as i32, None, STATS_BASIC)?;
    let Some(st) = st else {
        return Ok((0.0, 0));
    };
    let lay = Layer {
        data: &data,
        width: img.width(),
        height: img.height(),
        mono: img.channels() == 1,
        ushort,
        byte: cfa::plan_depth(img) == Depth::Byte,
        median: st.median,
        bgnoise: st.bgnoise,
        max: st.max,
        norm_value: st.norm_value,
    };
    let res = astrot_register::find_stars(&lay, layer, &e.starfinder, Some(200));
    if res.stars.is_empty() {
        return Ok((0.0, 0));
    }
    let mut fwhms: Vec<f32> = crate::parx::map_collect(&res.stars[..], |s| s.fwhmx as f32);
    let nb_stars = fwhms.len();
    crate::parx::sort_stable(&mut fwhms[..], |a, b| a.total_cmp(b));
    Ok((astrot_stats::robust::trmean_from_sorted_data_f32(0.15, &fwhms), nb_stars))
}

fn parse_findstar(args: &[String]) -> Result<Value> {
    let mut p = FindstarParams { out: None, layer: None, maxstars: 0 };
    for a in args {
        if let Some(v) = a.strip_prefix("-out=") {
            if v.is_empty() {
                return Err(Error::param("-out", format!("Missing argument to {a}, aborting.")));
            }
            p.out = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-layer=") {
            match strtoull_prefix(v) {
                Some(l) if (0..=2).contains(&l) => p.layer = Some(l as usize),
                _ => return Err(Error::param("-layer", format!("Unknown layer number {v}, must be between 0 and 2"))),
            }
        } else if let Some(v) = a.strip_prefix("-maxstars=") {
            if v.is_empty() {
                return Err(Error::param("-maxstars", format!("Missing argument to {a}, aborting.")));
            }
            let n = strtoull_prefix(v).filter(|n| (100..=2000).contains(n)).ok_or_else(|| {
                Error::param("-maxstars", format!("Max number of stars {v} not allowed. Should be between 100 and 2000."))
            })?;
            p.maxstars = n as usize;
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&p)
}

/// `fit_is_cfa`: a mono image whose Bayer pattern starts with R, G or B.
pub(crate) fn is_cfa(img: &Image) -> bool {
    is_cfa_header(&img.meta, img.channels())
}

/// [`is_cfa`] from the header of a frame.
pub(crate) fn is_cfa_header(meta: &astrot_core::Metadata, channels: usize) -> bool {
    channels == 1 && meta.get_str("BAYERPAT").is_some_and(|b| matches!(b.trim_start().chars().next(), Some('R' | 'G' | 'B')))
}

/// `interpolate_nongreen` on the engine samples (memory order): every non-green pixel but the last
/// row and column gets the weighted mean of its green neighbours, with the engine's weights (1 for
/// the right and lower neighbours, `0.70710678f` for the others); WORD data is rounded with
/// `roundf_to_WORD`.
pub(crate) fn interpolate_nongreen(v: &mut [f32], w: usize, h: usize, pattern: [u8; 4], ushort: bool) {
    if w < 2 || h < 2 {
        return;
    }
    let fc = |row: i64, col: i64| pattern[(((row & 1) << 1) | (col & 1)) as usize];
    // The engine `RECIPSQRT2` (0.70710678f) rounds to the same float as FRAC_1_SQRT_2.
    let recipsqrt2 = std::f32::consts::FRAC_1_SQRT_2;
    let src = v.to_vec();
    crate::parx::chunks_mut_enum(&mut v[..(h - 1) * w], w, |row_u, drow| {
        let row = row_u as i64;
        for col_u in 0..w - 1 {
            let col = col_u as i64;
            if fc(row, col) == 1 {
                continue;
            }
            let mut interp = 0.0f32;
            let mut weight = 0.0f32;
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let (nx, ny) = (col + dx, row + dy);
                    if fc(ny, nx) == 1 && nx >= 0 && nx < w as i64 && ny >= 0 && ny < h as i64 {
                        let distance = (dx + dy) as f32;
                        let wc = if distance == 1.0 { 1.0 } else { recipsqrt2 };
                        interp += wc * src[ny as usize * w + nx as usize];
                        weight += wc;
                    }
                }
            }
            let q = interp / weight;
            drow[col_u] = if ushort { f32::from(astrot_stats::robust::roundf_to_word(q)) } else { q };
        }
    });
}

/// The detection layer as the engine holds it, as floats (WORD values unchanged).
pub(crate) fn layer_samples(img: &Image, layer: usize) -> (Vec<f32>, bool) {
    match cfa::plan_plane(img, layer) {
        Samples::Words(v) => (crate::parx::map_collect(&v[..], |&x| f32::from(x)), true),
        Samples::Floats(v) => (v, false),
    }
}

/// Image from the engine samples of one layer (for the CFA interpolation copy).
pub(crate) fn image_from_layer(img: &Image, data: &[f32], ushort: bool) -> Result<Image> {
    let (w, h) = (img.width(), img.height());
    let mut meta = img.meta.clone();
    meta.display_top_down = false;
    let values: Vec<f32> = if ushort {
        meta.plan_float = false;
        let k = if cfa::plan_depth(img) == Depth::Byte { 255.0 } else { 65535.0 };

        crate::parx::map_collect(data, |&x| x / k)
    } else {
        meta.plan_float = true;
        data.to_vec()
    };
    meta.remove("BAYERPAT");
    let mut out = Image::from_planar(w, h, 1, values)?;
    out.meta = meta;
    Ok(out)
}

/// `peaker(image, layer, &com.pref.starfinder_conf, &n, NULL, FALSE, FALSE, 0, profile,
/// threads)` on a debayered or mono image, as the internal callers of the engine run it (the `unpurple`
/// star mask, `synthstar`). Returns the stars and the log lines the engine prints.
pub(crate) fn peaker_stars(e: &Engine, img: &Image, layer: usize) -> Result<(Vec<astrot_register::PsfStar>, Vec<String>)> {
    let finder = e.starfinder;
    peaker_stars_with(img, layer, &finder)
}

/// [`peaker_stars`] with an explicit star-finder parameter set: the reference stats
/// panel calls the detection with `StarFinderParams` defaults (radius 3,
/// maxRoundness 1.5), not with the user preferences of `setfindstar`.
pub(crate) fn peaker_stars_with(img: &Image, layer: usize, finder: &FinderParams) -> Result<(Vec<astrot_register::PsfStar>, Vec<String>)> {
    let layer = layer.min(img.channels().saturating_sub(1));
    let mut messages = vec![format!("Findstar: processing for channel {layer}...")];
    let (data, ushort) = layer_samples(img, layer);
    let (st, _) = image_statistics(img, layer as i32, None, STATS_BASIC)?;
    let Some(st) = st else {
        messages.push("Error: statistics computation failed.".into());
        return Ok((Vec::new(), messages));
    };
    let lay = Layer {
        data: &data,
        width: img.width(),
        height: img.height(),
        mono: img.channels() == 1,
        ushort,
        byte: cfa::plan_depth(img) == Depth::Byte,
        median: st.median,
        bgnoise: st.bgnoise,
        max: st.max,
        norm_value: st.norm_value,
    };
    let res = astrot_register::find_stars(&lay, layer, finder, None);
    if res.many_failures {
        messages.push("More than half of PSF fits have failed - try increasing the convergence criterion".into());
    }
    Ok((res.stars, messages))
}

/// The stars of the engine's `findstar` (the `peaker` of [`peaker_stars_with`]) in the form the tools
/// that draw masks, halos or spikes read: the centre in the rows of the planes, the half width at
/// half maximum, the amplitude above the background, and the colour of the pixel at the centre.
/// `layer` is the channel searched (`None`: green on a colour frame, the frame itself in mono).
pub(crate) fn findstar_hq(img: &Image, layer: Option<usize>, finder: &FinderParams) -> Vec<astrot_ops::HqStar> {
    let (w, c) = (img.width(), img.channels());
    let planes: Vec<&[f32]> = img.planes().collect();
    findstar_fits(img, layer, finder)
        .iter()
        .map(|(x, y, s)| {
            let (px, py) = ((x.round().max(0.0) as usize).min(w - 1), (y.round().max(0.0) as usize).min(img.height() - 1));
            let at = |ch: usize| planes[ch.min(c - 1)][py * w + px];
            astrot_ops::HqStar {
                x: *x,
                y: *y,
                brightness: s.a as f32,
                radius: ((s.fwhmx + s.fwhmy) / 4.0) as f32,
                r: at(0),
                g: at(1),
                b: at(2),
            }
        })
        .collect()
}

/// The stars of the engine's `findstar` on `layer` of `img` (`None`: green on a colour frame) with
/// their fitted profile, each with its centre in the rows of the planes (from the top, from the
/// pixel centre).
pub(crate) fn findstar_fits(img: &Image, layer: Option<usize>, finder: &FinderParams) -> Vec<(f32, f32, astrot_register::PsfStar)> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if w == 0 || h == 0 || c == 0 {
        return Vec::new();
    }
    let layer = layer.unwrap_or(if c >= 3 { 1 } else { 0 }).min(c - 1);
    let (data, ushort) = layer_samples(img, layer);
    let Ok((Some(st), _)) = image_statistics(img, layer as i32, None, STATS_BASIC) else {
        return Vec::new();
    };
    let lay = Layer {
        data: &data,
        width: w,
        height: h,
        mono: c == 1,
        ushort,
        byte: cfa::plan_depth(img) == Depth::Byte,
        median: st.median,
        bgnoise: st.bgnoise,
        max: st.max,
        norm_value: st.norm_value,
    };
    astrot_register::find_stars(&lay, layer, finder, None)
        .stars
        .into_iter()
        .map(|s| {
            // findstar gives the FITS position (pixel centres at +0.5, rows from the bottom of
            // the frame); the planes count from the top, from the pixel centre.
            ((s.xpos - 0.5) as f32, (h as f64 - s.ypos - 0.5) as f32, s)
        })
        .collect()
}

/// Stars of one sequence frame as the engine's `findstar_worker` returns them for registration, with
/// the log lines it prints and the statistics it caches in the sequence.
pub(crate) struct FrameStars {
    pub stars: Vec<astrot_register::PsfStar>,
    pub messages: Vec<String>,
    pub stats: Option<astrot_stats::imstats::ImStats>,
}

/// `fwhm_to_arcsec_if_needed` with the engine's keyword model (primary key then alternates).
fn fwhm_arcsec_all(img: &Image, stars: &mut [astrot_register::PsfStar]) {
    let first = |keys: &[&str]| keys.iter().find_map(|k| img.meta.get_f64(k));
    let focal = first(&["FOCALLEN", "FOCAL"]).unwrap_or(-999.0);
    let psx = first(&["XPIXSZ", "XPIXELSZ", "PIXSIZE1", "PIXSIZEX", "XPIXSIZE"]).unwrap_or(-999.0);
    let psy = first(&["YPIXSZ", "YPIXELSZ", "PIXSIZE2", "PIXSIZEY", "YPIXSIZE"]).unwrap_or(-999.0);
    let binning = |keys: &[&str]| match keys.iter().find_map(|k| img.meta.get_f64(k)) {
        Some(b) if b <= 0.0 => 1u32,
        Some(b) => b as u32,
        None => i32::MAX as u32,
    };
    let bx = binning(&["XBINNING", "BINX"]);
    let by = binning(&["YBINNING", "BINY"]);
    crate::parx::each_mut(&mut (stars)[..], |s| {
        astrot_register::starfinder::fwhm_to_arcsec(s, focal, psx, psy, bx, by);
    });
}

/// `findstar_worker` on frame `img` (already in the type the worker reads), layer `layer`,
/// limited to `max_stars` fitted stars, writing the `.lst` star list to `starfile`.
pub(crate) fn detect_frame(
    e: &Engine,
    img: &Image,
    layer: usize,
    max_stars: usize,
    starfile: Option<&std::path::Path>,
) -> Result<FrameStars> {
    detect_frame_sigma(e, img, layer, max_stars, starfile, None)
}

/// The way a frame reaches the sky: the solution of a reference frame and, for a frame that is
/// not plate solved itself, the homography that carries its stars onto that reference.
pub(crate) struct Equatorial {
    pub wcs: astrot_core::wcs::Wcs,
    /// `(H of the frame, H of the reference)`, for the frames without a solution of their own.
    pub transform: Option<([f64; 9], [f64; 9])>,
    /// Height of the frame being measured, which the display to FITS conversion flips the rows with.
    pub height: usize,
}

/// The display to FITS conversion then `pix2wcs2`: the row flips to the FITS order and the detector grid,
/// whose first pixel corner is the origin, sits half a pixel before the pixel coordinate wcslib
/// asks for.
pub(crate) fn sky_position(wcs: &astrot_core::wcs::Wcs, x: f64, y: f64, height: usize) -> Option<(f64, f64)> {
    let fx = x;
    let fy = height as f64 - y;
    let [ra, dec] = wcs.pixel_to_world([fx + 0.5, fy + 0.5])?;
    Some((ra, dec))
}

/// The sky position of one star of a frame described by `eq`; nothing when the homography route
/// has no reference to land on.
fn equatorial_of(eq: &Equatorial, x: f64, y: f64) -> Option<(f64, f64)> {
    let (mut x, mut y) = (x, y);
    if let Some((h_img, h_ref)) = &eq.transform {
        // `cvTransfPoint(x, y, H of the frame, H of the reference)`: H_ref^-1 * H_frame * p.
        super::seqreg::transf_point(&mut x, &mut y, h_img, h_ref, 1.0);
    }
    sky_position(&eq.wcs, x, y, eq.height)
}

/// The same detection with the detection threshold of a dialog: `sigma` replaces the one of the
/// session's star finder (`setfindstar -sigma=`), which is `threshold = sigma * 5 * noise`.
pub(crate) fn detect_frame_sigma(
    e: &Engine,
    img: &Image,
    layer: usize,
    max_stars: usize,
    starfile: Option<&std::path::Path>,
    sigma: Option<f64>,
) -> Result<FrameStars> {
    detect_frame_equatorial(e, img, layer, max_stars, starfile, sigma, None)
}

/// The detection with the sky positions of the stars filled in from `eq` when a star list is
/// written: the frame's own solution first, the homography route of the sequence second, and the
/// reference's invalid marker when neither exists (`9.99E9`).
pub(crate) fn detect_frame_equatorial(
    e: &Engine,
    img: &Image,
    layer: usize,
    max_stars: usize,
    starfile: Option<&std::path::Path>,
    sigma: Option<f64>,
    eq: Option<&Equatorial>,
) -> Result<FrameStars> {
    detect_frame_cached(e, img, layer, max_stars, starfile, sigma, eq, None)
}

/// The statistics a sequence already holds for a frame (`seq->stats`, read back from the `M`
/// lines of the `.seq`) and the factor `compute_threshold` turns them into
/// the units of the frame with (`normvalue`: 1 for a float sequence, `1 / 65535` for the float
/// frame of a 16-bit one).
#[derive(Debug, Clone, Copy)]
pub(crate) struct CachedStats {
    pub stats: astrot_stats::imstats::ImStats,
    pub norm_value: f64,
}

/// The samples the stars of a layer are searched on, whether they are words, and, for a CFA frame
/// whose green has been interpolated, the image made of them.
fn detection_samples(img: &Image, layer: usize) -> Result<(Vec<f32>, bool, Option<Image>)> {
    let (mut data, ushort) = layer_samples(img, layer);
    let Some(bayer) = is_cfa(img).then(|| cfa::validated_bayer(img)).flatten() else { return Ok((data, ushort, None)) };
    interpolate_nongreen(&mut data, img.width(), img.height(), bayer.compiled(), ushort);
    let green = image_from_layer(img, &data, ushort)?;
    Ok((data, ushort, Some(green)))
}

/// The statistics a star detection on `layer` measures.
pub(crate) fn detection_statistics(img: &Image, layer: usize) -> Result<Option<astrot_stats::imstats::ImStats>> {
    Ok(match detection_samples(img, layer)?.2 {
        Some(green) => image_statistics(&green, 0, None, STATS_BASIC)?.0,
        None => image_statistics(img, layer as i32, None, STATS_BASIC)?.0,
    })
}

/// The detection of a sequence frame: `statistics(seq, index, ...)` takes the cached fields as
/// they are and computes only the missing ones, so the threshold and the background guess of
/// the fits come from the values a `.seq` kept of an earlier run.
#[allow(clippy::too_many_arguments)]
pub(crate) fn detect_frame_cached(
    e: &Engine,
    img: &Image,
    layer: usize,
    max_stars: usize,
    starfile: Option<&std::path::Path>,
    sigma: Option<f64>,
    eq: Option<&Equatorial>,
    cached: Option<CachedStats>,
) -> Result<FrameStars> {
    let mut messages = Vec::new();
    let depth = cfa::plan_depth(img);
    let (data, ushort, work_img) = detection_samples(img, layer)?;
    if work_img.is_some() {
        messages.push("Undebayered CFA image. Detection is done on green pixels only, using interpolation".into());
    }
    let stat_img = work_img.as_ref().unwrap_or(img);
    let stat_layer = if work_img.is_some() { 0 } else { layer };
    messages.push(format!("Findstar: processing for channel {layer}..."));
    use astrot_stats::robust::NULL_STATS;
    let have = |v: f64| v != NULL_STATS;
    // the fields compute_threshold reads: all cached, or the missing ones computed
    let full = cached.filter(|c| [c.stats.median, c.stats.bgnoise, c.stats.max, c.stats.norm_value].into_iter().all(have));
    let (st, from_cache) = if let Some(c) = full {
        (c.stats, Some(c.norm_value))
    } else {
        let (st, _) = image_statistics(stat_img, stat_layer as i32, None, STATS_BASIC)?;
        let Some(mut st) = st else {
            messages.push("Error: statistics computation failed.".into());
            return Ok(FrameStars { stars: Vec::new(), messages, stats: None });
        };
        let mut nv = None;
        if let Some(c) = cached {
            // the computed fields in the units of the sequence, the cached ones kept
            let back = 1.0 / c.norm_value;
            let k = |v: f64| if have(v) { v * back } else { v };
            st = astrot_stats::imstats::ImStats {
                median: if have(c.stats.median) { c.stats.median } else { k(st.median) },
                bgnoise: if have(c.stats.bgnoise) { c.stats.bgnoise } else { k(st.bgnoise) },
                max: if have(c.stats.max) { c.stats.max } else { k(st.max) },
                min: if have(c.stats.min) { c.stats.min } else { k(st.min) },
                mean: if have(c.stats.mean) { c.stats.mean } else { k(st.mean) },
                sigma: if have(c.stats.sigma) { c.stats.sigma } else { k(st.sigma) },
                norm_value: if have(c.stats.norm_value) { c.stats.norm_value } else { st.norm_value * back },
                ..if c.stats.total < 0 { st } else { c.stats }
            };
            nv = Some(c.norm_value);
        }
        (st, nv)
    };
    // compute_threshold: `stat->x * normvalue`
    let f = from_cache.unwrap_or(1.0);
    let lay = Layer {
        data: &data,
        width: img.width(),
        height: img.height(),
        mono: img.channels() == 1,
        ushort,
        byte: depth == Depth::Byte,
        median: if from_cache.is_some() { st.median * f } else { st.median },
        bgnoise: if from_cache.is_some() { st.bgnoise * f } else { st.bgnoise },
        max: if from_cache.is_some() { st.max * f } else { st.max },
        norm_value: if from_cache.is_some() { st.norm_value * f } else { st.norm_value },
    };
    let mut sf = e.starfinder;
    if let Some(sigma) = sigma.filter(|s| s.is_finite() && *s > 0.0) {
        sf.sigma = sigma;
    }
    let res = astrot_register::find_stars(&lay, layer, &sf, (max_stars > 0).then_some(max_stars));
    if res.many_failures {
        messages.push("More than half of PSF fits have failed - try increasing the convergence criterion".into());
    }
    let mut stars = res.stars;
    if stars.is_empty() {
        return Ok(FrameStars { stars, messages, stats: Some(st) });
    }
    let fwhm = stars.iter().map(|s| s.fwhmx).sum::<f64>() / stars.len() as f64;
    fwhm_arcsec_all(img, &mut stars);
    if starfile.is_some() {
        let own = astrot_core::wcs::Wcs::from_meta(&img.meta);
        let place = |x: f64, y: f64| match eq {
            Some(q) => equatorial_of(q, x, y),
            None => own.as_ref().and_then(|w| sky_position(w, x, y, img.height())),
        };
        crate::parx::each_mut(&mut (stars)[..], |s| match place(s.xpos, s.ypos) {
            Some((ra, dec)) => {
                s.ra = ra;
                s.dec = dec;
            }
            None => {
                s.ra = 9.99e9;
                s.dec = 9.99e9;
            }
        });
    }
    let prof = if sf.profile == Profile::Gaussian { "Gaussian" } else { "Moffat" };
    messages.push(format!("Found {} {prof} profile stars in image, channel #{layer} (FWHM {fwhm:.6})", stars.len()));
    if let Some(dest) = starfile {
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir).map_err(|err| Error::io(dir, err))?;
        }
        let text = astrot_register::star_list_text(&stars, &sf, max_stars, layer, e.photometry.offset, true);
        astrot_core::textfile::write(dest, &text).map_err(|err| Error::io(dest, err))?;
    }
    Ok(FrameStars { stars, messages, stats: Some(st) })
}

/// `check_star_list`: the stars of a cached `.lst` file written with the same detection
/// parameters (the same `max_stars`, same layer), parsed from the printed values; `None` when the file cannot be used.
pub(crate) fn read_star_list(
    path: &std::path::Path,
    sf: &FinderParams,
    max_stars: usize,
    layer: usize,
) -> Option<Vec<astrot_register::PsfStar>> {
    let text = astrot_core::textfile::read(path).ok()?;
    let mut params_ok = false;
    let mut nb_stars: i64 = -1;
    let mut stars = Vec::new();
    let num = |t: Option<&str>| t.and_then(|v| v.parse::<f64>().ok());
    for raw in text.split_inclusive('\n') {
        let line = raw.trim_end_matches('\n');
        if !line.starts_with('#') && !params_ok {
            return None;
        }
        if let Some(rest) = line.strip_prefix("# ")
            && let Some(n) = rest.split_whitespace().next().and_then(|t| t.parse::<i64>().ok())
            && rest.split_whitespace().nth(1) == Some("stars")
            && rest.split_whitespace().nth(2) == Some("found")
        {
            nb_stars = n;
        }
        if let Some(rest) = line.strip_prefix("# sigma=") {
            let full = format!("sigma={rest}");
            let mut vals: Vec<(String, String)> = Vec::new();
            for tok in full.split_whitespace() {
                let (k, v) = tok.split_once('=')?;
                vals.push((k.to_string(), v.to_string()));
            }
            let want = ["sigma", "roundness", "radius", "relax", "profile", "minbeta", "max_stars", "layer", "minA", "maxA", "maxR"];
            let mut got = [0f64; 11];
            let mut parsed = 0;
            for (i, w) in want.iter().enumerate() {
                match vals.get(i) {
                    Some((k, v)) if k == w => match v.parse::<f64>() {
                        Ok(x) => {
                            got[i] = x;
                            parsed += 1;
                        }
                        Err(_) => break,
                    },
                    _ => break,
                }
            }
            if parsed < 8 {
                return None;
            }
            let profile = if sf.profile == Profile::Gaussian { 0.0 } else { 1.0 };
            params_ok = got[0] == sf.sigma
                && got[1] == sf.roundness
                && got[2] == f64::from(sf.radius)
                && got[3] == f64::from(i32::from(sf.relax_checks))
                && got[4] == profile
                && got[5] == sf.min_beta
                && got[6] == max_stars as f64
                && got[7] == layer as f64
                && got[8] == sf.min_a
                && got[9] == sf.max_a
                && got[10] == sf.max_r;
            if !params_ok {
                return None;
            }
        }
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if stars.len() as i64 >= nb_stars {
            return None;
        }
        let t: Vec<&str> = line.split_whitespace().collect();
        if t.len() < 16 {
            return None;
        }
        let f = |i: usize| num(t.get(i).copied());
        let star = astrot_register::PsfStar {
            profile: if t[15] == "Moffat" { Profile::Moffat } else { Profile::Gaussian },
            b: f(2)?,
            a: f(3)?,
            x0: 0.0,
            y0: 0.0,
            beta: f(4)?,
            sx: 0.0,
            sy: 0.0,
            fwhmx: f(7)?,
            fwhmy: f(8)?,
            angle: f(11)?,
            mag: f(13)?,
            rmse: f(12)?,
            xpos: f(5)?,
            ypos: f(6)?,
            layer: t[1].parse().ok()?,
            sat: 0.0,
            r: 0,
            has_saturated: t[14].parse::<i64>().ok()? != 0,
            fwhmx_arcsec: f(9)?,
            fwhmy_arcsec: f(10)?,
            ra: 0.0,
            dec: 0.0,
        };
        stars.push(star);
    }
    Some(stars)
}

fn exec_findstar(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: FindstarParams = de(v)?;
    let img = e.image()?;
    let mut messages = Vec::new();
    let mut layer = if img.channels() > 1 { 1 } else { 0 };
    if let Some(l) = p.layer {
        if img.channels() == 1 {
            messages.push("This sequence is mono, ignoring layer number.".into());
        } else {
            layer = l;
        }
    }
    let (mut data, ushort) = layer_samples(img, layer);
    let depth = cfa::plan_depth(img);
    let mut work_img: Option<Image> = None;
    if is_cfa(img)
        && let Some(b) = cfa::validated_bayer(img)
    {
        interpolate_nongreen(&mut data, img.width(), img.height(), b.compiled(), ushort);
        work_img = Some(image_from_layer(img, &data, ushort)?);
        messages.push("Undebayered CFA image. Detection is done on green pixels only, using interpolation".into());
    }
    let stat_img = work_img.as_ref().unwrap_or(img);
    let stat_layer = if work_img.is_some() { 0 } else { layer };
    messages.push(format!("Findstar: processing for channel {layer}..."));
    let (st, _) = image_statistics(stat_img, stat_layer as i32, None, STATS_BASIC)?;
    let Some(st) = st else {
        messages.push("Error: statistics computation failed.".into());
        return Ok(Outcome { messages, data: None });
    };
    let lay = Layer {
        data: &data,
        width: img.width(),
        height: img.height(),
        mono: img.channels() == 1,
        ushort,
        byte: depth == Depth::Byte,
        median: st.median,
        bgnoise: st.bgnoise,
        max: st.max,
        norm_value: st.norm_value,
    };
    let sf = e.starfinder;
    let res = astrot_register::find_stars(&lay, layer, &sf, (p.maxstars > 0).then_some(p.maxstars));
    if res.many_failures {
        messages.push("More than half of PSF fits have failed - try increasing the convergence criterion".into());
    }
    let mut stars = res.stars;
    // The engine keeps the list in `com.stars`, where `rl`, `sb` and `wiener` look for it; the widths
    // are kept in pixels, as `calculate_parameters` reads them, before the arcsecond conversion
    // the output is written with.
    let session_stars = stars.clone();
    if stars.is_empty() {
        return Ok(Outcome { messages, data: Some(json!({ "stars": 0, "candidates": res.candidates })) });
    }
    // The engine keyword model: primary key then its alternates; absent -> DEFAULT_*_VALUE.
    let first = |keys: &[&str]| keys.iter().find_map(|k| img.meta.get_f64(k));
    let focal = first(&["FOCALLEN", "FOCAL"]).unwrap_or(-999.0);
    let psx = first(&["XPIXSZ", "XPIXELSZ", "PIXSIZE1", "PIXSIZEX", "XPIXSIZE"]).unwrap_or(-999.0);
    let psy = first(&["YPIXSZ", "YPIXELSZ", "PIXSIZE2", "PIXSIZEY", "YPIXSIZE"]).unwrap_or(-999.0);
    let binning = |keys: &[&str]| match keys.iter().find_map(|k| img.meta.get_f64(k)) {
        Some(b) if b <= 0.0 => 1u32,
        Some(b) => b as u32,
        None => i32::MAX as u32,
    };
    let bx = binning(&["XBINNING", "BINX"]);
    let by = binning(&["YBINNING", "BINY"]);
    let mut sum = 0.0f64;
    for s in &mut stars {
        sum += s.fwhmx;
        astrot_register::starfinder::fwhm_to_arcsec(s, focal, psx, psy, bx, by);
        if p.out.is_some() {
            // With a solution of its own the list carries the sky position, otherwise the
            // invalid marker of the reference (`pix2wcs` is not called at all).
            match astrot_core::wcs::Wcs::from_meta(&img.meta).and_then(|w| sky_position(&w, s.xpos, s.ypos, img.height())) {
                Some((ra, dec)) => {
                    s.ra = ra;
                    s.dec = dec;
                }
                None => {
                    s.ra = 9.99e9;
                    s.dec = 9.99e9;
                }
            }
        }
    }
    let fwhm = sum / stars.len() as f64;
    let prof = if sf.profile == Profile::Gaussian { "Gaussian" } else { "Moffat" };
    messages.push(format!("Found {} {prof} profile stars in image, channel #{layer} (FWHM {fwhm:.6})", stars.len()));
    if let Some(out) = &p.out {
        let dest = e.resolve(out);
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir).map_err(|err| Error::io(dir, err))?;
        }
        let text = astrot_register::star_list_text(&stars, &sf, p.maxstars, layer, e.photometry.offset, false);
        astrot_core::textfile::write(&dest, &text).map_err(|err| Error::io(&dest, err))?;
    }
    let list: Vec<Value> = stars
        .iter()
        .take(2000)
        .map(|s| json!({"x": s.xpos, "y": s.ypos, "fwhmx": s.fwhmx, "fwhmy": s.fwhmy, "a": s.a, "b": s.b, "mag": s.mag, "angle": s.angle, "has_saturated": s.has_saturated}))
        .collect();
    e.stars = session_stars;
    Ok(Outcome { messages, data: Some(json!({ "stars": stars.len(), "candidates": res.candidates, "fwhm": fwhm, "list": list })) })
}

// ----------------------------------------------------------------------- star_analysis

#[derive(Debug, Serialize, Deserialize)]
struct StarAnalysisParams {
    /// `channel < 0`: the green layer of a colour image, the only one of a monochrome image.
    #[serde(default = "minus_one")]
    channel: i32,
    #[serde(default)]
    list: bool,
}

const fn minus_one() -> i32 {
    -1
}

/// `StarAnalysis`: `[-channel=] [-list]`. The process takes a `threshold` parameter that
/// `detectStarsHQ` never reads, so it is not offered here.
fn parse_star_analysis(args: &[String]) -> Result<Value> {
    let channel = match words::opt(args, "channel") {
        Some(v) => words::num(v, "channel")?.round() as i32,
        None => -1,
    };
    ser(&StarAnalysisParams { channel, list: words::flag(args, "list") })
}

/// The image is left alone: the analysis reports the stars and, with `-list`, every one of them.
fn exec_star_analysis(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: StarAnalysisParams = de(v)?;
    let img = e.image()?;
    let c = img.channels();
    let target = if p.channel < 0 { if c >= 3 { 1 } else { 0 } } else { (p.channel as usize).min(c - 1) };
    // The stars of the engine's findstar on the chosen channel.
    let stars = findstar_hq(img, (p.channel >= 0).then_some(target), &e.starfinder);
    let mut messages = vec![format!("Star Analysis: {} stars detected on channel #{}", stars.len(), target)];
    if p.list {
        for (i, s) in stars.iter().enumerate() {
            // The shortest text that reads back to the same float, so the list can be checked
            // against the upstream one number by number.
            messages.push(format!(
                "star {}: x={} y={} brightness={} radius={} rgb={},{},{}",
                i + 1,
                s.x,
                s.y,
                s.brightness,
                s.radius,
                s.r,
                s.g,
                s.b
            ));
        }
    }
    let list: Vec<Value> = stars
        .iter()
        .map(|s| json!({"x": s.x, "y": s.y, "brightness": s.brightness, "radius": s.radius, "r": s.r, "g": s.g, "b": s.b}))
        .collect();
    Ok(Outcome { messages, data: Some(json!({ "stars": stars.len(), "channel": target, "list": list })) })
}

// ---------------------------------------------------------------------------- star_stats

#[derive(Debug, Serialize, Deserialize)]
struct StarStatsParams {
    /// Detection threshold in units of the background `1.4826 MAD`.
    #[serde(default = "five")]
    sigma: f64,
    /// Smallest connected region that counts as a star.
    #[serde(default = "five")]
    minarea: f64,
}

const fn five() -> f64 {
    5.0
}

/// `StarAnalysisDialog`: `[-sigma=] [-minarea=]`.
fn parse_star_stats(args: &[String]) -> Result<Value> {
    let num = |name: &str, default: f64| -> Result<f64> {
        match words::opt(args, name) {
            Some(v) => Ok(words::num(v, name)?),
            None => Ok(default),
        }
    };
    let sigma = num("sigma", 5.0)?;
    if !(0.5..=100.0).contains(&sigma) {
        return Err(Error::param("sigma", "the threshold is between 0.5 and 100 sigma"));
    }
    ser(&StarStatsParams { sigma, minarea: num("minarea", 5.0)?.max(1.0) })
}

/// The stars of the luminance of the image (`0.2126 R + 0.7152 G + 0.0722 B`, the plane of a
/// monochrome one) by connected regions, with the flux, the half flux radius, the axes and the
/// orientation of each; the image is left alone.
fn exec_star_stats(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: StarStatsParams = de(v)?;
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let mono: Vec<f32> = if img.channels() >= 3 {
        match (img.plane(0), img.plane(1), img.plane(2)) {
            (Some(r), Some(g), Some(b)) => crate::parx::collect_range(r.len(), |i| 0.2126 * r[i] + 0.7152 * g[i] + 0.0722 * b[i]),
            _ => Vec::new(),
        }
    } else {
        img.plane(0).map(<[f32]>::to_vec).unwrap_or_default()
    };
    let stars = astrot_ops::extract_stars(&mono, w, h, p.sigma as f32, p.minarea as usize);
    let mut hfr: Vec<f32> = crate::parx::map_collect(&stars[..], |s| s.hfr);
    crate::parx::sort_total(&mut hfr[..]);
    let median_hfr = hfr.get(hfr.len() / 2).copied().unwrap_or(0.0);
    let mut message = format!("Star Analysis: Found {} stars", stars.len());
    if !stars.is_empty() {
        message.push_str(&format!(" (Median HFR: {median_hfr:.2} px)"));
    }
    let list: Vec<Value> = stars
        .iter()
        .map(|s| {
            json!({"x": s.x, "y": s.y, "flux": s.flux, "peak": s.peak, "a": s.a, "b": s.b, "theta": s.theta, "hfr": s.hfr, "eccentricity": s.eccentricity()})
        })
        .collect();
    Ok(Outcome { messages: vec![message], data: Some(json!({ "stars": stars.len(), "median_hfr": median_hfr, "list": list })) })
}

// ------------------------------------------------------------------ aberration_inspector

#[derive(Debug, Serialize, Deserialize)]
struct AberrationParams {
    #[serde(default = "three")]
    grid: f64,
    #[serde(default)]
    crop: f64,
}

const fn three() -> f64 {
    3.0
}

/// `AberrationInspector`: `[-grid=] [-crop=]`, the grid of square regions the inspector
/// measures (corners, edges and centre): one line per region with its stars and their mean FWHM.
fn parse_aberration(args: &[String]) -> Result<Value> {
    let num = |name: &str, default: f64| -> Result<f64> {
        match words::opt(args, name) {
            Some(v) => Ok(words::num(v, name)?),
            None => Ok(default),
        }
    };
    ser(&AberrationParams { grid: num("grid", 3.0)?, crop: num("crop", 256.0)? })
}

fn exec_aberration(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: AberrationParams = de(v)?;
    let img = e.image()?;
    let (w, h) = (img.width(), img.height());
    let grid = (p.grid as i64).clamp(1, 5) as usize;
    // `std::clamp(m_cropSize, 32, min(w, h) / 2)`: the high bound wins when it is the lower one,
    // which happens on an image smaller than 64 pixels on its short side.
    let high = (w.min(h) / 2) as f64;
    let crop = (if p.crop < 32.0 {
        32.0
    } else if high < p.crop {
        high
    } else {
        p.crop
    }) as usize;
    let names = ["TL", "TC", "TR", "ML", "MC", "MR", "BL", "BC", "BR"];
    let mut messages = vec![format!("Aberration Inspector: {grid}x{grid} regions of {crop} px")];
    let mut regions = Vec::new();
    let channels = img.channels();
    let planes: Vec<&[f32]> = img.planes().collect();
    let top_down = img.meta.display_top_down;
    for gy in 0..grid {
        for gx in 0..grid {
            let (cx, cy) = (w * (2 * gx + 1) / (2 * grid), h * (2 * gy + 1) / (2 * grid));
            let (x0, y0) = (cx.saturating_sub(crop / 2), cy.saturating_sub(crop / 2));
            let (rw, rh) = (crop.min(w - x0), crop.min(h - y0));
            // `JSAberrationInspectorProcess::executeOn`: the region, in the rows of the frame as
            // it is shown (a FITS frame is held bottom up), its stars (`detectStarsHQ(-1)`) and
            // their mean FWHM (twice the radius)
            let mut region = vec![0.0_f32; rw * rh * channels];
            if rw > 0 && rh > 0 && channels > 0 {
                crate::parx::chunks_exact_mut_enum(&mut region, rw * channels, |y, dst_row| {
                    let row = if top_down { y0 + y } else { h - 1 - (y0 + y) };
                    for x in 0..rw {
                        for (c, plane) in planes.iter().enumerate() {
                            dst_row[x * channels + c] = plane[row * w + x0 + x];
                        }
                    }
                });
            }
            let stars = astrot_ops::stars::detect_stars_hq(&region, rw, rh, channels, -1);
            let total: f64 = stars.iter().map(|s| f64::from(s.radius) * 2.0).sum();
            let fwhm = if stars.is_empty() { 0.0 } else { total / stars.len() as f64 };
            let label = if grid == 3 { names[gy * 3 + gx].to_string() } else { format!("({gx},{gy})") };
            regions.push(json!({"region": label, "x": x0, "y": y0, "width": rw, "height": rh, "stars": stars.len(), "fwhm": fwhm}));
            messages.push(format!("Region {label}: Stars = {}, Avg FWHM = {fwhm:.2} px", stars.len()));
        }
    }
    Ok(Outcome { messages, data: Some(json!({ "regions": regions })) })
}

// ------------------------------------------------------------------------- setfindstar

#[derive(Debug, Default, Serialize, Deserialize)]
struct SetFindstar {
    /// The line as the caller wrote it; empty when the window filled the fields.
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    reset: bool,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    radius: Option<f64>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    sigma: Option<f64>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    minbeta: Option<f64>,
    #[serde(default)]
    profile: String,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    roundness: Option<f64>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    focal: Option<f64>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    pixelsize: Option<f64>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_string")]
    relax: Option<String>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    convergence: Option<f64>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    mina: Option<f64>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    maxa: Option<f64>,
    #[serde(default, deserialize_with = "crate::commands::de_opt_num")]
    maxr: Option<f64>,
}

impl SetFindstar {
    /// The line of the command as the fields of the window describe it.
    fn args(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.reset {
            out.push("reset".to_string());
        }
        if let Some(v) = self.radius {
            out.push(format!("-radius={}", v as i64));
        }
        if let Some(v) = self.sigma {
            out.push(format!("-sigma={v}"));
        }
        if let Some(v) = self.minbeta {
            out.push(format!("-minbeta={v}"));
        }
        if !self.profile.is_empty() {
            out.push(format!("-{}", self.profile.to_ascii_lowercase()));
        }
        if let Some(v) = self.roundness {
            out.push(format!("-roundness={v}"));
        }
        if let Some(v) = self.focal {
            out.push(format!("-focal={v}"));
        }
        if let Some(v) = self.pixelsize {
            out.push(format!("-pixelsize={v}"));
        }
        if let Some(v) = &self.relax {
            out.push(format!("-relax={v}"));
        }
        if let Some(v) = self.convergence {
            out.push(format!("-convergence={}", v as i64));
        }
        if let Some(v) = self.mina {
            out.push(format!("-minA={v}"));
        }
        if let Some(v) = self.maxa {
            out.push(format!("-maxA={v}"));
        }
        if let Some(v) = self.maxr {
            out.push(format!("-maxR={v}"));
        }
        out
    }
}

/// The parse of `setfindstar`: the words stay the surface of the line and the fields of the
/// window are read out of them. A line the window cannot read keeps its words alone, so `exec`
/// reports it exactly as before.
fn parse_setfindstar(args: &[String]) -> Result<Value> {
    let mut p = SetFindstar { words: args.to_vec(), ..Default::default() };
    let num = |v: &str| strtod(v);
    for a in args {
        if let Some(v) = a.strip_prefix("-radius=") {
            p.radius = num(v);
        } else if let Some(v) = a.strip_prefix("-sigma=") {
            p.sigma = num(v);
        } else if let Some(v) = a.strip_prefix("-minbeta=") {
            p.minbeta = num(v);
        } else if a.starts_with("-gaussian") {
            p.profile = "gaussian".into();
        } else if a.starts_with("-moffat") {
            p.profile = "moffat".into();
        } else if let Some(v) = a.strip_prefix("-roundness=") {
            p.roundness = num(v);
        } else if let Some(v) = a.strip_prefix("-focal=") {
            p.focal = num(v);
        } else if let Some(v) = a.strip_prefix("-pixelsize=") {
            p.pixelsize = num(v);
        } else if let Some(v) = a.strip_prefix("-relax=") {
            p.relax = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("-convergence=") {
            p.convergence = num(v);
        } else if let Some(v) = a.strip_prefix("-minA=") {
            p.mina = num(v);
        } else if let Some(v) = a.strip_prefix("-maxA=") {
            p.maxa = num(v);
        } else if let Some(v) = a.strip_prefix("-maxR=") {
            p.maxr = num(v);
        } else if a.eq_ignore_ascii_case("reset") {
            p.reset = true;
        }
    }
    ser(&p)
}

fn strtod(s: &str) -> Option<f64> {
    super::misc::strtod_prefix(s)
}

fn exec_setfindstar(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SetFindstar = de(v)?;
    let words = if p.words.is_empty() { p.args() } else { p.words.clone() };
    let mut c = e.starfinder;
    let mut messages = Vec::new();
    let wrong = |m: &str| Error::param("arguments", m.to_string());
    for w in &words {
        if let Some(v) = w.strip_prefix("-radius=") {
            let r = strtoull_prefix(v)
                .filter(|r| (3..=50).contains(r))
                .ok_or_else(|| wrong("Wrong parameter values. Radius must be between 3 and 50, aborting."))?;
            c.radius = r as i32;
        } else if let Some(v) = w.strip_prefix("-sigma=") {
            c.sigma = strtod(v)
                .filter(|s| *s >= 0.05)
                .ok_or_else(|| wrong("Wrong parameter values. Sigma must be greater than 0.05, aborting"))?;
        } else if let Some(v) = w.strip_prefix("-minbeta=") {
            c.min_beta = strtod(v).filter(|b| *b >= 0.0 && *b < 10.0).ok_or_else(|| {
                wrong("Wrong parameter values. Minimum beta must be greater than or equal to 0.0 and less than 10, aborting")
            })?;
        } else if w.starts_with("-gaussian") {
            c.profile = Profile::Gaussian;
        } else if w.starts_with("-moffat") {
            c.profile = Profile::Moffat;
        } else if let Some(v) = w.strip_prefix("-roundness=") {
            c.roundness = strtod(v)
                .filter(|r| (0.0..=0.95).contains(r))
                .ok_or_else(|| wrong("Wrong parameter values. Roundness must be between 0 and 0.95, aborting."))?;
        } else if let Some(v) = w.strip_prefix("-focal=") {
            c.focal_length = strtod(v)
                .filter(|f| *f >= 0.0)
                .ok_or_else(|| wrong("Wrong parameter values. Focal length must be greater than 0, aborting."))?;
        } else if let Some(v) = w.strip_prefix("-pixelsize=") {
            c.pixel_size_x = strtod(v)
                .filter(|f| *f >= 0.0)
                .ok_or_else(|| wrong("Wrong parameter values. Pixel size must be greater than 0, aborting."))?;
        } else if let Some(v) = w.strip_prefix("-relax=") {
            if v.eq_ignore_ascii_case("on") {
                c.relax_checks = true;
            } else if v.eq_ignore_ascii_case("off") {
                c.relax_checks = false;
            } else {
                return Err(wrong("Wrong parameter values. Relax must be set to on or off, aborting."));
            }
        } else if let Some(v) = w.strip_prefix("-convergence=") {
            let n = strtoull_prefix(v)
                .filter(|n| (1..=3).contains(n))
                .ok_or_else(|| wrong("Wrong parameter values. Convergence must be between 1 and 3, aborting."))?;
            c.convergence = n as usize;
        } else if let Some(v) = w.strip_prefix("-minA=") {
            c.min_a = strtod(v).ok_or_else(|| wrong(&format!("Wrong parameter value {w}.")))?;
        } else if let Some(v) = w.strip_prefix("-maxA=") {
            c.max_a = strtod(v).ok_or_else(|| wrong(&format!("Wrong parameter value {w}.")))?;
        } else if let Some(v) = w.strip_prefix("-maxR=") {
            c.max_r = strtod(v).filter(|r| *r > 0.0 && *r <= 1.0).ok_or_else(|| wrong(&format!("Wrong parameter value {w}.")))?;
        } else if w.eq_ignore_ascii_case("reset") {
            messages.push("Resetting findstar parameters to default values.".into());
            c = FinderParams::default();
        } else {
            return Err(wrong(&format!("Unknown parameter {w}, aborting.")));
        }
    }
    messages.push(format!("sigma = {:3.2}", c.sigma));
    if c.max_r != 1.0 && c.max_r > c.roundness {
        messages.push(format!("roundness range = [{:.6}, {:.6}]", c.roundness, c.max_r));
    } else {
        messages.push(format!("roundness = {:3.2}", c.roundness));
        c.max_r = 1.0;
    }
    messages.push(format!("radius = {}", c.radius));
    if (c.min_a > 0.0 || c.max_a > 0.0) && c.min_a < c.max_a {
        messages.push(format!("amplitude range = [{:.6}, {:.6}]", c.min_a, c.max_a));
    } else {
        messages.push("amplitude range unlimited".into());
        c.min_a = 0.0;
        c.max_a = 0.0;
    }
    messages.push(format!("convergence = {}", c.convergence));
    messages.push(format!("focal = {:3.1}", c.focal_length));
    messages.push(format!("pixelsize = {:3.2}", c.pixel_size_x));
    messages.push(format!("relax = {}", if c.relax_checks { "on" } else { "off" }));
    messages.push(format!("profile = {}", if c.profile == Profile::Gaussian { "Gaussian" } else { "Moffat" }));
    if c.profile != Profile::Gaussian {
        messages.push(format!("minimum beta = {:3.2}", c.min_beta));
    }
    e.starfinder = c;
    Ok(Outcome { messages, data: None })
}

// ------------------------------------------------------------------------- psf

/// A double preference (`photometry.*`), with the value the engine starts from.
fn pref_double(e: &Engine, name: &str, default: f64) -> f64 {
    pref_value(e, name).and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(default)
}

/// `g_ascii_strtoll(s, &end, 10)` into an int: `None` when no digit is read.
pub(super) fn strtoll_prefix(s: &str) -> Option<i64> {
    let t = s.trim_start();
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t),
    };
    let n = strtoull_prefix(t)?;
    Some(if neg { -n } else { n })
}

/// Store a double of the photometry settings the way `set` stores them.
fn put_double(e: &mut Engine, key: &str, value: f64) {
    e.prefs.insert(format!("photometry.{key}"), fmt_g(value));
}

/// `com.pref.phot_set` as the session has it (`src/core/settings.c` `pref_init`).
pub(crate) fn phot_prefs(e: &Engine) -> PhotConfig {
    let d = PhotConfig::default();
    PhotConfig {
        inner: pref_double(e, "photometry.inner", d.inner),
        outer: pref_double(e, "photometry.outer", d.outer),
        aperture: pref_double(e, "photometry.aperture", d.aperture),
        force_radius: pref_bool(e, "photometry.force_radius"),
        auto_inner_factor: pref_double(e, "photometry.inner_factor", d.auto_inner_factor),
        auto_outer_factor: pref_double(e, "photometry.outer_factor", d.auto_outer_factor),
        auto_aperture_factor: pref_double(e, "photometry.auto_aperture_factor", d.auto_aperture_factor),
        gain: pref_double(e, "photometry.gain", d.gain),
        minval: pref_double(e, "photometry.minval", d.minval),
        maxval: pref_double(e, "photometry.maxval", d.maxval),
    }
}

/// `phot_set_adjusted_for_image`: the gain of the image wins over the setting, and a float image
/// moves the limits of the valid pixels by its own range.
pub(crate) fn phot_set_for_image(e: &Engine, img: &Image) -> PhotConfig {
    let mut c = phot_prefs(e);
    if let Some(cvf) = img.meta.get_f64("CVF").filter(|v| *v > 0.0) {
        c.gain = cvf;
    }
    // a mean of N frames has N times more electrons per ADU (as the reference does)
    if let Some(n) = img.meta.get_i64("STACKCNT").filter(|n| *n > 1 && *n != i64::from(u32::MAX)) {
        c.gain *= n as f64;
    }
    if cfa::plan_depth(img) == Depth::Float {
        c.gain *= 65535.0;
        c.minval /= 65535.0;
        c.maxval /= 65535.0;
    }
    c
}

#[derive(Debug, Serialize, Deserialize)]
struct PsfParams {
    #[serde(default)]
    channel: Option<usize>,
    /// An argument that `g_ascii_strtoull` cannot read as a channel number.
    #[serde(default)]
    channel_invalid: bool,
}

fn parse_psf(args: &[String]) -> Result<Value> {
    let mut p = PsfParams { channel: None, channel_invalid: false };
    for a in args {
        match strtoull_prefix(a.strip_prefix("-channel=").unwrap_or(a)) {
            Some(c) => p.channel = Some(c as usize),
            None => p.channel_invalid = true,
        }
    }
    ser(&p)
}

/// The star fitted in a box: `psf_get_minimisation` with the photometry of `getPhotometryData`.
#[derive(Debug, Clone)]
pub(crate) struct PsfFit {
    pub star: PsfStar,
    pub phot: Option<Photometry>,
    /// `psf->phot_is_valid`: the photometry was measured and no pixel was out of range.
    pub phot_valid: bool,
    /// Why the fit or the photometry did not succeed (`psf_error`).
    pub error: PsfError,
}

/// `psf_get_minimisation(fit, layer, area, for_photometry = TRUE, init_from_center = FALSE,
/// phot_set, verbose = TRUE, profile, error)`: the star of the selection of a single image, with
/// the messages the engine logs when something goes wrong. `None` when the fit did not happen.
pub(crate) fn psf_minimisation(
    e: &Engine,
    img: &Image,
    layer: usize,
    sel: Selection,
    phot_set: &PhotConfig,
    messages: &mut Vec<String>,
) -> Result<(Option<PsfFit>, PsfError)> {
    let (st, _) = image_statistics(img, layer as i32, Some(sel), STATS_BASIC)?;
    let Some(st) = st else {
        messages.push("Error: statistics computation failed.".into());
        return Ok((None, PsfError::InvalidImage));
    };
    // The background is the median of the selection, as the engine's `background()` measures it.
    let bg = st.median;
    let (rx, ry) = (img.width(), img.height());
    let samples = cfa::plan_plane(img, layer);
    let sat = match cfa::plan_depth(img) {
        Depth::Byte => 255.0,
        Depth::Ushort => 65535.0,
        Depth::Float => 1.0,
    };
    // The matrix is read from the bottom row of the box in memory up to the top one, which is
    // the row order of the displayed box turned over: the same as the engine's.
    let mut data = Vec::with_capacity(sel.w * sel.h);
    let start = ry - sel.y - sel.h;
    for row in start..start + sel.h {
        let from = row * rx + sel.x;
        match &samples {
            Samples::Words(v) => data.extend(v[from..from + sel.w].iter().map(|&x| f64::from(x))),
            Samples::Floats(v) => data.extend(v[from..from + sel.w].iter().map(|&x| f64::from(x))),
        }
    }
    let z = astrot_register::psf::Matrix { rows: sel.h, cols: sel.w, data };
    let sf = e.starfinder;
    // `psf` and `seqpsf` fit with `init_from_center = FALSE`, which is the `from_peaker` of the
    // initial guess: the star is looked for in the box instead of being taken at its centre.
    let (star, mut error) = astrot_register::psf::global_minimisation(&z, bg, sat, sf.convergence, sf.profile, false);
    let Some(mut star) = star else {
        return Ok((None, error));
    };
    star.layer = layer;
    fwhm_arcsec_all(img, std::slice::from_mut(&mut star));
    let (phot, perror, msg) = astrot_register::photometry::get_photometry_data(&z, &star, phot_set);
    if let Some(m) = msg {
        messages.push(m);
    }
    let phot_valid = phot.is_some_and(|p| p.valid) && perror == PsfError::None;
    if perror != PsfError::None && error == PsfError::None {
        error = perror;
    }
    Ok((Some(PsfFit { star, phot, phot_valid, error }), error))
}

/// `format_psf_result` without the part that needs a plate solution: the coordinates are the
/// pixels of the displayed image, and the FWHM is in arcsec only when the header carries the
/// focal length and the pixel size.
pub(crate) fn format_psf_result(fit: &PsfFit, sel: &Selection, nch: usize, mag_offset: f64) -> String {
    let PsfFit { star, phot, phot_valid, .. } = fit;
    let xpos = star.x0 + sel.x as f64;
    let ypos = sel.y as f64 + sel.h as f64 - star.y0;
    let (fwhmx, fwhmy, units) = if star.fwhmx_arcsec > 0.0 && star.fwhmy_arcsec > 0.0 {
        (star.fwhmx_arcsec, star.fwhmy_arcsec, "\"")
    } else {
        (star.fwhmx, star.fwhmy, "px")
    };
    let chan = if nch > 1 { ["red", "green", "blue"][star.layer.min(2)] } else { "monochrome" };
    let beta = if star.beta > 0.0 { format!(", beta={:.1}, {chan} channel", star.beta) } else { format!(", {chan} channel") };
    let profile = if star.profile == Profile::Gaussian { "Gaussian" } else { "Moffat" };
    let kind = if *phot_valid { "photometry" } else { "fit" };
    // `format_psf_result`: the magnitude carries the offset of `setmag`, and it is a true
    // reduced magnitude only when the offset is a positive one.
    let (mag, s_mag, snr) = match phot {
        Some(p) if *phot_valid => (p.mag + mag_offset, p.s_mag, p.snr),
        _ => (star.mag + mag_offset, 9.999, 0.0),
    };
    let mag_kind = if mag_offset > 0.0 { "true reduced" } else { "relative" };
    let quality = if snr > 40.0 {
        "Excellent"
    } else if snr > 25.0 {
        "Good"
    } else if snr > 15.0 {
        "Fair"
    } else if snr > 10.0 {
        "Poor"
    } else if snr > 0.0 {
        "Bad"
    } else {
        "N/A"
    };
    format!(
        "PSF {kind} Result ({profile}{beta}):\n\n\
         Centroid Coordinates:\n\t\tx0={:.2}px\n\t\ty0={:.2}px\n\n\
         Full Width Half Maximum:\n\t\tFWHMx={:.2}{units}\n\t\tFWHMy={:.2}{units}\n\t\tr={:.2}\n\
         Angle:\n\t\t{:.2}deg\n\n\
         Background Value:\n\t\tB={:.6}\n\n\
         Maximal Intensity:\n\t\tA={:.6}\n\n\
         Magnitude ({mag_kind}):\n\t\tm={:.4}\u{b1}{:.4}\n\n\
         Signal-to-noise ratio:\n\t\tSNR={:.1}dB ({quality})\n\n\
         RMSE:\n\t\tRMSE={}",
        xpos,
        ypos,
        fwhmx,
        fwhmy,
        fwhmy / fwhmx,
        star.angle,
        star.b,
        star.a,
        mag,
        s_mag,
        snr,
        // g_strdup_printf: GLib's printf writes two exponent digits.
        astrot_core::cfmt::fmt_e_card(star.rmse, 3)
    )
}

/// `process_psf`: the PSF of the star of the current selection.
fn exec_psf(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: PsfParams = de(v)?;
    let img = e.image()?;
    let nch = img.channels();
    let Some(sel) = e.selection else {
        return Err(Error::param("selection", "Select an area first"));
    };
    if sel.w > 300 || sel.h > 300 {
        return Err(Error::param(
            "selection",
            "Current selection is too large. To determine the PSF, please make a selection around a single star.",
        ));
    }
    // AstroT runs what the engine runs headless: a colour image needs the channel in the line.
    if p.channel.is_none() && nch > 1 {
        return Err(Error::param("channel", "Please display the channel on which you want to compute the PSF or use -channel argument"));
    }
    // An argument that is not a number is refused on a monochrome frame too.
    if p.channel_invalid {
        return Err(Error::param("channel", "Please provide the channel number starting from 0 for red"));
    }
    // Headless, the channel of the line is the one that is measured, the first one otherwise.
    let channel = match p.channel {
        None => 0,
        Some(c) if c < nch => c,
        Some(_) => {
            return Err(Error::param("channel", "Please provide the channel number starting from 0 for red"));
        }
    };
    let phot_set = phot_set_for_image(e, img);
    let mut messages = Vec::new();
    // The engine logs nothing when the fit did not happen: the report is the whole answer.
    let (fit, _error) = psf_minimisation(e, img, channel, sel, &phot_set, &mut messages)?;
    let Some(fit) = fit else {
        return Ok(Outcome { messages, data: None });
    };
    messages.push(format_psf_result(&fit, &sel, nch, e.photometry.offset));
    Ok(Outcome { messages, data: None })
}

// ------------------------------------------------------------------------- setphot

#[derive(Debug, Serialize, Deserialize)]
struct SetPhotParams {
    inner: f64,
    outer: f64,
    aperture: f64,
    gain: f64,
    force: f64,
    min: i64,
    max: i64,
    /// `-dyn_ratio=` was given.
    #[serde(default)]
    has_dyn: bool,
}

fn parse_setphot(args: &[String]) -> Result<Value> {
    let mut p = SetPhotParams { inner: -1.0, outer: -1.0, aperture: -1.0, gain: -1.0, force: -1.0, min: -65536, max: -1, has_dyn: false };
    for a in args {
        let val = |p: &str| a.strip_prefix(p).unwrap_or("");
        if let Some(v) = a.strip_prefix("-inner=") {
            p.inner = strtod(v).filter(|v| *v >= 1.0).ok_or_else(|| Error::param("arguments", "Error parsing arguments, aborting."))?;
        } else if a.starts_with("-outer=") {
            p.outer = strtod(val("-outer="))
                .filter(|v| *v >= 2.0)
                .ok_or_else(|| Error::param("arguments", "Error parsing arguments, aborting."))?;
        } else if a.starts_with("-aperture=") {
            p.aperture = strtod(val("-aperture="))
                .filter(|v| *v >= 1.0)
                .ok_or_else(|| Error::param("arguments", "Error parsing arguments, aborting."))?;
        } else if a.starts_with("-gain=") {
            p.gain = strtod(val("-gain="))
                .filter(|v| *v > 0.0)
                .ok_or_else(|| Error::param("arguments", "Error parsing arguments, aborting."))?;
        } else if a.starts_with("-min_val=") {
            p.min = strtoll_prefix(val("-min_val="))
                .filter(|v| *v < 65535)
                .ok_or_else(|| Error::param("arguments", "Error parsing arguments, aborting."))?;
        } else if a.starts_with("-max_val=") {
            p.max = strtoull_prefix(val("-max_val="))
                .filter(|v| *v > 0 && *v <= 65535)
                .ok_or_else(|| Error::param("arguments", "Error parsing arguments, aborting."))?;
        } else if a.starts_with("-dyn_ratio=") {
            p.force = strtod(val("-dyn_ratio=")).ok_or_else(|| Error::param("arguments", "Error parsing arguments, aborting."))?;
            p.has_dyn = true;
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&p)
}

/// `process_set_photometry`: the settings of the aperture photometry, and the summary the engine
/// prints at the end of every call.
fn exec_setphot(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SetPhotParams = de(v)?;
    let mut c = phot_prefs(e);
    let mut error = false;
    let mut messages = Vec::new();
    // The rings and the aperture are validated together and applied only if all are
    // valid; the aperture mode changes only when asked (a ratio in range makes it dynamic, a
    // ratio out of range or an explicit aperture forces it)
    let new_inner = if p.inner > 0.0 { p.inner } else { c.inner };
    let new_outer = if p.outer > 0.0 { p.outer } else { c.outer };
    if (p.inner > 0.0 || p.outer > 0.0) && new_inner >= new_outer {
        messages.push("Inner radius value must be less than outer. Please change the value.".into());
        error = true;
    }
    let new_force = if p.has_dyn {
        !(1.0..=5.0).contains(&p.force)
    } else if p.aperture > 0.0 {
        true
    } else {
        c.force_radius
    };
    let new_aperture = if p.aperture > 0.0 { p.aperture } else { c.aperture };
    if !error && (p.inner > 0.0 || p.aperture > 0.0 || p.has_dyn) && new_force && new_aperture >= new_inner {
        messages.push("The aperture radius must be smaller than the inner radius of the background annulus.".into());
        error = true;
    }
    if !error {
        put_double(e, "inner", new_inner);
        put_double(e, "outer", new_outer);
        put_double(e, "aperture", new_aperture);
        e.prefs.insert("photometry.force_radius".into(), if new_force { "true" } else { "false" }.into());
        (c.inner, c.outer, c.aperture, c.force_radius) = (new_inner, new_outer, new_aperture, new_force);
        if !new_force && p.has_dyn {
            put_double(e, "auto_aperture_factor", p.force);
            c.auto_aperture_factor = p.force;
        }
    }
    if p.gain > 0.0 {
        put_double(e, "gain", p.gain);
        c.gain = p.gain;
    }
    let minmax = "minimum value must be smaller than the maximum";
    if p.min >= -65536 {
        if p.max > 0 {
            if p.min < p.max {
                put_double(e, "minval", p.min as f64);
                put_double(e, "maxval", p.max as f64);
                c.minval = p.min as f64;
                c.maxval = p.max as f64;
            } else {
                messages.push(minmax.into());
                error = true;
            }
        } else if (p.min as f64) < c.maxval {
            put_double(e, "minval", p.min as f64);
            c.minval = p.min as f64;
        } else {
            messages.push(minmax.into());
            error = true;
        }
    } else if p.max > 0 {
        if c.minval < p.max as f64 {
            put_double(e, "maxval", p.max as f64);
            c.maxval = p.max as f64;
        } else {
            messages.push(minmax.into());
            error = true;
        }
    }
    if error {
        messages.push("Error parsing arguments, aborting.".into());
        return Err(Error::param("arguments", messages.join("\n")));
    }
    messages.push(format!(
        "Local background annulus radius: {:.1} to {:.1}, {}: {:.1} ({}), camera conversion gain: {} e-/ADU, using pixels with values ]{}, {}[",
        c.inner,
        c.outer,
        if c.force_radius { "aperture" } else { "dynamic aperture" },
        if c.force_radius { c.aperture } else { c.auto_aperture_factor },
        if c.force_radius { "forced" } else { "times the half-FWHM" },
        c.gain,
        c.minval,
        c.maxval
    ));
    Ok(Outcome { messages, data: None })
}

// ------------------------------------------------------------------------- seqpsf

/// A box in the engine selection coordinates that may hang out of the image while it is being moved
/// by the registration data, as the engine's `rectangle` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PsfBox {
    pub(crate) x: i64,
    pub(crate) y: i64,
    pub(crate) w: i64,
    pub(crate) h: i64,
}

impl PsfBox {
    pub(super) fn from_sel(s: Selection) -> Self {
        Self { x: s.x as i64, y: s.y as i64, w: s.w as i64, h: s.h as i64 }
    }

    /// `enforce_area_in_image`: the box is pushed back inside the image, and `true` means it
    /// had to be moved.
    pub(super) fn enforce(&mut self, rx: i64, ry: i64) -> bool {
        let mut crossed = false;
        if self.x < 0 {
            self.x = 0;
            crossed = true;
        }
        if self.y < 0 {
            self.y = 0;
            crossed = true;
        }
        if self.x + self.w > rx {
            self.x = rx - self.w;
            crossed = true;
        }
        if self.y + self.h > ry {
            self.y = ry - self.h;
            crossed = true;
        }
        crossed
    }
}

/// `selection_H_transform`: the centre of the box is moved by `Himg^-1 Href` and the box is
/// centred on it again.
fn selection_h_transform(a: &mut PsfBox, href: &[f64; 9], himg: &[f64; 9]) {
    let (mut xc, mut yc) = (a.x as f64 + a.w as f64 * 0.5, a.y as f64 + a.h as f64 * 0.5);
    super::seqreg::transf_point(&mut xc, &mut yc, href, himg, 1.0);
    a.x = i64::from(round_to_int(xc - a.w as f64 * 0.5));
    a.y = i64::from(round_to_int(yc - a.h as f64 * 0.5));
}

/// `framing_mode`: where the box of the star is looked for in each frame.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PsfFraming {
    Original,
    FollowStar,
    Registered,
}

#[derive(Debug, Serialize, Deserialize)]
struct SeqPsfParams {
    /// The line as the caller wrote it; empty when the window filled the fields.
    #[serde(default)]
    words: Vec<String>,
    #[serde(default)]
    seq: String,
    #[serde(default)]
    channel: Option<usize>,
    /// `-at=x,y`: the centre of the box.
    #[serde(default)]
    at: String,
    #[serde(default)]
    followstar: bool,
}

impl SeqPsfParams {
    /// The line of the command as the fields of the window describe it.
    fn args(&self) -> Vec<String> {
        if self.seq.is_empty() {
            return Vec::new();
        }
        let mut out = vec![self.seq.clone()];
        if let Some(c) = self.channel {
            out.push(c.to_string());
        }
        if !self.at.is_empty() {
            out.push(format!("-at={}", self.at));
        }
        if self.followstar {
            out.push("-followstar".to_string());
        }
        out
    }
}

/// The parse of `seqpsf`: the words stay the surface of the line and the fields of the window are
/// read out of them. A line that does not parse keeps its words alone, so `exec` reports it.
fn parse_seqpsf(args: &[String]) -> Result<Value> {
    let seq = args.first().cloned().unwrap_or_default();
    let (mut channel, mut at, mut followstar) = (None, String::new(), false);
    for a in args.iter().skip(1) {
        if a == "-followstar" {
            followstar = true;
        } else if let Some(rest) = a.strip_prefix("-at=") {
            at = rest.to_string();
        } else if a.starts_with("-wcs=") {
            // the words of the line carry it to `exec`
        } else if channel.is_none()
            && let Some(c) = strtoull_prefix(a)
        {
            channel = Some(c as usize);
        }
    }
    ser(&SeqPsfParams { words: args.to_vec(), seq, channel, at, followstar })
}

/// `-at=x,y` of `parse_star_position_arg`: the centre of the box, in the pixels of the image.
fn parse_at(v: &str) -> Option<(i64, i64)> {
    let (sx, sy) = v.split_once(',')?;
    Some((strtoll_prefix(sx)?, strtoll_prefix(sy)?))
}

/// The partial image of one frame: the box `a` of layer `layer`, as the engine's partial read gives
/// it to the hook (one plane, the rows in the order of the frame).
pub(crate) fn partial_frame(img: &Image, layer: usize, a: PsfBox) -> Result<Image> {
    let row = engine_to_tstar(img, a.y as usize, a.h as usize)?;
    let crop = astrot_ops::crop(img, Rect::new(a.x as usize, row, a.w as usize, a.h as usize))?;
    let np = crop.width() * crop.height();
    let plane = crop.data()[layer * np..(layer + 1) * np].to_vec();
    let mut out = Image::from_planar(crop.width(), crop.height(), 1, plane)?;
    out.meta = crop.meta.clone();
    Ok(out)
}

/// `layer_has_usable_registration`: no registration data, or nothing but identities.
pub(super) fn has_usable_registration(seq: &Sequence, layer: usize) -> bool {
    let Some(regs) = seq.regparam.get(layer).and_then(Option::as_ref) else {
        return false;
    };
    regs.iter().any(|r| super::seqreg::guess_transform_from_h(&r.h) > -1)
}

/// `process_seq_psf` and `seqpsf` (`src/core/command.c`, `src/io/sequence.c`): the PSF - and
/// the aperture photometry - of the star of the box on every selected frame of the sequence.
fn exec_seqpsf(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqPsfParams = de(v)?;
    let words = if p.words.is_empty() { p.args() } else { p.words.clone() };
    let mut it = words.iter();
    let name =
        it.next().ok_or_else(|| Error::param("seqpsf", "Sequence name is required as first argument (use '.' for current sequence)"))?;
    let seq = load_sequence(e, name)?;
    let nb_layers = seq.nb_layers.max(0) as usize;
    let mut layer: Option<usize> = None;
    let mut area: Option<PsfBox> = e.selection.filter(|s| s.w > 0 && s.h > 0).map(PsfBox::from_sel);
    let mut follow = false;
    let mut star_messages = Vec::new();
    for arg in it {
        if arg == "-followstar" {
            follow = true;
            continue;
        }
        // `-wcs=ra,dec`: the star given in equatorial coordinates, placed through the plate
        // solution of the first frame (`parse_star_position_arg`).
        if area.is_none() && arg.starts_with("-wcs=") {
            let wcs = astrot_core::wcs::Wcs::from_meta(&seq.frame_header(0)?.0);
            let outer = phot_prefs(e).outer;
            let found = super::lightcurve::star_area(arg, seq.rx as i64, seq.ry as i64, outer, wcs.as_ref(), &mut star_messages)
                .map_err(|err| Error::param("seqpsf", err.to_string()))?;
            area = found.map(|(a, _)| a);
            continue;
        }
        if layer.is_none()
            && let Some(l) = strtoull_prefix(arg).filter(|&l| (l as usize) < nb_layers)
        {
            layer = Some(l as usize);
            continue;
        }
        if area.is_none() {
            let rest = arg.strip_prefix("-at=").unwrap_or("");
            let (x, y) = parse_at(rest).ok_or_else(|| Error::param("seqpsf", format!("Invalid argument: {arg}")))?;
            // `parse_star_position_arg`: a box three times the outer radius of the annulus wide,
            // centred on the coordinates.
            let outer = phot_prefs(e).outer;
            let start = 1.5 * outer;
            let size = (3.0 * outer) as i64;
            let (x0, y0) = (x as f64 - start, y as f64 - start);
            let (rx, ry) = (seq.rx as i64, seq.ry as i64);
            if x0 < 0.0 || y0 < 0.0 || size <= 0 || (x0 + size as f64) >= rx as f64 || (y0 + size as f64) >= ry as f64 {
                return Err(Error::param("seqpsf", "The given coordinates are not in the image, aborting."));
            }
            let mut a = PsfBox { x: x0 as i64, y: y0 as i64, w: size, h: size };
            if a.enforce(rx, ry) {
                return Err(Error::param("seqpsf", "Selection was not completely inside the first image of the sequence, aborting."));
            }
            area = Some(a);
            continue;
        }
        return Err(Error::param("seqpsf", format!("Invalid argument: {arg}")));
    }
    let layer = layer.unwrap_or(0);
    if layer >= nb_layers {
        return Err(Error::param("seqpsf", format!("PSF cannot be computed on channel {layer} for this sequence of {nb_layers} channels")));
    }
    let Some(area) = area else {
        return Err(Error::param("seqpsf", "Layer and star position arguments are required when called from a script"));
    };
    if area.w > 300 || area.h > 300 {
        return Err(Error::param(
            "seqpsf",
            "Current selection is too large. To determine the PSF, please make a selection around a single star.",
        ));
    }

    let framing = if follow {
        PsfFraming::FollowStar
    } else if has_usable_registration(&seq, layer) {
        PsfFraming::Registered
    } else {
        PsfFraming::Original
    };
    run_seqpsf(e, &seq, layer, area, framing, star_messages)
}

/// The body of `seqpsf`, shared with the commands that call it more than once (`light_curve`):
/// the PSF and the aperture photometry of one box on every selected frame, recorded as one set
/// of measurements of the sequence.
#[allow(clippy::too_many_lines)]
pub(super) fn run_seqpsf(
    e: &mut Engine,
    seq: &Sequence,
    layer: usize,
    mut area: PsfBox,
    framing: PsfFraming,
    mut messages: Vec<String>,
) -> Result<Outcome> {
    let regs = if framing == PsfFraming::Registered { seq.regparam.get(layer).and_then(Option::as_ref).cloned() } else { None };
    let mut reference = 0usize;
    if let Some(regs) = regs.as_ref() {
        reference = seq.find_refimage().min(regs.len().saturating_sub(1));
        if super::seqreg::guess_transform_from_h(&regs[reference].h) == -2 {
            return Err(Error::param(
                "seqpsf",
                "The reference image has a null matrix and was not previously registered. Please select another one.",
            ));
        }
        // The star was picked on the loaded image, which is not always the reference one.
        let current =
            e.image_path.as_ref().and_then(|p| (0..seq.imgparam.len()).find(|&i| seq.image_path(i).as_deref() == Some(p.as_path())));
        if let Some(cur) = current.filter(|&c| c != reference && c < regs.len()) {
            if super::seqreg::guess_transform_from_h(&regs[cur].h) == -2 {
                return Err(Error::param(
                    "seqpsf",
                    "The current image has a null matrix and was not previously registered. Please load another one to select the star.",
                ));
            }
            selection_h_transform(&mut area, &regs[cur].h, &regs[reference].h);
            let (rx, ry) = (seq.rx as i64, seq.ry as i64);
            if area.x < 0 || area.x > rx - area.w || area.y < 0 || area.y > ry - area.h {
                return Err(Error::param(
                    "seqpsf",
                    "This area is outside of the reference image. Please select the reference image to select another star.",
                ));
            }
        }
    }
    match framing {
        PsfFraming::FollowStar => messages.push(
            "The sequence analysis of the PSF will use a sliding selection area centered on the previous found star; this disables parallel processing."
                .into(),
        ),
        PsfFraming::Registered => messages.push(
            "The sequence analysis of the PSF will use registration data to move the selection area for each image; this is compatible with parallel processing."
                .into(),
        ),
        PsfFraming::Original => {}
    }
    messages.push(format!("Running the PSF on the sequence, layer {layer}"));

    let n = seq.number.max(0) as usize;
    let mut exposure = 0.0f64;
    let mut warned_exposure = false;
    let mut frames: Vec<Value> = Vec::new();
    let mut failed = 0usize;
    let mut first: Option<(f64, f64, usize)> = None;
    // `seqpsf_finalize` keeps the magnitude, its error and the SNR of every frame of the
    // sequence, in their order.
    let mut magnitudes: Vec<Option<f64>> = vec![None; n];
    let mut errors: Vec<Option<f64>> = vec![None; n];
    let mut snrs: Vec<Option<f64>> = vec![None; n];
    for i in (0..n).filter(|&i| i < seq.imgparam.len() && seq.imgparam[i].incl) {
        let mut frame_area = area;
        if let Some(regs) = regs.as_ref() {
            if i < regs.len() && super::seqreg::guess_transform_from_h(&regs[i].h) > -2 {
                selection_h_transform(&mut frame_area, &regs[reference].h, &regs[i].h);
            }
            // A box the registration pushes out of the frame invalidates the image.
            if frame_area.enforce(seq.rx as i64, seq.ry as i64) {
                failed += 1;
                continue;
            }
        }
        if seq.image_path(i).is_none() {
            return Err(Error::param("seqpsf", format!("image {} of sequence {} not found", i + 1, seq.name)));
        }
        let img = seq.load_image(i)?;
        let mut partial = partial_frame(&img, layer, frame_area)?;
        // A CFA frame is fitted on its green pixels only, as the engine's hook does.
        if super::stars::is_cfa(&partial)
            && let Some(b) = cfa::validated_bayer(&partial)
        {
            let (mut data, ushort) = layer_samples(&partial, 0);
            interpolate_nongreen(&mut data, partial.width(), partial.height(), b.compiled(), ushort);
            partial = image_from_layer(&partial, &data, ushort)?;
            partial.meta.remove("BAYERPAT");
        }
        let phot_set = phot_set_for_image(e, &partial);
        let mut frame_messages = Vec::new();
        let (fit, fit_error) = psf_minimisation(
            e,
            &partial,
            0,
            Selection { x: 0, y: 0, w: partial.width(), h: partial.height() },
            &phot_set,
            &mut frame_messages,
        )?;
        messages.extend(frame_messages);
        let Some(fit) = fit else {
            let hint = if framing == PsfFraming::FollowStar { "use a larger area?" } else { "use 'follow star' option?" };
            messages.push(format!(
                "No star found in the area image {} around {},{}: error {} ({})",
                i,
                frame_area.x,
                frame_area.y,
                astrot_register::psf::psf_error_to_string(fit_error),
                hint
            ));
            failed += 1;
            continue;
        };
        let PsfFit { star, phot, phot_valid, error } = fit;
        let (mag, s_mag, snr) = match phot {
            Some(p) if phot_valid => (p.mag, p.s_mag, p.snr),
            _ => (star.mag, 9.999, 0.0),
        };
        if !phot_valid || s_mag > 9.0 {
            messages.push(format!("Photometry analysis failed for image {} ({})", i, astrot_register::psf::psf_error_to_string(error)));
        }
        // Back to the coordinates of the full frame: the fit was made on the box alone.
        let xpos = star.x0 + frame_area.x as f64;
        let ypos = frame_area.y as f64 + frame_area.h as f64 - star.y0;
        if framing == PsfFraming::FollowStar {
            area.x = i64::from(round_to_int(xpos - area.w as f64 * 0.5));
            area.y = i64::from(round_to_int(ypos - area.h as f64 * 0.5));
        }
        magnitudes[i] = Some(mag);
        errors[i] = Some(s_mag);
        snrs[i] = Some(snr);
        let exp = partial.meta.get_f64("EXPTIME").or_else(|| partial.meta.get_f64("EXPOSURE")).unwrap_or(0.0);
        if exposure > 0.0 && exp != exposure && !warned_exposure {
            messages.push("Star analysis does not give consistent results when exposure changes across the sequence.".into());
            warned_exposure = true;
        }
        if exp > 0.0 {
            exposure = exp;
        }
        if first.is_none() {
            first = Some((xpos, ypos, i));
        }
        frames.push(json!({
            "image": i,
            "x": xpos,
            "y": ypos,
            "fwhmx": star.fwhmx,
            "fwhmy": star.fwhmy,
            "angle": star.angle,
            "background": star.b,
            "amplitude": star.a,
            "magnitude": mag,
            "s_mag": s_mag,
            "rmse": star.rmse,
        }));
    }
    if let Some((x, y, i)) = first {
        messages.push(format!("Photometry for star at {x:.1}, {y:.1} in image {i}"));
    }
    // The engine clears the selection when the sequence has been walked through from a script.
    e.selection = None;
    record_photometry(e, &seq.name, magnitudes, errors, snrs);
    Ok(Outcome { messages, data: Some(json!({"frames": frames.len(), "failed": failed, "layer": layer, "psf": frames})) })
}
// ------------------------------------------------------------------------- magnitudes

/// The engine `setmag`: the magnitude of the star of the selection is measured, and what it takes to
/// turn it into the magnitude of the line is kept for every magnitude printed afterwards
/// (`com.magOffset`).
#[derive(Debug, Serialize, Deserialize)]
struct SetMagParams {
    magnitude: f64,
}

fn parse_setmag(args: &[String]) -> Result<Value> {
    let magnitude = args.first().and_then(|w| strtod(w)).ok_or_else(|| Error::param("setmag", "Wrong magnitude value."))?;
    ser(&SetMagParams { magnitude })
}

fn exec_setmag(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SetMagParams = de(v)?;
    // `process_set_mag`: the same PSF and photometry as `psf`, on the first channel, the
    // magnitude of the star being the only thing it asks of them.
    let (mag, mut messages) = {
        let img = e.image()?;
        let Some(sel) = e.selection else {
            return Err(Error::param("selection", "Select an area first"));
        };
        if sel.w > 300 || sel.h > 300 {
            return Err(Error::param(
                "selection",
                "Current selection is too large. To determine the PSF, please make a selection around a single star.",
            ));
        }
        let phot_set = phot_set_for_image(e, img);
        let mut messages = Vec::new();
        let (fit, error) = psf_minimisation(e, img, 0, sel, &phot_set, &mut messages)?;
        match fit {
            Some(f) if f.phot_valid => {
                let mag = f.phot.map(|p| p.mag).unwrap_or(f.star.mag);
                (Some(mag), messages)
            }
            _ => {
                messages.push(format!("PSF minimization failed with error {}", astrot_register::psf::psf_error_to_string(error)));
                (None, messages)
            }
        }
    };
    let Some(mag) = mag else {
        return Ok(Outcome { messages, data: None });
    };
    let offset = p.magnitude - mag;
    e.photometry.offset = offset;
    messages.push(format!("Relative magnitude: {:.3}, True reduced magnitude: {:.3}, Offset: {:.3}", mag, p.magnitude, offset));
    Ok(Outcome { messages, data: Some(json!({ "magnitude": p.magnitude, "relative": mag, "offset": offset })) })
}

/// The engine `unsetmag`: the magnitudes go back to being relative ones.
fn exec_unsetmag(e: &mut Engine, _: &Value) -> Result<Outcome> {
    e.photometry.offset = 0.0;
    Ok(Outcome::default())
}

/// The engine `seqsetmag`: the magnitude of the reference star of the sequence, which needs the
/// photometry of a `seqpsf` run to have been measured first.
#[derive(Debug, Serialize, Deserialize)]
struct SeqSetMagParams {
    magnitude: f64,
    /// AstroT: the sequence, which the engine takes to be the loaded one; left out, it is the one
    /// the last `seqpsf` was run on.
    sequence: Option<String>,
}

fn parse_seqsetmag(args: &[String]) -> Result<Value> {
    let mut it = args.iter();
    let magnitude = it.next().and_then(|w| strtod(w)).ok_or_else(|| Error::param("seqsetmag", "Wrong magnitude value."))?;
    let sequence = it.next().cloned();
    if it.next().is_some() {
        return Err(Error::param("seqsetmag", "Invalid argument"));
    }
    ser(&SeqSetMagParams { magnitude, sequence })
}

fn exec_seqsetmag(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqSetMagParams = de(v)?;
    // The engine works on the sequence of the session; AstroT takes the one of the line, then the
    // loaded one, then the one the last `seqpsf` was run on.
    let name = match p.sequence.clone().or_else(|| e.sequence.clone()) {
        Some(n) => n,
        None => e
            .photometry
            .sets
            .last()
            .map(|s| s.sequence.clone())
            .ok_or_else(|| Error::param("seqsetmag", "Run a PSF for the sequence first (see seqpsf)"))?,
    };
    let count = e.photometry.sets.iter().filter(|s| s.sequence == name).count();
    if count == 0 {
        return Err(Error::param("seqsetmag", "Run a PSF for the sequence first (see seqpsf)"));
    }
    // `process_set_mag_seq`: the star is the last set of measurements, the plot drawing them
    // with this magnitude as their reference.
    let star = (count - 1) as i32;
    e.photometry.reference_star = star;
    e.photometry.reference_mag = p.magnitude;
    let magnitudes = e.photometry.sets.iter().rev().find(|s| s.sequence == name).map(|s| s.magnitudes.clone());
    Ok(Outcome {
        messages: vec![format!(
            "Reference magnitude has been set for star {star} to {:.6} and will be computed for each image",
            p.magnitude
        )],
        data: Some(json!({ "sequence": name, "reference_star": star, "reference_mag": p.magnitude, "magnitudes": magnitudes })),
    })
}

/// The engine `sequnsetmag`: no reference magnitude any more.
fn exec_sequnsetmag(e: &mut Engine, _: &Value) -> Result<Outcome> {
    e.photometry.reference_star = -1;
    e.photometry.reference_mag = -1001.0;
    Ok(Outcome::msg("Reference magnitude unset for sequence"))
}

/// The engine `clearstar`: the stars of the last `findstar`, which feed the kernel of the
/// deconvolution commands, go away. Nothing is printed.
fn exec_clearstar(e: &mut Engine, _: &Value) -> Result<Outcome> {
    e.stars.clear();
    Ok(Outcome::default())
}

/// The engine `seqpsf_finalize`: one set of measurements per run, `MAX_SEQPSF` (50) of them at
/// most, the last pushing the second one out, and the sets of the other sequences going away as
/// they do when another sequence is loaded.
fn record_photometry(e: &mut Engine, sequence: &str, magnitudes: Vec<Option<f64>>, errors: Vec<Option<f64>>, snrs: Vec<Option<f64>>) {
    // `seqpsf_finalize_hook`: the set of the run is appended, and a sequence that already holds
    // MAX_SEQPSF of them loses the second one (the first is the variable star of a light curve).
    let set = PhotometrySet { sequence: sequence.to_string(), magnitudes, errors, snrs };
    if e.photometry.sets.len() >= super::lightcurve::MAX_REF_STARS {
        e.photometry.sets.remove(1);
    }
    e.photometry.sets.push(set);
}

// ---- ssr (simple star removal) ---------------------------------------------------------

/// `ssr [knoise]`: the value painted over the stars, `median + knoise * bgnoise`.
fn parse_ssr(args: &[String]) -> Result<Value> {
    // `-0.1` starts with a dash but it is the only argument of the command, not an option.
    match args {
        [] => Ok(json!({ "knoise": -0.1 })),
        [value] => {
            let knoise = value.parse::<f64>().map_err(|_| Error::param("knoise", format!("{value} is not a number, aborting.")))?;
            if !knoise.is_finite() {
                return Err(Error::param("knoise", "the noise coefficient must be finite, aborting."));
            }
            Ok(json!({ "knoise": knoise }))
        }
        _ => Err(words::usage_err("ssr [knoise]")),
    }
}

/// The engine `process_ssr`: the stars are detected on the green layer of a colour image (the only
/// layer of a mono one) and a disc of the radius the PSF asks for (`psf_get_star_radius`) is
/// painted on every layer with its `median + knoise * bgnoise`, in the units of the frame. The stars have display
/// coordinates, so the row `y` of a disc is the row `h - 1 - y` of the engine.
fn exec_ssr(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let knoise = v.get("knoise").and_then(Value::as_f64).unwrap_or(-0.1);
    let img = e.image()?;
    let (width, height, channels) = (img.width(), img.height(), img.channels());
    let layer = if channels == 3 { 1 } else { 0 };
    let depth = cfa::plan_depth(img);
    let mut planes: Vec<Vec<f32>> = (0..channels).map(|c| layer_samples(img, c).0).collect();
    let mut of_layers = Vec::with_capacity(channels);
    for c in 0..channels {
        let st = image_statistics(img, c as i32, None, STATS_BASIC)?.0;
        of_layers.push(st.ok_or_else(|| Error::param("ssr", "statistics computation failed"))?);
    }
    let st = &of_layers[layer];
    e.stars.clear();
    let finder = e.starfinder;
    let lay = Layer {
        data: &planes[layer],
        width,
        height,
        mono: channels == 1,
        ushort: depth != Depth::Float,
        byte: depth == Depth::Byte,
        median: st.median,
        bgnoise: st.bgnoise,
        max: st.max,
        norm_value: st.norm_value,
    };
    let stars = astrot_register::find_stars(&lay, layer, &finder, None).stars;
    if stars.is_empty() {
        return Ok(Outcome::msg("No star found"));
    }
    let values: Vec<f32> = of_layers
        .iter()
        .map(|s| {
            let value = s.median + knoise * s.bgnoise;
            if depth == Depth::Float { value as f32 } else { value.round().clamp(0.0, 65535.0) as f32 }
        })
        .collect();
    let mut written = 0usize;
    for star in &stars {
        let radius = astrot_register::star_radius(star, st.bgnoise, st.median + st.bgnoise);
        let ymin = 0.max(round_to_int(star.ypos - radius - 1.0));
        let ymax = (height as i32 - 1).min(round_to_int(star.ypos + radius));
        let xmin = 0.max(round_to_int(star.xpos - radius - 1.0));
        let xmax = (width as i32 - 1).min(round_to_int(star.xpos + radius));
        for y in ymin..=ymax {
            let dy = star.ypos - f64::from(y) - 0.5;
            let row = height - 1 - y as usize;
            for x in xmin..=xmax {
                let dx = star.xpos - f64::from(x) - 0.5;
                if (dx * dx + dy * dy).sqrt() <= radius {
                    for (plane, value) in planes.iter_mut().zip(&values) {
                        plane[row * width + x as usize] = *value;
                    }
                    written += 1;
                }
            }
        }
    }
    for (c, plane) in planes.into_iter().enumerate() {
        let samples = if depth == Depth::Float {
            Samples::Floats(plane)
        } else {
            Samples::Words(crate::parx::map_collect(&plane[..], |&x| x.round().clamp(0.0, 65535.0) as u16))
        };
        cfa::set_plan_plane(e.image_mut()?, c, &samples);
    }
    Ok(Outcome::msg(format!("Erased {} stars ({} pixels written).", stars.len(), written)))
}

pub(super) fn specs() -> Vec<CommandSpec> {
    use Origin::*;
    vec![
        CommandSpec {
            name: "findstar",
            aliases: &[],
            usage: "findstar [-out=] [-layer=] [-maxstars=]",
            summary: "Detect stars (peak finder + PSF fits); -out= writes the star list",
            origins: &[Engine, Application],
            needs_image: true,
            records_history: false,
            parse: parse_findstar,
            exec: exec_findstar,
            params: &[],
        },
        CommandSpec {
            name: "ssr",
            aliases: &[],
            usage: "ssr [knoise]",
            summary: "Erase the detected stars with a disc at median + knoise * noise",
            origins: &[Engine],
            needs_image: true,
            records_history: false,
            parse: parse_ssr,
            exec: exec_ssr,
            params: &[],
        },
        CommandSpec {
            name: "star_analysis",
            aliases: &[],
            usage: "star_analysis [-channel=] [-list]",
            summary: "Star analysis: count and describe the stars (HQ detection)",
            origins: &[Application],
            needs_image: true,
            records_history: false,
            parse: parse_star_analysis,
            exec: exec_star_analysis,
            params: &[],
        },
        CommandSpec {
            name: "star_stats",
            aliases: &[],
            usage: "star_stats [-sigma=5] [-minarea=5]",
            summary: "Star Analysis: the stars of the luminance by connected regions, with flux, HFR and axes",
            origins: &[Application],
            needs_image: true,
            records_history: false,
            parse: parse_star_stats,
            exec: exec_star_stats,
            params: &[],
        },
        CommandSpec {
            name: "aberration_inspector",
            aliases: &[],
            usage: "aberration_inspector [-grid=3] [-crop=256]",
            summary: "Aberration Inspector: the stars and the mean FWHM of every region of the grid, corners, edges and center",
            origins: &[Application],
            needs_image: true,
            records_history: false,
            parse: parse_aberration,
            exec: exec_aberration,
            params: &[],
        },
        CommandSpec {
            name: "psf",
            aliases: &[],
            usage: "psf [channel]",
            summary: "PSF: fit the star of the selection and measure it (aperture photometry)",
            origins: &[Engine],
            needs_image: true,
            records_history: false,
            parse: parse_psf,
            exec: exec_psf,
            params: &[],
        },
        CommandSpec {
            name: "seqpsf",
            aliases: &[],
            usage: "seqpsf sequencename [channel] [{ -at=x,y | -wcs=ra,dec }] [-followstar]",
            summary: "PSF on every frame of a sequence: fit and photometry of one star",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: parse_seqpsf,
            exec: exec_seqpsf,
            params: &[],
        },
        CommandSpec {
            name: "setmag",
            aliases: &[],
            usage: "setmag magnitude",
            summary: "Measure the star of the selection and give it that magnitude",
            origins: &[Engine],
            needs_image: true,
            records_history: false,
            parse: parse_setmag,
            exec: exec_setmag,
            params: &[],
        },
        CommandSpec {
            name: "unsetmag",
            aliases: &[],
            usage: "unsetmag",
            summary: "Magnitudes are printed relative again",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: no_args,
            exec: exec_unsetmag,
            params: &[],
        },
        CommandSpec {
            name: "seqsetmag",
            aliases: &[],
            usage: "seqsetmag magnitude [sequencename]",
            summary: "Reference magnitude of the sequence measured by seqpsf",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: parse_seqsetmag,
            exec: exec_seqsetmag,
            params: &[],
        },
        CommandSpec {
            name: "sequnsetmag",
            aliases: &[],
            usage: "sequnsetmag",
            summary: "Forget the reference magnitude of the sequence",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: no_args,
            exec: exec_sequnsetmag,
            params: &[],
        },
        CommandSpec {
            name: "clearstar",
            aliases: &[],
            usage: "clearstar",
            summary: "Forget the star list of the loaded image",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: no_args,
            exec: exec_clearstar,
            params: &[],
        },
        CommandSpec {
            name: "setphot",
            aliases: &[],
            usage: "setphot [-inner=] [-outer=] [-aperture=] [-gain=] [-min_val=] [-max_val=] [-dyn_ratio=]",
            summary: "Aperture photometry settings of psf and seqpsf",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: parse_setphot,
            exec: exec_setphot,
            params: &[],
        },
        CommandSpec {
            name: "setfindstar",
            aliases: &[],
            usage: "setfindstar [reset] [-radius=] [-sigma=] [-roundness=] [-focal=] [-pixelsize=] [-convergence=] [-gaussian|-moffat] [-minbeta=] [-relax=on|off] [-minA=] [-maxA=] [-maxR=]",
            summary: "Star detection parameters for findstar and registration",
            origins: &[Engine],
            needs_image: false,
            records_history: false,
            parse: parse_setfindstar,
            exec: exec_setfindstar,
            params: &[],
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A mono frame with one Gaussian star on a flat background.
    fn frame_with_one_star(size: usize, centre: f64, amplitude: f32) -> Image {
        let mut img = Image::new(size, size, 1).expect("a frame");
        let plane = img.plane_mut(0).expect("the layer");
        for y in 0..size {
            for x in 0..size {
                let dx = x as f64 - centre;
                let dy = y as f64 - centre;
                let star = amplitude * (-(dx * dx + dy * dy) / (2.0 * 1.5 * 1.5)).exp() as f32;
                plane[y * size + x] = 0.1 + star;
            }
        }
        img
    }

    /// `ssr`: the disc of the detected star is painted with `median + knoise * noise`, the rest
    /// of the frame is untouched.
    #[test]
    fn ssr_erases_the_detected_star_with_the_reference_value() {
        let mut e = crate::Engine::new();
        let size = 41;
        e.image = Some(frame_with_one_star(size, 20.0, 0.8));
        let before = e.image.as_ref().expect("image").data().to_vec();
        let out = e.exec_line("ssr").expect("the star removal runs");
        assert!(out.messages.iter().any(|m| m.starts_with("Erased 1 star")), "{:?}", out.messages);
        let after = e.image.as_ref().expect("image").data().to_vec();
        // The centre of the star loses its signal: it is painted with a value near the
        // background, not kept at 0.9.
        assert!(after[20 * size + 20] < 0.5, "{}", after[20 * size + 20]);
        assert!(after[20 * size + 20] < before[20 * size + 20]);
        // A corner far from the star is untouched.
        assert_eq!(after[0], before[0]);
        assert_eq!(after[size * size - 1], before[size * size - 1]);
    }

    /// `ssr`: the disc is painted on the row the display coordinate of the star names, the plane
    /// row `h - 1 - ypos` of the row table of `ssr_internal`. The star sits in the middle of a
    /// frame large enough to hold the whole disc: the centroid of the pixels written is the
    /// centroid of the star, while the two off-by-one readings `h - y` / `y - 1` of the old inline
    /// copy put it one row away.
    #[test]
    fn ssr_paints_the_star_on_its_own_row() {
        let (w, h) = (81usize, 81usize);
        let (cx, cy) = (40.0f64, 40.0f64);
        let mut img = Image::new(w, h, 1).expect("a frame");
        {
            let plane = img.plane_mut(0).expect("the plane");
            for y in 0..h {
                for x in 0..w {
                    let (dx, dy) = (x as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
                    plane[y * w + x] = (0.1 + 0.8 * (-(dx * dx + dy * dy) / (2.0 * 1.5 * 1.5)).exp()) as f32;
                }
            }
        }
        let mut e = crate::Engine::new();
        e.image = Some(img);
        let before = e.image.as_ref().expect("image").data().to_vec();
        let out = e.exec_line("ssr").expect("the star removal runs");
        assert!(out.messages.iter().any(|m| m.starts_with("Erased 1 star")), "{:?}", out.messages);
        let after = e.image.as_ref().expect("image").data().to_vec();
        // the centroid of the star as it was drawn, and of the pixels the removal wrote
        let (mut srow, mut sw) = (0.0f64, 0.0f64);
        let (mut prow, mut pn) = (0.0f64, 0.0f64);
        for y in 0..h {
            for x in 0..w {
                let v = before[y * w + x];
                if v > 0.1001 {
                    srow += y as f64 * f64::from(v - 0.1);
                    sw += f64::from(v - 0.1);
                }
                if (v - after[y * w + x]).abs() > 1e-4 {
                    prow += y as f64;
                    pn += 1.0;
                }
            }
        }
        assert!(pn > 10.0, "the star is painted ({pn} pixels)");
        let (star, painted) = (srow / sw, prow / pn);
        assert!((painted - star).abs() < 0.6, "the disc is painted on the row of the star ({star:.2}), not at {painted:.2}");
    }

    /// `ssr` on a WORD frame: the statistics of the layer are in ADU, so the value painted is
    /// `round_to_WORD(median + knoise * noise)` in ADU and the samples stay integers. Reading the
    /// normalised samples with ADU statistics would write a white value over the star.
    #[test]
    fn ssr_keeps_the_units_of_a_word_frame() {
        let (w, h) = (41usize, 41usize);
        let mut img = Image::new(w, h, 1).expect("a frame");
        {
            let plane = img.plane_mut(0).expect("the plane");
            for y in 0..h {
                for x in 0..w {
                    let dx = x as f64 - 20.0;
                    let dy = y as f64 - 20.0;
                    let adu = 4096.0 + 60000.0 * (-(dx * dx + dy * dy) / (2.0 * 1.5 * 1.5)).exp();
                    plane[y * w + x] = (adu.min(65535.0) / 65535.0) as f32;
                }
            }
        }
        img.meta.source_format = Some(astrot_core::SampleFormat::U16);
        let mut e = crate::Engine::new();
        e.image = Some(img);
        e.exec_line("ssr").expect("the star removal runs");
        let plane = e.image.as_ref().expect("image").plane(0).expect("plane").to_vec();
        // the background is 4096 ADU: the star is replaced by a value near it, never by white
        assert!(plane[20 * w + 20] < 0.08, "{}", plane[20 * w + 20]);
        assert!((plane[20 * w + 20] - 4096.0 / 65535.0).abs() < 0.01, "{}", plane[20 * w + 20]);
    }

    /// The coefficient is the only argument and may be negative, as the reference takes it.
    #[test]
    fn ssr_parses_the_noise_coefficient() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(parse_ssr(&a(&[])).expect("the default")["knoise"], -0.1);
        assert_eq!(parse_ssr(&a(&["-0.5"])).expect("the argument")["knoise"], -0.5);
        assert_eq!(parse_ssr(&a(&["0.25"])).expect("the argument")["knoise"], 0.25);
        assert!(parse_ssr(&a(&["abc"])).is_err());
        assert!(parse_ssr(&a(&["1", "2"])).is_err());
    }

    #[test]
    fn findstar_arguments() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let p: FindstarParams = de(&parse_findstar(&a(&["-out=s.lst", "-maxstars=150"])).unwrap()).unwrap();
        assert_eq!(p.out.as_deref(), Some("s.lst"));
        assert_eq!(p.maxstars, 150);
        assert!(parse_findstar(&a(&["-maxstars=50"])).is_err());
        assert!(parse_findstar(&a(&["-foo"])).is_err());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod psf_tests {
    use super::*;

    /// A float image with one Gaussian star (`sigma` 1.6, amplitude 0.5) at the centre, on a
    /// sky of 0.05.
    fn star_image(channels: usize) -> Image {
        let n = 64usize;
        let mut img = Image::new(n, n, channels).expect("the image");
        for plane in img.planes_mut() {
            for (i, v) in plane.iter_mut().enumerate() {
                let (x, y) = (i % n, i / n);
                let dx = x as f64 + 0.5 - 32.0;
                let dy = y as f64 + 0.5 - 32.0;
                *v = 0.05 + 0.5 * (-(dx * dx + dy * dy) / (2.0 * 1.6 * 1.6)).exp() as f32;
            }
        }
        img
    }

    fn whole(side: usize) -> Selection {
        Selection { x: 0, y: 0, w: side, h: side }
    }

    /// `psf`: the star of the selection is fitted and measured, and the report is the engine's.
    #[test]
    fn the_psf_of_a_synthetic_star() {
        let mut e = crate::Engine::new();
        e.image = Some(star_image(1));
        e.selection = Some(whole(64));
        let out = e.exec_line("psf").expect("the psf runs");
        let text = out.messages.join("\n");
        assert!(text.contains("PSF photometry Result (Gaussian, monochrome channel)"), "{text}");
        assert!(text.contains("x0=32.00px"), "{text}");
        assert!(text.contains("y0=32.00px"), "{text}");
        // sigma 1.6 is a full width of 3.77 pixels, and the star is round.
        assert!(text.contains("FWHMx=3.77px"), "{text}");
        assert!(text.contains("FWHMy=3.77px"), "{text}");
        assert!(text.contains("r=1.00"), "{text}");
        assert!(text.contains("Magnitude (relative)"), "{text}");
        // 2 pi A sigma^2 = 8.0425, the sky taken away by the annulus.
        let mag = text.split("m=").nth(1).expect("the magnitude").split('\u{b1}').next().expect("the value");
        let mag: f64 = mag.trim().parse().expect("a number");
        assert!((mag + 2.2648).abs() < 0.01, "{mag}");
        let snr = text.split("SNR=").nth(1).expect("the ratio").split("dB").next().expect("the value");
        let snr: f64 = snr.trim().parse().expect("a number");
        assert!(snr > 25.0, "{snr}");
        assert!(text.contains("(Good)"), "{text}");
    }

    /// The background and the amplitude of the fit, and the root mean square error of a star
    /// that is exactly a Gaussian: the model is the data.
    #[test]
    fn the_background_and_the_amplitude_are_the_ones_of_the_image() {
        let mut e = crate::Engine::new();
        e.image = Some(star_image(1));
        e.selection = Some(whole(64));
        let text = e.exec_line("psf").expect("the psf runs").messages.join("\n");
        let b = text.split("B=").nth(1).expect("the background").lines().next().expect("the value");
        assert!((b.trim().parse::<f64>().expect("a number") - 0.05).abs() < 1e-4, "{b}");
        let a = text.split("A=").nth(1).expect("the amplitude").lines().next().expect("the value");
        assert!((a.trim().parse::<f64>().expect("a number") - 0.5).abs() < 5e-3, "{a}");
        let rmse = text.split("RMSE=").nth(1).expect("the error").trim();
        assert!(rmse.starts_with("1."), "{rmse}");
    }

    /// A colour image needs the channel in the line: there is nobody to display one.
    #[test]
    fn a_colour_image_needs_the_channel() {
        let mut e = crate::Engine::new();
        e.image = Some(star_image(3));
        e.selection = Some(whole(64));
        let err = e.exec_line("psf").expect_err("no channel was given");
        assert!(format!("{err}").contains("use -channel argument"), "{err}");
        let text = e.exec_line("psf 1").expect("the green channel").messages.join("\n");
        assert!(text.contains("green channel"), "{text}");
        assert!(e.exec_line("psf 3").is_err(), "there is no fourth channel");
        assert!(e.exec_line("psf x").is_err(), "not a number");
    }

    /// `psf` with an argument that is not a channel number: `process_psf` reads it with
    /// `g_ascii_strtoull` and refuses the line (`word[1] == next`), on a monochrome frame too,
    /// where the colour check before it does not run. The parser used to record the bad argument
    /// and nobody read it, so the fit of the first channel went ahead instead of failing.
    #[test]
    fn psf_refuses_an_argument_that_is_not_a_channel() {
        let mut e = crate::Engine::new();
        e.image = Some(star_image(1));
        e.selection = Some(whole(64));
        let err = e.exec_line("psf x").expect_err("not a channel number");
        assert!(format!("{err}").contains("starting from 0 for red"), "{err}");
        assert!(e.exec_line("psf -1").is_err(), "a dash is not a digit either");
        // a number that is a channel still works
        assert!(e.exec_line("psf 0").is_ok(), "the only channel of a mono frame");
    }

    /// Without a selection, or with one that is too large, there is nothing to fit.
    #[test]
    fn the_selection_is_what_is_measured() {
        let mut e = crate::Engine::new();
        e.image = Some(star_image(1));
        let err = e.exec_line("psf").expect_err("there is no selection");
        assert!(format!("{err}").contains("Select an area first"), "{err}");
        e.image = Some(Image::new(400, 400, 1).expect("the image"));
        e.selection = Some(whole(400));
        let err = e.exec_line("psf").expect_err("the selection is too large");
        assert!(format!("{err}").contains("too large"), "{err}");
    }

    /// `setphot`: the settings of the annulus and of the aperture, and the summary the engine prints.
    #[test]
    fn setphot_changes_the_measurement() {
        let mut e = crate::Engine::new();
        let out = e.exec_line("setphot -inner=15 -outer=25 -aperture=8 -gain=1.5").expect("the settings");
        let text = out.messages.join("\n");
        assert!(text.contains("Local background annulus radius: 15.0 to 25.0, aperture: 8.0 (forced)"), "{text}");
        assert!(text.contains("gain: 1.5 e-/ADU"), "{text}");
        assert_eq!(e.prefs.get("photometry.inner").map(String::as_str), Some("15"));
        assert_eq!(e.prefs.get("photometry.outer").map(String::as_str), Some("25"));
        assert_eq!(e.prefs.get("photometry.gain").map(String::as_str), Some("1.5"));

        // The dynamic aperture: the radius follows the half width of the star.
        let out = e.exec_line("setphot -dyn_ratio=3").expect("the settings");
        let text = out.messages.join("\n");
        assert!(text.contains("dynamic aperture: 3.0 (times the half-FWHM)"), "{text}");
        assert_eq!(e.prefs.get("photometry.force_radius").map(String::as_str), Some("false"));

        // The inner radius has to stay below the outer one.
        let err = e.exec_line("setphot -inner=40").expect_err("the radii are wrong");
        assert!(format!("{err}").contains("Inner radius value must be less than outer"), "{err}");
        let err = e.exec_line("setphot -min_val=60000 -max_val=100").expect_err("the limits are wrong");
        assert!(format!("{err}").contains("minimum value must be smaller"), "{err}");
        assert!(e.exec_line("setphot -nonsense").is_err(), "an unknown option");
        assert!(e.exec_line("setphot -inner=abc").is_err(), "not a number");
    }

    /// The aperture of the settings is the one `psf` sums the flux on: a narrow one keeps part
    /// of the star out of the measurement.
    #[test]
    fn the_settings_reach_the_measurement() {
        let mut e = crate::Engine::new();
        e.image = Some(star_image(1));
        e.selection = Some(whole(64));
        let wide = e.exec_line("psf").expect("the psf runs").messages.join("\n");
        e.exec_line("setphot -aperture=2").expect("the settings");
        let tight = e.exec_line("psf").expect("the psf runs").messages.join("\n");
        let mag = |t: &str| -> f64 {
            t.split("m=").nth(1).expect("the magnitude").split('\u{b1}').next().expect("the value").trim().parse().expect("a number")
        };
        assert!((mag(&wide) - mag(&tight)).abs() > 0.5, "{} vs {}", mag(&wide), mag(&tight));
    }

    // ----------------------------------------------------------------- seqpsf

    /// Three frames of `side` x `side` with one Gaussian star each, written to `dir` as a
    /// regular sequence. The star of frame `i` is at the displayed position `(px, py + i step)`,
    /// which is what `-at=` counts.
    fn star_sequence(dir: &std::path::Path, side: usize, px: f64, py: f64, step: f64) -> Sequence {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).expect("the directory");
        for i in 0..3 {
            let mut img = Image::new(side, side, 1).expect("the image");
            // FITS rows are counted from the bottom: the display row is the image turned over.
            let cy = side as f64 - (py + i as f64 * step);
            for (k, v) in img.planes_mut().next().expect("the plane").iter_mut().enumerate() {
                let (x, y) = (k % side, k / side);
                let dx = x as f64 + 0.5 - px;
                let dy = y as f64 + 0.5 - cy;
                *v = 0.05 + 0.5 * (-(dx * dx + dy * dy) / (2.0 * 1.6 * 1.6)).exp() as f32;
            }
            let path = dir.join(format!("psf_{i:05}.fit"));
            astrot_fits::write_image(&path, &img, astrot_core::SampleFormat::U16).expect("the frame");
        }
        astrot_seq::create_one_regular_seq(dir, "psf_", ".fit").expect("the sequence").expect("three frames")
    }

    fn seq_engine(dir: &std::path::Path) -> crate::Engine {
        let mut e = crate::Engine::new();
        e.cwd = dir.to_path_buf();
        e
    }

    /// `seqpsf`: the star of the box is measured on every frame, and the report of the engine is
    /// printed once, for the first frame that has a star.
    #[test]
    fn the_psf_of_every_frame_of_a_sequence() {
        let dir = std::env::temp_dir().join(format!("astrot_seqpsf_{}", std::process::id()));
        star_sequence(&dir, 128, 64.0, 64.0, 0.0);
        let mut e = seq_engine(&dir);
        let out = e.exec_line("seqpsf psf_ -at=64,64").expect("the sequence runs");
        let text = out.messages.join("\n");
        assert!(text.contains("Running the PSF on the sequence, layer 0"), "{text}");
        assert!(text.contains("Photometry for star at 64.0, 64.0 in image 0"), "{text}");
        let data = out.data.expect("the data");
        assert_eq!(data["frames"], 3, "{data}");
        assert_eq!(data["failed"], 0, "{data}");
        let psf = data["psf"].as_array().expect("the list");
        assert_eq!(psf.len(), 3);
        for (i, p) in psf.iter().enumerate() {
            assert_eq!(p["image"], i);
            assert!((p["x"].as_f64().expect("x") - 64.0).abs() < 0.05, "{p}");
            assert!((p["y"].as_f64().expect("y") - 64.0).abs() < 0.05, "{p}");
            assert!((p["magnitude"].as_f64().expect("the magnitude") + 14.3046).abs() < 0.02, "{p}");
        }
        // The engine clears the selection once the sequence has been walked through.
        assert!(e.selection.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With `-followstar` the box slides onto the star that was found in the previous frame,
    /// so a star that drifts away from the first box is measured all the same.
    #[test]
    fn with_followstar_the_box_follows_the_star() {
        let dir = std::env::temp_dir().join(format!("astrot_seqpsf_follow_{}", std::process::id()));
        star_sequence(&dir, 128, 32.0, 32.0, 6.0);
        let mut e = seq_engine(&dir);
        // A box of eighteen pixels: aperture 3, inner radius 4 and outer radius 6.
        e.exec_line("setphot -aperture=3 -inner=4 -outer=6").expect("the settings");
        // Without it the box stays where the star of the first frame was, and the star of the
        // third one has walked out of it.
        let out = e.exec_line("seqpsf psf_ -at=32,32").expect("the sequence runs");
        let text = out.messages.join("\n");
        assert!(!text.contains("Photometry analysis failed for image 0"), "{text}");
        assert!(text.contains("Photometry analysis failed for image 2"), "{text}");

        let out = e.exec_line("seqpsf psf_ -at=32,32 -followstar").expect("the sequence runs");
        let text = out.messages.join("\n");
        assert!(text.contains("sliding selection area"), "{text}");
        assert!(!text.contains("Photometry analysis failed"), "{text}");
        let data = out.data.expect("the data");
        assert_eq!(data["failed"], 0, "{text}");
        let psf = data["psf"].as_array().expect("the list");
        assert_eq!(psf.len(), 3, "{text}");
        for (i, p) in psf.iter().enumerate() {
            assert!((p["y"].as_f64().expect("y") - (32.0 + 6.0 * i as f64)).abs() < 0.2, "{p}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What `seqpsf` refuses: no sequence, no star position, a position outside the image.
    #[test]
    fn seqpsf_refuses_what_it_cannot_measure() {
        let dir = std::env::temp_dir().join(format!("astrot_seqpsf_bad_{}", std::process::id()));
        star_sequence(&dir, 128, 64.0, 64.0, 0.0);
        let mut e = seq_engine(&dir);
        let err = e.exec_line("seqpsf").expect_err("no sequence was given");
        assert!(format!("{err}").contains("Sequence name is required"), "{err}");
        let err = e.exec_line("seqpsf psf_").expect_err("no star was given");
        assert!(format!("{err}").contains("Layer and star position arguments are required"), "{err}");
        let err = e.exec_line("seqpsf psf_ -at=5,5").expect_err("the star is on the edge");
        assert!(format!("{err}").contains("not in the image"), "{err}");
        let err = e.exec_line("seqpsf psf_ -nonsense").expect_err("an unknown argument");
        assert!(format!("{err}").contains("Invalid argument"), "{err}");
        // A selection is a star position like any other, but it must not be too large.
        e.selection = Some(Selection { x: 0, y: 0, w: 128, h: 128 });
        let out = e.exec_line("seqpsf psf_").expect("the sequence runs");
        assert_eq!(out.data.expect("the data")["frames"], 3, "{:?}", out.messages);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `seqpsf` reads the rows of its window: the sequence, the layer, the position of the star
    /// and the follow flag are the line of the command.
    #[test]
    fn seqpsf_reads_the_rows_of_its_window() {
        let dir = std::env::temp_dir().join(format!("astrot_seqpsf_rows_{}", std::process::id()));
        star_sequence(&dir, 128, 64.0, 64.0, 0.0);
        let mut e = seq_engine(&dir);
        let v = json!({ "seq": "psf_", "channel": 0, "at": "64,64", "followstar": false });
        let out = e.exec_json("seqpsf", &v).expect("the rows of the window run the command");
        assert_eq!(out.data.expect("the data")["frames"], 3, "{:?}", out.messages);
        // Without a sequence the window is still refused exactly as the line is.
        let v = json!({ "seq": "", "channel": 0, "at": "", "followstar": false });
        let err = e.exec_json("seqpsf", &v).expect_err("no sequence");
        assert!(format!("{err}").contains("Sequence name is required"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `setfindstar` reads the rows of its window: every setting of the search is a field, and a
    /// value out of range is reported as the line reports it.
    #[test]
    fn setfindstar_reads_the_rows_of_its_window() {
        let mut e = crate::Engine::new();
        let v = json!({
            "reset": false, "radius": 9, "sigma": 2.0, "minbeta": 1.5, "profile": "moffat",
            "roundness": 0.5, "focal": 0.0, "pixelsize": 0.0, "relax": "off",
            "convergence": 1, "mina": 0.0, "maxa": 0.0, "maxr": 1.0
        });
        let out = e.exec_json("setfindstar", &v).expect("the rows of the window run the command");
        assert_eq!(e.starfinder.radius, 9);
        assert_eq!(e.starfinder.profile, Profile::Moffat);
        assert!(out.messages.iter().any(|m| m == "radius = 9"), "{:?}", out.messages);
        let mut bad = v.clone();
        bad["radius"] = json!(99);
        let err = e.exec_json("setfindstar", &bad).expect_err("a radius out of range");
        assert!(format!("{err}").contains("Radius must be between 3 and 50"), "{err}");
    }

    /// `setmag`: the star of the selection is measured, and what it takes to call it the
    /// magnitude of the line is kept, so every magnitude printed afterwards is a true reduced
    /// one; `unsetmag` takes it away.
    #[test]
    fn setmag_gives_the_star_of_the_selection_its_magnitude() {
        let mut e = crate::Engine::new();
        e.image = Some(star_image(1));
        e.selection = Some(whole(64));
        let out = e.exec_line("setmag 12.5").expect("setmag runs");
        let text = out.messages.join("\n");
        let offset = out.data.as_ref().expect("the data")["offset"].as_f64().expect("the offset");
        // The relative magnitude of the synthetic star, and what it takes to call it 12.5.
        assert!((offset - 14.7648).abs() < 0.01, "{offset}");
        let relative = 12.5 - offset;
        assert!(
            text.contains(&format!("Relative magnitude: {relative:.3}, True reduced magnitude: 12.500, Offset: {offset:.3}")),
            "{text}"
        );
        assert_eq!(e.photometry.offset, offset);
        // From then on the report of `psf` gives the magnitude the star was said to have.
        let text = e.exec_line("psf").expect("the psf runs").messages.join("\n");
        assert!(text.contains("Magnitude (true reduced)"), "{text}");
        let mag = text.split("m=").nth(1).expect("the magnitude").split('\u{b1}').next().expect("the value");
        assert!((mag.trim().parse::<f64>().expect("a number") - 12.5).abs() < 0.001, "{mag}");
        // `unsetmag` takes the offset away, and the magnitudes are relative ones again.
        e.exec_line("unsetmag").expect("unsetmag runs");
        assert_eq!(e.photometry.offset, 0.0);
        let text = e.exec_line("psf").expect("the psf runs").messages.join("\n");
        assert!(text.contains("Magnitude (relative)"), "{text}");
        // A magnitude that is not a number is refused before anything is measured.
        assert!(e.exec_line("setmag bright").is_err());
        assert!(e.exec_line("setmag").is_err());
    }

    /// the display to FITS conversion + `pix2wcs2`: the centre of the frame maps to the tangent point and a
    /// step to the right walks down the right ascension, which the matrix says decreases.
    #[test]
    fn a_detector_position_reaches_the_sky_through_the_solution() {
        let mut m = astrot_core::Metadata::default();
        for (k, v) in [
            ("CRVAL1", 100.0),
            ("CRVAL2", 20.0),
            ("CRPIX1", 100.0),
            ("CRPIX2", 100.0),
            ("CD1_1", -1.0 / 3600.0),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 1.0 / 3600.0),
        ] {
            m.set(k, astrot_core::CardValue::Real(v), "");
        }
        let wcs = astrot_core::wcs::Wcs::from_meta(&m).expect("a solution");
        // The rows are flipped and the detector grid starts half a pixel before the FITS one:
        // the centre of a 200 pixel tall frame lands on the reference pixel of the solution.
        let (ra, dec) = sky_position(&wcs, 99.5, 100.5, 200).expect("a position");
        assert!((ra - 100.0).abs() < 1e-9, "ra {ra}");
        assert!((dec - 20.0).abs() < 1e-9, "dec {dec}");
        // Half a pixel to the left is half an arc second of tangent-plane offset, which at a
        // declination of twenty degrees is a little more on the right ascension.
        let (ra_half, _) = sky_position(&wcs, 99.0, 100.5, 200).expect("a position");
        let expected = 0.5 / 3600.0 / (20.0f64.to_radians().cos());
        assert!((ra_half - 100.0 - expected).abs() < 1e-9, "ra {ra_half}");
        // Ten pixels further right is ten arc seconds of tangent-plane offset less right
        // ascension, which the declination of the field stretches.
        let (ra2, _) = sky_position(&wcs, 109.5, 100.5, 200).expect("a position");
        let ten = 10.0 / 3600.0 / (20.0f64.to_radians().cos());
        assert!((ra - ra2 - ten).abs() < 1e-9, "{}", ra - ra2);
    }

    /// A frame without a solution of its own lands on the sky through its homography: a pure
    /// shift moves the star in the reference, and the reference names the position.
    #[test]
    fn a_homography_moves_a_star_onto_the_reference_sky() {
        let mut m = astrot_core::Metadata::default();
        for (k, v) in [
            ("CRVAL1", 10.0),
            ("CRVAL2", 2.0),
            ("CRPIX1", 50.0),
            ("CRPIX2", 50.0),
            ("CD1_1", -1.0 / 3600.0),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 1.0 / 3600.0),
        ] {
            m.set(k, astrot_core::CardValue::Real(v), "");
        }
        let wcs = astrot_core::wcs::Wcs::from_meta(&m).expect("a solution");
        let shift = [1.0, 0.0, 4.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        let eye = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        // Without a homography the star keeps its own position.
        let plain = Equatorial { wcs: wcs.clone(), transform: None, height: 100 };
        let moved = Equatorial { wcs: wcs.clone(), transform: Some((shift, eye)), height: 100 };
        let direct = equatorial_of(&plain, 45.5, 50.0).expect("a position");
        let through = equatorial_of(&moved, 45.5, 50.0).expect("a position");
        let reference = sky_position(&wcs, 49.5, 50.0, 100).expect("a position");
        assert!((through.0 - reference.0).abs() < 1e-9 && (through.1 - reference.1).abs() < 1e-9);
        assert!((direct.0 - through.0).abs() > 1e-6, "the four pixels matter");
    }

    /// `seqfindstar` names the stars of a frame that has no solution of its own by carrying them
    /// onto the plate solved reference with the homography of the registration.
    #[test]
    fn the_sequence_names_the_stars_through_the_registration_homography() {
        let dir = std::env::temp_dir().join(format!("astrot_seq_eq_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the directory");
        let mut solved = star_image(1);
        for (k, v) in [
            ("CRVAL1", 100.0),
            ("CRVAL2", 20.0),
            ("CRPIX1", 32.5),
            ("CRPIX2", 32.5),
            ("CD1_1", -1.0 / 3600.0),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 1.0 / 3600.0),
        ] {
            solved.meta.set(k, astrot_core::CardValue::Real(v), "");
        }
        for (k, v) in [("CTYPE1", "RA---TAN"), ("CTYPE2", "DEC--TAN")] {
            solved.meta.set(k, astrot_core::CardValue::Str(v.into()), "");
        }
        // The second frame shows the same field four pixels to the left and carries no solution.
        let mut shifted = star_image(1);
        {
            let plane = shifted.plane_mut(0).expect("the layer");
            let original = plane.to_vec();
            for y in 0..64 {
                for x in 0..64 {
                    plane[y * 64 + x] = original[y * 64 + (x + 4).min(63)];
                }
            }
        }
        astrot_io::save(dir.join("s_00001.fit"), &solved, &astrot_io::SaveOptions::default()).expect("the reference");
        astrot_io::save(dir.join("s_00002.fit"), &shifted, &astrot_io::SaveOptions::default()).expect("the frame");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.exec_line("link s").expect("the sequence");
        let mut seq = astrot_seq::Sequence::read(dir.join("s_.seq")).expect("the sequence file");
        seq.reference_image = 0;
        seq.nb_layers = 1;
        let mut regs = vec![astrot_seq::seqfile::RegParam::default(); 2];
        // H of the second frame maps its grid onto the reference: the stars are four pixels left.
        regs[1].h = [1.0, 0.0, -4.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        seq.regparam = vec![Some(regs)];
        seq.write().expect("the sequence is rewritten");

        e.exec_line("seqfindstar s_").expect("seqfindstar runs");
        let read = |stem: &str| -> Vec<(f64, f64)> {
            let text = std::fs::read_to_string(dir.join("cache").join(format!("{stem}.lst"))).expect("the list");
            text.lines()
                .filter(|l| !l.starts_with('#'))
                .map(|l| {
                    let cols: Vec<&str> = l.split('\t').collect();
                    (cols[16].trim().parse::<f64>().unwrap(), cols[17].trim().parse::<f64>().unwrap())
                })
                .collect()
        };
        let first = read("s_00001");
        assert!(!first.is_empty(), "the reference has stars");
        for (ra, dec) in &first {
            assert!((ra - 100.0).abs() < 0.02 && (dec - 20.0).abs() < 0.02, "reference star {ra} {dec}");
        }
        let second = read("s_00002");
        assert!(!second.is_empty(), "the shifted frame has stars");
        for (ra, dec) in &second {
            assert!(*ra < 9.0e9, "the homography named the star: {ra}");
            assert!((ra - 100.0).abs() < 0.02 && (dec - 20.0).abs() < 0.02, "frame star {ra} {dec}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The stars read back from the list of a frame are those found on it, digit by digit, and a
    /// list searched with other limits is not taken.
    #[test]
    fn the_cached_stars_are_those_that_were_found() {
        let list = std::env::temp_dir().join(format!("astrot_exact_{}.lst", std::process::id()));
        let e = crate::Engine::new();
        let found = detect_frame(&e, &star_image(1), 0, 50, Some(&list)).expect("the detection").stars;
        assert!(!found.is_empty());
        let read = read_star_list(&list, &e.starfinder, 50, 0).expect("the list");
        let of = |s: &[astrot_register::PsfStar]| -> Vec<_> {
            s.iter().map(|s| (s.xpos, s.ypos, s.a, s.b, s.fwhmx, s.fwhmy, s.angle, s.rmse, s.mag)).collect()
        };
        assert_eq!(of(&read), of(&found));
        assert!(read_star_list(&list, &e.starfinder, 20, 0).is_none());
        let _ = std::fs::remove_file(&list);
    }

    /// A plate solved frame writes the sky position of every star in its list; a frame without a
    /// solution writes the invalid marker of the reference.
    #[test]
    fn the_star_list_carries_the_sky_positions_of_a_plate_solved_frame() {
        let dir = std::env::temp_dir().join(format!("astrot_eq_lst_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the directory");
        let column = |name: &str, idx: usize| -> f64 {
            let text = std::fs::read_to_string(dir.join(name)).expect("the list");
            text.lines()
                .find(|l| !l.starts_with('#'))
                .expect("a star")
                .split('\t')
                .nth(idx)
                .expect("the column")
                .trim()
                .parse::<f64>()
                .expect("a number")
        };
        let mut solved = star_image(1);
        for (k, v) in [
            ("CRVAL1", 100.0),
            ("CRVAL2", 20.0),
            ("CRPIX1", 32.5),
            ("CRPIX2", 32.5),
            ("CD1_1", -1.0 / 3600.0),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 1.0 / 3600.0),
        ] {
            solved.meta.set(k, astrot_core::CardValue::Real(v), "");
        }
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.selection = Some(whole(64));
        e.image = Some(solved);
        e.exec_line("findstar -out=solved.lst").expect("findstar runs");
        let (ra, dec) = (column("solved.lst", 16), column("solved.lst", 17));
        assert!((ra - 100.0).abs() < 0.02, "the right ascension of the star: {ra}");
        assert!((dec - 20.0).abs() < 0.02, "the declination of the star: {dec}");

        e.image = Some(star_image(1));
        e.exec_line("findstar -out=plain.lst").expect("findstar runs");
        assert_eq!(column("plain.lst", 16), 9.99e9, "the invalid marker");
        assert_eq!(column("plain.lst", 17), 9.99e9, "the invalid marker");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The star list of `findstar` carries the offset too, as the engine's `save_list` does.
    #[test]
    fn the_star_list_of_findstar_carries_the_offset() {
        let dir = std::env::temp_dir().join(format!("astrot_setmag_lst_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the directory");
        let mut e = crate::Engine::new();
        e.cwd = dir.clone();
        e.image = Some(star_image(1));
        e.selection = Some(whole(64));
        let plain = e.exec_line("findstar -out=relative.lst").expect("findstar runs");
        let data = plain.data.as_ref().expect("the data");
        assert!(data["stars"].as_u64().expect("stars") > 0, "{:?}", plain.data);
        let first = data["list"].as_array().expect("the UI star list").first().expect("a star");
        assert!(first["has_saturated"].as_bool().is_some(), "the overlay payload carries saturation state: {first}");
        e.exec_line("setmag 12.5").expect("setmag runs");
        e.exec_line("findstar -out=reduced.lst").expect("findstar runs");
        let column = |name: &str| {
            let text = std::fs::read_to_string(dir.join(name)).expect("the list");
            text.lines()
                .find(|l| !l.starts_with('#'))
                .expect("a star")
                .split('\t')
                .nth(13)
                .expect("the magnitude")
                .trim()
                .parse::<f64>()
                .expect("a number")
        };
        let (relative, reduced) = (column("relative.lst"), column("reduced.lst"));
        assert!((reduced - relative - 14.7648).abs() < 0.01, "{relative} {reduced}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `seqsetmag`: the reference magnitude of the sequence, which needs the photometry of a
    /// `seqpsf` run; `sequnsetmag` forgets it but keeps the measurements.
    #[test]
    fn seqsetmag_gives_the_sequence_its_reference_magnitude() {
        let dir = std::env::temp_dir().join(format!("astrot_seqsetmag_{}", std::process::id()));
        let mut e = seq_engine(&dir);
        // Nothing has been measured: the engine asks for the PSF of the sequence first.
        let err = e.exec_line("seqsetmag 12.5").expect_err("no photometry yet");
        assert!(err.to_string().contains("Run a PSF for the sequence first (see seqpsf)"), "{err}");
        star_sequence(&dir, 128, 64.0, 64.0, 0.0);
        e.exec_line("seqpsf psf_ -at=64,64").expect("the sequence runs");
        let out = e.exec_line("seqsetmag 12.5").expect("seqsetmag runs");
        let text = out.messages.join("\n");
        assert!(text.contains("Reference magnitude has been set for star 0 to 12.500000 and will be computed for each image"), "{text}");
        assert_eq!(e.photometry.reference_star, 0);
        assert_eq!(e.photometry.reference_mag, 12.5);
        let data = out.data.expect("the data");
        let mags = data["magnitudes"].as_array().expect("the magnitudes");
        assert_eq!(mags.len(), 3);
        assert!((mags[0].as_f64().expect("a magnitude") + 14.3046).abs() < 0.02, "{mags:?}");
        // A second run makes a second set of measurements, and the reference star is its one.
        e.exec_line("seqpsf psf_ -at=64,64").expect("the sequence runs");
        let out = e.exec_line("seqsetmag 13.0 psf_").expect("seqsetmag runs");
        assert!(out.messages.join("\n").contains("has been set for star 1 to 13.000000"), "{:?}", out.messages);
        assert_eq!(e.photometry.reference_star, 1);
        // `sequnsetmag` forgets the magnitude, the measurements staying where they are.
        let out = e.exec_line("sequnsetmag").expect("sequnsetmag runs");
        assert!(out.messages.join("\n").contains("Reference magnitude unset for sequence"));
        assert_eq!(e.photometry.reference_star, -1);
        assert_eq!(e.photometry.reference_mag, -1001.0);
        assert_eq!(e.photometry.sets.len(), 2);
        // A magnitude that is not a number is refused.
        assert!(e.exec_line("seqsetmag faint").is_err());
        assert!(e.exec_line("seqsetmag").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `clearstar`: `clear_stars_list(TRUE)`, the stars the last `findstar` measured go away and
    /// the command says nothing. The kernel the deconvolution commands build from `Engine::stars`
    /// is gone after it.
    #[test]
    fn clearstar_empties_the_star_list_and_says_nothing() {
        let mut e = crate::Engine::new();
        e.image = Some(star_image(1));
        e.exec_line("findstar").expect("findstar runs");
        assert!(!e.stars.is_empty(), "the detector keeps its list");
        let out = e.exec_line("clearstar").expect("clearstar runs");
        assert!(out.messages.is_empty());
        assert!(out.data.is_none());
        assert!(e.stars.is_empty(), "the list of stars is cleared");
    }

    /// `seqsetmag`: the sequence of the session, when the line names none, as in the engine.
    #[test]
    fn seqsetmag_takes_the_sequence_of_the_session() {
        let dir = std::env::temp_dir().join(format!("astrot_seqsetmag_loaded_{}", std::process::id()));
        star_sequence(&dir, 128, 64.0, 64.0, 0.0);
        let mut e = seq_engine(&dir);
        e.exec_line("load_seq psf_").expect("the sequence loads");
        e.exec_line("seqpsf psf_ -at=64,64").expect("the sequence runs");
        let out = e.exec_line("seqsetmag 11.0").expect("seqsetmag runs");
        assert!(out.messages.join("\n").contains("has been set for star 0 to 11.000000"), "{:?}", out.messages);
        assert_eq!(e.photometry.reference_mag, 11.0);
        assert_eq!(e.photometry.reference_star, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod findstar_hq_tests {
    /// The adapter puts each star where it is in the planes: a star drawn at a known row and
    /// column comes back there, with its colour and a width near the one drawn.
    #[test]
    fn a_star_comes_back_where_it_was_drawn() {
        let (w, h) = (96usize, 64usize);
        let mut planes = vec![vec![0.05_f32; w * h]; 3];
        let (cx, cy, sigma) = (30.0_f32, 18.0_f32, 1.6_f32);
        for y in 0..h {
            for x in 0..w {
                let d2 = (x as f32 - cx).powi(2) + (y as f32 - cy).powi(2);
                let v = 0.7 * (-d2 / (2.0 * sigma * sigma)).exp();
                for (k, p) in planes.iter_mut().enumerate() {
                    p[y * w + x] += v * [1.0, 0.8, 0.6][k];
                }
            }
        }
        let data: Vec<f32> = planes.concat();
        let img = astrot_core::Image::from_planar(w, h, 3, data).expect("image");
        let stars = super::findstar_hq(&img, None, &astrot_register::FinderParams::default());
        assert_eq!(stars.len(), 1, "{stars:?}");
        let s = stars[0];
        assert!((s.x - cx).abs() < 0.3 && (s.y - cy).abs() < 0.3, "center {} {}", s.x, s.y);
        // The half width at half maximum of the Gaussian drawn: 1.1774 sigma.
        assert!((s.radius - 1.1774 * sigma).abs() < 0.4, "radius {}", s.radius);
        assert!(s.r > s.g && s.g > s.b, "color {} {} {}", s.r, s.g, s.b);
    }
}

#[cfg(test)]
mod mask_from_stars_tests {
    /// The discs of the star mask are drawn on the stars (they were drawn at the centre of each
    /// fitting box, in the bottom-left corner of the frame).
    #[test]
    fn mask_from_stars_lands_on_the_stars() {
        let (w, h) = (160usize, 120usize);
        let mut d = vec![0.05_f32; w * h];
        for (cx, cy) in [(40.0_f32, 30.0_f32), (120.0, 90.0)] {
            for y in 0..h {
                for x in 0..w {
                    let r2 = (x as f32 - cx).powi(2) + (y as f32 - cy).powi(2);
                    d[y * w + x] += 0.7 * (-r2 / (2.0 * 1.8 * 1.8)).exp();
                }
            }
        }
        let mut e = crate::Engine::new();
        e.image = Some(astrot_core::Image::from_planar(w, h, 1, d).expect("image"));
        e.exec_line("mask_from_stars 0 -r=2").expect("mask");
        let m = e.mask.clone().expect("mask");
        assert!(m[30 * w + 40] > 0.5 && m[90 * w + 120] > 0.5, "the mask misses the stars");
        assert!(m[10 * w + 10] < 0.5 && m[(h - 11) * w + 10] < 0.5, "a disc off the stars");
    }
}

#[cfg(test)]
mod findstar_tools_tests {
    /// A colour field with six Gaussian stars at known places on a flat sky.
    fn field() -> (astrot_core::Image, Vec<(f32, f32)>) {
        let (w, h) = (200usize, 150usize);
        let stars = vec![(30.0, 25.0), (150.0, 30.0), (100.0, 75.0), (40.0, 120.0), (170.0, 110.0), (75.0, 60.0)];
        let mut planes = vec![vec![0.08_f32; w * h]; 3];
        for &(cx, cy) in &stars {
            for y in 0..h {
                for x in 0..w {
                    let r2 = (x as f32 - cx).powi(2) + (y as f32 - cy).powi(2);
                    let v = 0.6 * (-r2 / (2.0 * 1.7 * 1.7)).exp();
                    // Magenta stars (red and blue above green), for the magenta star mask.
                    planes[0][y * w + x] += v;
                    planes[1][y * w + x] += v * 0.5;
                    planes[2][y * w + x] += v * 0.9;
                }
            }
        }
        (astrot_core::Image::from_planar(w, h, 3, planes.concat()).expect("image"), stars)
    }

    fn engine() -> crate::Engine {
        let mut e = crate::Engine::new();
        e.image = Some(field().0);
        e
    }

    #[test]
    fn star_analysis_finds_every_star_where_it_is() {
        let (img, drawn) = field();
        let found = super::findstar_hq(&img, None, &astrot_register::FinderParams::default());
        assert_eq!(found.len(), drawn.len(), "{found:?}");
        for (x, y) in drawn {
            assert!(found.iter().any(|s| (s.x - x).abs() < 0.5 && (s.y - y).abs() < 0.5), "missing star at {x},{y}");
        }
        let out = engine().exec_line("star_analysis").expect("analysis");
        assert!(out.messages[0].contains("6 stars detected"), "{:?}", out.messages);
    }

    #[test]
    fn the_magenta_star_mask_works_on_the_stars_only() {
        let mut e = engine();
        let before = e.image.clone().expect("image");
        e.exec_line("magenta_correction -amount=0.2 -starmask").expect("magenta");
        let after = e.image.as_ref().expect("image");
        let w = before.width();
        let blue = |img: &astrot_core::Image, x: usize, y: usize| img.plane(2).expect("blue")[y * w + x];
        assert!(blue(after, 100, 75) < blue(&before, 100, 75), "the blue of a star is pulled toward green");
        assert_eq!(blue(after, 10, 140), blue(&before, 10, 140), "the sky is left alone");
    }

    #[test]
    fn the_star_halo_script_dims_around_the_stars_only() {
        let mut e = engine();
        let before = e.image.clone().expect("image");
        e.exec_line("star_halo_removal -radius=50 -strength=1 -threshold=1").expect("halo");
        let after = e.image.as_ref().expect("image");
        let w = before.width();
        let changed = |x: usize, y: usize| (0..3).any(|c| after.plane(c).expect("p")[y * w + x] != before.plane(c).expect("p")[y * w + x]);
        assert!((95..106).any(|x| changed(x, 75)), "the ring around a star is dimmed");
        assert!(!changed(10, 140), "the sky far from the stars is left alone");
    }

    #[test]
    fn the_psf_viewer_sees_the_stars() {
        let dir = std::env::temp_dir().join(format!("astrot_findstar_tools_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let mut e = engine();
        e.cwd = dir.clone();
        e.exec_line("psf_viewer -stars=6 -out=psf.fit").expect("psf");
        assert!(dir.join("psf.fit").is_file());
        std::fs::remove_dir_all(&dir).ok();
    }
}
