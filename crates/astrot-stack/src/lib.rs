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
// -----------------------------------------------------------------------------

#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
// Index loops mirror the engine's C loops one to one (port fidelity is checked against the outputs of the reference).
#![allow(clippy::needless_range_loop)]

pub mod dates;
pub mod feather;
pub mod norm;
use astrot_par as parx;
pub mod rejection;

use astrot_core::{CardValue, Error, Image, Result, SampleFormat};
use astrot_seq::{Frame, Lane, RegParam, Sequence};
use astrot_stats::robust::{self, double_ushort_to_float_range, round_to_int, round_to_word, set_float_in_interval};
use rayon::prelude::*;

use norm::{Coeffs, compute_normalization, compute_normalization_overlaps, compute_weights};
use rejection::{RejectionParams, Scratch, mean_and_reject_f32, mean_and_reject_side_f32, mean_and_reject_u16};

/// Pixel combination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Sum,
    Mean,
    Median,
    Max,
    Min,
}

/// Rejection algorithm of the mean stacking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    None,
    Percentile,
    Sigma,
    Mad,
    SigMedian,
    Winsorized,
    LinearFit,
    Gesdt,
}

/// Input normalisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Normalization {
    None,
    Additive,
    Multiplicative,
    AdditiveScaling,
    MultiplicativeScaling,
}

/// Image weighting of the mean stacking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weighting {
    None,
    NbStars,
    Wfwhm,
    Noise,
    NbStack,
    /// PSF signal weight `psf_flux * psf_mean_flux` of the global registration.
    PsfSignal,
    /// PSF SNR `psf_flux^2`.
    PsfSnr,
}

/// Rejection maps (`-rejmap`, `-rejmaps`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejMaps {
    None,
    Merged,
    LowHigh,
}

/// Image selection (`-filter-*`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filter {
    All,
    Included,
    /// Frames accepted by registration-data filters (`astrot_seq::filter`), computed by the
    /// caller, with the `describe_filter_for_history` text.
    Indices {
        indices: Vec<usize>,
        history: String,
    },
}

/// Everything the `stack` command line can express.
#[derive(Debug, Clone, PartialEq)]
pub struct StackConfig {
    pub method: Method,
    pub rejection: Rejection,
    pub sig: [f32; 2],
    pub norm: Normalization,
    pub force_no_norm: bool,
    pub lite_norm: bool,
    pub output_norm: bool,
    pub equalize_rgb: bool,
    pub weighting: Weighting,
    pub force32b: bool,
    pub rejmaps: RejMaps,
    pub filter: Filter,
    pub maximize: bool,
    pub upscale: bool,
    pub feather: u32,
    pub overlap_norm: bool,
    /// the engine preference `force_16bit` (16-bit outputs); false by default as in the engine.
    pub force_16bit_pref: bool,
    /// Worker threads (`setcpu`); `None` uses every core.
    pub threads: Option<usize>,
    /// Weights given per stacked frame (in the order of the frames stacked) for a mean stack:
    /// they replace the weighting of `weighting`. The live stacking weighs its running stack by
    /// the sum of the weights of its frames and the new frame by its quality.
    pub frame_weights: Option<Vec<f64>>,
}

impl Default for StackConfig {
    fn default() -> Self {
        Self {
            method: Method::Sum,
            rejection: Rejection::None,
            sig: [0.0, 0.0],
            norm: Normalization::None,
            force_no_norm: false,
            lite_norm: false,
            output_norm: false,
            equalize_rgb: false,
            weighting: Weighting::None,
            force32b: false,
            rejmaps: RejMaps::None,
            filter: Filter::All,
            maximize: false,
            upscale: false,
            feather: 0,
            overlap_norm: false,
            force_16bit_pref: false,
            threads: None,
            frame_weights: None,
        }
    }
}

/// Stacking result.
#[derive(Debug, Clone)]
pub struct StackOutput {
    /// Result image; 16-bit results hold `ADU / 65535` and `format == U16`.
    pub image: Image,
    /// Sample format the engine saves the result with.
    pub format: SampleFormat,
    /// Rejection maps as `(file suffix, image)`.
    pub rejmaps: Vec<(String, Image)>,
    /// the engine-style log lines.
    pub log: Vec<String>,
    pub nb_stacked: usize,
    /// The `.seq` file was updated (new statistics) and has been written.
    pub seq_saved: bool,
}

const ROW_BUDGET_BYTES: usize = 256 * 1024 * 1024;

struct Plan {
    /// `-overlap_norm` once its conditions are met (`-maximize`).
    overlap_norm: bool,
    indices: Vec<usize>,
    ref_image: usize,
    rejection: Rejection,
    normalize: Normalization,
    weighting: Weighting,
    use32: bool,
    reglayer: Option<usize>,
    /// Per stacked frame: (shiftx, shifty) as the engine computes them (`translation_from_H`, y up),
    /// multiplied by `scale` when the sequence is integrated on the `-upscale` grid:
    /// output row y, column x read the (virtual) frame at row y - shifty, column x - shiftx.
    shifts: Vec<(i32, i32)>,
    /// Output size: the sequence size times `scale`, or the maximized framing (`-maximize`).
    canvas: (usize, usize),
    /// Per stacked frame: its own native size (differs from the canvas with `-maximize`); the
    /// upscaled grid hides the factor in [`Plan::scale`].
    sizes: Vec<(usize, usize)>,
    /// `-upscale` zoom: the engine rewrites the sequence double-sized with nearest-neighbor
    /// (`stacking/upscaling.c`), then stacks it with doubled shifts.
    scale: usize,
    /// sum.c:411-419 / median_and_mean.c:187-197 `offset[]` for the WCS reframe: maximize ->
    /// (xmin, -ymax) for sum/min/max or (xmin, -ymin) for mean/median; otherwise the integer
    /// part of the reference translation; `None` without registration data.
    wcs_offset: Option<(f64, f64)>,
    /// A-priori canvas height of the un-framed (no `-maximize`) result, for `cvApplyFlips`.
    orig_ry: usize,
    lane: Lane,
    layers: usize,
}

fn history_line(cfg: &StackConfig, p: &Plan, seq: &Sequence) -> String {
    let name = match cfg.method {
        Method::Sum => "sum",
        Method::Mean => "mean",
        Method::Median => "median",
        Method::Min => "minimum",
        Method::Max => "maximum",
    };
    let mut s = format!("{name} stacking");
    if cfg.method != Method::Mean {
        s.push_str(" without rejection");
    } else {
        s.push_str(match p.rejection {
            Rejection::None => " without rejection",
            Rejection::Percentile => " with percentile clipping rejection",
            Rejection::Sigma => " with sigma clipping rejection",
            Rejection::Mad => " with MAD clipping rejection",
            Rejection::SigMedian => " with median sigma clipping rejection",
            Rejection::Winsorized => " with winsorized sigma clipping rejection",
            Rejection::LinearFit => " with linear fit clipping rejection",
            Rejection::Gesdt => " with GESDT rejection",
        });
        if p.rejection == Rejection::Gesdt {
            s.push_str(&format!(" (outliers={:.3} significance={:.3})", cfg.sig[0], cfg.sig[1]));
        } else if p.rejection != Rejection::None {
            s.push_str(&format!(" (low={:.3} high={:.3})", cfg.sig[0], cfg.sig[1]));
        }
    }
    if !matches!(cfg.method, Method::Mean | Method::Median) {
        s.push_str(", unnormalized input");
    } else {
        s.push_str(match p.normalize {
            Normalization::None => ", unnormalized input",
            Normalization::Additive => ", additive normalized input",
            Normalization::Multiplicative => ", multiplicative normalized input",
            Normalization::AdditiveScaling => ", additive+scaling normalized input",
            Normalization::MultiplicativeScaling => ", multiplicative+scaling normalized input",
        });
        if p.normalize != Normalization::None && cfg.lite_norm {
            s.push_str(" (fast)");
        }
    }
    s.push_str(if cfg.output_norm { ", normalized output" } else { ", unnormalized output" });
    s.push_str(match p.weighting {
        Weighting::Noise => ", image weighting from noise",
        Weighting::NbStack => ", image weighting from image count",
        Weighting::Wfwhm => ", image weighting from weighted FWHM",
        Weighting::NbStars => ", image weighting from star count",
        Weighting::PsfSignal => ", image weighting from PSF signal weight",
        Weighting::PsfSnr => ", image weighting from PSF SNR",
        Weighting::None => ", no image weighting",
    });
    if seq.nb_layers > 1 {
        s.push_str(if cfg.equalize_rgb { ", equalized RGB" } else { ", unequalized RGB" });
    }
    match &cfg.filter {
        Filter::All => s.push_str(", filter all"),
        Filter::Included => s.push_str(", filter selected"),
        Filter::Indices { history, .. } => {
            s.push_str(", ");
            s.push_str(history);
        }
    }
    s
}

fn summary(cfg: &StackConfig, p: &Plan, seq: &Sequence) -> Vec<String> {
    let mut l = vec![format!("Integration of {} images on {} of the sequence:", p.indices.len(), seq.number)];
    l.push(
        match cfg.method {
            Method::Mean => "Pixel combination ......... average",
            Method::Sum => "Pixel combination ......... normalized sum",
            Method::Median => "Pixel combination ......... median",
            Method::Min => "Pixel combination ......... minimum",
            Method::Max => "Pixel combination ......... maximum",
        }
        .to_string(),
    );
    let norm = if !matches!(cfg.method, Method::Mean | Method::Median) {
        "none".to_string()
    } else {
        let base = match p.normalize {
            Normalization::None => "none",
            Normalization::Additive => "additive",
            Normalization::Multiplicative => "multiplicative",
            Normalization::AdditiveScaling => "additive + scaling",
            Normalization::MultiplicativeScaling => "multiplicative + scaling",
        };
        let lite = if cfg.lite_norm { " (fast)" } else { "" };
        let ov = if p.overlap_norm { " (overlaps)" } else { "" };
        format!(
            "{base}{}{}",
            if p.normalize != Normalization::None { lite } else { "" },
            if p.normalize != Normalization::None { ov } else { "" }
        )
    };
    l.push(format!("Input normalization ....... {norm}"));
    l.push(format!("Output normalization ...... {}", if cfg.output_norm { "enabled" } else { "disabled" }));
    if cfg.method != Method::Mean {
        l.push("Pixel rejection ........... none".into());
    } else {
        let r = match p.rejection {
            Rejection::None => "none",
            Rejection::Percentile => "percentile clipping",
            Rejection::Sigma => "sigma clipping",
            Rejection::Mad => "MAD clipping",
            Rejection::SigMedian => "median sigma clipping",
            Rejection::Winsorized => "winsorized sigma clipping",
            Rejection::LinearFit => "linear fit clipping",
            Rejection::Gesdt => "GESDT clipping",
        };
        l.push(format!("Pixel rejection ........... {r}"));
        if p.rejection != Rejection::None {
            if p.rejection == Rejection::Gesdt {
                l.push(format!("Rejection parameters ...... outliers={:.3} significance={:.3}", cfg.sig[0], cfg.sig[1]));
            } else {
                l.push(format!("Rejection parameters ...... low={:.3} high={:.3}", cfg.sig[0], cfg.sig[1]));
            }
            l.push(
                match cfg.rejmaps {
                    RejMaps::None => "Creating rejection maps ... no",
                    RejMaps::Merged => "Creating rejection maps ... yes (merged)",
                    RejMaps::LowHigh => "Creating rejection maps ... yes",
                }
                .into(),
            );
        }
    }
    l.push(
        match p.weighting {
            Weighting::Noise => "Image weighting ........... from noise",
            Weighting::NbStack => "Image weighting ........... from image count",
            Weighting::Wfwhm => "Image weighting ........... from weighted FWHM",
            Weighting::NbStars => "Image weighting ........... from star count",
            Weighting::PsfSignal => "Image weighting ........... from PSF signal weight",
            Weighting::PsfSnr => "Image weighting ........... from PSF SNR",
            Weighting::None => "Image weighting ........... disabled",
        }
        .into(),
    );
    if seq.nb_layers > 1 {
        l.push(format!("RGB equalization .......... {}", if cfg.equalize_rgb { "enabled" } else { "disabled" }));
    }
    l
}

/// Header facts read from every stacked frame (`get_date_data_from_fitsfile`).
#[derive(Debug, Clone, Default)]
struct FrameInfo {
    exposure: f64,
    livetime: f64,
    stackcnt: u32,
    date: Option<String>,
}

fn frame_info(f: &Frame) -> FrameInfo {
    let Some(r) = f.fits_reader() else {
        // A SER frame has no FITS header: the engine takes the exposure from the frame rate of
        // the container (`import_metadata_from_serfile`: `exposure = 1 / fps`) and the date of
        // the frame from the timestamp trailer (`ser_read_frame_date`). `stackcnt` stays 1 and
        // the lifetime equals the exposure, as for a FITS frame without its own `LIVETIME`
        // (the stack then writes `livetime = exposure * nb_frames`).
        let Some(meta) = f.ser_stack_meta() else {
            return FrameInfo { exposure: 0.0, livetime: 0.0, stackcnt: 1, date: None };
        };
        return FrameInfo { exposure: meta.exposure, livetime: meta.exposure, stackcnt: 1, date: f.ser_frame_date() };
    };
    let num = |k: &str| r.value(k).and_then(CardValue::as_f64);
    let exposure = num("EXPTIME").or_else(|| num("EXPOSURE")).unwrap_or(0.0);
    let livetime = num("LIVETIME").unwrap_or(exposure);
    let stackcnt = num("STACKCNT").or_else(|| num("NCOMBINE")).map(|v| v.max(0.0) as u32).unwrap_or(1);
    let date = r.value("DATE-OBS").and_then(CardValue::as_str).map(|s| s.trim().to_string());
    FrameInfo { exposure, livetime, stackcnt, date }
}

