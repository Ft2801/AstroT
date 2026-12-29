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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::Image;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::mtf::{MtfParams, mtf};
use crate::stf::{DEFAULT_SHADOWS_CLIP, is_ushort, plan_params_typed};

/// `ImageBuffer::DisplayMode` (toolbar combo order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DisplayMode {
    #[default]
    Linear,
    AutoStretch,
    Histogram,
    ArcSinh,
    Sqrt,
    Log,
}

impl DisplayMode {
    /// All modes in the reference toolbar order, with their reference labels.
    pub const ALL: [(DisplayMode, &'static str); 6] = [
        (DisplayMode::Linear, "Linear"),
        (DisplayMode::AutoStretch, "Auto Stretch"),
        (DisplayMode::Histogram, "Histogram"),
        (DisplayMode::ArcSinh, "ArcSinh"),
        (DisplayMode::Sqrt, "Square Root"),
        (DisplayMode::Log, "Logarithmic"),
    ];

    pub fn label(self) -> &'static str {
        Self::ALL.iter().find(|(m, _)| *m == self).map(|(_, l)| *l).unwrap_or("Linear")
    }
}

/// `ImageBuffer::ChannelView`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChannelView {
    #[default]
    Rgb,
    R,
    G,
    B,
}

/// Viewer options (the reference toolbar state).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DisplayOptions {
    pub mode: DisplayMode,
    /// Link the three channels for AutoStretch (the reference "Link channels" toggle).
    pub linked: bool,
    /// AutoStretch target median (the reference median button: 0.10 to 0.35, default 0.25).
    pub target_median: f32,
    pub inverted: bool,
    pub false_color: bool,
    pub channel_view: ChannelView,
    /// Maximum output size; 0 means unlimited.
    pub max_width: usize,
    pub max_height: usize,
    /// The reference "24-bit Autostretch (Smoother gradients)" (`display/24bit_stf`, default on): the
    /// AutoStretch view computes every sample in floating point instead of reading the 16-bit
    /// table, so faint gradients show no banding. The other modes of the view always use the
    /// table; [`burn`] takes every mode at full precision with it.
    #[serde(default = "yes")]
    pub hd: bool,
    /// The AutoStretch curves of another image, one per channel, in place of the ones of the
    /// image itself: images drawn with the same curves can be compared.
    #[serde(default)]
    pub lock: Option<[MtfParams; 3]>,
}

fn yes() -> bool {
    true
}

impl Default for DisplayOptions {
    fn default() -> Self {
        Self {
            mode: DisplayMode::AutoStretch,
            linked: true,
            target_median: 0.25,
            inverted: false,
            false_color: false,
            channel_view: ChannelView::Rgb,
            max_width: 0,
            max_height: 0,
            hd: true,
            lock: None,
        }
    }
}

/// 8-bit RGBA picture (alpha always 255), row-major, top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayImage {
    pub width: usize,
    pub height: usize,
    /// Integer downsampling step used (1 = full resolution).
    pub step: usize,
    pub rgba: Vec<u8>,
}

const LUT_SIZE: usize = 65536;

/// The engine `roundf_to_BYTE` (a NaN gives 0).
fn round_byte(f: f32) -> u8 {
    (f + 0.5).clamp(0.0, 255.0) as u8
}

/// The engine `float_to_ushort_range`: the 16-bit level of a sample, the index of the display tables.
fn word_of(v: f32) -> u16 {
    (v * 65535.0 + 0.5).clamp(0.0, 65535.0) as u16
}

/// `hsvToRgb` (uchar variant used by the LUT path: truncating `* 255`).
fn hsv_to_rgb_u8(h: f32, s: f32, v: f32) -> [u8; 3] {
    if s <= 0.0 {
        let g = (v * 255.0) as u8;
        return [g, g, g];
    }
    let mut hh = h;
    if hh >= 360.0 {
        hh = 0.0;
    }
    hh /= 60.0;
    let i = hh as i32;
    let ff = hh - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * ff);
    let t = v * (1.0 - s * (1.0 - ff));
    let (r, g, b) = match i {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8]
}

fn false_color_intensity(channels: usize, r: f32, g: f32, b: f32) -> f32 {
    let i = if channels == 3 { 0.2989 * r + 0.5870 * g + 0.1140 * b } else { r };
    i.clamp(0.0, 1.0)
}

