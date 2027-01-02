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
// Index loops mirror the engine's C loops one to one.
#![allow(clippy::needless_range_loop)]

use astrot_par as parx;
pub mod sensor_fixes;
pub mod xtrans;

use std::path::{Path, PathBuf};

use astrot_core::{CardValue, Error, Image, Metadata, Result, SampleFormat};
use astrot_seq::{Frame, ImgParam, Sequence};
use astrot_stats::robust;

/// The `-bias=` option.
#[derive(Debug, Clone, PartialEq)]
pub enum BiasSpec {
    None,
    Master(PathBuf),
    /// Synthetic offset in ADU (`-bias="=256"` or `"=10*$OFFSET"`, already evaluated).
    Level(i32),
}

/// Dark optimisation (`-opt`, `-opt=exp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DarkOpt {
    None,
    Noise,
    Exposure,
}

/// Calibration options (the engine `preprocessing_data`).
#[derive(Debug, Clone, PartialEq)]
pub struct CalibConfig {
    pub bias: BiasSpec,
    pub dark: Option<PathBuf>,
    pub flat: Option<PathBuf>,
    pub prefix: String,
    /// `com.pref.ext`: the extension of the frames written, without the dot.
    pub ext: String,
    /// `com.pref.force_16bit`: the integer frames stay integers through the calibration.
    pub force_16bit: bool,
    /// `-cc=dark [sigma_low sigma_high]`: `Some([cold, hot])`, -1 disables a side.
    pub cc_dark: Option<[f64; 2]>,
    pub cfa: bool,
    pub equalize_cfa: bool,
    pub opt: DarkOpt,
    /// `-all`: also process excluded frames.
    pub all: bool,
    /// `calibrate -fitseq`: write the calibrated sequence as one FITS multi-HDU container.
    pub fitseq: bool,
    /// `-fix_xtrans`: correct the auto-focus pixels of master bias and dark frames.
    pub fix_xtrans: bool,
    /// `-fixbanding`: correct the horizontal CMOS readout banding of every light
    /// (the reference preprocessing form "Fix banding", `fix_banding_c`).
    pub fix_banding: bool,
    /// `-bad_lines`: interpolate the defective rows and columns of every light
    /// (the reference preprocessing form "Fix bad lines", `fix_bad_lines_c`).
    pub bad_lines: bool,
    /// Camera-specific fallback rectangles for X-Trans correction.
    pub xtrans_preferences: xtrans::XtransPreferences,
    /// The engine only applies the header row order when this preference is enabled.
    pub xtrans_use_bayer_header: bool,
}

impl Default for CalibConfig {
    fn default() -> Self {
        Self {
            bias: BiasSpec::None,
            dark: None,
            flat: None,
            prefix: "pp_".into(),
            ext: "fit".into(),
            force_16bit: false,
            cc_dark: None,
            cfa: false,
            equalize_cfa: false,
            opt: DarkOpt::None,
            all: false,
            fitseq: false,
            fix_xtrans: false,
            fix_banding: false,
            bad_lines: false,
            xtrans_preferences: xtrans::XtransPreferences::default(),
            xtrans_use_bayer_header: true,
        }
    }
}

/// A master frame (float, the engine representation).
#[derive(Debug, Clone)]
pub struct Master {
    pub data: Vec<f32>,
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub exposure: f64,
    pub bayer: Option<String>,
    pub instrument: Option<String>,
    pub row_order_bottom_up: bool,
    /// The file holds integers and the mode keeps them: `data` holds the words, not 0..1.
    pub words: bool,
}

fn exposure_of(r: &astrot_fits::FitsImageReader) -> f64 {
    r.value("EXPTIME").or_else(|| r.value("EXPOSURE")).and_then(CardValue::as_f64).unwrap_or(0.0)
}

/// Degrees between a master dark and the lights over which the dark no longer removes the right
/// signal: the dark current of a sensor doubles about every 6 degrees.
pub const DARK_TEMPERATURE_TOLERANCE: f64 = 3.0;

/// The warning for a master dark taken at another temperature than the lights; `None` when they
/// agree, or when one of the two files does not carry the temperature.
pub fn dark_temperature_warning(dark: &Path, light: &Path) -> Option<String> {
    let read = |p: &Path| astrot_fits::read_metadata(p).ok()?.0.get_f64("CCD-TEMP").filter(|t| t.is_finite());
    let (d, l) = (read(dark)?, read(light)?);
    ((d - l).abs() > DARK_TEMPERATURE_TOLERANCE)
        .then(|| format!("Warning: the master dark was taken at {d:.0} °C and the lights at {l:.0} °C: hot pixels may remain."))
}

/// Resolve a master path like the engine's path parser in read mode (extension optional).
pub fn resolve_master(dir: &Path, name: &str) -> Result<PathBuf> {
    // an empty file field of a window names no file (not the working directory)
    if name.trim().is_empty() {
        return Err(Error::param("file", "No file selected."));
    }
    let p = if Path::new(name).is_absolute() { PathBuf::from(name) } else { dir.join(name) };
    if p.is_file() {
        return Ok(p);
    }
    // the compressed names come last: a master saved with the compression on is `name.fit.fz`
    for ext in ["fit", "fits", "fts", "FIT", "FITS", "fit.fz", "fits.fz", "fts.fz", "fz"] {
        let c = PathBuf::from(format!("{}.{ext}", p.display()));
        if c.is_file() {
            return Ok(c);
        }
    }
    Err(Error::io(p, std::io::Error::new(std::io::ErrorKind::NotFound, "master frame not found")))
}

/// Read an image as the engine does with `force_float`.
/// Read a master frame: FITS (`Frame::open`) or, for `.ser`, frame 0 of the SER file.
pub fn read_float(path: &Path) -> Result<Master> {
    let mut f = if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("ser")) {
        Frame::open_ser_frame(path, 0)?
    } else {
        Frame::open(path)?
    };
    let (w, h, c) = (f.width(), f.height(), f.channels());
    let mut data = Vec::with_capacity(w * h * c);
    for ch in 0..c {
        data.extend(f.read_rows_f32(ch, 0, h)?);
    }
    let fits = f.fits_reader();
    let exposure = fits.map(exposure_of).unwrap_or(0.0);
    let bayer = f.bayer_pattern();
    let instrument = fits.and_then(|r| r.value("INSTRUME")).and_then(CardValue::as_str).map(|s| s.trim().to_string());
    let row_order_bottom_up = fits.and_then(|r| r.value("ROWORDER")).and_then(CardValue::as_str).is_some_and(|s| s.trim() == "BOTTOM-UP");
    Ok(Master { data, width: w, height: h, channels: c, exposure, bayer, instrument, row_order_bottom_up, words: false })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Oper {
    Sub,
    Div,
}

/// `imoper_to_float`: `a = factor * (a oper b)`, clipped above 1, values below -1 set to 0.
/// Returns the ratio of negative results (`neg_ratio`).
fn imoper(a: &mut [f32], b: &[f32], op: Oper, factor: f32) -> f32 {
    let total = a.len();
    let n = total.min(b.len());
    let run_chunk = |ac: &mut [f32], bc: &[f32]| -> usize {
        crate::parx::simd(|| {
            let mut neg = 0usize;
            for (av, &bval) in ac.iter_mut().zip(bc.iter()) {
                let mut r = match op {
                    Oper::Sub => *av - bval,
                    Oper::Div => {
                        if bval == 0.0 {
                            0.0
                        } else {
                            *av / bval
                        }
                    }
                };
                if factor != 1.0 {
                    r *= factor;
                }
                if r > 1.0 {
                    r = 1.0;
                }
                if r < -1.0 {
                    r = 0.0;
                }
                if r < 0.0 {
                    neg += 1;
                }
                *av = r;
            }
            neg
        })
    };
    let nb_negative: usize = if n < crate::parx::MIN_LEN {
        run_chunk(&mut a[..n], &b[..n])
    } else {
        use rayon::prelude::*;
        const BLOCK: usize = 1 << 14;
        a[..n].par_chunks_mut(BLOCK).zip(b[..n].par_chunks(BLOCK)).map(|(ac, bc)| run_chunk(ac, bc)).sum()
    };
    (nb_negative as f64 / total.max(1) as f64) as f32
}

/// FnMeanSigma on an engine selection (`select_area_float`: y counted from the top of the
/// bottom-up display, so the first data row is `ry - y - h`).
fn selection_mean_sigma(data: &[f32], rx: usize, ry: usize, x: i64, y: i64, w: i64, h: i64) -> (usize, f64, f64) {
    let row0 = ry as i64 - y - h;
    let (from, to) = (x.clamp(0, rx as i64) as usize, (x + w).clamp(0, rx as i64) as usize);
    let area = crate::parx::gather_rows(h.max(0) as usize, w.max(0) as usize, |r, out| {
        let row = row0 + r as i64;
        if row >= 0 && (row as usize) < ry && from < to {
            out.extend_from_slice(&data[row as usize * rx + from..row as usize * rx + to]);
        }
    });
    robust::fn_mean_sigma_f32(&area)
}

/// One deviant pixel of the master dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Deviant {
    x: usize,
    y: usize,
    hot: bool,
}