/// Run the engine's `stack` on `seq` (which is updated and saved when statistics were computed).
pub fn stack(seq: &mut Sequence, cfg: &StackConfig) -> Result<StackOutput> {
    seq.check_basic_data()?;
    let mut log = vec![format!("Stacking sequence {}", seq.name)];
    let (cut, left_out) = seq.leave_out_cut();
    log.extend(left_out);
    let mut ref_image = seq.find_refimage();
    let rejection = if cfg.method == Method::Mean && (cfg.sig[0] != 0.0 || cfg.sig[1] != 0.0) {
        cfg.rejection
    } else {
        log.push("Not using rejection for stacking".into());
        Rejection::None
    };
    let normalize = if !cfg.force_no_norm && matches!(cfg.method, Method::Median | Method::Mean) { cfg.norm } else { Normalization::None };
    let mut weighting = if cfg.method == Method::Mean { cfg.weighting } else { Weighting::None };
    let reglayer = seq.registration_layer();
    if let Some(l) = reglayer
        && let Some(Some(regs)) = seq.regparam.get(l)
        && regs.iter().zip(&seq.imgparam).any(|(r, p)| p.incl && !r.is_shift_only())
    {
        return Err(Error::param(
            "registration",
            format!(
                "Stacking has detected registration data on layer {l} with more than simple shifts. You should apply existing registration before stacking"
            ),
        ));
    }
    // Reframing and upscale (`process_stackone`): `layer_has_usable_registration`, false when
    // every matrix is an identity or null (the output of a registration carries identities).
    let can_reframe = reglayer.is_some_and(|l| {
        seq.regparam
            .get(l)
            .and_then(Option::as_ref)
            .is_some_and(|regs| regs.iter().any(|r| astrot_seq::seqfile::guess_transform_from_h(&r.h) > -1))
    });
    let can_upscale = can_reframe && !seq.is_variable && !seq.is_drizzle;
    let must_reframe = can_reframe && seq.is_variable;
    let mut maximize = cfg.maximize;
    let mut upscale = cfg.upscale;
    if maximize && !can_reframe {
        log.push("No registration data in the sequence. Maximize framing will be ignored".into());
        maximize = false;
    }
    if !maximize && must_reframe {
        log.push("The sequence has different image sizes and registration data. Forcing to maximize framing".into());
        maximize = true;
    }
    if !can_reframe && seq.is_variable {
        return Err(Error::param("stack", "The sequence has different image sizes but no registration data, cannot stack. Aborting"));
    }
    if upscale && !can_upscale {
        log.push(
            "No registration data in the sequence or images with different sizes or drizzled. Upscale at stacking will be ignored".into(),
        );
        upscale = false;
    }
    if (upscale || maximize) && cfg.method == Method::Median {
        log.push("Cannot upscale or maximize framing with median stacking. Disabling".into());
        maximize = false;
        upscale = false;
    }
    let mut overlap_norm = cfg.overlap_norm;
    if !maximize && overlap_norm {
        log.push("Cannot compute overlap statistics if -maximize is not enabled. Disabling".into());
        overlap_norm = false;
    }
    let scale = if upscale { 2 } else { 1 };
    if normalize == Normalization::None && weighting == Weighting::Noise {
        log.push("Weighting by noise is allowed only if normalization has been activated, ignoring weights.".into());
        weighting = Weighting::None;
    }
    // The overlap statistics of a mosaic do not carry the
    // per-pixel noise estimator the noise weights need, so the engine drops them as well.
    if overlap_norm && weighting == Weighting::Noise {
        log.push("Weighting by noise cannot be used with overlap normalization, ignoring weights.".into());
        weighting = Weighting::None;
    }
    const MAX_IMAGES_FOR_OVERLAP: usize = 30;
    let mut indices: Vec<usize> = match &cfg.filter {
        Filter::All => (0..seq.imgparam.len()).collect(),
        Filter::Included => (0..seq.imgparam.len()).filter(|&i| seq.imgparam[i].incl).collect(),
        Filter::Indices { indices, .. } => indices.iter().copied().filter(|&i| i < seq.imgparam.len()).collect(),
    };
    indices.retain(|i| !cut.contains(i));
    if !indices.is_empty() && !indices.contains(&ref_image) {
        // stack_fill_list_of_unfiltered_images
        log.push(
            "The reference image is not in the selected set of images. To avoid issues, please change it or change the filtering parameters."
                .into(),
        );
        ref_image = indices[0];
        log.push(format!("Using image {} as temporary reference image", ref_image + 1));
    }
    if indices.len() < 2 {
        return Err(Error::param("filter", "Provided filtering options do not allow at least two images to be processed."));
    }
    if overlap_norm && indices.len() > MAX_IMAGES_FOR_OVERLAP {
        log.push(format!("Normalizing on overlaps for more than {MAX_IMAGES_FOR_OVERLAP} images can be slow"));
    }
    let lane = seq.lane();
    if cfg.force_16bit_pref && seq.bitpix == -32 {
        return Err(Error::param("bit depth", "Input sequence is in 32-bit format but preferences are set to 16-bit output format."));
    }
    let use32 = cfg.force32b
        || (!cfg.force_16bit_pref
            && match cfg.method {
                Method::Sum => seq.bitpix != 8 || indices.len() > 256,
                Method::Mean | Method::Median => true,
                Method::Min | Method::Max => lane == Lane::F32,
            });
    if cfg.method == Method::Mean && rejection == Rejection::Gesdt && indices.len() < 3 {
        return Err(Error::param(
            "rejection",
            "The Generalized Extreme Studentized Deviate Test needs at least three frames for stacking.",
        ));
    }
    let size_of = |i: usize| -> (usize, usize) {
        if seq.is_variable {
            seq.imgparam.get(i).map_or((seq.rx, seq.ry), |p| (p.rx.max(0) as usize, p.ry.max(0) as usize))
        } else {
            (seq.rx, seq.ry)
        }
    };
    let sizes: Vec<(usize, usize)> = crate::parx::map_collect(&indices[..], |&i| size_of(i));
    let reg = reglayer.and_then(|l| seq.regparam.get(l).cloned().flatten());
    // `translation_from_H`: dx = h02, dy = -h12.
    let tr = |r: &[RegParam], i: usize| -> (f64, f64) {
        let (h02, h12) = r.get(i).map_or((0.0, 0.0), RegParam::translation);
        (h02, -h12)
    };
    let mut wcs_off: (f64, f64) = (0.0, 0.0);
    let (shifts, canvas): (Vec<(i32, i32)>, (usize, usize)) = match &reg {
        Some(r) if maximize => {
            // `compute_max_framing` / `stack_open_all_files`: the frames sizes and the shifts
            // multiply by the `-upscale` factor (the engine rewrites the sequence first).
            let sc = scale as f64;
            let (mut xmin, mut xmax, mut ymin, mut ymax) = (f64::MAX, -f64::MAX, f64::MAX, -f64::MAX);
            // canvas extremes hoisted for the WCS reframe offsets
            for (k, &i) in indices.iter().enumerate() {
                let (h02, h12) = r.get(i).map_or((0.0, 0.0), RegParam::translation);
                let (rx, ry) = (sizes[k].0 as f64 * sc, sizes[k].1 as f64 * sc);
                if xmin > h02 * sc {
                    xmin = h02 * sc;
                }
                if ymin > h12 * sc {
                    ymin = h12 * sc;
                }
                if xmax < h02 * sc + rx {
                    xmax = h02 * sc + rx;
                }
                if ymax < h12 * sc + ry {
                    ymax = h12 * sc + ry;
                }
            }
            let canvas = ((xmax as i32 - xmin as i32 + 1).max(1) as usize, (ymax as i32 - ymin as i32 + 1).max(1) as usize);
            // Every method lays the frames on the canvas the same way, the reference included:
            // its solution moves by its place there, measured from the lowest corner.
            wcs_off = ((xmin as i32) as f64, -(ymin as i32) as f64);
            let shifts = indices
                .iter()
                .enumerate()
                .map(|(k, &i)| {
                    let (dx, dy) = tr(r, i);
                    match cfg.method {
                        // median_and_mean.c: offset = (xmin, -ymin), shift = d * scale - offset,
                        // applied to areas counted from the top of the frame (the partial FITS
                        // reads flip them): in memory rows the frame is read at
                        // y - (shifty + canvas_h - frame_h).
                        Method::Mean | Method::Median => {
                            let ch = (ymax as i32 - ymin as i32 + 1).max(1);
                            (
                                // the offset is already on the upscaled grid: only the shift of
                                // the frame is scaled, or the frames would leave the canvas
                                round_to_int(dx * sc - f64::from(xmin as i32)),
                                round_to_int(dy * sc + f64::from(ymin as i32)) + ch - sizes[k].1 as i32 * sc as i32,
                            )
                        }
                        // sum.c, stackminmax.c: offset = (xmin, -ymax) and dy -= ry.
                        _ => (
                            round_to_int(dx * sc - f64::from(xmin as i32)),
                            round_to_int(dy * sc + f64::from(ymax as i32) - sizes[k].1 as f64 * sc),
                        ),
                    }
                })
                .collect();

            (shifts, canvas)
        }
        Some(r) => {
            // No maximized framing: the canvas is the upscaled sequence size and the shifts
            // are the scaled translations against the reference frame (`translation_from_H`).
            let sc = scale as f64;
            let (rdx, rdy) = tr(r, ref_image);
            wcs_off = (rdx.trunc(), rdy.trunc());
            let (ox, oy) = (rdx as i32, rdy as i32);
            let shifts = indices
                .iter()
                .map(|&i| {
                    let (dx, dy) = tr(r, i);
                    (round_to_int((dx - f64::from(ox)) * sc), round_to_int((dy - f64::from(oy)) * sc))
                })
                .collect();
            (shifts, (seq.rx * scale, seq.ry * scale))
        }
        None => (vec![(0, 0); indices.len()], (seq.rx * scale, seq.ry * scale)),
    };
    // `if (update_wcs && has_wcs(...))`: only meaningful with registration data.
    // A maximized framing carries the lowest corner of the canvas; without -maximize the
    // offset is the truncated reference translation.
    let wcs_offset: Option<(f64, f64)> = reg.as_ref().map(|_| wcs_off);
    let ref_pos = plan_ref_position(&indices, ref_image);
    let plan = Plan {
        overlap_norm,
        indices,
        ref_image,
        rejection,
        normalize,
        weighting,
        use32,
        reglayer,
        shifts,
        canvas,
        // sum.c:434: `orig_ry = (is_variable) ? imgparam[reference].ry : seq->ry`
        orig_ry: if seq.is_variable { sizes[ref_pos].1 * scale } else { seq.ry * scale },
        sizes,
        scale,
        lane,
        layers: seq.nb_layers.max(1) as usize,
        wcs_offset,
    };
    if let Some(layer) = plan.reglayer {
        astrot_core::live::log(&format!("This operation will use registration data of layer {layer}"));
    }
    if use32 {
        log.push("Stacking result will be stored as a 32-bit image".into());
    }

    // normalization.c: the live log announces the normalisation, its threads and its time.
    astrot_core::live::flush(&mut log);
    let live_norm = plan.normalize != Normalization::None && !overlap_norm && astrot_core::live::active();
    let t_norm = std::time::Instant::now();
    if live_norm {
        use astrot_core::live::{Kind, emit};
        let threads = astrot_seq::parallel::max_threads();
        emit(Kind::Log, "Computing normalization...");
        astrot_core::live::progress("Computing normalization...", 0.0);
        emit(
            Kind::Log,
            &format!(
                "With the current memory and thread ({threads}) limits, up to {} thread(s) can be used for sequence normalization",
                normalization_threads(seq, threads)
            ),
        );
    }
    let (coeffs, stats_updated) = if overlap_norm && plan.normalize != Normalization::None {
        log.push("Computing normalization on overlaps...".into());
        astrot_core::live::flush(&mut log);
        compute_normalization_overlaps(seq, &plan.indices, plan.ref_image, plan.normalize, cfg.lite_norm, plan.reglayer)?
    } else {
        compute_normalization(seq, &plan.indices, plan.ref_image, plan.normalize, cfg.lite_norm, cfg.equalize_rgb, plan.reglayer)?
    };
    // the engine `stack_mean_or_median` / `stack_summing_generic` (is_drizzle): the float32
    // weight images saved by `seqapplyreg -drizzle` in ./drizztmp must all be present,
    // otherwise the stack refuses to run.
    if seq.is_drizzle {
        let mut missing = false;
        for &i in &plan.indices {
            let wp = drizzle_weight_path(seq, i);
            if !wp.is_file() {
                let name = wp.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                log.push(format!("Drizzle file {name} not found in ./drizztmp folder, aborting"));
                missing = true;
            }
        }
        if missing {
            return Err(Error::param("stack", "Drizzle stacking cannot be performed because drizzle weights are missing."));
        }
        log.push("Drizzle stacking will be used.".into());
    }
    let mut seq_saved = false;
    if stats_updated {
        seq.write()?;
        seq_saved = true;
    }

    if plan.normalize != Normalization::None {
        astrot_core::live::time_msg("Normalization computation time", t_norm);
    }
    astrot_core::live::flush(&mut log);
    // `compute_masks`, before the blocks of the stack are announced.
    let masks = if matches!(cfg.method, Method::Mean | Method::Median) && cfg.feather > 0 {
        Some(compute_masks(seq, cfg, &plan, &mut log)?)
    } else {
        None
    };
    if matches!(cfg.method, Method::Mean | Method::Median) && astrot_core::live::active() {
        use astrot_core::live;
        if plan.reglayer.is_none() {
            live::log("No registration layer passed, ignoring registration data!");
        }
        live::progress_fraction(0.0);
        live::progress("Opening images for stacking", 1.0);
        log_stack_blocks(cfg, &plan, seq.is_drizzle);
        live::log("Starting stacking...");
        live::progress(
            if cfg.method == Method::Mean { "Rejection stacking in progress..." } else { "Median stacking in progress..." },
            0.0,
        );
    }
    let run = |seq: &Sequence| match cfg.method {
        Method::Mean | Method::Median => stack_mean_median(seq, cfg, &plan, &coeffs, masks.as_ref()),
        Method::Sum => stack_sum(seq, &plan),
        Method::Min | Method::Max => stack_minmax(seq, &plan, cfg.method == Method::Max),
    };
    let (mut image, format, rejmaps, mut more) = match cfg.threads {
        Some(n) => rayon::ThreadPoolBuilder::new()
            .num_threads(n.max(1))
            .build()
            .map_err(|e| Error::Internal { op: "stack".into(), message: format!("thread pool: {e}") })?
            .install(|| run(seq))?,
        None => run(seq)?,
    };
    log.append(&mut more);
    log.extend(summary(cfg, &plan, seq));
    // sum.c:424-437 / median_and_mean.c:199-213: reframe the copied reference WCS by the
    // canvas placement of the reference (`update_wcs`; max/min share the sum.c path through
    // the stackminmax.c 1.5 rewrite into generic args). `has_wcs` == CRPIX cards present.
    if let (Some(off), Some(r)) = (plan.wcs_offset, reg.as_deref()) {
        if plan.scale > 1 {
            // the frames are doubled, then laid on the canvas: the solution of the reference follows
            let s = plan.scale as f64;
            let (dx, dy) = plan.shifts[plan_ref_position(&plan.indices, plan.ref_image)];
            let edge = (1.0 - s) / 2.0;
            astrot_core::wcs::remap_pixels(&mut image.meta, [s, 0.0, 0.0, s], [edge + f64::from(dx), edge + f64::from(dy)]);
        } else {
            reframe_result_crpix(&mut image.meta, r, plan.ref_image, off, plan.orig_ry, canvas.1);
        }
    }
    image.meta.history.push(history_line(cfg, &plan, seq));
    let rejmaps = rejmaps
        .into_iter()
        .map(|(suffix, mut m, low)| {
            let what = match (cfg.rejmaps, low) {
                (RejMaps::Merged, _) => "merged low+high rejection map for a ",
                (_, true) => "low rejection map for a ",
                (_, false) => "high rejection map for a ",
            };
            m.meta.history.push(format!("{what}{}", history_line(cfg, &plan, seq)));
            (suffix, m)
        })
        .collect();
    Ok(StackOutput { image, format, rejmaps, log, nb_stacked: plan.indices.len(), seq_saved })
}

/// Position of the reference frame inside the filtered stacking list.
fn plan_ref_position(indices: &[usize], ref_image: usize) -> usize {
    indices.iter().position(|&i| i == ref_image).unwrap_or(0)
}

type MethodResult = (Image, SampleFormat, Vec<(String, Image, bool)>, Vec<String>);
/// Per output row: rejection counts per pixel (low, high) and row totals.
type RowRejections = (Vec<[u16; 2]>, [u64; 2]);
/// Channel and first row of a block of rows.
type BlockKey = (usize, usize);
/// The rows of a block, one vector per frame, read ahead of its combination.
type ReadAhead<T> = Option<(BlockKey, Result<Vec<Vec<T>>>)>;
/// The combined rows of a block and their rejections.
type Combined = (Vec<Vec<f32>>, Vec<RowRejections>);