fn step_for(img: &Image, opt: &DisplayOptions) -> usize {
    let (w, h) = (img.width(), img.height());
    let sx = if opt.max_width > 0 && w > opt.max_width { w / opt.max_width } else { 1 };
    let sy = if opt.max_height > 0 && h > opt.max_height { h / opt.max_height } else { 1 };
    sx.max(sy).max(1)
}

/// The engine's cutoffs of the linear, log, square root and arcsinh views, in 16-bit levels:
/// `MIPS-HI`/`MIPS-LO` (or their float forms) when the file has them, otherwise the extrema of all
/// the channels (`init_layers_hi_and_lo_values`).
fn cutoffs(img: &Image) -> (u16, u16) {
    let key = |k: &str| img.meta.get_f64(k).unwrap_or(0.0);
    let (mut lo, mut hi) = (key("MIPS-LO") as u16, key("MIPS-HI") as u16);
    if hi == 0 && !is_ushort(img) {
        lo = word_of(key("MIPS-FLO") as f32);
        hi = word_of(key("MIPS-FHI") as f32);
    }
    if hi != 0 {
        return (lo, hi);
    }
    let extrema = |a: (f32, f32), b: (f32, f32)| (a.0.min(b.0), a.1.max(b.1));
    let (min, max) = img
        .planes()
        .map(|p| {
            p.par_chunks(1 << 16)
                .map(|c| c.iter().filter(|v| !v.is_nan()).fold((f32::MAX, f32::MIN), |r, &v| extrema(r, (v, v))))
                .reduce(|| (f32::MAX, f32::MIN), extrema)
        })
        .fold((f32::MAX, f32::MIN), extrema);
    (word_of(min), word_of(max))
}

/// One table of the engine `make_index_for_current_display`: levels from `level` until one reaches
/// the maximum, the maximum afterwards.
fn table(level: impl Fn(usize) -> u8) -> Vec<u8> {
    let mut lut = vec![u8::MAX; LUT_SIZE];
    for (i, v) in lut.iter_mut().enumerate() {
        *v = level(i);
        if *v == u8::MAX {
            break;
        }
    }
    lut
}

/// The engine's histogram equalisation table of one channel (`computeHisto` and `remap`): zero
/// samples stay out of the histogram but count in the number of pixels.
fn equalised(plane: &[f32], ushort: bool) -> Vec<u8> {
    cumulative(plane, ushort).iter().map(|&f| (f * 255.0 + 0.5).clamp(0.0, 255.0) as u8).collect()
}

/// The share of the pixels at or below each 16-bit level of the equalisation (`remap` before its
/// 8-bit rounding); the first level stays at zero as in the table.
fn cumulative(plane: &[f32], ushort: bool) -> Vec<f64> {
    let bins = LUT_SIZE;
    let xmax = 1.0 + 1.0 / 65535.0f64;
    let range = |i: usize| (i as f64 / bins as f64) * xmax;
    let hist = plane
        .par_chunks(1 << 16)
        .fold(
            || vec![0u64; bins],
            |mut h, chunk| {
                for &v in chunk {
                    if v == 0.0 || v.is_nan() {
                        continue;
                    }
                    if ushort {
                        h[word_of(v) as usize] += 1;
                        continue;
                    }
                    let x = f64::from(v);
                    if !(0.0..xmax).contains(&x) {
                        continue;
                    }
                    // gsl_histogram_increment: the uniform guess, corrected against the bin ranges
                    let mut b = (((x / xmax) * bins as f64) as usize).min(bins - 1);
                    while x < range(b) && b > 0 {
                        b -= 1;
                    }
                    while b + 1 < bins && x >= range(b + 1) {
                        b += 1;
                    }
                    h[b] += 1;
                }
                h
            },
        )
        .reduce(
            || vec![0u64; bins],
            |mut a, b| {
                crate::parx::each_mut_zip(&mut (a)[..], &(b)[..], |x, y| {
                    *x += *y;
                });
                a
            },
        );
    let pixels = plane.len() as f64;
    let mut cdf = vec![0.0f64; bins];
    let mut sum = hist[0] as f64;
    for i in 1..bins {
        sum += hist[i] as f64;
        cdf[i] = sum / pixels;
    }
    cdf
}