/// `find_deviant_pixels` on layer 0 of a float master.
fn find_deviant_pixels(m: &Master, sig: [f64; 2]) -> (Vec<Deviant>, usize, usize) {
    if sig[0] == -1.0 && sig[1] == -1.0 {
        return (Vec::new(), 0, 0);
    }
    let plane = &m.data[..m.width * m.height];
    let (n, sigma, median) = if m.words {
        let words: Vec<u16> = crate::parx::map_collect(plane, |&v| v as u16);
        let (n, _mean, sigma) = robust::fn_mean_sigma_u16(&words);
        let mut good = crate::parx::gather(&words, |_, &v| (v != 0).then_some(v));
        (n, sigma, robust::histogram_median_u16(&mut good))
    } else {
        let (n, _mean, sigma) = robust::fn_mean_sigma_f32(plane);
        let good = crate::parx::gather(plane, |_, &v| (v != 0.0 && !v.is_nan()).then_some(v));
        (n, sigma, robust::histogram_median_f32(&good))
    };
    if n == 0 {
        return (Vec::new(), 0, 0);
    }
    let thres_cold = if sig[0] == -1.0 { -1.0f32 } else { ((median - sig[0] * sigma) as f32).max(0.0) };
    let thres_hot =
        if sig[1] == -1.0 { 65535.0f32 + 1.0 } else { ((median + sig[1] * sigma) as f32).min(if m.words { 65535.0 } else { 1.0 }) };
    let w = m.width.max(1);
    let dev = crate::parx::gather(&plane[..m.width * m.height], |i, &p| {
        let hot = p >= thres_hot;
        (hot || p <= thres_cold).then_some(Deviant { x: i % w, y: i / w, hot })
    });
    let hot = dev.iter().filter(|d| d.hot).count();
    let cold = dev.len() - hot;
    (dev, cold, hot)
}

/// `get_median_float(buf, x, y, w, h, radius = 2, is_cfa, include_self = FALSE)`.
fn median_neighbourhood(buf: &[f32], xx: usize, yy: usize, w: usize, h: usize, is_cfa: bool) -> f32 {
    let (step, radius) = if is_cfa { (2i64, 4i64) } else { (1, 2) };
    let mut values = Vec::with_capacity(25);
    let (xx, yy) = (xx as i64, yy as i64);
    let mut y = yy - radius;
    while y <= yy + radius {
        let mut x = xx - radius;
        while x <= xx + radius {
            if y >= 0 && y < h as i64 && x >= 0 && x < w as i64 && (x != xx || y != yy) {
                values.push(buf[(x + y * w as i64) as usize]);
            }
            x += step;
        }
        y += step;
    }
    robust::quickmedian_f32(&mut values) as f32
}

/// `getAverage3x3_float` (centre excluded).
fn average3x3(buf: &[f32], xx: usize, yy: usize, w: usize, h: usize, is_cfa: bool) -> f32 {
    let step = if is_cfa { 2i64 } else { 1 };
    let radius = step;
    let (xx, yy) = (xx as i64, yy as i64);
    let mut n: i64 = -1;
    let mut value = -buf[(xx + yy * w as i64) as usize];
    let mut y = yy - radius;
    while y <= yy + radius {
        if y >= 0 && y < h as i64 {
            let mut x = xx - radius;
            while x <= xx + radius {
                if x >= 0 && x < w as i64 {
                    value += buf[(x + y * w as i64) as usize];
                    n += 1;
                }
                x += step;
            }
        }
        y += step;
    }
    if n == 0 { 0.0 } else { value / n as f32 }
}

fn cosmetic_correction(buf: &mut [f32], w: usize, h: usize, dev: &[Deviant], is_cfa: bool) {
    for d in dev {
        let v = if d.hot { average3x3(buf, d.x, d.y, w, h, is_cfa) } else { median_neighbourhood(buf, d.x, d.y, w, h, is_cfa) };
        buf[d.x + d.y * w] = v;
    }
}

/// The engine's `filter_pattern` list (Bayer then X-Trans).
const FILTER_PATTERNS: [&str; 8] = [
    "RGGB",
    "BGGR",
    "GBRG",
    "GRBG",
    "GGRGGBGGBGGRBRGRBGGGBGGRGGRGGBRBGBRG",
    "RBGBRGGGRGGBGGBGGRBRGRBGGGBGGRGGRGGB",
    "GRGGBGBGBRGRGRGGBGGBGGRGRGRBGBGBGGRG",
    "GBGGRGRGRBGBGBGGRGGRGGBGBGBRGRGRGGBG",
];

/// `compute_grey_flat` + `equalize_cfa_fit_with_coeffs` on layer 0 of a float flat
/// (also the `grey_flat` command).
pub fn grey_flat(m: &mut Master) {
    let (width, height) = (m.width, m.height);
    let mut mean = [0.0f64; 36];
    let mut cnt = [0usize; 36];
    let (startx, starty) = (width / 3, height / 3);
    // Each cell of the 6 x 6 pattern is summed in the order of its rows, one row of the pattern on a core.
    let of_row = |r: usize| {
        let (mut mean, mut cnt) = ([0.0f64; 6], [0usize; 6]);
        for row in (starty..height.saturating_sub(starty)).filter(|row| row % 6 == r) {
            for col in startx..width.saturating_sub(startx) {
                mean[col % 6] += f64::from(m.data[col + row * width]);
                cnt[col % 6] += 1;
            }
        }
        (mean, cnt)
    };
    for (r, (sums, counts)) in crate::parx::task_range(6, of_row).into_iter().enumerate() {
        mean[r * 6..r * 6 + 6].copy_from_slice(&sums);
        cnt[r * 6..r * 6 + 6].copy_from_slice(&counts);
    }
    for c in 0..36 {
        mean[c] /= cnt[c] as f64;
    }
    let mut green_var = [0.0f64; 8];
    let mut ch_mean = [[0.0f64; 3]; 8];
    let mut guessed = 0usize;
    for (pat, p) in FILTER_PATTERNS.iter().enumerate() {
        let pb = p.as_bytes();
        let mut ch_n = [0u32; 3];
        let pat_width = ((pb.len() as f64).sqrt() + 0.1) as usize;
        for cell in 0..36usize {
            let pat_cell = (cell / 6 % pat_width) * pat_width + cell % pat_width;
            match pb[pat_cell] {
                b'G' => {
                    let delta = mean[cell] - ch_mean[pat][1];
                    ch_n[1] += 1;
                    ch_mean[pat][1] += delta / f64::from(ch_n[1]);
                    green_var[pat] += delta * (mean[cell] - ch_mean[pat][1]);
                }
                b'R' => {
                    let delta = mean[cell] - ch_mean[pat][0];
                    ch_n[0] += 1;
                    ch_mean[pat][0] += delta / f64::from(ch_n[0]);
                }
                b'B' => {
                    let delta = mean[cell] - ch_mean[pat][2];
                    ch_n[2] += 1;
                    ch_mean[pat][2] += delta / f64::from(ch_n[2]);
                }
                _ => {}
            }
        }
        green_var[pat] /= f64::from(ch_n[1]) - 1.0;
        if green_var[pat] < green_var[guessed] {
            guessed = pat;
        }
    }
    let coeff1 = (ch_mean[guessed][0] / ch_mean[guessed][1]) as f32;
    let coeff2 = (ch_mean[guessed][2] / ch_mean[guessed][1]) as f32;
    // a black frame, or one too small to hold the pattern, has no levels to equalise
    if !(coeff1.is_finite() && coeff1 > 0.0 && coeff2.is_finite() && coeff2 > 0.0) {
        return;
    }
    let cfa = FILTER_PATTERNS[guessed].as_bytes();
    let pat_width = ((cfa.len() as f64).sqrt() + 0.1) as usize;
    let words = m.words;
    crate::parx::chunks_mut_enum(&mut m.data[..width * height], width, |row, drow| {
        let pat_row = (row % pat_width) * pat_width;
        for col in 0..width {
            match cfa[pat_row + col % pat_width] {
                // `equalize_cfa_fit_with_coeffs`: a word divided in single precision and rounded.
                b'R' if words => drow[col] = f32::from(robust::round_to_word(f64::from(drow[col] / coeff1))),
                b'B' if words => drow[col] = f32::from(robust::round_to_word(f64::from(drow[col] / coeff2))),
                b'R' => drow[col] /= coeff1,
                b'B' => drow[col] /= coeff2,
                _ => {}
            }
        }
    });
}

/// Golden ratio constant of `goldenSectionSearch`.
fn golden() -> f32 {
    (5.0f32.sqrt() - 1.0) / 2.0
}

fn noise_of_calibrated(raw: &[f32], dark: &[f32], k: f32, rx: usize, ry: usize, channels: usize) -> f32 {
    let size = 512i64;
    let ax = (rx as i64 - size) / 2;
    let ay = (ry as i64 - size) / 2;
    let row0 = ry as i64 - ay - size;
    let r_lo = (0i64.max(-row0)) as usize;
    let r_hi = (size.min(ry as i64 - row0)).max(0) as usize;
    let c_lo = (0i64.max(-ax)) as usize;
    let c_hi = (size.min(rx as i64 - ax)).max(0) as usize;
    let crop_w = c_hi.saturating_sub(c_lo);
    let crop_h = r_hi.saturating_sub(r_lo);
    let np = rx * ry;
    let mut area = Vec::with_capacity(crop_w * crop_h);
    let mut noise = 0.0f32;
    for ch in 0..channels {
        let raw_p = &raw[ch * np..(ch + 1) * np];
        let dark_p = &dark[ch * np..(ch + 1) * np];
        area.clear();
        crate::parx::simd(|| {
            for r in r_lo..r_hi {
                let base = (row0 + r as i64) as usize * rx + (ax + c_lo as i64) as usize;
                let r_row = &raw_p[base..base + crop_w];
                let d_row = &dark_p[base..base + crop_w];
                for (&rv, &dv) in r_row.iter().zip(d_row.iter()) {
                    let mut v = rv - dv * k;
                    if v > 1.0 {
                        v = 1.0;
                    }
                    if v < -1.0 {
                        v = 0.0;
                    }
                    area.push(v);
                }
            }
        });
        let (_, _, sigma) = robust::fn_mean_sigma_f32(&area);
        noise = (f64::from(noise) + sigma) as f32;
    }
    noise
}