/// sum.c:429-437 `reframe_wcs(result->keywords.wcslib, &Hs)` + `update_wcsdata_from_wcs` (and
/// median_and_mean.c:199-213 with offset = (xmin, -ymin)): when the stacked canvas differs
/// from the raw reference frame (`-maximize`, `-upscale`, or a moved reference), the WCS
/// copied from the reference is reframed by the translation Hs (reframe H, see
/// [`reframe_h`]). AstroT images have no `upside_down` flag (frame data is stored bottom-up
/// like in the engine memory): `cvApplyFlips` leaves Hs unchanged and this reduces to
/// CRPIX1 += h02, CRPIX2 -= h12 (the engine reframe wcs with a flipless translation, and the
/// AstroT writer keeps the same flipped-double axis sum.c `h12 = offset[1] - dy` yields).
fn reframe_result_crpix(
    meta: &mut astrot_core::Metadata,
    r: &[RegParam],
    ref_image: usize,
    offset: (f64, f64),
    orig_ry: usize,
    result_ry: usize,
) {
    let Some(hs) = reframe_h(r, ref_image, offset, orig_ry, result_ry) else { return };
    let cr1 = meta.get_f64("CRPIX1");
    let cr2 = meta.get_f64("CRPIX2");
    if let (Some(c1), Some(c2)) = (cr1, cr2) {
        meta.set("CRPIX1", CardValue::Real(c1 + hs.h02), "Axis1 reference pixel");
        meta.set("CRPIX2", CardValue::Real(c2 - hs.h12), "Axis2 reference pixel");
    }
}

/// 3x3 homography restricted to what the stacking WCS reframe needs (sum.c:423 `Homography Hs`).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Homog {
    h02: f64,
    h12: f64,
}

/// sum.c:424-435: Hs before flips = (translation_from_H(ref) - offset[]) = (dx - offset[0],
/// offset[1] - dy); with `dy = -h12` (registration.c:296). `cvApplyFlips(&Hs, orig_ry,
/// result_ry)` = F2^-1 * Hs * F1 (opencv.cpp), which for a translation changes
/// h12 -> h12 + (orig_ry - result_ry). Then `reframe_wcs` moves the reference image POINT:
/// refpointout = Hs * (crpix - 0.5) (+0.5) == crpix translated by (h02, h12).
fn reframe_h(regs: &[RegParam], ref_image: usize, offset: (f64, f64), orig_ry: usize, result_ry: usize) -> Option<Homog> {
    let rp = regs.get(ref_image)?;
    let (h02, h12) = rp.translation();
    let (dx, dy) = (h02, -h12); // translation_from_H
    Some(Homog { h02: dx - offset.0, h12: (offset.1 - dy) + (orig_ry as f64 - result_ry as f64) })
}

fn result_metadata(img: &mut Image, ref_frame: &Frame, infos: &[FrameInfo], stackcnt: u32, livetime: f64) {
    let mut meta = match ref_frame.fits_reader() {
        Some(r) => r.metadata(),
        None => astrot_core::Metadata { source_format: Some(ref_frame.format()), ..Default::default() },
    };
    meta.cards.retain(|c| !matches!(c.key.as_str(), "STACKCNT" | "LIVETIME" | "EXPSTART" | "EXPEND" | "HISTORY" | "DATAMAX" | "DATAMIN"));
    // the engine rewrites DATE-OBS from its parsed date when saving.
    if let Some(d) = meta.get_str("DATE-OBS").and_then(dates::parse_fits_date) {
        let comment = meta.card("DATE-OBS").map(|c| c.comment.clone()).unwrap_or_default();
        meta.set("DATE-OBS", CardValue::Str(dates::to_fits_date(&d)), &comment);
    }
    meta.set("STACKCNT", CardValue::Int(i64::from(stackcnt)), "Stack frames");
    meta.set("LIVETIME", CardValue::Real(livetime), "[s] Exposure time after deadtime correction");
    // `import_metadata_from_serfile`: a SER reference carries no FITS cards, so the three
    // strings of the container header and the exposure of the frame rate are copied in; the
    // engine saves a string only when it is not empty. Without timestamps there is no
    // exposure to write.
    if let Some(sm) = ref_frame.ser_stack_meta() {
        let pair = [
            ("INSTRUME", &sm.instrument, "Instrument name"),
            ("OBSERVER", &sm.observer, "Observer name"),
            ("TELESCOP", &sm.telescope, "Telescope used to acquire this image"),
        ];
        for (key, text, comment) in pair {
            if !text.is_empty() {
                meta.set(key, CardValue::Str(text.clone()), comment);
            }
        }
        // the mosaic of a film is named for its rows from the top, held here from the bottom
        if let Some(pattern) = ref_frame.bayer_pattern().filter(|_| img.channels() == 1) {
            meta.set("BAYERPAT", CardValue::Str(pattern), "Bayer color pattern");
            meta.set("ROWORDER", CardValue::Str("BOTTOM-UP".into()), "Order of the rows in image array");
        }
        if sm.exposure > 0.0 {
            meta.set("EXPTIME", CardValue::Real(sm.exposure), "[s] Exposure time duration");
        }
    }
    let dated: Vec<(f64, f64, &str)> = infos
        .iter()
        .filter_map(|f| f.date.as_deref().and_then(|d| dates::parse_fits_date(d).map(|dt| (dates::julian(&dt), f.exposure, d))))
        .collect();
    if !dated.is_empty() {
        let mut sorted: Vec<&(f64, f64, &str)> = dated.iter().collect();
        crate::parx::sort_stable(&mut sorted[..], |a, b| a.0.total_cmp(&b.0));
        if let (Some(first), Some(last)) = (sorted.first(), sorted.last()) {
            meta.set("EXPSTART", CardValue::Real(first.0), "[JD] Exposure start time (standard Julian date)");
            if let Some(end) = dates::parse_fits_date(last.2).map(|d| dates::add_seconds(&d, last.1)) {
                meta.set("EXPEND", CardValue::Real(dates::julian(&end)), "[JD] Exposure end time (standard Julian date)");
            }
        }
    }
    meta.source_format = img.meta.source_format;
    img.meta = meta;
}

/// the engine `get_sequence_cache_filename(seq, i, "drizztmp", "fit")`: `seqapplyreg -drizzle`
/// stores a float32 weight image per frame in the `drizztmp` folder of the sequence
/// directory, named like the registered image (`{seqname}{filenum:0fixed$}.fit`,
/// `.fit.fz` for compressed sequences). The name carries no prefix because the stack
/// always operates on the registered sequence, whose name already includes it.
pub fn drizzle_weight_path(seq: &Sequence, i: usize) -> std::path::PathBuf {
    let base = std::path::Path::new(&seq.name).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let filenum = seq.imgparam[i].filenum;
    let root = if seq.fixed <= 1 { format!("{base}{filenum}") } else { format!("{base}{filenum:0w$}", w = seq.fixed as usize) };
    let ext = if seq.fz { ".fit.fz" } else { ".fit" };
    seq.dir.join("drizztmp").join(format!("{root}{ext}"))
}

fn open_frames(seq: &Sequence, p: &Plan) -> Result<Vec<Frame>> {
    let mut frames = Vec::with_capacity(p.indices.len());
    for (k, &i) in p.indices.iter().enumerate() {
        astrot_core::stop::point();
        let f = Frame::open_sequence(seq, i)?;
        if f.width() != p.sizes[k].0 || f.height() != p.sizes[k].1 {
            return Err(Error::param(
                "sequence",
                format!(
                    "Rejection stack error: sequence has wrong image size ({}x{} for sequence, {}x{} for image {})",
                    seq.rx,
                    seq.ry,
                    f.width(),
                    f.height(),
                    i + 1
                ),
            ));
        }
        if f.channels() != p.layers {
            return Err(Error::param("sequence", "It looks like your sequence contains a mix of monochrome and RGB images"));
        }
        if f.lane() != p.lane {
            return Err(Error::param("sequence", "the sequence mixes 16-bit and 32-bit images"));
        }
        frames.push(f);
    }
    Ok(frames)
}

/// Rows `y0..y0+h` of `channel` on the `-upscale` grid of the frame: nearest-neighbour
/// duplication (`cvResizeGaussian` with `OPENCV_NEAREST`, `stacking/upscaling.c`): virtual row
/// `v` reads source row `v / scale`, virtual column `x` reads source column `x / scale`.
fn read_rows_upscaled_f32(fr: &mut Frame, c: usize, y0: usize, h: usize, scale: usize) -> Result<Vec<f32>> {
    if scale <= 1 {
        return fr.read_rows_f32(c, y0, h);
    }
    let w = fr.width();
    let mut out = Vec::with_capacity(h * w * scale);
    for j in 0..h {
        let row = fr.read_rows_f32(c, (y0 + j) / scale, 1)?;
        for &v in &row {
            for _ in 0..scale {
                out.push(v);
            }
        }
    }
    Ok(out)
}

/// [`read_rows_upscaled_f32`] in the `WORD` lane.
fn read_rows_upscaled_u16(fr: &mut Frame, c: usize, y0: usize, h: usize, scale: usize) -> Result<Vec<u16>> {
    if scale <= 1 {
        return fr.read_rows_u16(c, y0, h);
    }
    let w = fr.width();
    let mut out = Vec::with_capacity(h * w * scale);
    for j in 0..h {
        let row = fr.read_rows_u16(c, (y0 + j) / scale, 1)?;
        for &v in &row {
            for _ in 0..scale {
                out.push(v);
            }
        }
    }
    Ok(out)
}