/// `getDisplayImage`: the AutoStretch links the statistics of the channels of a colour
/// image only (three channels); any other image is stretched channel by channel.
fn linked_view(img: &Image, opt: &DisplayOptions) -> bool {
    opt.linked && img.channels() == 3
}

/// The AutoStretch curves of the view: the locked ones, or the ones of the image.
fn curves(img: &Image, opt: &DisplayOptions, ushort: bool) -> Vec<MtfParams> {
    match opt.lock {
        Some(p) => p.to_vec(),
        None => plan_params_typed(img, DEFAULT_SHADOWS_CLIP, opt.target_median, linked_view(img, opt), ushort),
    }
}

/// The AutoStretch curves of `img` with `opt`, to draw other images with them ([`DisplayOptions::lock`]).
pub fn lock_of(img: &Image, opt: &DisplayOptions) -> [MtfParams; 3] {
    let own = curves(img, &DisplayOptions { lock: None, ..*opt }, is_ushort(img));
    std::array::from_fn(|c| own.get(c).or(own.last()).copied().unwrap_or_default())
}

/// The tables [`render`] reads for `img` with `opt`, to draw other images with the same stretch
/// through [`render_with_tables`].
pub fn tables(img: &Image, opt: &DisplayOptions) -> Vec<Vec<u8>> {
    build_luts(img, opt)
}

/// The tables of the view, indexed by 16-bit level: one per channel, or a single one shared by
/// all of them.
fn build_luts(img: &Image, opt: &DisplayOptions) -> Vec<Vec<u8>> {
    let ushort = is_ushort(img);
    let delta = || {
        let (lo, hi) = cutoffs(img);
        f32::from(hi) - f32::from(lo)
    };
    match opt.mode {
        DisplayMode::AutoStretch => curves(img, opt, ushort)
            .into_iter()
            .map(|p| table(|i| round_byte(mtf(i as f32 / 65535.0, p.midtones, p.shadows, p.highlights) * 255.0)))
            .collect(),
        DisplayMode::Histogram => img.planes().map(|p| equalised(p, ushort)).collect(),
        DisplayMode::Linear => {
            let slope = 255.0 / delta();
            vec![table(|i| round_byte(i as f32 * slope))]
        }
        DisplayMode::Log => {
            let slope = (255.0 / (delta() * 0.1).ln()).abs();
            vec![table(|i| if i < 10 { 0 } else { round_byte((i as f32 / 10.0).ln() * slope) })]
        }
        DisplayMode::Sqrt => {
            let slope = 255.0 / delta().sqrt();
            vec![table(|i| round_byte((i as f32).sqrt() * slope))]
        }
        DisplayMode::ArcSinh => {
            let slope = 255.0 / (delta() * 0.001).asinh();
            vec![table(|i| round_byte((i as f32 / 1000.0).asinh() * slope))]
        }
    }
}

/// Render the display picture of `img`: the views of the engine (`remap`), on the reference's viewer options.
pub fn render(img: &Image, opt: &DisplayOptions) -> DisplayImage {
    render_with_tables(img, opt, None)
}

/// [`render`] with the tables of a script in place of the stretch of the view (the reference
/// `getDisplayImage(..., overrideLUT, ...)`): one table per channel, indexed by 16-bit level.
pub fn render_with_tables(img: &Image, opt: &DisplayOptions, tables: Option<&[Vec<u8>]>) -> DisplayImage {
    Viewer::new(img, opt, tables).draw(img, [0, 0, img.width(), img.height()], step_for(img, opt))
}

/// The stretch of a view, worked out once on the whole image: any part of it can then be drawn, at
/// any step, with the very levels it has in the whole picture.
#[derive(Debug, Clone)]
pub struct Viewer {
    opt: DisplayOptions,
    /// The 24-bit AutoStretch: the curve of each channel on the sample itself (the reference takes it
    /// only when no table of a script replaces the stretch).
    direct: Option<Vec<MtfParams>>,
    luts: Vec<Vec<u8>>,
}

impl Viewer {
    pub fn new(img: &Image, opt: &DisplayOptions, tables: Option<&[Vec<u8>]>) -> Self {
        let direct: Option<Vec<MtfParams>> =
            (tables.is_none() && opt.hd && opt.mode == DisplayMode::AutoStretch).then(|| curves(img, opt, is_ushort(img)));
        // the tables are read only without the direct curve: its statistics are not worked out twice
        let luts = match tables {
            Some(t) if !t.is_empty() && t.iter().all(|x| x.len() == 65536) => t.to_vec(),
            _ if direct.is_some() => vec![Vec::new()],
            _ => build_luts(img, opt),
        };
        Self { opt: *opt, direct, luts }
    }