fn golden_section_search(raw: &[f32], dark: &[f32], rx: usize, ry: usize, c: usize) -> f32 {
    let (mut a, mut b, tol) = (0.0f32, 2.0f32, 0.001f32);
    let gr = golden();
    let mut cc = b - gr * (b - a);
    let mut d = a + gr * (b - a);
    let mut fc = noise_of_calibrated(raw, dark, cc, rx, ry, c);
    let mut fd = noise_of_calibrated(raw, dark, d, rx, ry, c);
    if fc == fd {
        return 1.0;
    }
    for _ in 0..10_000 {
        if fc < 0.0 || fd < 0.0 {
            return -1.0;
        }
        if fc < fd {
            b = d;
            d = cc;
            fd = fc;
            cc = b - gr * (b - a);
            fc = noise_of_calibrated(raw, dark, cc, rx, ry, c);
        } else {
            a = cc;
            cc = d;
            fc = fd;
            d = a + gr * (b - a);
            fd = noise_of_calibrated(raw, dark, d, rx, ry, c);
        }
        if (cc - d).abs() <= tol {
            break;
        }
    }
    (b + a) * 0.5
}

/// `imoper_to_ushort`, subtraction: the master in words, or in floats brought to words.
fn words_sub(a: &mut [u16], b: &Master, norm: f32) {
    crate::parx::each_mut_zip(&mut (a)[..], &(b.data)[..], |v, &m| {
        let bval = if b.words { m as i64 } else { i64::from(roundf_to_int(m * norm)) };
        *v = robust::truncate_to_word(i64::from(*v) - bval);
    });
}

/// `roundf_to_int`.
fn roundf_to_int(f: f32) -> i32 {
    if f >= 0.0 { (f + 0.5) as i32 } else { (f - 0.5) as i32 }
}

/// `imoper_to_ushort`, division by the flat with its normalisation.
fn words_div(a: &mut [u16], b: &[f32], master_words: bool, norm: f32, factor: f32) {
    crate::parx::each_mut_zip(a, b, |v, &m| {
        if m == 0.0 {
            *v = 0;
            return;
        }
        let aval = f32::from(*v);
        let bval = if master_words { m } else { m * norm };
        *v = robust::roundf_to_word(if factor != 1.0 { factor * (aval / bval) } else { aval / bval });
    });
}

/// `soper` of a master by the factor of the dark optimisation: the words stay words.
fn scaled_master(m: &Master, k: f32, invnorm: f32) -> Master {
    let mut out = m.clone();
    if m.words {
        let k = k * invnorm;
        crate::parx::each_mut(&mut out.data[..], |v| {
            *v = f32::from(robust::roundf_to_word(*v * k));
        });
    } else {
        crate::parx::each_mut(&mut out.data[..], |v| {
            *v *= k;
        });
    }
    out
}

/// `evaluateNoiseOfCalibratedImage` on words.
fn noise_of_calibrated_words(
    raw: &[u16],
    dark: &Master,
    k: f32,
    (rx, ry, channels): (usize, usize, usize),
    norm: f32,
    invnorm: f32,
) -> f32 {
    let size = 512i64;
    let ax = ((rx as i64 - size) / 2).max(0) as usize;
    let ay = ((ry as i64 - size) / 2).max(0) as usize;
    let (aw, ah) = ((size as usize).min(rx), (size as usize).min(ry));
    let first = ry - ay - ah;
    let np = rx * ry;
    let mut area = Vec::with_capacity(aw * ah);
    let mut noise = 0.0f32;
    let dark_words = dark.words;
    let kw = k * invnorm;
    for ch in 0..channels {
        let raw_p = &raw[ch * np..(ch + 1) * np];
        let dark_p = &dark.data[ch * np..(ch + 1) * np];
        area.clear();
        crate::parx::simd(|| {
            for y in first..first + ah {
                let base = y * rx + ax;
                let r_row = &raw_p[base..base + aw];
                let d_row = &dark_p[base..base + aw];
                if dark_words {
                    for (&rv, &dv) in r_row.iter().zip(d_row.iter()) {
                        let m = f32::from(robust::roundf_to_word(dv * kw));
                        let bval = m as i64;
                        area.push(robust::truncate_to_word(i64::from(rv) - bval));
                    }
                } else {
                    for (&rv, &dv) in r_row.iter().zip(d_row.iter()) {
                        let m = dv * k;
                        let bval = i64::from(roundf_to_int(m * norm));
                        area.push(robust::truncate_to_word(i64::from(rv) - bval));
                    }
                }
            }
        });
        let (_, _, sigma) = robust::fn_mean_sigma_u16(&area);
        noise = (f64::from(noise) + sigma / f64::from(norm)) as f32;
    }
    noise
}

fn golden_section_search_words(raw: &[u16], dark: &Master, shape: (usize, usize, usize), norm: f32, invnorm: f32) -> f32 {
    let (mut a, mut b, tol) = (0.0f32, 2.0f32, 0.001f32);
    let gr = golden();
    let noise = |k: f32| noise_of_calibrated_words(raw, dark, k, shape, norm, invnorm);
    let mut cc = b - gr * (b - a);
    let mut d = a + gr * (b - a);
    let mut fc = noise(cc);
    let mut fd = noise(d);
    if fc == fd {
        return 1.0;
    }
    for _ in 0..10_000 {
        if fc < 0.0 || fd < 0.0 {
            return -1.0;
        }
        if fc < fd {
            b = d;
            d = cc;
            fd = fc;
            cc = b - gr * (b - a);
            fc = noise(cc);
        } else {
            a = cc;
            cc = d;
            fc = fd;
            d = a + gr * (b - a);
            fd = noise(d);
        }
        if (cc - d).abs() <= tol {
            break;
        }
    }
    (b + a) * 0.5
}

/// `cosmeticCorrection` on words: the mean of the neighbours rounded, their median truncated.
fn cosmetic_correction_words(buf: &mut [u16], w: usize, h: usize, dev: &[Deviant], is_cfa: bool) {
    let step = if is_cfa { 2i64 } else { 1 };
    for d in dev {
        let (xx, yy) = (d.x as i64, d.y as i64);
        let radius = if d.hot { step } else { 2 * step };
        let mut values = Vec::with_capacity(25);
        let mut y = yy - radius;
        while y <= yy + radius {
            let mut x = xx - radius;
            while x <= xx + radius {
                if y >= 0 && y < h as i64 && x >= 0 && x < w as i64 && (x != xx || y != yy) {
                    values.push(buf[(x + y * w as i64) as usize]);
                }
                x += step;
            }
            y += step;
        }
        let v = if d.hot {
            let mut value = 0.0f32;
            for &v in &values {
                value += f32::from(v);
            }
            let mean = if values.is_empty() { 0.0 } else { value / values.len() as f32 };
            robust::round_to_word(f64::from(mean))
        } else {
            robust::quickmedian_u16(&mut values) as u16
        };
        buf[d.x + d.y * w] = v;
    }
}

/// `prepro_image_hook` in 16-bit mode, on the words of a frame. `norm` is the largest value of the
/// input (`USHRT_MAX` or `UCHAR_MAX`).
#[allow(clippy::too_many_arguments)]
fn calibrate_words(
    p: &Prepared,
    a: &mut [u16],
    w: usize,
    h: usize,
    c: usize,
    exposure: f64,
    index: usize,
    norm: f32,
    hist: &mut Vec<String>,
    log: &mut Vec<String>,
) -> Result<()> {
    let invnorm = if norm < 256.0 { 1.0 / 255.0f32 } else { 1.0 };
    if p.cfg.opt != DarkOpt::None
        && let Some(d) = &p.dark
    {
        check_dims(d, w, h, c, "dark")?;
        let k0 = if p.cfg.opt == DarkOpt::Exposure {
            if d.exposure <= 0.0 {
                return Err(Error::param("dark", "The dark frame contains no exposure data or incorrect exposure data."));
            }
            if exposure <= 0.0 {
                return Err(Error::param(
                    "light",
                    format!("The light frame ({index}) contains no exposure data or incorrect exposure data."),
                ));
            }
            let k = (exposure / d.exposure) as f32;
            if k > 1.0 {
                log.push("Warning: master dark is shorter than lights. It is recommended that the master dark be at least as long as the lights.".to_string());
            }
            k
        } else {
            golden_section_search_words(a, d, (w, h, c), norm, invnorm)
        };
        if k0 < 0.0 {
            return Err(Error::param("dark", format!("Dark optimization of image {index} failed")));
        }
        words_sub(a, &scaled_master(d, k0, invnorm), norm);
        log.push(format!("Dark optimization of image {index}: k0={k0:.3}"));
        if !p.history.is_empty() {
            hist.push(format!("Calibrated with an optimized master dark (factor: {k0:.3})"));
        }
    }
    if let Some(level) = p.bias_level {
        // `soper_ushort_to_ushort`: through the normalized value.
        let inv = 1.0 / norm;
        crate::parx::each_mut(&mut (a)[..], |v| {
            *v = robust::roundf_to_word((f32::from(*v) * inv - level) * 65535.0);
        });
    } else if let Some(b) = &p.bias {
        check_dims(b, w, h, c, "bias")?;
        words_sub(a, b, norm);
    }
    if p.cfg.opt == DarkOpt::None
        && let Some(d) = &p.dark
    {
        check_dims(d, w, h, c, "dark")?;
        words_sub(a, d, norm);
    }
    if let Some(f) = &p.flat {
        check_dims(f, w, h, c, "flat")?;
        let np = w * h;
        for ch in 0..c {
            let range = ch * np..(ch + 1) * np;
            words_div(&mut a[range.clone()], &f.data[range], f.words, norm, p.normalisation[ch]);
        }
    }
    if !p.deviants.is_empty() {
        cosmetic_correction_words(&mut a[..w * h], w, h, &p.deviants, p.cfg.cfa);
    }
    Ok(())
}