/// Rows `y0..y0+h` of the output (canvas width `w`) from a frame of size `w_img` x `h_img`
/// shifted by `sy` (output row y reads frame row y - sy), zero outside the frame; each frame row
/// is padded with zeros to the canvas width (`rearrange_block_data`).
#[allow(clippy::too_many_arguments)]
fn read_shifted<T: Copy + Default>(
    h_img: usize,
    w_img: usize,
    w: usize,
    y0: usize,
    h: usize,
    sy: i32,
    mut read: impl FnMut(usize, usize) -> Result<Vec<T>>,
) -> Result<Vec<T>> {
    let mut out = vec![T::default(); h * w];
    let src0 = y0 as i64 - i64::from(sy);
    let lo = src0.max(0);
    let hi = (src0 + h as i64).min(h_img as i64);
    if hi > lo {
        let rows = read(lo as usize, (hi - lo) as usize)?;
        let dst = ((lo - src0) as usize) * w;
        if w_img == w {
            out[dst..dst + rows.len()].copy_from_slice(&rows);
        } else {
            for (r, src) in rows.chunks_exact(w_img.max(1)).enumerate() {
                let o = dst + r * w;
                let n = w_img.min(w);
                out[o..o + n].copy_from_slice(&src[..n]);
            }
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn stack_mean_median(seq: &Sequence, cfg: &StackConfig, p: &Plan, coeffs: &Coeffs, masks: Option<&MaskSet>) -> Result<MethodResult> {
    let is_mean = cfg.method == Method::Mean;
    let mut frames = open_frames(seq, p)?;
    let n = frames.len();
    let ((w, h), layers) = (p.canvas, p.layers);
    let infos: Vec<FrameInfo> = frames.iter().map(frame_info).collect();
    let stackcnt_sum: u32 = infos.iter().map(|i| i.stackcnt).sum();
    let livetime: f64 = infos.iter().map(|i| i.livetime).sum();
    let stackcnt_w: Vec<f64> = crate::parx::map_collect(&infos[..], |i| f64::from(i.stackcnt));
    let mut weight_log = Vec::new();
    let weights = match (&cfg.frame_weights, is_mean) {
        (_, false) => None,
        (Some(given), true) => {
            if given.len() != n || given.iter().any(|w| !w.is_finite() || *w < 0.0) || given.iter().all(|w| *w == 0.0) {
                return Err(Error::param("weight", format!("{} frame weights given for {n} frames", given.len())));
            }
            Some(vec![given.clone(); layers])
        }
        (None, true) => compute_weights(seq, &p.indices, p.weighting, coeffs, p.reglayer, &stackcnt_w, &mut weight_log)?,
    };
    astrot_core::live::flush(&mut weight_log);
    let params = RejectionParams::new(if is_mean { p.rejection } else { Rejection::None }, cfg.sig, n);
    let elem = if p.lane == Lane::F32 { 4 } else { 2 };
    let block_h = (ROW_BUDGET_BYTES / (n * w * elem).max(1)).clamp(1, h.max(1));
    let want_maps = is_mean && p.rejection != Rejection::None && cfg.rejmaps != RejMaps::None;
    let mut out = vec![0.0f32; w * h * layers];
    let mut map_low = if want_maps { vec![0u16; w * h * layers] } else { Vec::new() };
    let mut map_high = if want_maps && cfg.rejmaps == RejMaps::LowHigh { vec![0u16; w * h * layers] } else { Vec::new() };
    let mut irej = vec![[0u64; 2]; layers];
    let use32 = p.use32;
    let output_norm = cfg.output_norm;
    let byte_input = seq.bitpix == 8;

    // `seqapplyreg -drizzle` weight images (`mean_and_reject.*`: the float32 hit counts are
    // read per frame with the same row cropping as the data; is_drizzle checked in `stack()`).
    let mut wframes: Option<Vec<Frame>> = if seq.is_drizzle {
        let mut v = Vec::with_capacity(n);
        for &i in &p.indices {
            v.push(Frame::open(&drizzle_weight_path(seq, i))?);
        }
        Some(v)
    } else {
        None
    };

    // Only the mean weighs its pixels by the masks.
    let masks = masks.filter(|_| is_mean);

    // The rows of a block are read from every frame at once; while a block is combined, the
    // next one is read, so the readers and the combination run together as the threads of the
    // reference, each reading and combining its own rows, do.
    let read_block_f32 = |frames: &mut [Frame], c: usize, y0: usize, bh: usize| -> Result<Vec<Vec<f32>>> {
        frames
            .par_iter_mut()
            .enumerate()
            .map(|(f, fr)| {
                crate::parx::simd(|| {
                    let (fw, fh) = p.sizes[f];
                    read_shifted(fh * p.scale, fw * p.scale, w, y0, bh, p.shifts[f].1, |a, b| read_rows_upscaled_f32(fr, c, a, b, p.scale))
                })
            })
            .collect()
    };
    let read_block_u16 = |frames: &mut [Frame], c: usize, y0: usize, bh: usize| -> Result<Vec<Vec<u16>>> {
        frames
            .par_iter_mut()
            .enumerate()
            .map(|(f, fr)| {
                crate::parx::simd(|| {
                    let (fw, fh) = p.sizes[f];
                    read_shifted(fh * p.scale, fw * p.scale, w, y0, bh, p.shifts[f].1, |a, b| read_rows_upscaled_u16(fr, c, a, b, p.scale))
                })
            })
            .collect()
    };
    // The blocks of the log, rows from the bottom of the file; with no memory limit known, the
    // budget of a block.
    let channel_blocks: Vec<Vec<(usize, usize)>> = match block_plan(cfg, p, seq.is_drizzle) {
        Some(plan) => {
            crate::parx::map_collect(&plan.layouts[..], |l| l.iter().rev().map(|&(start, height)| (h - start - height, height)).collect())
        }
        None => crate::parx::collect_range(layers, |_| (0..h).step_by(block_h).map(|y| (y, block_h.min(h - y))).collect()),
    };
    let next_block = |c: usize, k: usize| -> Option<(usize, usize, usize)> {
        if let Some(&(y, height)) = channel_blocks[c].get(k + 1) {
            Some((c, y, height))
        } else {
            channel_blocks.get(c + 1).and_then(|l| l.first()).map(|&(y, height)| (c + 1, y, height))
        }
    };
    // The progress of the reference: every 16 rows of all the channels.
    let live = astrot_core::live::active();
    let rows_done = std::sync::atomic::AtomicUsize::new(0);
    let rows_total = (layers * h + 2) as f64;
    let stop = astrot_core::stop::token();
    let row_done = || {
        stop.point();
        if live {
            let k = rows_done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if k.is_multiple_of(16) {
                astrot_core::live::progress_fraction(k as f64 / rows_total);
            }
        }
    };
    let mut pending: Option<(BlockKey, Vec<Vec<f32>>)> = None;
    let mut pending_words: Option<(BlockKey, Vec<Vec<u16>>)> = None;
    // The integer lane: the rows of frames without shifts, masks or weights are taken straight,
    // their normalised values from one table per frame, computed as each sample would be.
    let plain_rows = masks.is_none() && wframes.is_none() && p.shifts.iter().all(|s| s.0 == 0);
    for c in 0..layers {
        let word_tables: Vec<Vec<u16>> = if p.lane == Lane::U16 && plain_rows && p.normalize != Normalization::None {
            (0..n)
                .into_par_iter()
                .map(|f| {
                    crate::parx::simd(|| {
                        (0..=u16::MAX)
                            .map(|px| match p.normalize {
                                Normalization::None => px,
                                Normalization::Additive | Normalization::AdditiveScaling => {
                                    if px > 0 {
                                        round_to_word(f64::from(px) * coeffs.scale[c][f] - coeffs.offset[c][f])
                                    } else {
                                        0
                                    }
                                }
                                Normalization::Multiplicative | Normalization::MultiplicativeScaling => {
                                    round_to_word(f64::from(px) * coeffs.scale[c][f] * coeffs.mul[c][f])
                                }
                            })
                            .collect()
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        for (block, &(y0, bh)) in channel_blocks[c].iter().enumerate() {
            let (rows_out, rej_rows): (Vec<Vec<f32>>, Vec<RowRejections>) = match p.lane {
                Lane::F32 => {
                    let pix: Vec<Vec<f32>> = match pending.take() {
                        Some((key, v)) if key == (c, y0) => v,
                        _ => read_block_f32(&mut frames, c, y0, bh)?,
                    };
                    let wpix: Option<Vec<Vec<f32>>> = match wframes.as_mut() {
                        Some(wfs) => {
                            let mut v = Vec::with_capacity(n);
                            for (f, wf) in wfs.iter_mut().enumerate() {
                                let (fw, fh) = p.sizes[f];
                                // Drizzle sequences are never upscaled at stacking (`can_upscale`).
                                v.push(read_shifted(fh * p.scale, fw * p.scale, w, y0, bh, p.shifts[f].1, |a, b| {
                                    wf.read_rows_stored(c, a, b)
                                })?);
                            }
                            Some(v)
                        }
                        None => None,
                    };
                    let ahead_of = next_block(c, block).filter(|_| wpix.is_none());
                    const TILE_F32: usize = rejection::SIDE;
                    let wl = weights.as_ref().map(|wv| wv[c].as_slice());
                    let (combined, ahead): (Combined, ReadAhead<f32>) = rayon::join(
                        || {
                            (0..bh)
                                .into_par_iter()
                                .map_init(
                                    || {
                                        (
                                            Scratch::<f32>::new(n),
                                            if masks.is_some() { vec![0.0f64; n] } else { Vec::new() },
                                            if wpix.is_some() { vec![0.0f32; n] } else { Vec::new() },
                                            if plain_rows { vec![[0.0f32; TILE_F32]; n] } else { Vec::new() },
                                            (Vec::new(), Vec::new()),
                                        )
                                    },
                                    |(sc, mw, dz, tile, (work, columns)), r| {
                                        crate::parx::simd(|| {
                                            let mut row = vec![0.0f32; w];
                                            let mut rr = vec![[0u16; 2]; if want_maps { w } else { 0 }];
                                            let mut tot = [0u64; 2];
                                            if plain_rows {
                                                let mut x0 = 0usize;
                                                while x0 < w {
                                                    let tw = TILE_F32.min(w - x0);
                                                    match p.normalize {
                                                        Normalization::None => {
                                                            for f in 0..n {
                                                                let src = &pix[f][r * w + x0..r * w + x0 + tw];
                                                                tile[f][..tw].copy_from_slice(src);
                                                            }
                                                        }
                                                        Normalization::Additive | Normalization::AdditiveScaling => {
                                                            let scales = &coeffs.scale[c];
                                                            let offsets = &coeffs.offset[c];
                                                            for f in 0..n {
                                                                let src = &pix[f][r * w + x0..r * w + x0 + tw];
                                                                let sc_f = scales[f];
                                                                let off_f = offsets[f];
                                                                for dx in 0..tw {
                                                                    let fp = src[dx];
                                                                    tile[f][dx] = if fp != 0.0 {
                                                                        let tmp = f64::from(fp) * sc_f;
                                                                        (tmp - off_f) as f32
                                                                    } else {
                                                                        0.0
                                                                    };
                                                                }
                                                            }
                                                        }
                                                        Normalization::Multiplicative | Normalization::MultiplicativeScaling => {
                                                            let scales = &coeffs.scale[c];
                                                            let muls = &coeffs.mul[c];
                                                            for f in 0..n {
                                                                let src = &pix[f][r * w + x0..r * w + x0 + tw];
                                                                let sc_f = scales[f];
                                                                let mul_f = muls[f];
                                                                for dx in 0..tw {
                                                                    let tmp = f64::from(src[dx]) * sc_f;
                                                                    tile[f][dx] = (tmp * mul_f) as f32;
                                                                }
                                                            }
                                                        }
                                                    }
                                                    let mut rejected = [[0i32; 2]; TILE_F32];
                                                    let mut means = [0.0f64; TILE_F32];
                                                    if is_mean {
                                                        // the places after the end of the row repeat its last pixel
                                                        for line in tile.iter_mut() {
                                                            let last = line[tw - 1];
                                                            line[tw..].fill(last);
                                                        }
                                                        means =
                                                            mean_and_reject_side_f32(&params, sc, tile, work, columns, wl, &mut rejected);
                                                    }
                                                    for dx in 0..tw {
                                                        let x = x0 + dx;
                                                        let result = if is_mean {
                                                            let rej = rejected[dx];
                                                            tot[0] += rej[0] as u64;
                                                            tot[1] += rej[1] as u64;
                                                            if want_maps {
                                                                rr[x] = if cfg.rejmaps == RejMaps::Merged {
                                                                    [robust::truncate_to_word(i64::from(rej[0] + rej[1])), 0]
                                                                } else {
                                                                    [
                                                                        robust::truncate_to_word(i64::from(rej[0])),
                                                                        robust::truncate_to_word(i64::from(rej[1])),
                                                                    ]
                                                                };
                                                            }
                                                            means[dx]
                                                        } else {
                                                            sc.stack.iter_mut().zip(tile.iter()).for_each(|(s, line)| *s = line[dx]);
                                                            robust::quickmedian_f32(&mut sc.stack[..n])
                                                        };
                                                        row[x] = if use32 {
                                                            if output_norm {
                                                                result as f32
                                                            } else {
                                                                set_float_in_interval(result as f32, 0.0, 1.0)
                                                            }
                                                        } else {
                                                            f32::from(round_to_word(result)) / 65535.0
                                                        };
                                                    }
                                                    x0 += tw;
                                                }
                                            } else {
                                                mw.fill(0.0);
                                                dz.fill(0.0);
                                                for x in 0..w {
                                                    for f in 0..n {
                                                        let sx = p.shifts[f].0;
                                                        let ix = x as i64 - i64::from(sx);
                                                        if sx != 0 && (ix < 0 || ix >= w as i64) {
                                                            sc.stack[f] = 0.0;
                                                            continue;
                                                        }
                                                        if let Some(ms) = masks {
                                                            mw[f] = f64::from(ms.weight(c, f, h - 1 - (y0 + r), ix as usize));
                                                        }
                                                        if let Some(wpx) = wpix.as_ref() {
                                                            dz[f] = wpx[f][r * w + ix as usize];
                                                        }
                                                        let fp = pix[f][r * w + ix as usize];
                                                        sc.stack[f] = match p.normalize {
                                                            Normalization::None => fp,
                                                            Normalization::Additive | Normalization::AdditiveScaling => {
                                                                if fp != 0.0 {
                                                                    let tmp = f64::from(fp) * coeffs.scale[c][f];
                                                                    (tmp - coeffs.offset[c][f]) as f32
                                                                } else {
                                                                    0.0
                                                                }
                                                            }
                                                            Normalization::Multiplicative | Normalization::MultiplicativeScaling => {
                                                                let tmp = f64::from(fp) * coeffs.scale[c][f];
                                                                (tmp * coeffs.mul[c][f]) as f32
                                                            }
                                                        };
                                                    }
                                                    let result = if is_mean {
                                                        let mut rej = [0i32; 2];
                                                        let dzs = if dz.is_empty() { None } else { Some(dz.as_slice()) };
                                                        let m = mean_and_reject_f32(
                                                            &params,
                                                            sc,
                                                            wl,
                                                            masks.map(|_| mw.as_slice()),
                                                            dzs,
                                                            &mut rej,
                                                        );
                                                        tot[0] += rej[0] as u64;
                                                        tot[1] += rej[1] as u64;
                                                        if want_maps {
                                                            rr[x] = if cfg.rejmaps == RejMaps::Merged {
                                                                [robust::truncate_to_word(i64::from(rej[0] + rej[1])), 0]
                                                            } else {
                                                                [
                                                                    robust::truncate_to_word(i64::from(rej[0])),
                                                                    robust::truncate_to_word(i64::from(rej[1])),
                                                                ]
                                                            };
                                                        }
                                                        m
                                                    } else {
                                                        robust::quickmedian_f32(&mut sc.stack[..n])
                                                    };
                                                    row[x] = if use32 {
                                                        if output_norm {
                                                            result as f32
                                                        } else {
                                                            set_float_in_interval(result as f32, 0.0, 1.0)
                                                        }
                                                    } else {
                                                        f32::from(round_to_word(result)) / 65535.0
                                                    };
                                                }
                                            }
                                            row_done();
                                            (row, (rr, tot))
                                        })
                                    },
                                )
                                .unzip()
                        },
                        || ahead_of.map(|(nc, ny, nh)| ((nc, ny), read_block_f32(&mut frames, nc, ny, nh))),
                    );
                    if let Some((key, block)) = ahead {
                        pending = Some((key, block?));
                    }
                    combined
                }
                Lane::U16 => {
                    let pix: Vec<Vec<u16>> = match pending_words.take() {
                        Some((key, v)) if key == (c, y0) => v,
                        _ => read_block_u16(&mut frames, c, y0, bh)?,
                    };
                    let wpix: Option<Vec<Vec<f32>>> = match wframes.as_mut() {
                        Some(wfs) => {
                            let mut v = Vec::with_capacity(n);
                            for (f, wf) in wfs.iter_mut().enumerate() {
                                let (fw, fh) = p.sizes[f];
                                v.push(read_shifted(fh * p.scale, fw * p.scale, w, y0, bh, p.shifts[f].1, |a, b| {
                                    wf.read_rows_stored(c, a, b)
                                })?);
                            }
                            Some(v)
                        }
                        None => None,
                    };
                    let ahead_of = next_block(c, block).filter(|_| wpix.is_none());
                    const TILE_U16: usize = 32;
                    let wl = weights.as_ref().map(|wv| wv[c].as_slice());
                    let (combined, ahead): (Combined, ReadAhead<u16>) = rayon::join(
                        || {
                            (0..bh)
                                .into_par_iter()
                                .map_init(
                                    || {
                                        (
                                            Scratch::<u16>::new(n),
                                            if masks.is_some() { vec![0.0f64; n] } else { Vec::new() },
                                            if wpix.is_some() { vec![0.0f32; n] } else { Vec::new() },
                                            if plain_rows { vec![0u16; TILE_U16 * n] } else { Vec::new() },
                                        )
                                    },
                                    |(sc, mw, dz, tile), r| {
                                        crate::parx::simd(|| {
                                            let mut row = vec![0.0f32; w];
                                            let mut rr = vec![[0u16; 2]; if want_maps { w } else { 0 }];
                                            let mut tot = [0u64; 2];
                                            if plain_rows {
                                                let mut x0 = 0usize;
                                                while x0 < w {
                                                    let tw = TILE_U16.min(w - x0);
                                                    if word_tables.is_empty() {
                                                        for f in 0..n {
                                                            let src = &pix[f][r * w + x0..r * w + x0 + tw];
                                                            for dx in 0..tw {
                                                                tile[dx * n + f] = src[dx];
                                                            }
                                                        }
                                                    } else {
                                                        for f in 0..n {
                                                            let src = &pix[f][r * w + x0..r * w + x0 + tw];
                                                            let tab = &word_tables[f];
                                                            for dx in 0..tw {
                                                                tile[dx * n + f] = tab[src[dx] as usize];
                                                            }
                                                        }
                                                    }
                                                    for dx in 0..tw {
                                                        let x = x0 + dx;
                                                        sc.stack[..n].copy_from_slice(&tile[dx * n..(dx + 1) * n]);
                                                        let result = if is_mean {
                                                            let mut rej = [0i32; 2];
                                                            let m = mean_and_reject_u16(&params, sc, wl, None, None, &mut rej);
                                                            tot[0] += rej[0] as u64;
                                                            tot[1] += rej[1] as u64;
                                                            if want_maps {
                                                                rr[x] = if cfg.rejmaps == RejMaps::Merged {
                                                                    [robust::truncate_to_word(i64::from(rej[0] + rej[1])), 0]
                                                                } else {
                                                                    [
                                                                        robust::truncate_to_word(i64::from(rej[0])),
                                                                        robust::truncate_to_word(i64::from(rej[1])),
                                                                    ]
                                                                };
                                                            }
                                                            m
                                                        } else {
                                                            robust::quickmedian_u16(&mut sc.stack[..n])
                                                        };
                                                        row[x] = if use32 {
                                                            let v = double_ushort_to_float_range(result);
                                                            if output_norm { v } else { set_float_in_interval(v, 0.0, 1.0) }
                                                        } else {
                                                            let r =
                                                                if output_norm && byte_input { result * (65535.0 / 255.0) } else { result };
                                                            f32::from(round_to_word(r)) / 65535.0
                                                        };
                                                    }
                                                    x0 += tw;
                                                }
                                            } else {
                                                mw.fill(0.0);
                                                dz.fill(0.0);
                                                for x in 0..w {
                                                    for f in 0..n {
                                                        let sx = p.shifts[f].0;
                                                        let ix = x as i64 - i64::from(sx);
                                                        if sx != 0 && (ix < 0 || ix >= w as i64) {
                                                            sc.stack[f] = 0;
                                                            continue;
                                                        }
                                                        if let Some(ms) = masks {
                                                            mw[f] = f64::from(ms.weight(c, f, h - 1 - (y0 + r), ix as usize));
                                                        }
                                                        if let Some(wpx) = wpix.as_ref() {
                                                            dz[f] = wpx[f][r * w + ix as usize];
                                                        }
                                                        let px = pix[f][r * w + ix as usize];
                                                        sc.stack[f] = match p.normalize {
                                                            Normalization::None => px,
                                                            Normalization::Additive | Normalization::AdditiveScaling => {
                                                                if px > 0 {
                                                                    let tmp = f64::from(px) * coeffs.scale[c][f];
                                                                    round_to_word(tmp - coeffs.offset[c][f])
                                                                } else {
                                                                    0
                                                                }
                                                            }
                                                            Normalization::Multiplicative | Normalization::MultiplicativeScaling => {
                                                                let tmp = f64::from(px) * coeffs.scale[c][f];
                                                                round_to_word(tmp * coeffs.mul[c][f])
                                                            }
                                                        };
                                                    }
                                                    let result = if is_mean {
                                                        let mut rej = [0i32; 2];
                                                        let dzl = if dz.is_empty() { None } else { Some(dz.as_slice()) };
                                                        let m = mean_and_reject_u16(
                                                            &params,
                                                            sc,
                                                            wl,
                                                            masks.map(|_| mw.as_slice()),
                                                            dzl,
                                                            &mut rej,
                                                        );
                                                        tot[0] += rej[0] as u64;
                                                        tot[1] += rej[1] as u64;
                                                        if want_maps {
                                                            rr[x] = if cfg.rejmaps == RejMaps::Merged {
                                                                [robust::truncate_to_word(i64::from(rej[0] + rej[1])), 0]
                                                            } else {
                                                                [
                                                                    robust::truncate_to_word(i64::from(rej[0])),
                                                                    robust::truncate_to_word(i64::from(rej[1])),
                                                                ]
                                                            };
                                                        }
                                                        m
                                                    } else {
                                                        robust::quickmedian_u16(&mut sc.stack[..n])
                                                    };
                                                    row[x] = if use32 {
                                                        let v = double_ushort_to_float_range(result);
                                                        if output_norm { v } else { set_float_in_interval(v, 0.0, 1.0) }
                                                    } else {
                                                        let r = if output_norm && byte_input { result * (65535.0 / 255.0) } else { result };
                                                        f32::from(round_to_word(r)) / 65535.0
                                                    };
                                                }
                                            }
                                            row_done();
                                            (row, (rr, tot))
                                        })
                                    },
                                )
                                .unzip()
                        },
                        || ahead_of.map(|(nc, ny, nh)| ((nc, ny), read_block_u16(&mut frames, nc, ny, nh))),
                    );
                    if let Some((key, block)) = ahead {
                        pending_words = Some((key, block?));
                    }
                    combined
                }
            };
            let first = (c * h + y0) * w;
            crate::parx::chunks_mut_enum(&mut out[first..first + bh * w], w.max(1), |r, row| row.copy_from_slice(&rows_out[r]));
            for (r, (rr, tot)) in rej_rows.into_iter().enumerate() {
                irej[c][0] += tot[0];
                irej[c][1] += tot[1];
                if want_maps {
                    let base = (c * h + y0 + r) * w;
                    for (x, v) in rr.into_iter().enumerate() {
                        map_low[base + x] = v[0];
                        if cfg.rejmaps == RejMaps::LowHigh {
                            map_high[base + x] = v[1];
                        }
                    }
                }
            }
        }
    }
    astrot_core::live::progress("Finalizing stacking...", rows_done.load(std::sync::atomic::Ordering::Relaxed) as f64 / rows_total);
    let mut log = weight_log;
    if is_mean {
        let nb_tot = w as f64 * h as f64 * n as f64;
        for (c, r) in irej.iter().enumerate() {
            log.push(format!(
                "Pixel rejection in channel #{c}: {:.3}% - {:.3}%",
                r[0] as f64 / nb_tot * 100.0,
                r[1] as f64 / nb_tot * 100.0
            ));
        }
    }
    if use32 && output_norm {
        norm_to_0_1_range(&mut out);
    }
    astrot_core::live::flush(&mut log);
    astrot_core::live::progress(if is_mean { "Rejection stacking complete." } else { "Median stacking complete." }, 1.0);
    log.push(format!("{} stacking complete. {} images have been stacked.", if is_mean { "Rejection" } else { "Median" }, n));
    let mut img = Image::from_planar(w, h, layers, out)?;
    let format = if use32 { SampleFormat::F32 } else { SampleFormat::U16 };
    img.meta.source_format = Some(format);
    let ref_pos = p.indices.iter().position(|&i| i == p.ref_image).unwrap_or(0);
    let stackcnt = if stackcnt_sum == 0 { n as u32 } else { stackcnt_sum };
    result_metadata(&mut img, &frames[ref_pos], &infos, stackcnt, livetime);
    let mut maps = Vec::new();
    if want_maps {
        let inv = 1.0f32 / n as f32;
        let to_img = |m: &[u16]| Image::from_planar(w, h, layers, crate::parx::map_collect(m, |&v| f32::from(v) * inv));
        if cfg.rejmaps == RejMaps::Merged {
            maps.push(("_low+high_rejmap".to_string(), to_img(&map_low)?, true));
        } else {
            maps.push(("_low_rejmap".to_string(), to_img(&map_low)?, true));
            maps.push(("_high_rejmap".to_string(), to_img(&map_high)?, false));
        }
        for m in &mut maps {
            m.1.meta.source_format = Some(SampleFormat::F32);
        }
    }
    Ok((img, format, maps, log))
}

/// `normalization_get_max_number_of_threads`.
fn normalization_threads(seq: &Sequence, threads: usize) -> usize {
    let pixels = seq.rx as u64 * seq.ry as u64;
    let layers = seq.nb_layers.max(1) as u64;
    let per_image = if seq.bitpix == -32 { pixels * (layers + 2) * 4 } else { pixels * ((layers + 1) * 2 + 8) };
    let mb = (per_image / (1024 * 1024)).max(1);
    astrot_seq::parallel::max_memory_mb().map_or(threads, |avail| (avail / mb) as usize).min(threads)
}

/// `stack_get_max_number_of_rows` and `stack_compute_parallel_blocks` of the reference: the memory
/// available for the stacking and its plan of parallel blocks, on the live log.
struct BlockPlan {
    memory: u64,
    blocks: u64,
    height: u64,
    remainder: u64,
    /// Per channel, the blocks as (first row from the top, height).
    layouts: Vec<Vec<(usize, usize)>>,
}

/// `stack_get_max_number_of_rows`, `refine_blocks_candidate`, `stack_compute_parallel_blocks`.
fn block_plan(cfg: &StackConfig, p: &Plan, drizzle: bool) -> Option<BlockPlan> {
    const MB: u64 = 1024 * 1024;
    let avail = astrot_seq::parallel::max_memory_mb().unwrap_or(1 << 40);
    let ((w, h), layers) = ((p.canvas.0 as u64, p.canvas.1 as u64), p.layers as u64);
    let n = p.indices.len() as u64;
    let elem = if p.lane == Lane::F32 { 4 } else { 2 };
    let is_mean = cfg.method == Method::Mean;
    let maps = match (is_mean && p.rejection != Rejection::None, cfg.rejmaps) {
        (false, _) | (_, RejMaps::None) => 0,
        (_, RejMaps::Merged) => 1,
        (_, RejMaps::LowHigh) => 2,
    };
    let memory = avail.saturating_sub(w * h * layers * elem / MB).saturating_sub(maps * w * h * layers * 2 / MB);
    let masking = cfg.feather > 0;
    let per_row = n * w * (elem + if masking { 4 } else { 0 } + if drizzle { 4 } else { 0 }) + if masking { w * 4 } else { 0 };
    let rows = (memory * MB / per_row.max(1)).min(h * layers);
    let threads = astrot_seq::parallel::max_threads() as u64;
    if rows == 0 {
        return None;
    }
    let mut candidate = threads;
    while rows * candidate / threads < h * layers {
        candidate += 1;
    }
    let factor = if layers == 3 { 3 } else { 1 };
    let ceiling = |v: u64, m: u64| v.div_ceil(m) * m;
    let blocks = if threads < 4 {
        let of = if factor != 1 && threads.is_multiple_of(factor) { threads } else { factor * threads };
        ceiling(candidate, of)
    } else {
        let allowed = if threads < 8 { 1 } else { 3 };
        let mut c = ceiling(candidate, factor);
        loop {
            let rem = c % threads;
            if rem == 0 || rem >= threads - allowed {
                break c;
            }
            c += factor;
        }
    };
    let height = h * layers / blocks;
    let first_remainder = h % (blocks / layers).max(1);
    let mut layouts = vec![Vec::new(); layers as usize];
    let (mut channel, mut row, mut remainder, mut j) = (0u64, 0i64, first_remainder as i64, 0u64);
    let (ih, ih_block) = (h as i64, height as i64);
    while channel < layers {
        if j >= blocks {
            return None;
        }
        let start = row;
        let mut end = row + ih_block - 1;
        if remainder > 0 {
            end += 1;
            remainder -= 1;
        }
        let same_channel = channel;
        if end >= ih - 1 || ih - end < ih_block / 10 {
            end = ih - 1;
            row = 0;
            channel += 1;
            remainder = ih - (blocks / layers) as i64 * ih_block;
        } else {
            row = end + 1;
        }
        layouts[same_channel as usize].push((start as usize, (end - start + 1) as usize));
        j += 1;
    }
    Some(BlockPlan { memory, blocks, height, remainder: first_remainder, layouts })
}

/// The log of `stack_get_max_number_of_rows` and `stack_compute_parallel_blocks`.
fn log_stack_blocks(cfg: &StackConfig, p: &Plan, drizzle: bool) {
    if astrot_seq::parallel::max_memory_mb().is_none() {
        return;
    }
    let Some(plan) = block_plan(cfg, p, drizzle) else { return };
    astrot_core::live::log(&format!("Using {} MB memory maximum for stacking", plan.memory));
    astrot_core::live::log(&format!("We have {} parallel blocks of size {} (+{}) for stacking.", plan.blocks, plan.height, plan.remainder));
}

/// The stored mask of a frame, its size and the log of its worker.
type StoredMask = (Vec<f32>, (usize, usize), Vec<String>);

/// The masks of the frames of a stack, one per distinct block layout of the channels.
struct MaskSet {
    layout_of: Vec<usize>,
    frames: Vec<Vec<feather::FrameMask>>,
}

impl MaskSet {
    fn weight(&self, channel: usize, frame: usize, row: usize, col: usize) -> f32 {
        self.frames[frame][self.layout_of[channel]].get(row, col)
    }
}

/// `get_sequence_cache_filename(seq, i, "cache", "msk")`, with the date check of the reference.
fn mask_cache_file(seq: &Sequence, i: usize) -> Option<std::path::PathBuf> {
    let base = seq.image_basename(i)?;
    Some(seq.dir.join("cache").join(format!("{base}.msk")))
}

fn cached_mask(seq: &Sequence, i: usize, file: &std::path::Path, size: (usize, usize)) -> Option<Vec<f32>> {
    let secs = |p: &std::path::Path| {
        std::fs::metadata(p).and_then(|m| m.modified()).ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs())
    };
    if secs(file)? < secs(&seq.image_path(i)?)? {
        let _ = std::fs::remove_file(file);
        return None;
    }
    let mut r = astrot_fits::FitsImageReader::open(file).ok()?;
    if (r.width(), r.height()) != size {
        return None;
    }
    r.read_rows(0, 0, size.1).ok()
}

/// `compute_masks`: the distance mask of every frame, kept in the cache folder of the sequence and
/// used again while it is newer than the frame; then the masks over the blocks of the stack.
fn compute_masks(seq: &Sequence, cfg: &StackConfig, p: &Plan, log: &mut Vec<String>) -> Result<MaskSet> {
    let plan = block_plan(cfg, p, seq.is_drizzle).ok_or_else(|| Error::param("stack", "Not enough memory to do this operation"))?;
    let n = p.indices.len();
    let layers = p.layers;
    let description = "Compute feathering masks";
    let elem = if p.lane == Lane::F32 { 4 } else { 2 };
    let largest = p.sizes.iter().map(|s| s.0 * s.1 * p.scale * p.scale).max().unwrap_or(0);
    let copies = (largest + largest / 100 + largest / 100 * 8) as u64 / (1024 * 1024);
    let required = (largest * layers * elem) as u64 / (1024 * 1024) + copies;
    let workers = astrot_seq::parallel::parallel_images(required.max(1), n);
    log.push(format!("{description}: with the current memory and thread limits, up to {workers} thread(s) can be used"));
    log.push(format!("{description}: processing..."));
    astrot_core::live::flush(log);
    let started = std::time::Instant::now();
    let done = std::sync::atomic::AtomicUsize::new(0);
    let order: Vec<usize> = (0..n).collect();
    let layer = if layers == 3 { 1 } else { 0 };
    let computed = astrot_seq::parallel::map_ordered(&order, workers, |&f| -> Result<StoredMask> {
        let i = p.indices[f];
        let (fw, fh) = p.sizes[f];
        let (rx, ry) = (fw * p.scale, fh * p.scale);
        let size = feather::downscaled_size(rx, ry);
        if size.0 == 0 || size.1 == 0 {
            return Err(Error::param("stack", format!("Failed to save mask for image {}", i + 1)));
        }
        let mut lines = Vec::new();
        // The frames of `-upscale` exist only on the grid of the stack: their masks are not kept.
        let file = if p.scale == 1 { mask_cache_file(seq, i) } else { None };
        if let Some(stored) = file.as_deref().and_then(|c| cached_mask(seq, i, c, size)) {
            lines.push(format!("Mask for image {} already exists, skipping", i + 1));
            astrot_core::live::flush(&mut lines);
            return Ok((stored, size, lines));
        }
        let mut frame = Frame::open_sequence(seq, i)?;
        let plane = frame.read_rows_f32(layer, 0, fh)?;
        let mut mask = vec![0u8; rx * ry];
        crate::parx::chunks_mut_enum(&mut (mask)[..], rx, |y, row_out| {
            if y >= ry {
                return;
            }
            let src = &plane[(y / p.scale) * fw..(y / p.scale + 1) * fw];
            for x in 0..rx {
                if src[x / p.scale] != 0.0 {
                    row_out[x] = 255;
                }
            }
        });
        drop(plane);
        let stored = feather::downscale_blend_mask(&mut mask, rx, ry, size.0, size.1);
        if let Some(c) = file.as_deref() {
            if let Some(dir) = c.parent() {
                std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, e))?;
            }
            let image = Image::from_planar(size.0, size.1, 1, stored.clone())?;
            astrot_fits::write_image(c, &image, SampleFormat::F32)
                .map_err(|e| Error::param("stack", format!("Failed to save mask for image {}: {e}", i + 1)))?;
            lines.push(format!("Saving mask file {}", c.display()));
            astrot_core::live::flush(&mut lines);
        }
        let k = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let name = seq.image_path(i).and_then(|f| f.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
        astrot_core::live::progress(&format!("{description}. Processing image {} ({name})", i + 1), k as f64 / n as f64);
        Ok((stored, size, lines))
    });
    let mut stored_all = Vec::with_capacity(n);
    for frame in computed {
        let (stored, size, mut lines) = frame?;
        log.append(&mut lines);
        stored_all.push((stored, size));
    }
    log.push("Sequence processing succeeded.".into());
    astrot_core::live::flush(log);
    astrot_core::live::time_msg("Execution time", started);

    let mut layouts: Vec<&Vec<(usize, usize)>> = Vec::new();
    let mut layout_of = Vec::with_capacity(layers);
    for l in &plan.layouts {
        let id = layouts.iter().position(|o| *o == l).unwrap_or_else(|| {
            layouts.push(l);
            layouts.len() - 1
        });
        layout_of.push(id);
    }
    let canvas_h = p.canvas.1;
    let frames: Vec<Vec<feather::FrameMask>> = (0..n)
        .into_par_iter()
        .map(|f| {
            crate::parx::simd(|| {
                let (rx, ry) = (p.sizes[f].0 * p.scale, p.sizes[f].1 * p.scale);
                // The rows of the stack read the frame at y - shifty in the file: from the top, the
                // shift of the reference is that one less the difference of the heights.
                let shifty = i64::from(p.shifts[f].1) - (canvas_h as i64 - ry as i64);
                let (stored, size) = &stored_all[f];

                crate::parx::tasks(&layouts[..], |l| feather::frame_mask(stored, *size, (rx, ry), canvas_h, l, shifty, cfg.feather))
            })
        })
        .collect();
    Ok(MaskSet { layout_of, frames })
}

/// `norm_to_0_1_range`: min/max over non-zero samples starting at index 1 (as in C).
fn norm_to_0_1_range(data: &mut [f32]) {
    let wider = |(lo, hi): (f32, f32), (a, b): (f32, f32)| (if a < lo { a } else { lo }, if b > hi { b } else { hi });
    let none = (f32::MAX, -f32::MAX);
    let (mini, maxi) = crate::parx::blocks(data.get(1..).unwrap_or(&[]), |_, part| {
        part.iter().filter(|v| **v != 0.0).fold(none, |ends, &v| wider(ends, (v, v)))
    })
    .into_iter()
    .fold(none, wider);
    crate::parx::each_mut(&mut (data)[..], |v| {
        *v = if *v == 0.0 { 0.0 } else { (*v - mini) / (maxi - mini) };
    });
}

fn read_frame_f32(f: &mut Frame, layers: usize) -> Result<Vec<f32>> {
    let h = f.height();
    let mut v = Vec::new();
    for c in 0..layers {
        v.extend(f.read_rows_f32(c, 0, h)?);
    }
    Ok(v)
}

fn read_frame_u16(f: &mut Frame, layers: usize) -> Result<Vec<u16>> {
    let h = f.height();
    let mut v = Vec::new();
    for c in 0..layers {
        v.extend(f.read_rows_u16(c, 0, h)?);
    }
    Ok(v)
}

fn stack_sum(seq: &Sequence, p: &Plan) -> Result<MethodResult> {
    let drizzle = seq.is_drizzle;
    let mut frames = open_frames(seq, p)?;
    let ((w, h), layers) = (p.canvas, p.layers);
    let nbdata = w * h;
    let infos: Vec<FrameInfo> = frames.iter().map(frame_info).collect();
    let use_fsum = drizzle || p.lane == Lane::F32;
    let mut fsum = if use_fsum { vec![0.0f64; nbdata * layers] } else { Vec::new() };
    // the engine `sum.c`: drizzle (like 32-bit input) always accumulates in double;
    // the weights sum in `fweight` replaces the usual max normalisation.
    let mut fweight = if drizzle { vec![0.0f64; nbdata * layers] } else { Vec::new() };
    let mut isum = if use_fsum { Vec::new() } else { vec![0u64; nbdata * layers] };
    // The frames are read by parallel workers, a batch at a time; the sums keep the order of the
    // frames, so the rounding of the accumulation does not depend on the workers.
    let workers = astrot_seq::parallel::parallel_images(astrot_seq::parallel::image_mb(w, h, layers, 8), frames.len());
    type SumFrame = (Option<Vec<f32>>, Option<Vec<u16>>, Option<Vec<f32>>);
    let mut pending: std::collections::VecDeque<SumFrame> = std::collections::VecDeque::new();
    let total = frames.len();
    for f in 0..total {
        if pending.is_empty() {
            let end = (f + workers).min(total);
            let read: Result<Vec<SumFrame>> = frames[f..end]
                .par_iter_mut()
                .enumerate()
                .map(|(k, fr)| {
                    crate::parx::simd(|| {
                        let (_, fh) = p.sizes[f + k];
                        let fnb = p.sizes[f + k].0 * fh;
                        let fdata = if p.lane == Lane::F32 { Some(read_frame_f32(fr, layers)?) } else { None };
                        let udata = if p.lane == Lane::U16 { Some(read_frame_u16(fr, layers)?) } else { None };
                        let wdata = if drizzle {
                            let mut wf = Frame::open(&drizzle_weight_path(seq, p.indices[f + k]))?;
                            let mut v = vec![0.0f32; fnb * layers];
                            for l in 0..layers {
                                let rows = wf.read_rows_stored(l, 0, fh)?;
                                v[l * fnb..(l + 1) * fnb].copy_from_slice(&rows);
                            }
                            Some(v)
                        } else {
                            None
                        };
                        Ok((fdata, udata, wdata))
                    })
                })
                .collect();
            pending.extend(read?);
        }
        let Some((fdata, udata, wdata)) = pending.pop_front() else { break };
        let (sx, sy) = p.shifts[f];
        let (fw, fh) = p.sizes[f];
        let fnb = fw * fh;
        let (vfw, vfh) = (fw * p.scale, fh * p.scale);
        let y_start = i64::from(sy).clamp(0, h as i64) as usize;
        let y_end = ((vfh as i64 + i64::from(sy)).clamp(0, h as i64)) as usize;
        let x_start = i64::from(sx).clamp(0, w as i64) as usize;
        let x_end = ((vfw as i64 + i64::from(sx)).clamp(0, w as i64)) as usize;
        if y_start >= y_end || x_start >= x_end {
            continue;
        }
        let scale = p.scale;
        let row_x_len = x_end - x_start;
        let src_x0_base = (x_start as i64 - i64::from(sx)) as usize;
        // Frames stay strictly in 0..total order; within a frame, destination rows are disjoint,
        // so parallelizing per-row accumulation is bit-exact.
        if let Some(wd) = &wdata {
            for l in 0..layers {
                let fsum_layer = &mut fsum[l * nbdata + y_start * w..l * nbdata + y_end * w];
                let fw_layer = &mut fweight[l * nbdata + y_start * w..l * nbdata + y_end * w];
                let wd_layer = &wd[l * fnb..(l + 1) * fnb];
                let fd_layer = fdata.as_deref().map(|d| &d[l * fnb..(l + 1) * fnb]);
                let ud_layer = udata.as_deref().map(|d| &d[l * fnb..(l + 1) * fnb]);
                fsum_layer.par_chunks_mut(w).zip(fw_layer.par_chunks_mut(w)).enumerate().for_each(|(dy, (srow, wrow))| {
                    crate::parx::simd(|| {
                        let ny = (y_start + dy) as i64 - i64::from(sy);
                        let src_row_base = (ny as usize / scale) * fw;
                        if src_row_base >= fnb {
                            return;
                        }
                        if scale == 1 {
                            let len = row_x_len.min(fnb.saturating_sub(src_row_base + src_x0_base));
                            let dst_s = &mut srow[x_start..x_start + len];
                            let dst_w = &mut wrow[x_start..x_start + len];
                            let w_src = &wd_layer[src_row_base + src_x0_base..src_row_base + src_x0_base + len];
                            if let Some(d) = fd_layer {
                                let p_src = &d[src_row_base + src_x0_base..src_row_base + src_x0_base + len];
                                for ((ds, dw), (&pv, &wv)) in dst_s.iter_mut().zip(dst_w.iter_mut()).zip(p_src.iter().zip(w_src.iter())) {
                                    let wgt = f64::from(wv);
                                    *ds += f64::from(pv) * wgt;
                                    *dw += wgt;
                                }
                            } else if let Some(d) = ud_layer {
                                let p_src = &d[src_row_base + src_x0_base..src_row_base + src_x0_base + len];
                                for ((ds, dw), (&pv, &wv)) in dst_s.iter_mut().zip(dst_w.iter_mut()).zip(p_src.iter().zip(w_src.iter())) {
                                    let wgt = f64::from(wv);
                                    *ds += f64::from(pv) * wgt;
                                    *dw += wgt;
                                }
                            } else {
                                for (dw, &wv) in dst_w.iter_mut().zip(w_src.iter()) {
                                    *dw += f64::from(wv);
                                }
                            }
                        } else {
                            for x in x_start..x_end {
                                let ii = src_row_base + ((x as i64 - i64::from(sx)) as usize / scale);
                                if ii < fnb {
                                    let wgt = f64::from(wd_layer[ii]);
                                    if let Some(d) = fd_layer {
                                        srow[x] += f64::from(d[ii]) * wgt;
                                    } else if let Some(d) = ud_layer {
                                        srow[x] += f64::from(d[ii]) * wgt;
                                    }
                                    wrow[x] += wgt;
                                }
                            }
                        }
                    });
                });
            }
        } else if let Some(d) = &fdata {
            for l in 0..layers {
                let fsum_layer = &mut fsum[l * nbdata + y_start * w..l * nbdata + y_end * w];
                let d_layer = &d[l * fnb..(l + 1) * fnb];
                fsum_layer.par_chunks_mut(w).enumerate().for_each(|(dy, srow)| {
                    crate::parx::simd(|| {
                        let ny = (y_start + dy) as i64 - i64::from(sy);
                        let src_row_base = (ny as usize / scale) * fw;
                        if src_row_base >= fnb {
                            return;
                        }
                        if scale == 1 {
                            let len = row_x_len.min(fnb.saturating_sub(src_row_base + src_x0_base));
                            let dst_s = &mut srow[x_start..x_start + len];
                            let p_src = &d_layer[src_row_base + src_x0_base..src_row_base + src_x0_base + len];
                            for (ds, &pv) in dst_s.iter_mut().zip(p_src.iter()) {
                                *ds += f64::from(pv);
                            }
                        } else {
                            for x in x_start..x_end {
                                let ii = src_row_base + ((x as i64 - i64::from(sx)) as usize / scale);
                                if ii < fnb {
                                    srow[x] += f64::from(d_layer[ii]);
                                }
                            }
                        }
                    });
                });
            }
        } else if let Some(d) = &udata {
            for l in 0..layers {
                let isum_layer = &mut isum[l * nbdata + y_start * w..l * nbdata + y_end * w];
                let d_layer = &d[l * fnb..(l + 1) * fnb];
                isum_layer.par_chunks_mut(w).enumerate().for_each(|(dy, srow)| {
                    crate::parx::simd(|| {
                        let ny = (y_start + dy) as i64 - i64::from(sy);
                        let src_row_base = (ny as usize / scale) * fw;
                        if src_row_base >= fnb {
                            return;
                        }
                        if scale == 1 {
                            let len = row_x_len.min(fnb.saturating_sub(src_row_base + src_x0_base));
                            let dst_s = &mut srow[x_start..x_start + len];
                            let p_src = &d_layer[src_row_base + src_x0_base..src_row_base + src_x0_base + len];
                            for (ds, &pv) in dst_s.iter_mut().zip(p_src.iter()) {
                                *ds += u64::from(pv);
                            }
                        } else {
                            for x in x_start..x_end {
                                let ii = src_row_base + ((x as i64 - i64::from(sx)) as usize / scale);
                                if ii < fnb {
                                    srow[x] += u64::from(d_layer[ii]);
                                }
                            }
                        }
                    });
                });
            }
        }
    }
    let (data, format) = if seq.is_drizzle {
        // divide by the drizzle weights instead of normalising by the max (sum.c).
        let out32 = p.use32 || p.lane == Lane::F32;
        let is_f32_lane = p.lane == Lane::F32;
        let mut data = vec![0.0f32; nbdata * layers];
        crate::parx::each_mut_enum(&mut data[..], |px, out_px| {
            let ws = fweight[px];
            *out_px = if ws > 0.0 {
                let m = fsum[px] / ws;
                if out32 {
                    if is_f32_lane { m as f32 } else { (m * (1.0 / 65535.0)) as f32 }
                } else {
                    f32::from(round_to_word(m)) / 65535.0
                }
            } else {
                0.0 // avoid division by zero (sum.c `*fromw > 0.0` guard)
            };
        });
        (data, if out32 { SampleFormat::F32 } else { SampleFormat::U16 })
    } else if p.lane == Lane::F32 {
        let fmax = crate::parx::blocks(&fsum, |_, part| part.iter().fold(0.0f64, |m, &v| if v > m { v } else { m }))
            .into_iter()
            .fold(0.0, f64::max);
        if fmax == 0.0 {
            return Err(Error::param("sum", "sum stacking produced an empty image"));
        }
        let ratio = 1.0 / fmax;
        (crate::parx::map_collect(&fsum[..], |&v| (v * ratio) as f32), SampleFormat::F32)
    } else {
        let max = isum.par_iter().copied().max().unwrap_or(0);
        if max == 0 {
            return Err(Error::param("sum", "sum stacking produced an empty image"));
        }
        if p.use32 {
            let ratio = 1.0 / max as f64;
            (crate::parx::map_collect(&isum[..], |&v| (v as f64 * ratio) as f32), SampleFormat::F32)
        } else {
            let ratio = if max > 65535 { 65535.0 / max as f64 } else { 1.0 };
            (
                crate::parx::map_collect(&isum[..], |&v| {
                    f32::from(if ratio == 1.0 { round_to_word(v as f64) } else { round_to_word(v as f64 * ratio) }) / 65535.0
                }),
                SampleFormat::U16,
            )
        }
    };
    let mut img = Image::from_planar(w, h, layers, data)?;
    img.meta.source_format = Some(format);
    let livetime: f64 = infos.iter().map(|i| i.exposure).sum();
    let ref_pos = p.indices.iter().position(|&i| i == p.ref_image).unwrap_or(0);
    result_metadata(&mut img, &frames[ref_pos], &infos, frames.len() as u32, livetime);
    Ok((img, format, Vec::new(), vec!["Sum stacking complete.".into()]))
}

fn stack_minmax(seq: &Sequence, p: &Plan, ismax: bool) -> Result<MethodResult> {
    let mut frames = open_frames(seq, p)?;
    let ((w, h), layers) = (p.canvas, p.layers);
    let nbdata = w * h;
    let infos: Vec<FrameInfo> = frames.iter().map(frame_info).collect();
    let is_float = p.lane == Lane::F32;
    let mut ff = if is_float { vec![if ismax { 0.0f32 } else { 1.0 }; nbdata * layers] } else { Vec::new() };
    let mut fw = if is_float { Vec::new() } else { vec![if ismax { 0u16 } else { 65535 }; nbdata * layers] };
    let workers =
        astrot_seq::parallel::parallel_images(astrot_seq::parallel::image_mb(w, h, layers, if is_float { 4 } else { 2 }), frames.len());
    type MinMaxFrame = (Option<Vec<f32>>, Option<Vec<u16>>);
    let mut pending: std::collections::VecDeque<MinMaxFrame> = std::collections::VecDeque::new();
    let total = frames.len();
    for f in 0..total {
        if pending.is_empty() {
            let end = (f + workers).min(total);
            let read: Result<Vec<MinMaxFrame>> = frames[f..end]
                .par_iter_mut()
                .map(|fr| {
                    crate::parx::simd(|| {
                        let fdata = if is_float { Some(read_frame_f32(fr, layers)?) } else { None };
                        let udata = if is_float { None } else { Some(read_frame_u16(fr, layers)?) };
                        Ok((fdata, udata))
                    })
                })
                .collect();
            pending.extend(read?);
        }
        let Some((fdata, udata)) = pending.pop_front() else { break };
        let (sx, sy) = p.shifts[f];
        let (iw, ih) = p.sizes[f];
        let fnb = iw * ih;
        let (viw, vih) = (iw * p.scale, ih * p.scale);
        let y_start = i64::from(sy).clamp(0, h as i64) as usize;
        let y_end = ((vih as i64 + i64::from(sy)).clamp(0, h as i64)) as usize;
        let x_start = i64::from(sx).clamp(0, w as i64) as usize;
        let x_end = ((viw as i64 + i64::from(sx)).clamp(0, w as i64)) as usize;
        if y_start >= y_end || x_start >= x_end {
            continue;
        }
        let scale = p.scale;
        let row_x_len = x_end - x_start;
        let src_x0_base = (x_start as i64 - i64::from(sx)) as usize;
        if let Some(d) = &fdata {
            for l in 0..layers {
                let dst_layer = &mut ff[l * nbdata + y_start * w..l * nbdata + y_end * w];
                let d_layer = &d[l * fnb..(l + 1) * fnb];
                dst_layer.par_chunks_mut(w).enumerate().for_each(|(dy, drow)| {
                    crate::parx::simd(|| {
                        let ny = (y_start + dy) as i64 - i64::from(sy);
                        let src_row_base = (ny as usize / scale) * iw;
                        if scale == 1 {
                            let dst_s = &mut drow[x_start..x_start + row_x_len];
                            let p_src = &d_layer[src_row_base + src_x0_base..src_row_base + src_x0_base + row_x_len];
                            if ismax {
                                for (dst, &cur) in dst_s.iter_mut().zip(p_src.iter()) {
                                    if cur > *dst {
                                        *dst = cur;
                                    }
                                }
                            } else {
                                for (dst, &cur) in dst_s.iter_mut().zip(p_src.iter()) {
                                    if cur < *dst {
                                        *dst = cur;
                                    }
                                }
                            }
                        } else if ismax {
                            for x in x_start..x_end {
                                let cur = d_layer[src_row_base + ((x as i64 - i64::from(sx)) as usize / scale)];
                                if cur > drow[x] {
                                    drow[x] = cur;
                                }
                            }
                        } else {
                            for x in x_start..x_end {
                                let cur = d_layer[src_row_base + ((x as i64 - i64::from(sx)) as usize / scale)];
                                if cur < drow[x] {
                                    drow[x] = cur;
                                }
                            }
                        }
                    });
                });
            }
        } else if let Some(d) = &udata {
            for l in 0..layers {
                let dst_layer = &mut fw[l * nbdata + y_start * w..l * nbdata + y_end * w];
                let d_layer = &d[l * fnb..(l + 1) * fnb];
                dst_layer.par_chunks_mut(w).enumerate().for_each(|(dy, drow)| {
                    crate::parx::simd(|| {
                        let ny = (y_start + dy) as i64 - i64::from(sy);
                        let src_row_base = (ny as usize / scale) * iw;
                        if scale == 1 {
                            let dst_s = &mut drow[x_start..x_start + row_x_len];
                            let p_src = &d_layer[src_row_base + src_x0_base..src_row_base + src_x0_base + row_x_len];
                            if ismax {
                                for (dst, &cur) in dst_s.iter_mut().zip(p_src.iter()) {
                                    if cur > *dst {
                                        *dst = cur;
                                    }
                                }
                            } else {
                                for (dst, &cur) in dst_s.iter_mut().zip(p_src.iter()) {
                                    if cur < *dst {
                                        *dst = cur;
                                    }
                                }
                            }
                        } else if ismax {
                            for x in x_start..x_end {
                                let cur = d_layer[src_row_base + ((x as i64 - i64::from(sx)) as usize / scale)];
                                if cur > drow[x] {
                                    drow[x] = cur;
                                }
                            }
                        } else {
                            for x in x_start..x_end {
                                let cur = d_layer[src_row_base + ((x as i64 - i64::from(sx)) as usize / scale)];
                                if cur < drow[x] {
                                    drow[x] = cur;
                                }
                            }
                        }
                    });
                });
            }
        }
    }
    let (data, format) = if is_float {
        (ff, SampleFormat::F32)
    } else {
        let fmt = if seq.bitpix == 8 { SampleFormat::U8 } else { SampleFormat::U16 };
        let scale = if seq.bitpix == 8 { 1.0 / 255.0 } else { 1.0 / 65535.0 };
        (crate::parx::map_collect(&fw[..], |&v| f32::from(v) * scale as f32), fmt)
    };
    let mut img = Image::from_planar(w, h, layers, data)?;
    img.meta.source_format = Some(format);
    let livetime: f64 = infos.iter().map(|i| i.exposure).sum();
    let ref_pos = p.indices.iter().position(|&i| i == p.ref_image).unwrap_or(0);
    result_metadata(&mut img, &frames[ref_pos], &infos, frames.len() as u32, livetime);
    Ok((img, format, Vec::new(), vec!["Stacking complete.".into()]))
}

/// the engine's default result name: `<seqname>[_]stacked`.
pub fn default_output_name(seq: &Sequence) -> String {
    let suffix = if seq.name.ends_with('_') || seq.name.ends_with('-') { "" } else { "_" };
    format!("{}{}stacked", seq.name, suffix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astrot_seq::RegParam;

    fn u16_frame(dir: &std::path::Path, name: &str, w: usize, h: usize, fill: impl Fn(usize, usize) -> u16) {
        let data: Vec<f32> = (0..h * w).map(|i| fill(i % w, i / w) as f32 / 65535.0).collect();
        let mut img = Image::from_planar(w, h, 1, data).expect("the frame allocates");
        img.meta.source_format = Some(SampleFormat::U16);
        astrot_fits::write_image(dir.join(name), &img, SampleFormat::U16).expect("the frame is written");
    }

    fn translated(dx: f64, dy: f64) -> RegParam {
        let mut r = RegParam::default();
        r.h[2] = dx;
        r.h[5] = dy;
        r
    }

    /// A file cut short is left out of the stack and named; the reference moves to a whole frame.
    #[test]
    fn a_file_cut_short_is_left_out() {
        for cut in 1..=3 {
            let dir = std::env::temp_dir().join(format!("astrot_stack_cut{cut}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("scratch");
            for k in 1..=3u16 {
                u16_frame(&dir, &format!("s_0000{k}.fit"), 64, 64, |_, _| 1000 * k);
            }
            let path = dir.join(format!("s_0000{cut}.fit"));
            let bytes = std::fs::read(&path).expect("frame");
            std::fs::write(&path, &bytes[..bytes.len() - 5000]).expect("cut");
            let mut seq = Sequence::new_regular(dir.clone(), "s_", 1, 3, 5);
            seq.seq_type = astrot_seq::SeqType::Regular;
            seq.reference_image = cut - 1;
            let out = stack(&mut seq, &StackConfig { method: Method::Mean, ..Default::default() }).expect("the others are stacked");
            let mean = f32::from((6000 - 1000 * cut as u16) / 2) / 65535.0;
            assert!((out.image.data()[0] - mean).abs() < 1e-4, "{} {mean}", out.image.data()[0]);
            assert!(out.log.iter().any(|l| l.contains(&format!("s_0000{cut}.fit is incomplete"))), "{:?}", out.log);
            std::fs::remove_dir_all(&dir).expect("cleanup");
        }
    }

    /// `-upscale`: the engine rewrites the sequence double-sized (`stacking/upscaling.c`,
    /// `OPENCV_NEAREST`) and stacks it with doubled shifts; the result is the same grid we
    /// synthesise on the fly.
    #[test]
    fn upscale_stacks_on_the_doubled_nearest_grid() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_upscale_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        // Frame 1: a bright 4x4 square at (2..6, 2..6); frame 2: the same shifted by (1, 0).
        u16_frame(&dir, "s_00001.fit", 12, 12, |x, y| if (2..6).contains(&x) && (2..6).contains(&y) { 40000 } else { 1000 });
        u16_frame(&dir, "s_00002.fit", 12, 12, |x, y| if (3..7).contains(&x) && (2..6).contains(&y) { 40000 } else { 1000 });
        let mut seq = Sequence::new_regular(dir.clone(), "s_", 1, 2, 5);
        seq.seq_type = astrot_seq::SeqType::Regular;
        seq.regparam = vec![Some(vec![translated(0.0, 0.0), translated(1.0, 0.0)])];
        let cfg = StackConfig { method: Method::Mean, upscale: true, ..Default::default() };
        let out = stack(&mut seq, &cfg).expect("the upscaled stack runs");
        let img = out.image;
        assert_eq!((img.width(), img.height()), (24, 24), "the canvas is doubled");
        let v = |x: usize, y: usize| img.data()[y * 24 + x];
        // Canvas reference: frame1 square covers virtual x in 4..11, y in 4..11; frame2 adds
        // x in 8..15 (native 3..6 doubled) after the doubled shift of +2.
        let px = |x: usize, y: usize| v(x, y) * 65535.0;
        assert!((px(2, 2) - 1000.0).abs() < 200.0, "outside background {}", px(2, 2));
        // Frame1 square: virtual x 4..11, y 4..11; frame2 (native 3..6 doubled) shifted +2: 8..15.
        assert!((px(5, 6) - 20500.0).abs() < 300.0, "frame1 half {}?? mean(40000,1000)", px(5, 6));
        assert!((px(10, 6) - 40000.0).abs() < 200.0, "overlap cell {}", px(10, 6));
        assert!((px(13, 6) - 20500.0).abs() < 300.0, "frame2 half {}", px(13, 6));
        assert!((px(17, 6) - 1000.0).abs() < 200.0, "past the squares {}", px(17, 6));
        assert!((px(10, 3) - 1000.0).abs() < 200.0, "above the squares {}", px(10, 3));
        assert!((px(10, 12) - 1000.0).abs() < 200.0, "below the squares {}", px(10, 12));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// `-maximize -upscale` together: the framing doubles along with the doubled shifts.
    #[test]
    fn upscale_with_maximize_places_frames_on_the_doubled_framing() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_upmax_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        u16_frame(&dir, "s_00001.fit", 12, 12, |x, y| if (2..6).contains(&x) && (2..6).contains(&y) { 40000 } else { 1000 });
        u16_frame(&dir, "s_00002.fit", 12, 12, |x, y| if (3..7).contains(&x) && (2..6).contains(&y) { 40000 } else { 1000 });
        let mut seq = Sequence::new_regular(dir.clone(), "s_", 1, 2, 5);
        seq.regparam = vec![Some(vec![translated(0.0, 0.0), translated(1.25, 0.0)])];
        let cfg = StackConfig { method: Method::Mean, upscale: true, maximize: true, ..Default::default() };
        let out = stack(&mut seq, &cfg).expect("the maximized upscale stack runs");
        let img = out.image;
        // C: xmin=0 (int), xmax=(int)(26.5)=26, W=27; ymin=0, ymax=24, H=25 (extent +1).
        assert!(img.width() == 27 && img.height() == 25, "doubled framing {}x{}", img.width(), img.height());
        // the engine's doubled shift for the 1.25-px registration is round(1.25*2) = 2: frame2's
        // square lands 2 virtual pixels right of frame1's, exactly as on the 2x tmp sequence.
        let (w, h) = (img.width(), img.height());
        let px = |x: usize, y: usize| img.data()[y * w + x] * 65535.0;
        assert!((px(10, 6) - 40000.0).abs() < 200.0, "double-covered center {}", px(10, 6));
        assert!((px(13, 6) - 20500.0).abs() < 300.0, "frame2 half {}", px(13, 6));
        assert!((px(5, 6) - 20500.0).abs() < 300.0, "frame1 half {}", px(5, 6));
        let _ = h;
        std::fs::remove_dir_all(&dir).ok();
    }

    /// WCS reframe helper for the tests: a constant frame with a full TAN WCS.
    fn wcs_frame(dir: &std::path::Path, name: &str, w: usize, h: usize, value: u16) {
        let data: Vec<f32> = vec![value as f32 / 65535.0; w * h];
        let mut img = Image::from_planar(w, h, 1, data).expect("the frame allocates");
        img.meta.source_format = Some(SampleFormat::U16);
        img.meta.set("CRPIX1", CardValue::Real(48.0), "Axis1 reference pixel");
        img.meta.set("CRPIX2", CardValue::Real(48.0), "Axis2 reference pixel");
        img.meta.set("CRVAL1", CardValue::Real(83.0), "");
        img.meta.set("CRVAL2", CardValue::Real(22.0), "");
        img.meta.set("CD1_1", CardValue::Real(-3.0e-4), "");
        img.meta.set("CD2_2", CardValue::Real(3.0e-4), "");
        img.meta.set("CTYPE1", CardValue::Str("RA---TAN".into()), "");
        img.meta.set("CTYPE2", CardValue::Str("DEC--TAN".into()), "");
        astrot_fits::write_image(dir.join(name), &img, SampleFormat::U16).expect("the frame is written");
    }

    /// sum.c:429-437 (identical in median_and_mean.c:199-213): the stacked canvas of a
    /// `-maximize` sum gets its reference WCS moved by the place of the reference on it.
    #[test]
    fn sum_maximize_reframes_the_reference_wcs() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_wcsmax_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        wcs_frame(&dir, "s_00001.fit", 96, 96, 1000);
        u16_frame(&dir, "s_00002.fit", 96, 96, |_, _| 1000);
        u16_frame(&dir, "s_00003.fit", 96, 96, |_, _| 1000);
        let mut seq = Sequence::new_regular(dir.clone(), "s_", 1, 3, 5);
        // reference (img 1) at the origin; frames 2 and 3 moved by (+3,+1) and (-1,+2)
        seq.regparam = vec![Some(vec![translated(0.0, 0.0), translated(3.0, 1.0), translated(-1.0, 2.0)])];
        let cfg = StackConfig { method: Method::Sum, maximize: true, ..Default::default() };
        let out = stack(&mut seq, &cfg).expect("the maximized sum stack runs");
        assert!(out.image.width() == 101 && out.image.height() == 99, "framing {}x{}", out.image.width(), out.image.height());
        let (c1, c2) = (out.image.meta.get_f64("CRPIX1").unwrap(), out.image.meta.get_f64("CRPIX2").unwrap());
        // the reference lies one column in (frame 3 reaches x = -1) and, in the rows of the
        // memory, three rows up (the canvas is 99 rows high, the reference 96, at the top)
        assert!(c1 == 49.0 && c2 == 51.0, "CRPIX ({c1}, {c2})");
        assert!(out.image.meta.get_f64("CD1_1").unwrap() == -3.0e-4);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Without `-maximize`: sum.c:411-419 takes offset = (int dx, int dy) of the reference,
    /// so Hs keeps only the fractional part of the reference translation (1.5-era default in
    /// median_and_mean.c too) and the canvas is the sequence's.
    #[test]
    fn sum_no_maximize_reframes_by_the_fractional_reference_shift() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_wcsnomax_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        wcs_frame(&dir, "s_00001.fit", 96, 96, 1000);
        u16_frame(&dir, "s_00002.fit", 96, 96, |_, _| 1000);
        u16_frame(&dir, "s_00003.fit", 96, 96, |_, _| 1000);
        let mut seq = Sequence::new_regular(dir.clone(), "s_", 1, 3, 5);
        seq.regparam = vec![Some(vec![translated(2.4, -1.6), translated(1.0, 1.0), translated(0.0, 0.0)])];
        let cfg = StackConfig { method: Method::Sum, ..Default::default() };
        let out = stack(&mut seq, &cfg).expect("the sum stack runs");
        let (c1, c2) = (out.image.meta.get_f64("CRPIX1").unwrap(), out.image.meta.get_f64("CRPIX2").unwrap());
        // sum.c:411-418 offsets (int dx, int dy) = (2, 1): the reference keeps the fractions of
        // its shift, 0.4 to the right and 0.6 up in the rows of the memory.
        assert!((c1 - 48.4).abs() < 1e-12 && (c2 - 48.6).abs() < 1e-12, "CRPIX ({c1}, {c2})");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// `-upscale -maximize` with frames on both sides of the reference: the whole of every frame
    /// lies on the canvas.
    #[test]
    fn upscale_with_maximize_keeps_the_frames_on_the_canvas() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_upneg_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        for name in ["s_00001.fit", "s_00002.fit"] {
            u16_frame(&dir, name, 12, 12, |_, _| 20000);
        }
        let mut seq = Sequence::new_regular(dir.clone(), "s_", 1, 2, 5);
        seq.regparam = vec![Some(vec![translated(0.0, 0.0), translated(-4.0, -3.0)])];
        let cfg = StackConfig { method: Method::Mean, upscale: true, maximize: true, ..Default::default() };
        let img = stack(&mut seq, &cfg).expect("the stack runs").image;
        let (w, h) = (img.width(), img.height());
        assert_eq!((w, h), (33, 31));
        let covered = img.data().iter().filter(|v| **v > 0.0).count();
        // two squares of 24 pixels, 8 columns and 6 rows apart
        assert_eq!(covered, 2 * 24 * 24 - 16 * 18);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// `-upscale` doubles the frames: the solution of the result has half the pixel scale, and a
    /// star keeps its place on the sky.
    #[test]
    fn upscale_scales_the_reference_wcs() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_wcsup_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        wcs_frame(&dir, "s_00001.fit", 96, 96, 1000);
        u16_frame(&dir, "s_00002.fit", 96, 96, |_, _| 1000);
        let mut seq = Sequence::new_regular(dir.clone(), "s_", 1, 2, 5);
        seq.regparam = vec![Some(vec![translated(0.0, 0.0), translated(3.0, 1.0)])];
        let cfg = StackConfig { method: Method::Mean, upscale: true, ..Default::default() };
        let out = stack(&mut seq, &cfg).expect("the upscaled stack runs");
        let get = |k: &str| out.image.meta.get_f64(k).unwrap();
        assert_eq!((out.image.width(), get("CRPIX1"), get("CRPIX2")), (192, 95.5, 95.5));
        assert!((get("CD1_1") + 1.5e-4).abs() < 1e-15 && (get("CD2_2") - 1.5e-4).abs() < 1e-15);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// `-feather=`: the border pixel of a frame whose leading columns are invalid gets a
    /// ramped weight, the far interior a weight of one (`stacking/blending.c`).
    #[test]
    fn feather_blends_frames_by_their_distance_to_the_edges() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_feather_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        u16_frame(&dir, "s_00001.fit", 64, 64, |_x, _y| 40000);
        u16_frame(&dir, "s_00002.fit", 64, 64, |x, _y| if x >= 12 { 50000 } else { 0 });
        let mut seq = Sequence::new_regular(dir.clone(), "s_", 1, 2, 5);
        let cfg = StackConfig { method: Method::Mean, feather: 4, ..Default::default() };
        let out = stack(&mut seq, &cfg).expect("the feathered stack runs");
        let img = out.image;
        let v = |x: usize, y: usize| img.data()[y * 64 + x] * 65535.0;
        // Frame 2 has no value on the left columns: the stack keeps frame1's level there.
        assert!((v(0, 32) - 40000.0).abs() < 300.0, "masked-out border {}", v(0, 32));
        // Elsewhere both frames weigh, frame2 less and less towards its edge.
        assert!(v(32, 32) > 40000.0 && v(32, 32) < 50000.0, "interior {}", v(32, 32));
        assert!(dir.join("cache/s_00001.msk").is_file(), "the masks stay in the cache folder");
        // The masks found in the cache give the same stack.
        let again = stack(&mut seq, &cfg).expect("the feathered stack runs again");
        assert_eq!(again.image.data(), img.data());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Weights given per frame make the mean a weighted one, and a wrong count is refused.
    #[test]
    fn given_frame_weights_weigh_the_mean() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_fw_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        f32_frame(&dir, "w_00001.fit", 16, 16, |_, _| 0.2);
        f32_frame(&dir, "w_00002.fit", 16, 16, |_, _| 0.6);
        let mut seq = Sequence::new_regular(dir.clone(), "w_", 1, 2, 5);
        let cfg = StackConfig { method: Method::Mean, frame_weights: Some(vec![3.0, 1.0]), ..Default::default() };
        let out = stack(&mut seq, &cfg).expect("the weighted stack runs");
        assert!(out.image.data().iter().all(|v| (v - 0.3).abs() < 1e-5), "{:?}", &out.image.data()[..4]);
        let bad = StackConfig { method: Method::Mean, frame_weights: Some(vec![1.0]), ..Default::default() };
        assert!(stack(&mut seq, &bad).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Noise weights are dropped when the normalisation is
    /// computed on the overlaps, since the overlap statistics carry no per-pixel noise.
    #[test]
    fn overlap_normalisation_drops_the_noise_weights() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_ovnoise_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        u16_frame(&dir, "s_00001.fit", 32, 32, |_, _| 1000);
        u16_frame(&dir, "s_00002.fit", 32, 32, |_, _| 1200);
        let mut seq = Sequence::new_regular(dir.clone(), "s_", 1, 2, 5);
        seq.regparam = vec![Some(vec![translated(0.0, 0.0), translated(1.0, 1.0)])];
        let cfg = StackConfig {
            method: Method::Mean,
            norm: Normalization::Additive,
            weighting: Weighting::Noise,
            maximize: true,
            overlap_norm: true,
            ..Default::default()
        };
        let out = stack(&mut seq, &cfg).expect("the overlap stack runs");
        assert!(
            out.log.iter().any(|l| l == "Weighting by noise cannot be used with overlap normalization, ignoring weights."),
            "the engine warning is missing: {:?}",
            out.log
        );
        assert!(out.log.iter().all(|l| !l.starts_with("Computing weights based on noise")), "noise weights were computed");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A minimal SER capture written by hand: 4x3 mono 16-bit frames, the three header strings
    /// and one timestamp per frame, exactly as `ser_create_file` + `ser_write_frame_from_fit`
    /// lay the container out.
    fn ser_capture(dir: &std::path::Path, name: &str, times: &[u64]) {
        const HDR: usize = 178;
        let (w, h) = (4usize, 3usize);
        let mut b = vec![0u8; HDR];
        b[..14].copy_from_slice(b"LUCAM-RECORDER");
        b[18..22].copy_from_slice(&0i32.to_le_bytes()); // SER_MONO
        b[22..26].copy_from_slice(&0i32.to_le_bytes()); // little endian
        b[26..30].copy_from_slice(&(w as i32).to_le_bytes());
        b[30..34].copy_from_slice(&(h as i32).to_le_bytes());
        b[34..38].copy_from_slice(&16i32.to_le_bytes());
        b[38..42].copy_from_slice(&(times.len() as u32).to_le_bytes());
        for (off, text) in [(42usize, "Observer One"), (82, "CamX"), (122, "ScopeY")] {
            b[off..off + text.len()].copy_from_slice(text.as_bytes());
        }
        for t in times {
            b[162..170].copy_from_slice(&t.to_le_bytes());
            for i in 0..w * h {
                b.extend_from_slice(&((1000 + i) as u16).to_le_bytes());
            }
        }
        for t in times {
            b.extend_from_slice(&t.to_le_bytes());
        }
        std::fs::write(dir.join(name), b).expect("the capture is written");
    }

    /// `import_metadata_from_serfile` + `ser_read_frame_date`: a SER sequence gives the stacked
    /// result the container strings, `EXPTIME = 1 / fps` from the timestamp trailer, `LIVETIME`
    /// from that exposure and the Julian `EXPSTART`/`EXPEND` of the first and last frames.
    #[test]
    fn ser_stack_takes_its_metadata_from_the_container() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_sermeta_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        // 4 frames one second apart, starting at 2024-05-01T22:10:30 UTC (the SER epoch is
        // 0001-01-01, 621355968000000000 ticks before 1970).
        let t0 = 638_501_982_300_000_000u64;
        let times: Vec<u64> = (0..4).map(|i| t0 + i * 10_000_000).collect();
        ser_capture(&dir, "cap_.ser", &times);
        let mut seq = Sequence::new_regular(dir.clone(), "cap_", 0, 4, 0);
        seq.seq_type = astrot_seq::SeqType::Ser;
        let cfg = StackConfig { method: Method::Median, force_no_norm: true, ..Default::default() };
        let out = stack(&mut seq, &cfg).expect("the SER stack runs");
        let m = &out.image.meta;
        assert_eq!(m.get_str("INSTRUME"), Some("CamX"), "the instrument is copied from the container");
        assert_eq!(m.get_str("OBSERVER"), Some("Observer One"));
        assert_eq!(m.get_str("TELESCOP"), Some("ScopeY"));
        // fps = (4 - 1) * 10000 / (3 s in units of 100 us = 30000) = 1 -> EXPTIME = 1 s.
        assert_eq!(m.get_f64("EXPTIME"), Some(1.0), "EXPTIME is 1 / fps");
        assert_eq!(m.get_f64("LIVETIME"), Some(4.0), "LIVETIME is exposure * frames");
        assert_eq!(m.get_f64("STACKCNT"), Some(4.0));
        // EXPSTART = the Julian date of 2024-05-01T22:10:30, EXPEND = the last frame's
        // (22:10:33) plus its exposure of 1 s (`compute_date_time_keywords`).
        let start = dates::julian(&dates::parse_fits_date("2024-05-01T22:10:30").expect("the date parses"));
        let end = dates::julian(&dates::parse_fits_date("2024-05-01T22:10:34").expect("the date parses"));
        assert!((m.get_f64("EXPSTART").expect("EXPSTART") - start).abs() < 1e-9, "{:?}", m.get_f64("EXPSTART"));
        assert!((m.get_f64("EXPEND").expect("EXPEND") - end).abs() < 1e-9, "{:?}", m.get_f64("EXPEND"));
        // `import_metadata_from_serfile` leaves `date_obs` unset, so the saved card is absent:
        // only EXPSTART/EXPEND carry the dates of the frames.
        assert_eq!(m.get_str("DATE-OBS"), None, "a SER stack has no DATE-OBS card");
        std::fs::remove_dir_all(&dir).ok();
    }

    fn f32_frame(dir: &std::path::Path, name: &str, w: usize, h: usize, fill: impl Fn(usize, usize) -> f32) {
        let data: Vec<f32> = (0..h * w).map(|i| fill(i % w, i / w)).collect();
        let mut img = Image::from_planar(w, h, 1, data).expect("the frame allocates");
        img.meta.source_format = Some(SampleFormat::F32);
        astrot_fits::write_image(dir.join(name), &img, SampleFormat::F32).expect("the frame is written");
    }

    /// `stack` on `is_drizzle`: `mean_and_reject` keeps only pixels whose data and drizzle
    /// weight are both nonzero, and the mean is weighted by the weights (median_and_mean.c).
    #[test]
    fn drizzle_mean_excludes_and_weights_by_the_weight_maps() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_driz_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("drizztmp")).expect("scratch");
        // r_ frames written by applyreg: constant 0.5 / 1.0 of a 6x6 area.
        f32_frame(&dir, "r_s_00001.fit", 6, 6, |_, _| 0.5);
        f32_frame(&dir, "r_s_00002.fit", 6, 6, |_, _| 1.0);
        // Weight 1: all ones. Weight 2: 2.0 everywhere but 0.0 at (1,1).
        f32_frame(&dir.join("drizztmp"), "r_s_00001.fit", 6, 6, |_, _| 1.0);
        f32_frame(&dir.join("drizztmp"), "r_s_00002.fit", 6, 6, |x, y| if x == 1 && y == 1 { 0.0 } else { 2.0 });
        let mut seq = Sequence::new_regular(dir.clone(), "r_s_", 1, 2, 5);
        seq.is_drizzle = true;
        let mut cfg = StackConfig { method: Method::Mean, ..Default::default() };
        cfg.threads = Some(1);
        let out = stack(&mut seq, &cfg).expect("drizzle mean stack runs");
        assert!(out.log.iter().any(|l| l == "Drizzle stacking will be used."), "blue message, got {:?}", out.log);
        let img = out.image;
        let px = |x: usize, y: usize| img.data()[y * 6 + x];
        // (1,1): frame 2 has weight 0 -> only frame 1 counts -> 0.5.
        assert!((px(1, 1) - 0.5).abs() < 1e-6, "excluded-zero-weight pixel {}", px(1, 1));
        // anywhere else: (0.5*1 + 1.0*2) / (1+2) = 0.83333.
        let expect = (0.5f32 * 1.0 + 2.0) / 3.0;
        assert!((px(2, 2) - expect).abs() < 1e-6, "weighted mean {} vs {}", px(2, 2), expect);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Missing ./drizztmp weights refuse the stack with the engine's error sentence.
    #[test]
    fn drizzle_without_weight_files_aborts() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_drizmiss_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        f32_frame(&dir, "r_s_00001.fit", 4, 4, |_, _| 0.5);
        f32_frame(&dir, "r_s_00002.fit", 4, 4, |_, _| 1.0);
        let mut seq = Sequence::new_regular(dir.clone(), "r_s_", 1, 2, 5);
        seq.is_drizzle = true;
        let err = stack(&mut seq, &StackConfig { method: Method::Mean, ..Default::default() }).expect_err("missing weights abort");
        let msg = format!("{err:?}");
        assert!(msg.contains("Drizzle stacking cannot be performed because drizzle weights are missing."), "{msg}");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Sum stacking on drizzle (`sum.c`): value*weight accumulation, then /total weights.
    #[test]
    fn drizzle_sum_divides_by_the_weights() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_drizsum_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("drizztmp")).expect("scratch");
        f32_frame(&dir, "r_s_00001.fit", 5, 5, |_, _| 0.4);
        f32_frame(&dir, "r_s_00002.fit", 5, 5, |_, _| 0.8);
        f32_frame(&dir.join("drizztmp"), "r_s_00001.fit", 5, 5, |_, _| 1.0);
        f32_frame(&dir.join("drizztmp"), "r_s_00002.fit", 5, 5, |_, _| 3.0);
        let mut seq = Sequence::new_regular(dir.clone(), "r_s_", 1, 2, 5);
        seq.is_drizzle = true;
        let out = stack(&mut seq, &StackConfig { method: Method::Sum, ..Default::default() }).expect("drizzle sum stack runs");
        let v = out.image.data()[0];
        assert!((v - (0.4 + 0.8 * 3.0) / 4.0).abs() < 1e-6, "sum/weights: {v}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn tiled_stack_and_sum_minmax_are_bit_exact_across_tile_boundaries() {
        let dir = std::env::temp_dir().join(format!("astrot_stack_bitexact_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        let (w, h, n) = (37usize, 7usize, 6usize);
        let frames_f32: Vec<Vec<f32>> = (0..n)
            .map(|f| {
                (0..w * h)
                    .map(|idx| {
                        let x = idx % w;
                        let y = idx / w;
                        if f == 4 && x == 19 && y == 3 { 0.99 } else { 0.1 + 0.01 * f as f32 + 0.0007 * x as f32 + 0.002 * y as f32 }
                    })
                    .collect()
            })
            .collect();
        for (f, data) in frames_f32.iter().enumerate() {
            f32_frame(&dir, &format!("f_{:05}.fit", f + 1), w, h, |x, y| data[y * w + x]);
        }
        let mut seq = Sequence::new_regular(dir.clone(), "f_", 1, n as i32, 5);
        for rej in [Rejection::Winsorized, Rejection::Gesdt, Rejection::Sigma] {
            let cfg =
                StackConfig { method: Method::Mean, rejection: rej, norm: Normalization::None, sig: [2.0, 2.0], ..Default::default() };
            let out = stack(&mut seq, &cfg).expect("f32 mean stack runs");
            let params = RejectionParams::new(rej, [2.0, 2.0], n);
            let mut sc = rejection::Scratch::<f32>::new(n);
            for y in 0..h {
                for x in 0..w {
                    for f in 0..n {
                        sc.stack[f] = frames_f32[f][y * w + x];
                    }
                    let mut crej = [0i32; 2];
                    let expected =
                        set_float_in_interval(mean_and_reject_f32(&params, &mut sc, None, None, None, &mut crej) as f32, 0.0, 1.0);
                    let got = out.image.data()[y * w + x];
                    assert_eq!(got.to_bits(), expected.to_bits(), "mismatch at ({x},{y}) for {rej:?}: got {got}, expected {expected}");
                }
            }
        }
        // Sum and Min/Max bit-exact verification across tile/row parallelization.
        let sum_out = stack(&mut seq, &StackConfig { method: Method::Sum, norm: Normalization::None, ..Default::default() })
            .expect("f32 sum stack runs");
        let max_out = stack(&mut seq, &StackConfig { method: Method::Max, norm: Normalization::None, ..Default::default() })
            .expect("f32 max stack runs");
        let min_out = stack(&mut seq, &StackConfig { method: Method::Min, norm: Normalization::None, ..Default::default() })
            .expect("f32 min stack runs");
        let mut expected_sum = vec![0.0f64; w * h];
        let mut max_sum = 0.0f64;
        for f in 0..n {
            for i in 0..w * h {
                expected_sum[i] += f64::from(frames_f32[f][i]);
            }
        }
        for &v in &expected_sum {
            if v > max_sum {
                max_sum = v;
            }
        }
        let ratio = if max_sum > 1.0 { 1.0 / max_sum } else { 1.0 };
        for i in 0..w * h {
            let exp_sum = (expected_sum[i] * ratio) as f32;
            let mut exp_max = 0.0f32;
            let mut exp_min = f32::MAX;
            for f in 0..n {
                let v = frames_f32[f][i];
                if v > exp_max {
                    exp_max = v;
                }
                if v < exp_min {
                    exp_min = v;
                }
            }
            assert_eq!(sum_out.image.data()[i].to_bits(), exp_sum.to_bits(), "sum mismatch at {i}");
            assert_eq!(max_out.image.data()[i].to_bits(), exp_max.to_bits(), "max mismatch at {i}");
            assert_eq!(min_out.image.data()[i].to_bits(), exp_min.to_bits(), "min mismatch at {i}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