    /// One pixel every `step` of the part `[x, y, width, height]` of `img`, which must lie inside it.
    pub fn draw(&self, img: &Image, [left, top, pw, ph]: [usize; 4], step: usize) -> DisplayImage {
        let Self { opt, direct, luts } = self;
        let (w, h, nc) = (img.width(), img.height(), img.channels());
        let (ow, oh) = (pw / step, ph / step);
        let mut rgba = vec![255u8; ow * oh * 4];
        if ow == 0 || oh == 0 || nc == 0 {
            return DisplayImage { width: ow, height: oh, step, rgba };
        }
        let planes: Vec<&[f32]> = img.planes().collect();
        let sample = |c: usize, x: usize, y: usize| -> f32 {
            let (sx, sy) = ((left + x * step).min(w - 1), (top + y * step).min(h - 1));
            planes.get(c).map(|p| p[sy * w + sx]).unwrap_or(0.0)
        };
        let gray = nc == 1 && !opt.false_color;
        let lut = |c: usize| &luts[c.min(luts.len() - 1)];
        let level = |c: usize, s: f32| -> u8 {
            match direct {
                Some(params) => {
                    let p = &params[c.min(params.len() - 1)];
                    round_byte(mtf(s.clamp(0.0, 1.0), p.midtones, p.shadows, p.highlights) * 255.0)
                }
                None => lut(c)[word_of(s) as usize],
            }
        };
        // Rows are independent: they are rendered on every core.
        crate::parx::chunks_mut_enum(&mut rgba[..], ow * 4, |y, row| {
            for x in 0..ow {
                let mut v = [0u8; 3];
                for (c, vc) in v.iter_mut().enumerate().take(nc) {
                    *vc = level(c, sample(c, x, y));
                    if opt.inverted {
                        *vc = u8::MAX - *vc;
                    }
                }
                let o = x * 4;
                if opt.false_color {
                    let f = |b: u8| f32::from(b) / 255.0;
                    let hue = (1.0 - false_color_intensity(nc, f(v[0]), f(v[1]), f(v[2]))) * 300.0;
                    row[o..o + 3].copy_from_slice(&hsv_to_rgb_u8(hue, 1.0, 1.0));
                } else if gray {
                    row[o..o + 3].copy_from_slice(&[v[0]; 3]);
                } else {
                    row[o..o + 3].copy_from_slice(&v);
                }
            }
        });
        if nc == 3 && !gray && opt.channel_view != ChannelView::Rgb {
            let ch = match opt.channel_view {
                ChannelView::G => 1,
                ChannelView::B => 2,
                _ => 0,
            };
            crate::parx::chunks_exact_mut(&mut rgba[..], 4, |px| {
                let v = px[ch];
                px[0] = v;
                px[1] = v;
                px[2] = v;
            });
        }
        DisplayImage { width: ow, height: oh, step, rgba }
    }
}