/// Everything prepared once per run (`prepro_prepare_hook`).
#[derive(Debug, Clone)]
pub struct Prepared {
    cfg: CalibConfig,
    bias: Option<Master>,
    bias_level: Option<f32>,
    dark: Option<Master>,
    flat: Option<Master>,
    /// The normalisation of the flat for every plane (the same value, the one of the first plane).
    normalisation: Vec<f32>,
    deviants: Vec<Deviant>,
    history: Vec<String>,
    pub log: Vec<String>,
    /// The largest value of the integer input, in 16-bit mode (`None`: floats).
    words_norm: Option<f32>,
    /// Bayer master-dark pattern string (used by `fix_banding` / `bad_lines` to split the
    /// rows by CFA phase, like `extractCfaPattern` of the preprocessing form).
    pub dark_bayer: Option<String>,
}

fn fix_xtrans_master(m: &mut Master, cfg: &CalibConfig) -> Result<xtrans::XtransReport> {
    let boxes = xtrans::resolve_boxes(m.instrument.as_deref().unwrap_or(""), m.width, m.height, cfg.xtrans_preferences)?;
    let n = m.width.checked_mul(m.height).ok_or_else(|| Error::param("fix_xtrans", "Image dimensions overflow."))?;
    if m.channels == 0 || m.data.len() < n {
        return Err(Error::param("fix_xtrans", "The master does not contain a complete first plane."));
    }
    let pattern = m.bayer.as_deref().unwrap_or("");
    xtrans::correct_master_plane(&mut m.data[..n], m.width, m.height, pattern, boxes, cfg.xtrans_use_bayer_header && m.row_order_bottom_up)
}

/// Load the masters and precompute flat normalisation and deviant pixels.
pub fn prepare(dir: &Path, cfg: &CalibConfig, seq_bitpix: i64) -> Result<Prepared> {
    let mut log = Vec::new();
    // `readfits` of a master, under the name it was given.
    let read_master = |p: &Path| -> Result<Master> {
        let path = resolve_master(dir, &p.to_string_lossy())?;
        let mut m = read_float(&path)?;
        // `readfits(..., !force_16bit)`: in 16-bit mode a master in integers stays in integers.
        let integer = cfg.force_16bit
            && Frame::open(&path).is_ok_and(|f| matches!(f.format(), SampleFormat::U8 | SampleFormat::U16 | SampleFormat::I16));
        if integer {
            let unit = if Frame::open(&path).is_ok_and(|f| f.format() == SampleFormat::U8) { 255.0f64 } else { 65535.0 };
            crate::parx::each_mut(&mut m.data[..], |v| *v = (f64::from(*v) * unit).round() as f32);
            m.words = true;
        }
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        astrot_core::live::reading_fits(&name, m.channels, m.width, m.height, if integer { 16 } else { 32 });
        Ok(m)
    };
    let (mut bias, bias_level) = match &cfg.bias {
        BiasSpec::None => (None, None),
        BiasSpec::Master(p) => (Some(read_master(p)?), None),
        BiasSpec::Level(l) => {
            let maxlevel = if seq_bitpix == 8 { 255 } else { 65535 };
            if *l > maxlevel || *l < -maxlevel {
                return Err(Error::param(
                    "-bias",
                    format!("The offset value is out of allowable bounds [-{maxlevel},{maxlevel}], aborting."),
                ));
            }
            log.push(format!("Synthetic offset: Level = {l}"));
            let inv = if seq_bitpix == 8 { 0.003_921_568_6f32 } else { robust::INV_USHRT_MAX_SINGLE };
            (None, Some(*l as f32 * inv))
        }
    };
    let mut dark = match &cfg.dark {
        Some(p) => Some(read_master(p)?),
        None => None,
    };
    let mut flat = match &cfg.flat {
        Some(p) => Some(read_master(p)?),
        None => None,
    };
    if cfg.opt != DarkOpt::None && dark.is_none() {
        return Err(Error::param("-opt", "dark optimization needs a master dark (-dark=)"));
    }
    if cfg.opt != DarkOpt::None && seq_bitpix == 8 {
        return Err(Error::param("-opt", "Dark optimization: This process cannot be applied to 8b images"));
    }
    if cfg.cc_dark.is_some() && dark.is_none() {
        return Err(Error::param("-cc", "You must specify a masterdark with -dark= before activating this option, aborting."));
    }
    let mut history = Vec::new();
    if dark.is_some() && cfg.opt == DarkOpt::None {
        history.insert(0, "Calibrated with a master dark".to_string());
    }
    match &cfg.bias {
        BiasSpec::Level(l) => history.insert(0, format!("Calibrated with a synthetic bias of {l}")),
        BiasSpec::Master(_) => history.insert(0, "Calibrated with a master bias".to_string()),
        BiasSpec::None => {}
    }
    let mut normalisation = Vec::new();
    if let Some(f) = flat.as_mut() {
        if cfg.equalize_cfa {
            if f.channels != 1 {
                return Err(Error::param("flat", "CFA equalization requires a single-channel mosaic flat"));
            }
            grey_flat(f);
        }
        // `prepro` of the reference: one normalisation for every channel, the mean of the centre
        // of the first plane (the third of the frame starting at a third of its sides, away from
        // the vignetting), so the flat corrects the colour balance of the frames as well.
        let (w, h) = (f.width, f.height);
        let (sx, sy) = ((w / 3).max(1), (h / 3).max(1));
        let (count, mean, _) = selection_mean_sigma(&f.data[..w * h], w, h, (w / 3) as i64, (h / 3) as i64, sx as i64, sy as i64);
        let mut value = mean as f32;
        // A flat without a positive centre would divide every frame into garbage.
        if count == 0 || !value.is_finite() || value <= 0.0 {
            return Err(Error::param("flat", "The master flat has no valid positive central normalization"));
        }
        // The special cases of the division factor, caused by how `imoper` works.
        if cfg.force_16bit && !f.words {
            value *= if seq_bitpix == 8 { 255.0 } else { 65535.0 };
        }
        normalisation = vec![value; f.channels];
        log.push(format!("Normalization value auto evaluated: {value:.3}"));
        history.push(format!("Calibrated with a master flat, normalization of {value:.3}"));
    }
    if cfg.fix_xtrans {
        if let Some(master_dark) = dark.as_mut() {
            match fix_xtrans_master(master_dark, cfg) {
                Ok(_) => history.push("Fixed X-Trans sensor artifact on the master dark".to_string()),
                Err(error) => log.push(format!("Fix X-Trans could not correct the master dark: {error}")),
            }
        }
        if let Some(master_bias) = bias.as_mut() {
            match fix_xtrans_master(master_bias, cfg) {
                Ok(_) => history.push("Fixed X-Trans sensor artifact on the master bias".to_string()),
                Err(error) => log.push(format!("Fix X-Trans could not correct the master bias: {error}")),
            }
        }
    }
    let mut deviants = Vec::new();
    if let (Some(sig), Some(d)) = (cfg.cc_dark, dark.as_ref()) {
        if d.bayer.as_ref().is_some_and(|b| b.len() > 4) {
            log.push("Cosmetic correction cannot be applied on X-Trans files.".into());
        } else if d.channels == 1 {
            let (dev, cold, hot) = find_deviant_pixels(d, sig);
            log.push(format!("{} corrected pixel{} ({cold} + {hot})", cold + hot, if cold + hot == 1 { "" } else { "s" }));
            history.push(format!("Cosmetic correction of {cold} cold pixels and {hot} hot pixels"));
            deviants = dev;
        } else {
            log.push("Darkmap cosmetic correction is only supported with single channel images".into());
        }
    }
    let dark_bayer = dark.as_ref().and_then(|d| d.bayer.clone());
    let words_norm = (cfg.force_16bit && seq_bitpix != -32).then_some(if seq_bitpix == 8 { 255.0 } else { 65535.0 });
    Ok(Prepared { cfg: cfg.clone(), bias, bias_level, dark, flat, normalisation, deviants, history, log, words_norm, dark_bayer })
}

fn check_dims(m: &Master, w: usize, h: usize, c: usize, what: &str) -> Result<()> {
    if m.width != w || m.height != h || m.channels != c {
        return Err(Error::param(
            what,
            format!("Images must have same dimensions ({what} is {}x{}x{}, image {w}x{h}x{c})", m.width, m.height, m.channels),
        ));
    }
    Ok(())
}

/// Calibrate one frame in place (`prepro_image_hook` without debayering). Returns extra
/// history lines (dark optimisation factor) and log lines.
pub fn calibrate_frame(
    p: &Prepared,
    data: &mut [f32],
    w: usize,
    h: usize,
    c: usize,
    exposure: f64,
    index: usize,
) -> Result<(Vec<String>, Vec<String>)> {
    calibrate_frame_cfa(p, data, w, h, c, exposure, index, None)
}

/// `calibrate_frame` with the frame CFA pattern string (from the FITS header `BAYERPAT`),
/// which the reference "Fix banding" / "Fix bad lines" options need to split the rows by phase
/// (`extractCfaPattern(image, channels)` of the preprocessing form).
#[allow(clippy::too_many_arguments)]
pub fn calibrate_frame_cfa(
    p: &Prepared,
    data: &mut [f32],
    w: usize,
    h: usize,
    c: usize,
    exposure: f64,
    index: usize,
    cfa_pattern: Option<&str>,
) -> Result<(Vec<String>, Vec<String>)> {
    let mut hist = Vec::new();
    let mut log = Vec::new();
    let n = w.checked_mul(h).and_then(|n| n.checked_mul(c)).ok_or_else(|| Error::param("calibrate", "Image dimensions overflow"))?;
    if data.len() != n || c == 0 {
        return Err(Error::param("calibrate", "Image data length does not match its dimensions and channels"));
    }
    // Validate every master before touching a pixel: a later mismatch must not
    // leave a caller with a partially calibrated image.
    for (name, master) in [("bias", &p.bias), ("dark", &p.dark), ("flat", &p.flat)] {
        if let Some(master) = master {
            check_dims(master, w, h, c, name)?;
            if master.data.len() != n {
                return Err(Error::param(name, "Master has incomplete samples"));
            }
        }
    }
    if p.flat.is_some() && p.normalisation.len() != c {
        return Err(Error::param("flat", "Flat normalization does not match the image channels"));
    }
    if p.cfg.force_16bit && p.words_norm.is_none() && (p.dark.is_some() || p.flat.is_some() || p.bias.is_some() || p.bias_level.is_some()) {
        return Err(Error::param("calibrate", "Image operations can only be kept 16 bits if first input images are 16 bits. Aborting."));
    }
    if let Some(norm) = p.words_norm {
        let mut words: Vec<u16> = crate::parx::map_collect(&data[..], |&v| (f64::from(v) * f64::from(norm)).round() as u16);
        calibrate_words(p, &mut words, w, h, c, exposure, index, norm, &mut hist, &mut log)?;
        // The frame goes on as a 16-bit image, whatever the input was.
        crate::parx::each_mut_zip(&mut (data)[..], &(words)[..], |v, &word| {
            *v = f32::from(word) * robust::INV_USHRT_MAX_SINGLE;
        });
    }
    if p.words_norm.is_none()
        && p.cfg.opt != DarkOpt::None
        && let Some(d) = &p.dark
    {
        check_dims(d, w, h, c, "dark")?;
        let k0 = if p.cfg.opt == DarkOpt::Exposure {
            if d.exposure <= 0.0 {
                return Err(Error::param("dark", "The dark frame contains no exposure data or incorrect exposure data."));
            }
            if exposure <= 0.0 {
                return Err(Error::param(
                    "light",
                    format!("The light frame ({}) contains no exposure data or incorrect exposure data.", index + 1),
                ));
            }
            let k = (exposure / d.exposure) as f32;
            if k > 1.0 {
                log.push("Warning: master dark is shorter than lights. It is recommended that the master dark be at least as long as the lights.".into());
            }
            k
        } else {
            golden_section_search(data, &d.data, w, h, c)
        };
        if k0 < 0.0 {
            return Err(Error::param("dark", format!("Dark optimization of image {index} failed")));
        }
        let dk: Vec<f32> = crate::parx::map_collect(&d.data[..], |v| v * k0);
        imoper(data, &dk, Oper::Sub, 1.0);
        log.push(format!("Dark optimization of image {index}: k0={k0:.3}"));
        // The engine appends to its per-image copy of the history list with g_slist_append on a
        // local pointer: when that list is empty the new node is lost (quirk kept).
        if !p.history.is_empty() {
            hist.push(format!("Calibrated with an optimized master dark (factor: {k0:.3})"));
        }
    }
    // preprocess()
    if p.words_norm.is_some() {
        // done on the words
    } else if let Some(level) = p.bias_level {
        crate::parx::each_mut(&mut (data)[..], |v| {
            *v -= level;
        });
    } else if let Some(b) = &p.bias {
        check_dims(b, w, h, c, "bias")?;
        imoper(data, &b.data, Oper::Sub, 1.0);
    }
    if p.words_norm.is_none()
        && p.cfg.opt == DarkOpt::None
        && let Some(d) = &p.dark
    {
        check_dims(d, w, h, c, "dark")?;
        let neg = imoper(data, &d.data, Oper::Sub, 1.0);
        if neg > 0.2 {
            log.push(format!(
                "After dark subtraction, the image contains many negative pixels ({}%), calibration frames are probably incorrect",
                (100.0 * neg) as i32
            ));
        }
    }
    if p.words_norm.is_none() {
        if let Some(f) = &p.flat {
            check_dims(f, w, h, c, "flat")?;
            let np = w * h;
            for ch in 0..c {
                let range = ch * np..(ch + 1) * np;
                imoper(&mut data[range.clone()], &f.data[range], Oper::Div, p.normalisation[ch]);
            }
        }
        if !p.deviants.is_empty() {
            cosmetic_correction(&mut data[..w * h], w, h, &p.deviants, p.cfg.cfa);
        }
    }
    // The reference preprocessing form ("Fix banding" / "Fix bad lines" of the calibration phase,
    // `CalibrationEngine::fixBanding` / `fixBadLines`; GPL-3.0 port in `sensor_fixes.rs`).
    // `extractCfaPattern`: 4 for an X-Trans string, a non-negative code for a Bayer string,
    // only usable on single channel (mosaic) images.
    if p.cfg.fix_banding || p.cfg.bad_lines {
        let pattern = cfa_pattern.or(p.dark_bayer.as_deref()).map(str::to_ascii_uppercase);
        let cfa_code: i32 = match (c == 1, pattern) {
            (true, Some(s)) if s.contains("XTRANS") => 4,
            (true, Some(s)) if sensor_fixes::BAYER_PATTERNS.iter().any(|b| *b == s) => 0,
            _ => -1,
        };
        if p.cfg.fix_banding {
            sensor_fixes::fix_banding(data, w, h, c, cfa_code);
            hist.push("Corrected CMOS readout banding (fix banding)".to_string());
        }
        if p.cfg.bad_lines {
            sensor_fixes::fix_bad_lines(data, w, h, c, cfa_code);
            hist.push("Interpolated bad rows/columns (fix bad lines)".to_string());
        }
    }
    Ok((hist, log))
}

/// Result of a sequence calibration.
#[derive(Debug, Clone)]
pub struct CalibOutput {
    pub seq: Sequence,
    pub files: Vec<PathBuf>,
    pub log: Vec<String>,
}

fn output_meta(src: &astrot_fits::FitsImageReader, history: &[String]) -> Metadata {
    let mut meta = src.metadata();
    meta.cards.retain(|c| !matches!(c.key.as_str(), "HISTORY" | "DATAMAX" | "DATAMIN"));
    meta.source_format = Some(SampleFormat::F32);
    meta.history = history.to_vec();
    meta
}

/// Per-image step applied after calibration and cosmetic correction, before saving (the engine
/// `prepro_image_hook`: `-debayer`); it may append log lines or abort with an error. The frames
/// are calibrated in parallel, so the hook is shared between the workers.
pub type PostHook<'a> = dyn Fn(Image, &mut Vec<String>) -> Result<Image> + Sync + 'a;

/// The engine `calibrate` on a sequence: writes `<prefix><seqname><index>.fit` (float) and the
/// output `.seq` file.
pub fn calibrate_sequence(seq: &mut Sequence, cfg: &CalibConfig) -> Result<CalibOutput> {
    calibrate_sequence_with(seq, cfg, &|img, _| Ok(img))
}

/// One calibrated frame: the image (kept only for a FITS sequence output, written in order
/// afterwards), its number, its size and the lines of its log.
struct CalibratedFrame {
    image: Option<Image>,
    filenum: i32,
    dims: (usize, usize, usize),
    dest: Option<PathBuf>,
    log: Vec<String>,
}

/// `prepro_compute_mem_limits`: how many frames are calibrated at once. Each worker holds its
/// input frame, twice as much when integers become floats, and its debayered output (three
/// planes) or the three copies of the dark optimisation; the masters stay in memory once.
fn calibration_workers(seq: &Sequence, cfg: &CalibConfig, p: &Prepared, frames: usize, debayer: bool) -> usize {
    use astrot_seq::parallel::{image_mb, max_memory_mb, max_threads};
    let input_float = seq.bitpix == -32;
    let layers = seq.nb_layers.max(1) as usize;
    let mut mb_in = image_mb(seq.rx.max(1), seq.ry.max(1), layers, if input_float { 4 } else { 2 });
    if !input_float {
        mb_in *= 2;
    }
    let masters = [p.dark.is_some(), p.bias.is_some(), p.flat.is_some()].iter().filter(|&&m| m).count() as u64;
    let required = if debayer {
        mb_in + mb_in * 3
    } else if cfg.opt != DarkOpt::None && p.dark.is_some() {
        4 * mb_in
    } else {
        mb_in
    };
    let limit = max_memory_mb().map_or(max_threads(), |avail| (avail.saturating_sub(masters * mb_in) / required.max(1)) as usize);
    limit.min(max_threads()).min(frames).max(1)
}