/// `ImageBuffer::getDisplayImage()` with its defaults (`Display_Linear`): the identity
/// table, each sample times 255 and rounded, on the same integer downsampling as [`render`]. The
/// dialogs that draw the image they work on (RawEditor, AstroSpike, CLAHE, Morphology, Selective
/// Color, Star Halo Removal) show it this way, not through the stretch of the viewer.
pub fn render_identity(img: &Image, max_width: usize, max_height: usize) -> DisplayImage {
    let (w, h, nc) = (img.width(), img.height(), img.channels());
    let opt = DisplayOptions { max_width, max_height, ..DisplayOptions::default() };
    let step = step_for(img, &opt);
    let (ow, oh) = (w / step, h / step);
    let mut rgba = vec![255u8; ow * oh * 4];
    if ow == 0 || oh == 0 || nc == 0 {
        return DisplayImage { width: ow, height: oh, step, rgba };
    }
    let planes: Vec<&[f32]> = img.planes().collect();
    let byte = |v: f32| if v.is_nan() { 0 } else { (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8 };
    crate::parx::chunks_mut_enum(&mut rgba[..], ow * 4, |y, row| {
        let sy = (y * step).min(h - 1);
        for x in 0..ow {
            let i = sy * w + (x * step).min(w - 1);
            let o = x * 4;
            if nc >= 3 {
                row[o] = byte(planes[0][i]);
                row[o + 1] = byte(planes[1][i]);
                row[o + 2] = byte(planes[2][i]);
            } else {
                let g = byte(planes[0][i]);
                row[o..o + 3].copy_from_slice(&[g; 3]);
            }
        }
    });
    DisplayImage { width: ow, height: oh, step, rgba }
}

/// `ImageBuffer::applyDisplayTransform`: the picture of `render` at full resolution and in
/// float, the same transfer of every mode (target median, linked channels, inversion, false
/// colour, channel view) without the 8-bit rounding, so the burnt image looks as the view did.
///
/// With `hd` (the default) every mode reads the sample itself
/// instead of its 16-bit level: the curves of Linear, Sqrt, Log and ArcSinh run on the continuous
/// level, the equalisation interpolates its cumulative shares and the false colour takes its hue
/// from the unrounded values, so the burnt picture has no 16-bit or 8-bit steps (the precision of
/// a 24-bit table or finer). Without `hd` the transfer is the reference's table path.
pub fn burn(img: &Image, opt: &DisplayOptions) -> Image {
    let (w, h, nc) = (img.width(), img.height(), img.channels());
    if w == 0 || h == 0 || nc == 0 {
        return img.clone();
    }
    let ushort = is_ushort(img);
    let hd = opt.hd;
    let level = move |v: f32| {
        let v = if v.is_nan() { 0.0 } else { v };
        if hd { v.clamp(0.0, 1.0) * 65535.0 } else { f32::from(word_of(v)) }
    };
    // One transfer per channel (or a single shared one), from a sample to [0, 1].
    let transfer: Vec<Box<dyn Fn(f32) -> f32 + Sync>> = match opt.mode {
        DisplayMode::AutoStretch => curves(img, opt, ushort)
            .into_iter()
            .map(|p| {
                // The 24-bit view reads the sample itself, the table view its 16-bit level.
                Box::new(move |v: f32| mtf(level(v) / 65535.0, p.midtones, p.shadows, p.highlights).clamp(0.0, 1.0))
                    as Box<dyn Fn(f32) -> f32 + Sync>
            })
            .collect(),
        DisplayMode::Histogram => img
            .planes()
            .map(|p| {
                if hd {
                    // The cumulative share between the two levels around the sample.
                    let cdf = cumulative(p, ushort);
                    Box::new(move |v: f32| {
                        let x = f64::from(level(v));
                        let i = (x.floor() as usize).min(LUT_SIZE - 1);
                        let j = (i + 1).min(LUT_SIZE - 1);
                        let f = x - i as f64;
                        (cdf[i] + (cdf[j] - cdf[i]) * f).clamp(0.0, 1.0) as f32
                    }) as Box<dyn Fn(f32) -> f32 + Sync>
                } else {
                    let lut = equalised(p, ushort);
                    Box::new(move |v: f32| f32::from(lut[level(v) as usize]) / 255.0) as Box<dyn Fn(f32) -> f32 + Sync>
                }
            })
            .collect(),
        mode => {
            let (lo, hi) = cutoffs(img);
            let delta = f32::from(hi) - f32::from(lo);
            let f: Box<dyn Fn(f32) -> f32 + Sync> = match mode {
                DisplayMode::Log => {
                    let slope = (1.0 / (delta * 0.1).ln()).abs();
                    Box::new(move |v: f32| {
                        let i = level(v);
                        if i < 10.0 { 0.0 } else { ((i / 10.0).ln() * slope).clamp(0.0, 1.0) }
                    })
                }
                DisplayMode::Sqrt => {
                    let slope = 1.0 / delta.sqrt();
                    Box::new(move |v: f32| (level(v).sqrt() * slope).clamp(0.0, 1.0))
                }
                DisplayMode::ArcSinh => {
                    let slope = 1.0 / (delta * 0.001).asinh();
                    Box::new(move |v: f32| ((level(v) / 1000.0).asinh() * slope).clamp(0.0, 1.0))
                }
                _ => {
                    let slope = 1.0 / delta;
                    Box::new(move |v: f32| (level(v) * slope).clamp(0.0, 1.0))
                }
            };
            vec![f]
        }
    };
    let tf = |c: usize| &transfer[c.min(transfer.len() - 1)];
    let planes: Vec<&[f32]> = img.planes().collect();
    let n = w * h;
    let colour_out = opt.false_color || nc == 3;
    let out_c = if colour_out { 3 } else { 1 };
    let mut out = vec![0.0f32; n * out_c];
    let view = match opt.channel_view {
        ChannelView::G => 1,
        ChannelView::B => 2,
        _ => 0,
    };
    // Every output pixel from the samples of its input pixel, on every core.
    let pixel = |i: usize| -> [f32; 3] {
        let mut v = [0.0f32; 3];
        for (c, vc) in v.iter_mut().enumerate().take(nc.min(3)) {
            *vc = tf(c)(planes[c][i]);
            if opt.inverted {
                *vc = 1.0 - *vc;
            }
        }
        if opt.false_color {
            // The table path takes the hue from the 8-bit levels, as on screen (the false colour
            // scale turns a level of difference into several levels of colour); the full
            // precision path from the values themselves.
            let q = |x: f32| if hd { x } else { f32::from(round_byte(x * 255.0)) / 255.0 };
            let hue = (1.0 - false_color_intensity(nc, q(v[0]), q(v[1]), q(v[2]))) * 300.0;
            return hsv_to_rgb_f(hue, 1.0, 1.0);
        }
        if nc == 3 && opt.channel_view != ChannelView::Rgb {
            return [v[view]; 3];
        }
        if nc != 3 {
            return [v[0]; 3];
        }
        v
    };
    let values: Vec<[f32; 3]> = (0..n).into_par_iter().map(pixel).collect();
    for (i, v) in values.iter().enumerate() {
        out[i] = v[0];
        if out_c == 3 {
            out[n + i] = v[1];
            out[2 * n + i] = v[2];
        }
    }
    let mut burnt = Image::from_planar(w, h, out_c, out).unwrap_or_else(|_| img.clone());
    burnt.meta = img.meta.clone();
    // The display cutoffs of the linear data no longer describe the burnt pixels.
    for key in ["MIPS-HI", "MIPS-LO", "MIPS-FHI", "MIPS-FLO"] {
        burnt.meta.remove(key);
    }
    burnt
}

/// `hsvToRgb` in float (the burn keeps the colours the view truncates to bytes).
fn hsv_to_rgb_f(h: f32, s: f32, v: f32) -> [f32; 3] {
    if s <= 0.0 {
        return [v; 3];
    }
    let mut hh = h;
    if hh >= 360.0 {
        hh = 0.0;
    }
    hh /= 60.0;
    let i = hh as i32;
    let ff = hh - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * ff);
    let t = v * (1.0 - s * (1.0 - ff));
    match i {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn ramp(w: usize, h: usize, c: usize) -> Image {
        let n = w * h;
        let data: Vec<f32> = (0..n * c).map(|i| ((i % n) as f32 / n as f32) * 0.5 + 0.01 * (i / n) as f32).collect();
        Image::from_planar(w, h, c, data).unwrap()
    }

    #[test]
    fn linear_rounds_between_the_cutoffs() {
        let img = Image::from_planar(3, 1, 1, vec![0.0, 0.5, 1.0]).unwrap();
        let d = render(&img, &DisplayOptions { mode: DisplayMode::Linear, ..Default::default() });
        // level 32768 of 65535 (min 0, max 1): 127.5 + 0.5 rounds up
        assert_eq!(&d.rgba[..4], &[0, 0, 0, 255]);
        assert_eq!(&d.rgba[4..8], &[128, 128, 128, 255]);
        assert_eq!(&d.rgba[8..12], &[255, 255, 255, 255]);
    }

    #[test]
    fn auto_stretch_puts_the_median_on_the_target() {
        let data: Vec<f32> = (0..4096).map(|i| 0.05 + 0.002 * ((i % 13) as f32 / 6.0 - 1.0)).collect();
        let img = Image::from_planar(64, 64, 1, data).unwrap();
        let d = render(&img, &DisplayOptions::default());
        let mut grey: Vec<u8> = d.rgba.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
        grey.sort_unstable();
        assert!((i32::from(grey[grey.len() / 2]) - 64).abs() <= 2, "{}", grey[grey.len() / 2]);
    }

    #[test]
    fn histogram_view_ignores_zeros_but_counts_them() {
        let img = Image::from_planar(4, 1, 1, vec![0.0, 0.0, 0.5, 1.0]).unwrap();
        let d = render(&img, &DisplayOptions { mode: DisplayMode::Histogram, ..Default::default() });
        assert_eq!(d.rgba[0], 0);
        assert_eq!(d.rgba[8], 64);
        assert_eq!(d.rgba[12], 128);
    }

    #[test]
    fn nan_and_out_of_range_are_safe() {
        let img = Image::from_planar(3, 1, 1, vec![f32::NAN, -1.0, 7.0]).unwrap();
        for (mode, _) in DisplayMode::ALL {
            for fc in [false, true] {
                let d = render(&img, &DisplayOptions { mode, false_color: fc, ..Default::default() });
                assert_eq!(d.rgba.len(), 12);
            }
        }
    }

    #[test]
    fn a_part_has_the_levels_of_the_whole_view() {
        let (w, h) = (90, 60);
        let data = (0..w * h * 3).map(|i| (i * 7919 % 1009) as f32 / 1009.0).collect();
        let img = Image::from_planar(w, h, 3, data).unwrap();
        for hd in [true, false] {
            let opt = DisplayOptions { hd, ..DisplayOptions::default() };
            let whole = render(&img, &opt);
            let part = Viewer::new(&img, &opt, None).draw(&img, [20, 10, 40, 30], 2);
            assert_eq!((part.width, part.height), (20, 15));
            for y in 0..15 {
                for x in 0..20 {
                    let (a, b) = ((y * 20 + x) * 4, ((10 + y * 2) * w + 20 + x * 2) * 4);
                    assert_eq!(part.rgba[a..a + 4], whole.rgba[b..b + 4]);
                }
            }
        }
    }

    #[test]
    fn downsampling_uses_integer_step() {
        let img = ramp(100, 50, 3);
        let d = render(&img, &DisplayOptions { max_width: 30, max_height: 30, ..Default::default() });
        assert_eq!((d.step, d.width, d.height), (3, 33, 16));
    }

    #[test]
    fn channel_view_replicates_channel() {
        let img = ramp(8, 8, 3);
        let d = render(&img, &DisplayOptions { mode: DisplayMode::Linear, channel_view: ChannelView::G, ..Default::default() });
        assert!(d.rgba.as_chunks::<4>().0.iter().all(|p| p[0] == p[1] && p[1] == p[2]));
    }

    #[test]
    fn invert_flips_linear() {
        let img = Image::from_planar(1, 1, 1, vec![0.0]).unwrap();
        let d = render(&img, &DisplayOptions { mode: DisplayMode::Linear, inverted: true, ..Default::default() });
        assert_eq!(&d.rgba[..3], &[255, 255, 255]);
    }

    #[test]
    fn the_burn_looks_like_the_view_in_every_mode() {
        for c in [1usize, 3] {
            let img = ramp(40, 30, c);
            for (mode, _) in DisplayMode::ALL {
                for (inverted, false_color, linked, target) in
                    [(false, false, true, 0.25), (true, false, false, 0.12), (false, true, true, 0.3)]
                {
                    // The table path is the reference's burn of the view.
                    let opt =
                        DisplayOptions { mode, inverted, false_color, linked, target_median: target, hd: false, ..Default::default() };
                    let view = render(&img, &opt);
                    let burnt = burn(&img, &opt);
                    let n = 40 * 30;
                    for i in 0..n {
                        for k in 0..3 {
                            let plane = if burnt.channels() == 3 { k } else { 0 };
                            let b = (burnt.data()[plane * n + i] * 255.0).round() as i32;
                            let v = i32::from(view.rgba[i * 4 + k]);
                            assert!((b - v).abs() <= 1, "{mode:?} c{c} inv {inverted} fc {false_color}: pixel {i} channel {k}: {b} vs {v}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_full_precision_burn_has_no_table_steps() {
        // A faint ramp: the 16-bit levels share a value between neighbours, the full precision
        // burn tells them apart in every mode, inverted and in false colour too, and stays on
        // the picture of the view.
        let w = 4096;
        let data: Vec<f32> = (0..w).map(|i| 1e-4 + i as f32 * 2e-6).collect();
        let img = Image::from_planar(w, 1, 1, data).unwrap();
        let distinct = |b: &Image| {
            let mut v: Vec<u32> = b.data()[..w].iter().map(|x| x.to_bits()).collect();
            v.dedup();
            v.len()
        };
        for (mode, _) in DisplayMode::ALL {
            for (inverted, false_color) in [(false, false), (true, false), (false, true)] {
                let opt = DisplayOptions { mode, inverted, false_color, ..Default::default() };
                let full = burn(&img, &opt);
                let table = burn(&img, &DisplayOptions { hd: false, ..opt });
                assert!(
                    distinct(&full) > distinct(&table),
                    "{mode:?} inv {inverted} fc {false_color}: {} values at full precision, {} through the table",
                    distinct(&full),
                    distinct(&table)
                );
                if !false_color {
                    let view = render(&img, &DisplayOptions { hd: false, ..opt });
                    for i in 0..w {
                        let b = (full.data()[i] * 255.0).round() as i32;
                        // One level of rounding; the log curve, steep at its knee, moves by up
                        // to the gap between two 16-bit levels there.
                        let tol = if mode == DisplayMode::Log { 3 } else { 1 };
                        let v = i32::from(view.rgba[i * 4]);
                        assert!((b - v).abs() <= tol, "{mode:?} inv {inverted}: pixel {i}: {b} vs {v}");
                    }
                }
            }
        }
    }

    #[test]
    fn false_color_extremes() {
        // intensity 1 -> hue 0 (red); intensity 0 -> hue 300 (magenta)
        let img = Image::from_planar(2, 1, 1, vec![1.0, 0.0]).unwrap();
        let d = render(&img, &DisplayOptions { mode: DisplayMode::Linear, false_color: true, ..Default::default() });
        assert_eq!(&d.rgba[..3], &[255, 0, 0]);
        assert_eq!(&d.rgba[4..7], &[255, 0, 255]);
    }

    #[test]
    fn the_24_bit_autostretch_keeps_the_gradients_the_table_bands() {
        // A faint ramp: through the 16-bit table many neighbours share a level that the direct
        // curve tells apart.
        let w = 4096;
        let data: Vec<f32> = (0..w).map(|i| 0.01 + i as f32 * 1e-7).collect();
        let img = Image::from_planar(w, 1, 1, data).unwrap();
        let levels = |hd: bool| {
            let d = render(&img, &DisplayOptions { hd, ..Default::default() });
            let mut v: Vec<u8> = d.rgba.as_chunks::<4>().0.iter().map(|p| p[0]).collect();
            v.dedup();
            v.len()
        };
        assert!(levels(true) > levels(false), "{} levels direct, {} through the table", levels(true), levels(false));
        // The other modes ignore the switch.
        let a = render(&img, &DisplayOptions { mode: DisplayMode::Linear, hd: true, ..Default::default() });
        let b = render(&img, &DisplayOptions { mode: DisplayMode::Linear, hd: false, ..Default::default() });
        assert_eq!(a.rgba, b.rgba);
    }

    /// Two images of different brightness drawn with the curves of the first one: the brighter one
    /// looks brighter, and the burn gives what the view shows.
    #[test]
    fn a_locked_stretch_keeps_the_difference_between_two_images() {
        let frame = |level: f32| {
            let data: Vec<f32> = (0..64 * 64).map(|i| level + (i % 13) as f32 * 0.0005).collect();
            Image::from_planar(64, 64, 1, data).unwrap()
        };
        let (a, b) = (frame(0.02), frame(0.03));
        let own = DisplayOptions::default();
        let locked = DisplayOptions { lock: Some(lock_of(&a, &own)), ..own };
        let mean = |img: &Image, o: &DisplayOptions| render(img, o).rgba.iter().step_by(4).map(|v| f64::from(*v)).sum::<f64>() / 4096.0;
        assert_eq!(render(&a, &own), render(&a, &locked));
        assert!((mean(&b, &own) - mean(&a, &own)).abs() < 2.0, "each with its own stretch they look the same");
        assert!(mean(&b, &locked) > mean(&a, &locked) + 20.0);
        let table = DisplayOptions { hd: false, ..locked };
        assert!((mean(&b, &table) - mean(&b, &locked)).abs() < 1.0);
        let shown = burn(&b, &locked).data().iter().map(|v| f64::from(*v) * 255.0).sum::<f64>() / 4096.0;
        assert!((shown - mean(&b, &locked)).abs() < 1.0);
    }
}