/// The mosaic of a film, named for its rows from the top.
fn film_pattern(f: &Frame) -> Option<&'static str> {
    f.ser_header().and_then(|h| h.color.bayer_pattern())
}

/// The frames of a film are held from the bottom row, which the header has to tell for the
/// pattern to be read in the right place.
fn set_film_pattern(img: &mut Image, pattern: &str) {
    if img.channels() == 1 {
        img.meta.set("BAYERPAT", CardValue::Str(pattern.into()), "Bayer color pattern");
        img.meta.set("ROWORDER", CardValue::Str("BOTTOM-UP".into()), "Order of the rows in image array");
    }
}

/// [`calibrate_sequence`] with a [`PostHook`] run on every calibrated image.
pub fn calibrate_sequence_with(seq: &mut Sequence, cfg: &CalibConfig, post: &PostHook) -> Result<CalibOutput> {
    seq.check_basic_data()?;
    let t_start = std::time::Instant::now();
    let mut p = prepare(&seq.dir, cfg, seq.bitpix)?;
    let mut log = std::mem::take(&mut p.log);
    let (cut, left_out) = seq.leave_out_cut();
    log.extend(left_out);
    let indices: Vec<usize> = (0..seq.imgparam.len()).filter(|&i| (cfg.all || seq.imgparam[i].incl) && !cut.contains(&i)).collect();
    if indices.is_empty() {
        return Err(Error::param("calibrate", "no image selected in the sequence"));
    }
    let out_name = format!("{}{}", cfg.prefix, seq.name);
    let mut out_seq = Sequence::new_regular(seq.dir.clone(), out_name.clone(), 0, 0, if cfg.fitseq { 0 } else { seq.fixed });
    out_seq.imgparam.clear();
    if cfg.fitseq {
        out_seq.seq_type = astrot_seq::SeqType::FitSeq;
        out_seq.nb_layers = -1;
    }
    let fitseq_path = cfg.fitseq.then(|| seq.dir.join(format!("{out_name}.{}", cfg.ext)));
    let mut fitseq_writer: Option<astrot_fits::FitsSequenceWriter> = None;
    let mut files = Vec::new();
    // generic_sequence_worker: the frames are calibrated, debayered and saved by parallel workers.
    let workers = calibration_workers(seq, cfg, &p, indices.len(), true);
    log.push(format!("Preprocessing: with the current memory and thread limits, up to {workers} thread(s) can be used"));
    log.push("Preprocessing: processing...".into());
    astrot_core::live::flush(&mut log);
    let progress = astrot_seq::parallel::Progress::new("Preprocessing", indices.len());
    let seq_ref: &Sequence = seq;
    let p_ref: &Prepared = &p;
    let frames = astrot_seq::parallel::map_ordered(&indices, workers, |&i| -> Result<std::result::Result<CalibratedFrame, String>> {
        let mut log = Vec::new();
        let seq = seq_ref;
        let p = p_ref;
        let read = || -> Result<(Frame, Vec<f32>)> {
            let mut f = Frame::open_sequence(seq, i)?;
            let (h, c) = (f.height(), f.channels());
            let mut data = if c == 1 { f.read_rows_f32(0, 0, h)? } else { Vec::with_capacity(f.width() * h * c) };
            for ch in 0..if c == 1 { 0 } else { c } {
                data.extend(f.read_rows_f32(ch, 0, h)?);
            }
            Ok((f, data))
        };
        let (f, mut data) = match read() {
            Ok(frame) => frame,
            Err(e) => return seq.unreadable(i, &e).map(Err).ok_or(e),
        };
        let (w, h, c) = (f.width(), f.height(), f.channels());
        if let Some(file) = seq.image_path(i).and_then(|f| f.file_name().map(|n| n.to_string_lossy().into_owned())) {
            astrot_core::live::reading_fits(&file, c, w, h, 32);
        }
        let exposure = f.fits_reader().map(exposure_of).unwrap_or(0.0);
        let (extra_hist, mut extra_log) = calibrate_frame(p, &mut data, w, h, c, exposure, i)?;
        astrot_core::live::flush(&mut extra_log);

        log.append(&mut extra_log);
        let mut hist: Vec<String> = Vec::new();
        // The engine appends the dark optimisation line to the per-image copy of the list.
        hist.extend(p.history.iter().cloned());
        hist.extend(extra_hist);
        let mut img = Image::from_planar(w, h, c, data)?;
        // FITS inputs keep their header; SER frames carry no header so the calibrated FITS
        // starts from the default metadata (as the engine's generic fits filled from the SER does).
        if let Some(r) = f.fits_reader() {
            img.meta = output_meta(r, &hist);
        } else {
            img.meta = astrot_core::Metadata { source_format: Some(SampleFormat::F32), ..Default::default() };
            img.meta.history = hist;
        }
        let film = film_pattern(&f);
        let film_date = f.ser_frame_date();
        drop(f);
        if cfg.force_16bit {
            img.meta.source_format = Some(SampleFormat::U16);
            img.meta.plan_float = false;
        }
        if let Some(pattern) = film {
            set_film_pattern(&mut img, pattern);
        }
        let mut img = post(img, &mut log)?;
        if let Some(date) = film_date {
            img.meta.set("DATE-OBS", CardValue::Str(date), "");
        }
        let dims = (img.width(), img.height(), img.channels());

        let filenum = seq.imgparam[i].filenum;
        let done = |log: &mut Vec<String>| {
            astrot_core::live::flush(log);
            progress.image_done(
                i,
                &seq.image_path(i).and_then(|f| f.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default(),
            );
        };
        if fitseq_path.is_some() {
            done(&mut log);
            return Ok(Ok(CalibratedFrame { image: Some(img), filenum, dims, dest: None, log }));
        }
        let fname = if seq.fixed <= 1 {
            format!("{out_name}{filenum}.{}", cfg.ext)
        } else {
            format!("{out_name}{filenum:0width$}.{}", cfg.ext, width = seq.fixed as usize)
        };
        let dest = seq.dir.join(&fname);
        // `save_opened_fits`: the calibrated frame keeps the `bitpix` of the light in integer
        // mode, so eight-bit lights give eight-bit frames.
        let (format, bits) = if !cfg.force_16bit {
            (SampleFormat::F32, 32)
        } else if seq.bitpix == 8 && dims.2 == seq.nb_layers.max(1) as usize {
            (SampleFormat::U8, 8)
        } else {
            (SampleFormat::U16, 16)
        };
        astrot_fits::write_image(&dest, &img, format)?;
        log.push(format!("Saving FITS: file {fname}, {} layer(s), {}x{} pixels, {bits} bits", dims.2, dims.0, dims.1));
        done(&mut log);
        Ok(Ok(CalibratedFrame { image: None, filenum, dims, dest: Some(dest), log }))
    });
    let mut failed = 0;
    for frame in frames {
        let frame = match frame? {
            Ok(frame) => frame,
            Err(line) => {
                log.push(line);
                failed += 1;
                continue;
            }
        };
        log.extend(frame.log);
        let (out_w, out_h, out_c) = frame.dims;
        if let Some(dest) = &fitseq_path {
            let img = frame.image.ok_or_else(|| Error::param("calibrate", "the calibrated frame is missing"))?;
            if let Some(writer) = fitseq_writer.as_mut() {
                writer.append(&img)?;
            } else {
                fitseq_writer = Some(astrot_fits::FitsSequenceWriter::create(
                    dest,
                    &img,
                    if cfg.force_16bit { SampleFormat::U16 } else { SampleFormat::F32 },
                )?);
                files.push(dest.clone());
                out_seq.rx = out_w;
                out_seq.ry = out_h;
                out_seq.bitpix = -32;
            }
            let filenum = out_seq.imgparam.len() as i32;
            log.push(format!("writer: Saving image {filenum}, {out_c} layer(s), {out_w}x{out_h} pixels, 32 bits"));
            out_seq.imgparam.push(ImgParam { filenum, incl: true, rx: 0, ry: 0 });
        } else {
            out_seq.imgparam.push(ImgParam { filenum: frame.filenum, incl: true, rx: 0, ry: 0 });
            if let Some(dest) = frame.dest {
                files.push(dest);
            }
        }
    }
    if let Some(writer) = fitseq_writer {
        writer.finish()?;
    }
    astrot_core::live::flush(&mut log);
    if failed == indices.len() {
        return Err(Error::param("calibrate", "no image of the sequence can be read"));
    }
    astrot_core::live::sequence_done(t_start, failed, indices.len());
    out_seq.number = out_seq.imgparam.len() as i32;
    out_seq.selnum = out_seq.number;
    out_seq.beg = out_seq.imgparam.first().map(|p| p.filenum).unwrap_or(0);
    out_seq.nb_layers = -1;
    if cfg.fitseq {
        out_seq.seq_type = astrot_seq::SeqType::FitSeq;
        out_seq.fixed = 0;
    }
    out_seq.write()?;
    Ok(CalibOutput { seq: out_seq, files, log })
}

/// The engine `calibrate_single`: calibrate one image file, save `<prefix><name>.fit`.
pub fn calibrate_single(dir: &Path, file: &str, cfg: &CalibConfig) -> Result<(PathBuf, Vec<String>)> {
    calibrate_single_with(dir, file, cfg, &|img, _| Ok(img))
}

/// [`calibrate_single`] with a [`PostHook`] run on the calibrated image.
pub fn calibrate_single_with(dir: &Path, file: &str, cfg: &CalibConfig, post: &PostHook) -> Result<(PathBuf, Vec<String>)> {
    let path = resolve_master(dir, file)?;
    let mut f = if path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("ser")) {
        Frame::open_ser_frame(&path, 0)?
    } else {
        Frame::open(&path)?
    };
    let bitpix = astrot_seq::frames::plan_bitpix(f.format());
    let mut p = prepare(dir, cfg, bitpix)?;
    let mut log = std::mem::take(&mut p.log);
    let (w, h, c) = (f.width(), f.height(), f.channels());
    let mut data = Vec::with_capacity(w * h * c);
    for ch in 0..c {
        data.extend(f.read_rows_f32(ch, 0, h)?);
    }
    let exposure = f.fits_reader().map(exposure_of).unwrap_or(0.0);
    let light_cfa: Option<String> = f.bayer_pattern();
    let (extra_hist, mut extra_log) = calibrate_frame_cfa(&p, &mut data, w, h, c, exposure, 0, light_cfa.as_deref())?;
    log.append(&mut extra_log);
    let mut hist = p.history.clone();
    hist.extend(extra_hist);
    let mut img = Image::from_planar(w, h, c, data)?;
    if let Some(r) = f.fits_reader() {
        img.meta = output_meta(r, &hist);
    } else {
        img.meta = astrot_core::Metadata { source_format: Some(SampleFormat::F32), ..Default::default() };
        img.meta.history = hist;
        if let Some(pattern) = film_pattern(&f) {
            set_film_pattern(&mut img, pattern);
        }
    }
    if cfg.force_16bit {
        img.meta.source_format = Some(SampleFormat::U16);
        img.meta.plan_float = false;
    }
    let img = post(img, &mut log)?;
    let stem = Path::new(file).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let dest = dir.join(format!("{}{}.{}", cfg.prefix, stem, cfg.ext));
    astrot_fits::write_image(&dest, &img, if cfg.force_16bit { SampleFormat::U16 } else { SampleFormat::F32 })?;
    log.push(format!("Saving image {stem}"));
    Ok((dest, log))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use astrot_seq::SeqType;

    /// A master named without its extension is found also when it was saved compressed.
    #[test]
    fn a_compressed_master_is_found_by_its_name() {
        let dir = std::env::temp_dir().join(format!("astrot_calib_fz_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("bias_stacked.fit.fz"), b"x").unwrap();
        assert_eq!(resolve_master(&dir, "bias_stacked").unwrap(), dir.join("bias_stacked.fit.fz"));
        std::fs::write(dir.join("bias_stacked.fit"), b"x").unwrap();
        assert_eq!(resolve_master(&dir, "bias_stacked").unwrap(), dir.join("bias_stacked.fit"));
        assert!(resolve_master(&dir, "dark_stacked").is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn imoper_clips_like_the_reference() {
        let mut a = vec![0.5f32, 0.1, 0.9, 0.2];
        let b = vec![0.2f32, 0.3, 0.0, 0.0];
        let neg = imoper(&mut a, &b, Oper::Sub, 1.0);
        assert_eq!(a, vec![0.3f32, 0.1 - 0.3, 0.9, 0.2]);
        assert!((neg - 0.25).abs() < 1e-7);
        let mut c = vec![0.5f32, 0.5, -3.0];
        imoper(&mut c, &[0.25, 0.0, 1.0], Oper::Div, 0.6);
        assert_eq!(c, vec![1.0, 0.0, 0.0]);
    }

    #[test]
    fn cosmetic_hot_pixel_is_replaced_by_neighbour_mean() {
        let mut buf = vec![0.1f32; 25];
        buf[12] = 0.9;
        cosmetic_correction(&mut buf, 5, 5, &[Deviant { x: 2, y: 2, hot: true }], false);
        assert!((buf[12] - 0.1).abs() < 1e-6);
    }

    #[test]
    fn grey_flat_equalises_bayer_cells() {
        let (w, h) = (24usize, 24usize);
        let mut data = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                data[x + y * w] = match (y % 2, x % 2) {
                    (0, 0) => 0.8,
                    (1, 1) => 0.4,
                    _ => 0.5,
                };
            }
        }
        let mut m = Master {
            data,
            words: false,
            width: w,
            height: h,
            channels: 1,
            exposure: 0.0,
            bayer: None,
            instrument: None,
            row_order_bottom_up: false,
        };
        grey_flat(&mut m);
        assert!(m.data.iter().all(|v| (v - 0.5).abs() < 1e-6), "{:?}", &m.data[..4]);
    }

    #[test]
    fn calibrate_fitseq_reads_and_writes_each_image_hdu() {
        let unique =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|duration| duration.as_nanos()).unwrap_or_default();
        let dir = std::env::temp_dir().join(format!("astrot-calib-fitseq-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the temporary directory");

        let first = Image::from_planar(4, 3, 1, vec![0.7; 12]).expect("first FITSEQ frame");
        let second = Image::from_planar(4, 3, 1, vec![0.9; 12]).expect("second FITSEQ frame");
        let source = dir.join("light.fit");
        let mut writer = astrot_fits::FitsSequenceWriter::create(&source, &first, SampleFormat::F32).expect("source FITSEQ writer");
        writer.append(&second).expect("second source HDU");
        writer.finish().expect("source FITSEQ commit");

        let mut sequence = Sequence::new_regular(dir.clone(), "light", 0, 2, 0);
        sequence.seq_type = SeqType::FitSeq;
        sequence.write().expect("source sequence metadata");
        let config = CalibConfig { bias: BiasSpec::Level(32768), fitseq: true, ..CalibConfig::default() };
        let result = calibrate_sequence(&mut sequence, &config).expect("FITSEQ calibration");
        assert_eq!(result.files, [dir.join("pp_light.fit")]);
        assert_eq!(result.seq.seq_type, SeqType::FitSeq);
        assert_eq!(result.seq.fixed, 0);
        assert_eq!(result.seq.number, 2);
        assert_eq!(result.seq.image_path(0), Some(dir.join("pp_light.fit")));
        assert_eq!(result.seq.image_path(1), Some(dir.join("pp_light.fit")));

        let out0 = astrot_fits::read_image_index(dir.join("pp_light.fit"), 0, false).expect("calibrated primary HDU");
        let out1 = astrot_fits::read_image_index(dir.join("pp_light.fit"), 1, false).expect("calibrated image extension");
        let bias = 32768.0f32 * robust::INV_USHRT_MAX_SINGLE;
        assert!(out0.data().iter().all(|value| (*value - (0.7 - bias)).abs() < 1e-6));
        assert!(out1.data().iter().all(|value| (*value - (0.9 - bias)).abs() < 1e-6));
        assert_ne!(out0.data(), out1.data());
        std::fs::remove_dir_all(dir).expect("temporary files are removed");
    }

    #[test]
    fn calibrate_fix_xtrans_corrects_the_loaded_master_dark_and_bias() {
        const MATRIX: &[u8; 72] = b"G0-G0-G3-G3---G--GG1-G1-G0-G0---G--GG2-G2-G1-G1---G--GG3-G3-G2-G2---G--G";
        let (width, height) = (36usize, 36usize);
        let pattern: String = MATRIX[..36].iter().map(|&c| if c == b'-' { 'R' } else { 'G' }).collect();
        let mut image = Image::new(width, height, 1).expect("the fixture image");
        let plane = image.plane_mut(0).expect("the fixture plane");
        for y in 0..height {
            for x in 0..width {
                let site = MATRIX[(y % 12) * 6 + (x % 6)];
                plane[y * width + x] = if site == b'2' { 0.6 } else { 0.5 };
            }
        }
        image.meta.set("BAYERPAT", CardValue::Str(pattern), "X-Trans pattern");
        image.meta.set("INSTRUME", CardValue::Str("Synthetic X-Trans".to_string()), "camera model");
        let unique =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|duration| duration.as_nanos()).unwrap_or_default();
        let dir = std::env::temp_dir().join(format!("astrot-xtrans-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the temporary directory");
        let dark_path = dir.join("dark.fit");
        let bias_path = dir.join("bias.fit");
        astrot_fits::write_image(&dark_path, &image, SampleFormat::F32).expect("the master dark FITS");
        astrot_fits::write_image(&bias_path, &image, SampleFormat::F32).expect("the master bias FITS");
        let config = CalibConfig {
            bias: BiasSpec::Master(PathBuf::from("bias.fit")),
            dark: Some(PathBuf::from("dark.fit")),
            fix_xtrans: true,
            xtrans_preferences: xtrans::XtransPreferences { autofocus: [0, 0, 35, 35], sample: [0, 0, 35, 35] },
            ..CalibConfig::default()
        };
        let prepared = prepare(&dir, &config, 16).expect("calibration preparation");
        assert!(prepared.history.iter().any(|line| line == "Fixed X-Trans sensor artifact on the master dark"));
        assert!(prepared.history.iter().any(|line| line == "Fixed X-Trans sensor artifact on the master bias"));
        let dark = prepared.dark.as_ref().expect("the dark master");
        assert!(dark.data.iter().all(|value| (*value - 0.5).abs() < 1e-6));
        let bias = prepared.bias.as_ref().expect("the bias master");
        assert!(bias.data.iter().all(|value| (*value - 0.5).abs() < 1e-6));
        std::fs::remove_dir_all(dir).expect("temporary files are removed");
    }

    /// CAL-002: the "Fix banding" / "Fix bad lines" options of the reference preprocessing form
    /// (`calibrate ... -fixbanding -bad_lines`) repair a line/row offset and a bad row of a
    /// synthetic light, with the history lines of the two calibration passes.
    #[test]
    fn calibrate_single_fixes_banding_and_bad_lines() {
        let width = 32usize;
        let height = 16usize;
        let mut image = Image::new(width, height, 1).expect("the light fixture image");
        for v in image.data_mut().iter_mut() {
            *v = 0.5;
        }
        // Horizontal banding offset on row 5 and a full bad row on row 8.
        for x in 0..width {
            image.data_mut()[5 * width + x] += 0.2;
            image.data_mut()[8 * width + x] = 0.95;
        }
        image.meta.set("DATE-OBS", CardValue::Str("2026-01-01T00:00:00".to_string()), "exposure start");
        let unique =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|duration| duration.as_nanos()).unwrap_or_default();
        let dir = std::env::temp_dir().join(format!("astrot-sensorfix-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the temporary directory");
        astrot_fits::write_image(dir.join("light.fit"), &image, SampleFormat::F32).expect("the light FITS");
        let config = CalibConfig { fix_banding: true, bad_lines: true, ..CalibConfig::default() };
        let (path, log) = calibrate_single(&dir, "light.fit", &config).expect("the calibrated light");
        drop(log);
        let out = crate::read_float(&path).expect("the calibrated output reads back");
        // Banding correction brought row 5 back to the background level...
        assert!((out.data[5 * width + 3] - 0.5).abs() < 1e-3, "row 5: {}", out.data[5 * width + 3]);
        // ...and the bad row 8 was interpolated to the clean neighbours.
        assert!((out.data[8 * width + 3] - 0.5).abs() < 1e-3, "row 8: {}", out.data[8 * width + 3]);
        std::fs::remove_dir_all(dir).expect("temporary files are removed");
    }

    /// A three-channel master flat is normalised as the reference does it: one value, the mean of
    /// the centre of the first plane, for every channel, so the flat corrects the colour balance
    /// of the light as well (a channel twice as bright in the flat comes out half as bright).
    #[test]
    fn a_three_channel_flat_takes_the_normalisation_of_its_first_plane() {
        let (width, height) = (18usize, 12usize);
        let unique =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|duration| duration.as_nanos()).unwrap_or_default();
        let dir = std::env::temp_dir().join(format!("astrot-calib-rgbflat-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the temporary directory");
        let np = width * height;
        let mut light = Image::new(width, height, 3).expect("the light fixture");
        for v in light.data_mut().iter_mut() {
            *v = 0.5;
        }
        light.meta.set("DATE-OBS", CardValue::Str("2026-01-01T00:00:00".to_string()), "exposure start");
        astrot_fits::write_image(dir.join("light.fit"), &light, SampleFormat::F32).expect("the light FITS");
        // The flat: 0.30 in the first plane, 0.60 in the second, 0.90 in the third.
        let mut flat = Image::new(width, height, 3).expect("the flat fixture");
        for ch in 0..3 {
            for v in flat.data_mut()[ch * np..(ch + 1) * np].iter_mut() {
                *v = 0.3 * (ch + 1) as f32;
            }
        }
        astrot_fits::write_image(dir.join("flat.fit"), &flat, SampleFormat::F32).expect("the flat FITS");
        let config = CalibConfig { flat: Some(dir.join("flat.fit")), ..CalibConfig::default() };
        let (path, log) = calibrate_single(&dir, "light.fit", &config).expect("the calibrated light");
        let joined = log.join("\n");
        assert!(joined.contains("Normalization value auto evaluated: 0.300"), "one normalization is logged: {joined}");
        let out = crate::read_float(&path).expect("the calibrated output reads back");
        assert_eq!(out.channels, 3);
        for ch in 0..3 {
            // 0.5 / (0.3 (ch + 1) / 0.3)
            let expected = 0.5 / (ch + 1) as f32;
            for (i, v) in out.data[ch * np..(ch + 1) * np].iter().enumerate() {
                assert!((v - expected).abs() < 1e-3, "channel {ch}, pixel {i}: {v} for {expected}");
            }
        }
        std::fs::remove_dir_all(dir).expect("temporary files are removed");
    }

    /// `prepare` refuses a flat whose normalisation (the centre of its first plane) is not a
    /// positive finite value before any frame is written, so a bad master cannot divide frames
    /// into garbage.
    #[test]
    fn a_flat_with_a_black_first_plane_is_refused_before_any_frame() {
        let (width, height) = (12usize, 9usize);
        let unique =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|duration| duration.as_nanos()).unwrap_or_default();
        let dir = std::env::temp_dir().join(format!("astrot-calib-blackflat-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the temporary directory");
        let np = width * height;
        let mut flat = Image::new(width, height, 3).expect("the flat fixture");
        flat.data_mut()[..np].fill(0.0);
        flat.data_mut()[np..].fill(0.5);
        astrot_fits::write_image(dir.join("flat.fit"), &flat, SampleFormat::F32).expect("the flat FITS");
        let config = CalibConfig { flat: Some(dir.join("flat.fit")), ..CalibConfig::default() };
        let err = prepare(&dir, &config, -32).expect_err("the black first plane is refused");
        assert!(err.to_string().contains("no valid positive central normalization"), "{err}");
        std::fs::remove_dir_all(dir).expect("temporary files are removed");
    }

    #[test]
    fn dark_opt_crop_noise_matches_full_frame_bit_for_bit() {
        for &(rx, ry) in &[(64usize, 48usize), (600usize, 540usize)] {
            let np = rx * ry;
            let raw_f: Vec<f32> = (0..np).map(|i| 0.2 + ((i * 37) % 1000) as f32 * 0.0005).collect();
            let dark_f: Vec<f32> = (0..np).map(|i| 0.05 + ((i * 19) % 500) as f32 * 0.0002).collect();
            let k = 0.87f32;
            let got_f = noise_of_calibrated(&raw_f, &dark_f, k, rx, ry, 1);
            let dk: Vec<f32> = dark_f.iter().map(|&v| v * k).collect();
            let mut full_f = raw_f.clone();
            imoper(&mut full_f, &dk, Oper::Sub, 1.0);
            let (_, _, exp_sigma) = selection_mean_sigma(&full_f, rx, ry, (rx as i64 - 512) / 2, (ry as i64 - 512) / 2, 512, 512);
            assert_eq!(got_f.to_bits(), (exp_sigma as f32).to_bits(), "f32 noise mismatch for {rx}x{ry}");

            let raw_u: Vec<u16> = raw_f.iter().map(|&v| (v * 65535.0) as u16).collect();
            for words in [true, false] {
                let dark_m = Master {
                    data: if words { dark_f.iter().map(|&v| (v * 65535.0).round()).collect() } else { dark_f.clone() },
                    width: rx,
                    height: ry,
                    channels: 1,
                    exposure: 1.0,
                    bayer: None,
                    instrument: None,
                    row_order_bottom_up: false,
                    words,
                };
                let got_u = noise_of_calibrated_words(&raw_u, &dark_m, k, (rx, ry, 1), 65535.0, 1.0);
                let dk_m = scaled_master(&dark_m, k, 1.0);
                let mut full_u = raw_u.clone();
                words_sub(&mut full_u, &dk_m, 65535.0);
                let ax = ((rx as i64 - 512) / 2).max(0) as usize;
                let ay = ((ry as i64 - 512) / 2).max(0) as usize;
                let (aw, ah) = (512usize.min(rx), 512usize.min(ry));
                let first = ry - ay - ah;
                let mut area = Vec::with_capacity(aw * ah);
                for y in first..first + ah {
                    area.extend_from_slice(&full_u[y * rx + ax..y * rx + ax + aw]);
                }
                let (_, _, sig) = robust::fn_mean_sigma_u16(&area);
                let exp_u = (sig / 65535.0) as f32;
                assert_eq!(got_u.to_bits(), exp_u.to_bits(), "u16 noise mismatch for {rx}x{ry} words={words}");
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod dark_temperature {
    use super::*;

    /// The warning comes over the tolerance only, and never without both temperatures.
    #[test]
    fn a_dark_of_another_temperature_is_reported() {
        let dir = std::env::temp_dir().join(format!("astrot_darktemp_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, t: Option<f64>| {
            let mut img = Image::from_planar(4, 4, 1, vec![0.1; 16]).unwrap();
            if let Some(t) = t {
                img.meta.set("CCD-TEMP", CardValue::Real(t), "");
            }
            let path = dir.join(name);
            astrot_fits::write_image(&path, &img, SampleFormat::U16).unwrap();
            path
        };
        let light = write("light.fit", Some(-10.0));
        let warn = |t| dark_temperature_warning(&write("dark.fit", t), &light);
        assert!(warn(Some(-12.0)).is_none());
        assert!(warn(None).is_none());
        let text = warn(Some(5.0)).unwrap();
        assert!(text.contains("5 °C") && text.contains("-10 °C"), "{text}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A master saved with the compression on is found by the name it was given.
    #[test]
    fn a_compressed_master_is_found_by_its_plain_name() {
        let dir = std::env::temp_dir().join(format!("astrot_master_fz_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("mb.fit.fz"), b"x").unwrap();
        for name in ["mb", "mb.fit", "mb.fit.fz"] {
            assert_eq!(resolve_master(&dir, name).unwrap(), dir.join("mb.fit.fz"), "{name}");
        }
        assert!(resolve_master(&dir, "other.fit").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
