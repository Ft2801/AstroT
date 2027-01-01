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
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
// -----------------------------------------------------------------------------

use astrot_core::{CardValue, Error, Image, Metadata, Result, SampleFormat};
use astrot_stats::robust;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::seqproc::{self, SeqJob};
use super::{de, ser};
use crate::registry::{CommandSpec, Origin};
use crate::{Engine, Outcome};

// ------------------------------------------------------------------------- Bayer pattern

/// The four 2x2 Bayer patterns, named by their cells in memory order (row 0 then row 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bayer {
    // The windows name the patterns in capitals.
    #[serde(alias = "RGGB")]
    Rggb,
    #[serde(alias = "BGGR")]
    Bggr,
    #[serde(alias = "GBRG")]
    Gbrg,
    #[serde(alias = "GRBG")]
    Grbg,
}

impl Bayer {
    /// the engine `get_cfa_pattern_index_from_string` restricted to Bayer patterns
    /// (case-insensitive).
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "RGGB" => Some(Self::Rggb),
            "BGGR" => Some(Self::Bggr),
            "GBRG" => Some(Self::Gbrg),
            "GRBG" => Some(Self::Grbg),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Rggb => "RGGB",
            Self::Bggr => "BGGR",
            Self::Gbrg => "GBRG",
            Self::Grbg => "GRBG",
        }
    }

    /// the engine `get_compiled_pattern` for a 2x2 matrix: the filter of each cell in memory order
    /// (row 0 then row 1), 0 red, 1 green, 2 blue.
    pub fn compiled(self) -> [u8; 4] {
        [self.cell(0, 0), self.cell(0, 1), self.cell(1, 0), self.cell(1, 1)]
    }

    /// Filter of a cell in memory order: 0 red, 1 green, 2 blue (the engine compiled pattern).
    fn cell(self, row: usize, col: usize) -> u8 {
        match self.name().as_bytes()[((row & 1) << 1) | (col & 1)] {
            b'R' => 0,
            b'G' => 1,
            _ => 2,
        }
    }

    /// `adjust_Bayer_pattern_orientation` with `flip`: rows swapped, accounting for an odd
    /// number of rows.
    fn flipped(self, ry: usize) -> Self {
        let b = self.name().as_bytes();
        let off = ry % 2;
        let mut out = [0u8; 4];
        crate::parx::chunks_mut_enum(&mut (out)[..], 2, |i, row_out| {
            if i >= 2 {
                return;
            }
            let y = (1 + off - i) % 2;
            for j in 0..2 {
                row_out[j] = b[y * 2 + j];
            }
        });
        std::str::from_utf8(&out).ok().and_then(Self::parse).unwrap_or(self)
    }

    /// `adjust_Bayer_pattern_offset`.
    fn offset(self, xoff: i64, yoff: i64) -> Self {
        let mut p = self;
        if xoff % 2 != 0 {
            p = match p {
                Self::Rggb => Self::Grbg,
                Self::Bggr => Self::Gbrg,
                Self::Gbrg => Self::Bggr,
                Self::Grbg => Self::Rggb,
            };
        }
        if yoff % 2 != 0 {
            p = match p {
                Self::Rggb => Self::Gbrg,
                Self::Bggr => Self::Grbg,
                Self::Gbrg => Self::Rggb,
                Self::Grbg => Self::Bggr,
            };
        }
        p
    }
}

/// the engine `get_validated_cfa_pattern(fit, FALSE, FALSE)` with the default preferences (pattern
/// from the header, row order from `ROWORDER` with top-down as fallback, offsets from
/// `XBAYROFF`/`YBAYROFF`). `None` when the image has no Bayer pattern (X-Trans included).
pub fn validated_bayer(img: &Image) -> Option<Bayer> {
    bayer_of_header(&img.meta, img.height())
}

/// [`validated_bayer`] from the header of a frame `height` rows high.
pub(super) fn bayer_of_header(meta: &astrot_core::Metadata, height: usize) -> Option<Bayer> {
    let mut p = Bayer::parse(meta.get_str("BAYERPAT")?.trim_end())?;
    if meta.get_str("ROWORDER").map(str::trim_end) == Some("BOTTOM-UP") {
        p = p.flipped(height);
    }
    Some(p.offset(meta.get_i64("XBAYROFF").unwrap_or(0), meta.get_i64("YBAYROFF").unwrap_or(0)))
}

/// The Bayer pattern of a mosaic whose pixels were moved (a flip, a quarter turn, a crop):
/// `before` is the pattern the frame had and `height` its rows, `from` gives the old place of a new
/// pixel, both in the rows as stored. The header keeps the order of its rows, so the pattern is
/// written the way it is read back.
pub(super) fn move_bayer(img: &mut Image, before: Option<Bayer>, height: usize, from: impl Fn(usize, usize) -> (usize, usize)) {
    let Some(p) = before else { return };
    let mut name = String::new();
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        // the pattern counts the rows from the bottom of the picture
        let stored = |row: usize, rows: usize| if img.meta.display_top_down { rows + 1 - row % 2 } else { row } % 2;
        let (sx, sy) = from(x, stored(y, img.height()));
        let sy = stored(sy, height);
        name.push(['R', 'G', 'B'][usize::from(p.cell(sy, sx))]);
    }
    let Some(mut q) = Bayer::parse(&name) else { return };
    if img.meta.get_str("ROWORDER").map(str::trim_end) == Some("BOTTOM-UP") {
        q = q.flipped(img.height());
    }
    img.meta.set("BAYERPAT", CardValue::Str(q.name().into()), "Bayer color pattern");
    for key in ["XBAYROFF", "YBAYROFF"] {
        if img.meta.card(key).is_some() {
            img.meta.set(key, CardValue::Int(0), "");
        }
    }
}

// ------------------------------------------------------------------------- samples

/// One plane as the engine holds it.
#[derive(Debug, Clone, PartialEq)]
pub enum Samples {
    Words(Vec<u16>),
    Floats(Vec<f32>),
}

/// Rows of plane `c` in the engine's memory order.
fn plan_rows(img: &Image, c: usize) -> Vec<f32> {
    let (w, h) = (img.width(), img.height());
    let d = &img.data()[c * w * h..(c + 1) * w * h];
    if !img.meta.display_top_down || w == 0 {
        return d.to_vec();
    }
    let mut rows = vec![0.0f32; w * h];
    crate::parx::chunks_exact_mut_enum(&mut rows, w, |y, row| row.copy_from_slice(&d[(h - 1 - y) * w..][..w]));
    rows
}

/// The samples of plane `c` as the engine holds them: WORDs for 8 and 16-bit data that is still
/// integer, floats otherwise; rows in the engine's memory order.
pub fn plan_plane(img: &Image, c: usize) -> Samples {
    let rows = plan_rows(img, c.min(img.channels().saturating_sub(1)));
    if img.meta.plan_float {
        return Samples::Floats(rows);
    }
    match img.meta.source_format {
        Some(SampleFormat::U8) => {
            Samples::Words(crate::parx::map_collect(&rows[..], |&v| (f64::from(v) * 255.0).round().clamp(0.0, 255.0) as u16))
        }
        Some(SampleFormat::U16 | SampleFormat::I16) => Samples::Words(crate::parx::map_collect(&rows[..], |&v| robust::word_of(v))),
        _ => Samples::Floats(rows),
    }
}

/// Store the engine samples (rows in the engine's memory order) back into plane `c`: WORDs are scaled
/// by the image's integer range (255 for 8-bit sources, 65535 otherwise), rows are put back
/// in AstroT's order. The inverse of [`plane`].
pub fn set_plan_plane(img: &mut Image, c: usize, s: &Samples) {
    let (w, h) = (img.width(), img.height());
    let top_down = img.meta.display_top_down;
    let scale = if matches!(img.meta.source_format, Some(SampleFormat::U8)) && !img.meta.plan_float { 255.0f32 } else { 65535.0f32 };
    let Some(plane) = img.plane_mut(c) else { return };
    if plane.len() != w * h || w == 0 {
        return;
    }
    let len = match s {
        Samples::Words(v) => v.len(),
        Samples::Floats(v) => v.len(),
    };
    if len != w * h {
        return;
    }
    crate::parx::chunks_exact_mut_enum(plane, w, |y, row| {
        let from = if top_down { h - 1 - y } else { y } * w;
        match s {
            Samples::Words(v) => row.iter_mut().zip(&v[from..from + w]).for_each(|(d, &x)| *d = f32::from(x) / scale),
            Samples::Floats(v) => row.copy_from_slice(&v[from..from + w]),
        }
    });
}

/// The samples of a mono image as the engine holds them (plane 0, see [`plane`]).
pub fn plan_samples(img: &Image) -> Samples {
    plan_plane(img, 0)
}

/// the engine's `BITPIX` class of the image in memory (`fit->bitpix`), for statistics.
pub fn plan_depth(img: &Image) -> astrot_stats::imstats::Depth {
    use astrot_stats::imstats::Depth;
    if img.meta.plan_float {
        return Depth::Float;
    }
    match img.meta.source_format {
        Some(SampleFormat::U8) => Depth::Byte,
        Some(SampleFormat::U16 | SampleFormat::I16) => Depth::Ushort,
        _ => Depth::Float,
    }
}

/// An image from the engine samples (rows in memory order, which is also AstroT's FITS order).
fn image_from(w: usize, h: usize, s: Samples, mut meta: Metadata) -> Result<Image> {
    meta.display_top_down = false;
    meta.plan_float = false;
    let data = match s {
        Samples::Words(v) => {
            meta.source_format = Some(SampleFormat::U16);
            crate::parx::map_collect(&v[..], |&x| f32::from(x) / 65535.0)
        }
        Samples::Floats(v) => {
            meta.source_format = Some(SampleFormat::F32);
            v
        }
    };
    let mut img = Image::from_planar(w, h, 1, data)?;
    img.meta = meta;
    Ok(img)
}

// ------------------------------------------------------------------------- metadata

/// WCS keywords removed by `free_wcs` (they would describe the parent's geometry).
fn is_wcs_key(k: &str) -> bool {
    const KEYS: &[&str] = &[
        "WCSAXES", "CTYPE1", "CTYPE2", "CUNIT1", "CUNIT2", "CRPIX1", "CRPIX2", "CRVAL1", "CRVAL2", "CDELT1", "CDELT2", "CROTA1", "CROTA2",
        "CD1_1", "CD1_2", "CD2_1", "CD2_2", "PC1_1", "PC1_2", "PC2_1", "PC2_2", "LONPOLE", "LATPOLE", "RADESYS", "EQUINOX", "A_ORDER",
        "B_ORDER", "AP_ORDER", "BP_ORDER", "PLTSOLVD",
    ];
    if KEYS.contains(&k) {
        return true;
    }
    let sip = ["A_", "B_", "AP_", "BP_", "PV1_", "PV2_"];
    sip.iter().any(|p| k.strip_prefix(p).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())))
}

/// the engine `free_wcs`: the WCS keywords are dropped.
pub(super) fn free_wcs_cards(m: &mut Metadata) {
    m.cards.retain(|c| !is_wcs_key(&c.key));
}

/// `update_filter_information(fit, filter, TRUE)`.
fn update_filter(m: &mut Metadata, filter: &str) {
    let cur = m.get_str("FILTER").map(str::trim).unwrap_or("").to_string();
    let mut name = if cur != filter && !cur.is_empty() { format!("{cur}_{filter}") } else { filter.to_string() };
    name.truncate(70);
    m.set("FILTER", CardValue::Str(name), "Active filter name");
}

/// `update_sampling_information`: Bayer keywords cleared, pixel size times `factor`.
fn update_sampling(m: &mut Metadata, factor: f64) {
    for k in ["BAYERPAT", "XBAYROFF", "YBAYROFF"] {
        m.remove(k);
    }
    for k in ["XPIXSZ", "YPIXSZ", "PIXSIZE1", "PIXSIZE2"] {
        if let Some(v) = m.get_f64(k) {
            let comment = m.card(k).map(|c| c.comment.clone()).unwrap_or_default();
            m.set(k, CardValue::Real(v * factor), &comment);
        }
    }
}

/// Where the pixels of a derived image lie on its parent: the place of the first one (from zero,
/// in the memory order of the engine) and the step from one to the next.
#[derive(Clone, Copy)]
struct Grid {
    first: [f64; 2],
    step: f64,
}

/// Metadata of an image derived from a CFA frame of `rows` rows: `copy_fits_metadata` (no
/// HISTORY), sampling, filter, one HISTORY line; the plate solution follows the pixels.
fn child_meta(src: &Metadata, rows: usize, factor: f64, filter: Option<&str>, history: &str, grid: Grid) -> Metadata {
    let mut m = src.clone();
    m.cards.retain(|c| c.key != "HISTORY");
    if src.display_top_down {
        // the samples are taken with the rows turned over
        astrot_core::wcs::remap_pixels(&mut m, [1.0, 0.0, 0.0, -1.0], [0.0, rows as f64 + 1.0]);
    }
    let s = 1.0 / grid.step;
    astrot_core::wcs::remap_pixels(&mut m, [s, 0.0, 0.0, s], grid.first.map(|f| 1.0 - (1.0 + f) * s));
    m.history = if history.is_empty() { Vec::new() } else { vec![history.to_string()] };
    update_sampling(&mut m, factor);
    if let Some(f) = filter {
        update_filter(&mut m, f);
    }
    m
}

// ------------------------------------------------------------------------- kernels

fn require_mono(img: &Image) -> Result<()> {
    if img.channels() != 1 {
        return Err(Error::param("image", "This command can only be used on CFA (monochrome) images"));
    }
    Ok(())
}

/// the engine refuses Bayer strings longer than 4 characters (X-Trans) in the extraction kernels.
fn require_bayer_string(img: &Image, what: &str) -> Result<()> {
    if img.meta.get_str("BAYERPAT").is_some_and(|b| b.trim_end().len() > 4) {
        return Err(Error::param("image", format!("{what} does not work on non-Bayer filter camera images!")));
    }
    Ok(())
}

/// The four Bayer sub-images in the engine's read order: c0 = (col, row), c1 = (col + 1, row),
/// c2 = (col, row + 1), c3 = (col + 1, row + 1); odd last row and column dropped.
pub fn split_cfa(img: &Image) -> Result<[Image; 4]> {
    require_mono(img)?;
    require_bayer_string(img, "Split CFA")?;
    let (w, h) = (img.width(), img.height());
    let (w2, h2) = (w / 2, h / 2);
    fn quad<T: Copy + Send + Sync + Default>(d: &[T], w: usize, h: usize) -> [Vec<T>; 4] {
        let (w2, h2) = (w / 2, h / 2);
        let n2 = w2 * h2;
        if w2 == 0 || h2 == 0 {
            return std::array::from_fn(|_| Vec::new());
        }
        let p0 = crate::parx::collect_range(n2, |i| {
            let (r, c) = ((i / w2) * 2, (i % w2) * 2);
            d[c + r * w]
        });
        let p1 = crate::parx::collect_range(n2, |i| {
            let (r, c) = ((i / w2) * 2, (i % w2) * 2);
            d[1 + c + r * w]
        });
        let p2 = crate::parx::collect_range(n2, |i| {
            let (r, c) = ((i / w2) * 2, (i % w2) * 2);
            d[c + (1 + r) * w]
        });
        let p3 = crate::parx::collect_range(n2, |i| {
            let (r, c) = ((i / w2) * 2, (i % w2) * 2);
            d[1 + c + (1 + r) * w]
        });
        [p0, p1, p2, p3]
    }
    let planes: Vec<Samples> = match plan_samples(img) {
        Samples::Words(d) => quad(&d, w, h).into_iter().map(Samples::Words).collect(),
        Samples::Floats(d) => quad(&d, w, h).into_iter().map(Samples::Floats).collect(),
    };
    let mut out = Vec::with_capacity(4);
    for (k, p) in planes.into_iter().enumerate() {
        let meta = child_meta(
            &img.meta,
            h,
            2.0,
            Some(&format!("CFA{k}")),
            &format!("CFA{k} Bayer channel\n"),
            Grid { first: [(k % 2) as f64, (k / 2) as f64], step: 2.0 },
        );
        out.push(image_from(w2, h2, p, meta)?);
    }
    out.try_into().map_err(|_| Error::param("split_cfa", "internal: four planes expected"))
}

/// the engine `extractGreen_ushort` / `extractGreen_float`: the mean of the two green samples of
/// every cell (integer division for WORDs).
pub fn extract_green(img: &Image, p: Bayer) -> Result<Image> {
    require_mono(img)?;
    require_bayer_string(img, "Extract_Green")?;
    let (w, h) = (img.width(), img.height());
    let (w2, h2) = (w / 2, h / 2);
    let n2 = w2 * h2;
    let diag_pair = matches!(p, Bayer::Grbg | Bayer::Gbrg);
    let pair = |i: usize| {
        let (row, col) = ((i / w2) * 2, (i % w2) * 2);
        if diag_pair { (col + row * w, 1 + col + (1 + row) * w) } else { (1 + col + row * w, col + (1 + row) * w) }
    };
    let s = match plan_samples(img) {
        Samples::Words(d) => Samples::Words(crate::parx::collect_range(n2, |i| {
            let (a, b) = pair(i);
            ((u32::from(d[a]) + u32::from(d[b])) / 2) as u16
        })),
        Samples::Floats(d) => Samples::Floats(crate::parx::collect_range(n2, |i| {
            let (a, b) = pair(i);
            (d[a] + d[b]) * 0.5
        })),
    };
    let meta = child_meta(&img.meta, h, 2.0, Some("G"), "Extraction: extract Green channel\n", Grid { first: [0.5; 2], step: 2.0 });
    image_from(w2, h2, s, meta)
}

/// Offset of the red (Ha) sample in a cell.
fn red_offset(p: Bayer, rx: usize) -> usize {
    match p {
        Bayer::Rggb => 0,
        Bayer::Bggr => rx + 1,
        Bayer::Grbg => 1,
        Bayer::Gbrg => rx,
    }
}

/// The place of the red samples, `doubled` when they are resized to the size of the mosaic (the
/// edges of the frame stay on the edges).
fn red_grid(p: Bayer, doubled: bool) -> Grid {
    let off = red_offset(p, 2);
    let first = [(off % 2) as f64, (off / 2) as f64];
    if doubled { Grid { first: first.map(|f| f - 0.5), step: 1.0 } } else { Grid { first, step: 2.0 } }
}

/// `verbose_resize_gaussian(fit, nw, nh, OPENCV_LANCZOS4, TRUE)` on a derived image, in the
/// type the engine holds it (16-bit kernels for WORD data).
fn lanczos_resize(img: &Image, nw: usize, nh: usize) -> Result<Image> {
    let mut out = if img.meta.source_format == Some(SampleFormat::U16) {
        astrot_ops::resample_u16(img, nw, nh, astrot_ops::Interpolation::Lanczos4, true)?
    } else {
        astrot_ops::resample(img, nw, nh, astrot_ops::Interpolation::Lanczos4, true)?
    };
    out.meta = img.meta.clone();
    Ok(out)
}

/// the engine `extractHa_ushort` / `extractHa_float`: the red sample of every cell, optionally
/// upscaled x2 with Lanczos4 (`-upscale`, sampling factor 1 instead of 2).
pub fn extract_ha(img: &Image, p: Bayer, upscale: bool) -> Result<Image> {
    require_mono(img)?;
    require_bayer_string(img, "Extract_Ha")?;
    let (w, h) = (img.width(), img.height());
    let (w2, h2) = (w / 2, h / 2);
    let n2 = w2 * h2;
    let off = red_offset(p, w);
    let at = |i: usize| {
        let (row, col) = ((i / w2) * 2, (i % w2) * 2);
        col + row * w + off
    };
    let s = match plan_samples(img) {
        Samples::Words(d) => Samples::Words(crate::parx::collect_range(n2, |i| d[at(i)])),
        Samples::Floats(d) => Samples::Floats(crate::parx::collect_range(n2, |i| d[at(i)])),
    };
    let meta = child_meta(&img.meta, h, if upscale { 1.0 } else { 2.0 }, Some("Ha"), "Ha channel", red_grid(p, upscale));
    let ha = image_from(w2, h2, s, meta)?;
    if upscale { lanczos_resize(&ha, w2 * 2, h2 * 2) } else { Ok(ha) }
}

/// Median and MAD of the pixels of one CFA filter (the engine `statistics()` with layer `-f-1`
/// and `STATS_LITENORM`: `extract_CFA_buffer_*` in memory order, zeros excluded).
fn cfa_median_mad(s: &Samples, w: usize, h: usize, p: Bayer, filter: u8) -> Option<(f64, f64)> {
    let pick = |y: usize, x: usize| p.cell(y, x) == filter;
    match s {
        Samples::Words(d) => {
            let mut good = crate::parx::gather_rows(h, w, |y, out| {
                let row = d[y * w..y * w + w].iter().enumerate();
                out.extend(row.filter(|&(x, &v)| v != 0 && pick(y, x)).map(|(_, &v)| v));
            });
            if good.is_empty() {
                return None;
            }
            let median = robust::histogram_median_u16(&mut good);
            let mad = f64::from(robust::mad_u16(&good, median));
            Some((median, mad))
        }
        Samples::Floats(d) => {
            let buf = crate::parx::gather_rows(h, w, |y, out| {
                out.extend(d[y * w..y * w + w].iter().enumerate().filter(|&(x, _)| pick(y, x)).map(|(_, &v)| v));
            });
            let n = buf.len();
            let st = astrot_seq::frames::stats_float(&buf, n, 1, 1.0, None, astrot_seq::StatsLevel::LiteNorm)?;
            Some((st.median, st.mad))
        }
    }
}

/// `SQRTF_2` in `extraction.c` (`1.41421356f`, bits 0x3FB504F3; the shorter decimal
/// `1.4142136` would round to the next float).
const SQRTF_2: f32 = f32::from_bits(0x3FB5_04F3);

/// the engine's weighted interpolation of the OIII value at a red site (`extractHaOIII_*`): the
/// orthogonal (green) neighbours weigh `SQRTF_2`, the diagonal (blue) ones 1, in the engine's
/// accumulation order.
fn interp_at(o: &[f32], ha: usize, rx: usize, ry: usize) -> f32 {
    let mut interp = 0.0f32;
    let mut weight = 0.0f32;
    let first_y = ha / rx == 0;
    let last_y = ha / rx == ry - 1;
    let first_x = ha.is_multiple_of(rx);
    let last_x = ha % rx == rx - 1;
    let one_plus = 1.0f32 + SQRTF_2;
    if !first_y {
        interp += o[ha - rx] * SQRTF_2;
        weight += SQRTF_2;
        if !first_x {
            interp += o[ha - 1] * SQRTF_2;
            interp += o[(ha - rx) - 1];
            weight += one_plus;
        }
        if !last_x {
            interp += o[(ha - rx) + 1];
            interp += o[ha + 1] * SQRTF_2;
            weight += one_plus;
        }
    } else {
        if !first_x {
            interp += o[ha - 1] * SQRTF_2;
            weight += SQRTF_2;
        }
        if !last_x {
            interp += o[ha + 1] * SQRTF_2;
            weight += SQRTF_2;
        }
    }
    if !last_y {
        interp += o[ha + rx] * SQRTF_2;
        weight += SQRTF_2;
        if !first_x {
            interp += o[(ha + rx) - 1];
            weight += 1.0;
        }
        if !last_x {
            interp += o[ha + rx + 1];
            weight += 1.0;
        }
    }
    interp / weight
}

/// the engine `crop(in, {0, 0, rx & ~1, ry & ~1})` as done by `extractHaOIII_*` on odd sizes: the
/// last column and the first memory row go (the engine's crop counts y from the bottom).
fn crop_even(img: &Image) -> Result<Option<Image>> {
    let (w, h) = (img.width(), img.height());
    if w % 2 == 0 && h % 2 == 0 {
        return Ok(None);
    }
    let (nw, nh) = (w & !1, h & !1);
    // Rows to keep in AstroT's order: the engine drops its memory row 0, which is AstroT's last
    // row for images read from top-down rasters.
    let first = if h % 2 == 1 && !img.meta.display_top_down { 1 } else { 0 };
    let npix = nw * nh;
    let mut data = vec![0.0f32; npix * img.channels()];
    if nw > 0 && nh > 0 {
        for (c, plane) in img.planes().enumerate() {
            crate::parx::chunks_mut_enum(&mut data[c * npix..(c + 1) * npix], nw, |r, dst| {
                let sr = first + r;
                dst.copy_from_slice(&plane[sr * w..sr * w + nw]);
            });
        }
    }
    let mut out = img.with_data(nw, nh, img.channels(), data)?;
    out.meta = img.meta.clone();
    astrot_core::wcs::remap_pixels(&mut out.meta, [1.0, 0.0, 0.0, 1.0], [0.0, -(first as f64)]);
    Ok(Some(out))
}

/// the engine `extractHaOIII_ushort` / `extractHaOIII_float`. Returns `(Ha, OIII, cropped input)`:
/// odd-sized inputs are cropped first and the engine keeps the cropped image as the loaded one.
/// `-resample=ha` upsamples Ha to the OIII size, `-resample=oiii` downsamples OIII to the Ha
/// size (Lanczos4 with clamping).
pub fn extract_ha_oiii(img: &Image, p: Bayer, resample: Resample) -> Result<(Image, Image, Option<Image>)> {
    require_mono(img)?;
    let cropped = crop_even(img)?;
    let src = cropped.as_ref().unwrap_or(img);
    require_bayer_string(src, "Extract_HaOIII")?;
    let (rx, ry) = (src.width(), src.height());
    if rx < 2 || ry < 2 {
        return Err(Error::param("image", "image too small for Ha-OIII extraction"));
    }
    let samples = plan_samples(src);
    let (med_g, mad_g) = cfa_median_mad(&samples, rx, ry, p, 1)
        .ok_or_else(|| Error::param("statistics", "Error calculating image statistics for Ha-OIII extraction."))?;
    let (med_b, mad_b) = cfa_median_mad(&samples, rx, ry, p, 2)
        .ok_or_else(|| Error::param("statistics", "Error calculating image statistics for Ha-OIII extraction."))?;
    let scaleb = (mad_g / mad_b) as f32;
    let offsetb = (f64::from(scaleb) * med_b - med_g) as f32;
    let ha_off = red_offset(p, rx);
    // Offsets (within a cell) of the two greens and of the blue sample, correct for every
    // pattern (see the module note on the engine's 16-bit GBRG indices).
    let (g1, g2, b) = match p {
        Bayer::Rggb => (1, rx, rx + 1),
        Bayer::Bggr => (1, rx, 0),
        Bayer::Grbg => (0, rx + 1, rx),
        Bayer::Gbrg => (0, rx + 1, 1),
    };
    let mut cells = Vec::with_capacity((rx / 2) * (ry / 2));
    let mut row = 0;
    while row + 1 < ry {
        let mut col = 0;
        while col + 1 < rx {
            cells.push(row * rx + col);
            col += 2;
        }
        row += 2;
    }
    let (ha_s, oiii_s) = match samples {
        Samples::Words(d) => {
            let ha: Vec<u16> = crate::parx::map_collect(&cells[..], |&c| d[c + ha_off]);
            let mut o = vec![0u16; rx * ry];
            for &c in &cells {
                o[c + g1] = d[c + g1];
                o[c + g2] = d[c + g2];
                o[c + b] = robust::roundf_to_word(scaleb * f32::from(d[c + b]) - offsetb);
            }
            let of: Vec<f32> = crate::parx::map_collect(&o[..], |&v| f32::from(v));
            for &c in &cells {
                let hi = c + ha_off;
                o[hi] = robust::roundf_to_word(interp_at(&of, hi, rx, ry));
            }
            (Samples::Words(ha), Samples::Words(o))
        }
        Samples::Floats(d) => {
            let ha: Vec<f32> = crate::parx::map_collect(&cells[..], |&c| d[c + ha_off]);
            let mut o = vec![0f32; rx * ry];
            for &c in &cells {
                o[c + g1] = d[c + g1];
                o[c + g2] = d[c + g2];
                o[c + b] = scaleb * d[c + b] - offsetb;
            }
            let snapshot = o.clone();
            for &c in &cells {
                let hi = c + ha_off;
                o[hi] = interp_at(&snapshot, hi, rx, ry);
            }
            (Samples::Floats(ha), Samples::Floats(o))
        }
    };
    let (fha, foiii) = match resample {
        Resample::Ha => (1.0, 1.0),
        Resample::Oiii => (2.0, 2.0),
        Resample::None => (2.0, 1.0),
    };
    let oiii_grid = if resample == Resample::Oiii { Grid { first: [0.5; 2], step: 2.0 } } else { Grid { first: [0.0; 2], step: 1.0 } };
    let mut ha = image_from(
        rx / 2,
        ry / 2,
        ha_s,
        child_meta(&src.meta, ry, fha, Some("Ha"), "Ha channel\n", red_grid(p, resample == Resample::Ha)),
    )?;
    let mut oiii = image_from(rx, ry, oiii_s, child_meta(&src.meta, ry, foiii, Some("OIII"), "OIII channel\n", oiii_grid))?;
    match resample {
        Resample::Ha => ha = lanczos_resize(&ha, rx, ry)?,
        Resample::Oiii => oiii = lanczos_resize(&oiii, rx / 2, ry / 2)?,
        Resample::None => {}
    }
    Ok((ha, oiii, cropped))
}

/// the engine `merge_cfa`: interleave four half-size planes into a Bayer mosaic, with the
/// solution of the first one.
pub fn merge_cfa(c: [&Image; 4], p: Bayer) -> Result<Image> {
    let (w, h) = (c[0].width(), c[0].height());
    let s: Vec<Samples> = crate::parx::tasks(&c[..], |i| plan_samples(i));
    let same_kind = s.iter().all(|x| matches!(x, Samples::Words(_))) || s.iter().all(|x| matches!(x, Samples::Floats(_)));
    let compat = c.iter().all(|i| i.width() == w && i.height() == h && i.channels() == 1) && same_kind;
    if !compat {
        return Err(Error::param(
            "merge_cfa",
            "Input files are incompatible (all must be mono with the same size and bit depth). Aborting...",
        ));
    }
    let (ow, oh) = (w * 2, h * 2);
    fn interleave<T: Copy + Default + Send + Sync>(p: [&[T]; 4], w: usize, h: usize) -> Vec<T> {
        let ow = w * 2;
        let mut out = vec![T::default(); ow * h * 2];
        if ow > 0 && h > 0 {
            crate::parx::chunks_mut_enum(&mut out, ow * 2, |y, pair_rows| {
                let (r0, r1) = pair_rows.split_at_mut(ow);
                let base = y * w;
                for x in 0..w {
                    let i = base + x;
                    let ox = x * 2;
                    r0[ox] = p[0][i];
                    r0[ox + 1] = p[1][i];
                    r1[ox] = p[2][i];
                    r1[ox + 1] = p[3][i];
                }
            });
        }
        out
    }
    let merged = match (&s[0], &s[1], &s[2], &s[3]) {
        (Samples::Words(a), Samples::Words(b), Samples::Words(cc), Samples::Words(d)) => Samples::Words(interleave([a, b, cc, d], w, h)),
        (Samples::Floats(a), Samples::Floats(b), Samples::Floats(cc), Samples::Floats(d)) => {
            Samples::Floats(interleave([a, b, cc, d], w, h))
        }
        _ => return Err(Error::param("merge_cfa", "Input files not all the same bit depth")),
    };
    // copy_fits_metadata(cfa0), update_sampling_information(0.5), Bayer pattern set.
    let mut meta = child_meta(&c[0].meta, h, 0.5, None, "", Grid { first: [0.0; 2], step: 0.5 });
    meta.set("BAYERPAT", CardValue::Str(p.name().into()), "Bayer color pattern");
    // `clear_Bayer_information` (in `update_sampling_information`) leaves the offsets at 0, which
    // the new pattern makes the engine write.
    meta.set("XBAYROFF", CardValue::Int(0), "X offset of Bayer array");
    meta.set("YBAYROFF", CardValue::Int(0), "Y offset of Bayer array");
    image_from(ow, oh, merged, meta)
}

// ------------------------------------------------------------------------- single-image commands

/// Base name of the loaded file without its extension (the engine `remove_ext_from_filename` of
/// `com.uniq->filename`, then `g_path_get_basename`).
fn loaded_stem(e: &Engine) -> String {
    e.image_path.as_deref().and_then(astrot_core::paths::image_stem).unwrap_or_else(|| "(null)".into())
}

/// the engine `save1fits16` / `save1fits32`: the type held in memory.
fn save_child(e: &Engine, name: &str, img: &Image) -> Result<String> {
    let path = e.resolve(name);
    astrot_fits::write_image(&path, img, seqproc::data_type_format(img))?;
    Ok(name.to_string())
}

fn pattern_or_err(img: &Image, what: &str) -> Result<Bayer> {
    validated_bayer(img).ok_or_else(|| Error::param("image", format!("This image does not have a Bayer CFA pattern, cannot {what}.")))
}

/// the engine ignores any word after `split_cfa` and `extract_Green`.
fn parse_ignore(_args: &[String]) -> Result<Value> {
    Ok(Value::Object(Default::default()))
}

fn exec_split_cfa(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let stem = loaded_stem(e);
    let subs = split_cfa(e.image()?)?;
    let mut names = Vec::new();
    for (k, sub) in subs.iter().enumerate() {
        names.push(save_child(e, &format!("CFA{k}_{stem}.{}", e.fits_ext), sub)?);
    }
    Ok(Outcome::msg(format!("Saved {}", names.join(", "))))
}

fn exec_extract_green(e: &mut Engine, _p: &Value) -> Result<Outcome> {
    let img = e.image()?;
    let p = pattern_or_err(img, "extract green channel")?;
    let g = extract_green(img, p)?;
    let name = save_child(e, &format!("Green_{}.{}", loaded_stem(e), e.fits_ext), &g)?;
    Ok(Outcome::msg(format!("Saved {name}")))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Resample {
    None,
    Ha,
    Oiii,
}

#[derive(Debug, Serialize, Deserialize)]
struct HaParams {
    #[serde(default)]
    upscale: bool,
}

/// `extract_Ha [-upscale]`: the engine only looks at the first word.
fn parse_extract_ha(args: &[String]) -> Result<Value> {
    ser(&HaParams { upscale: args.first().is_some_and(|w| w.starts_with("-upscale")) })
}

fn exec_extract_ha(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let hp: HaParams = de(v)?;
    let img = e.image()?;
    let p = pattern_or_err(img, "extract Ha")?;
    let ha = extract_ha(img, p, hp.upscale)?;
    let name = save_child(e, &format!("Ha_{}.{}", loaded_stem(e), e.fits_ext), &ha)?;
    Ok(Outcome::msg(format!("Saved {name}")))
}

#[derive(Debug, Serialize, Deserialize)]
struct HaOiiiParams {
    resample: Resample,
}

/// `extract_HaOIII [-resample=ha|oiii]` (first word only, the value in any case).
fn parse_resample_word(w: Option<&String>) -> Result<Resample> {
    let Some(v) = w.and_then(|w| w.strip_prefix("-resample=")) else { return Ok(Resample::None) };
    if v.is_empty() {
        return Err(Error::param("resample", "Missing argument to -resample=, aborting."));
    }
    let eq = |a: &str| v.eq_ignore_ascii_case(a);
    Ok(if eq("ha") {
        Resample::Ha
    } else if eq("oiii") {
        Resample::Oiii
    } else {
        return Err(Error::param("resample", format!("unknown {v} (ha|oiii)")));
    })
}

fn parse_extract_ha_oiii(args: &[String]) -> Result<Value> {
    ser(&HaOiiiParams { resample: parse_resample_word(args.first())? })
}

fn exec_extract_ha_oiii(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let hp: HaOiiiParams = de(v)?;
    let img = e.image()?;
    let p = pattern_or_err(img, "extract Ha/OIII channels")?;
    let (ha, oiii, cropped) = extract_ha_oiii(img, p, hp.resample)?;
    let stem = loaded_stem(e);
    let mut messages = Vec::new();
    if let Some(c) = cropped {
        messages.push("Image dimensions must be even. Trimming by 1 pixel.".to_string());
        e.image = Some(c);
    }
    let a = save_child(e, &format!("Ha_{stem}.{}", e.fits_ext), &ha)?;
    let b = save_child(e, &format!("OIII_{stem}.{}", e.fits_ext), &oiii)?;
    messages.push(format!("Saved {a}, {b}"));
    Ok(Outcome { messages, data: None })
}

#[derive(Debug, Serialize, Deserialize)]
struct MergeParams {
    #[serde(deserialize_with = "crate::commands::de_files4")]
    files: [String; 4],
    pattern: Bayer,
}

/// `merge_cfa f0 f1 f2 f3 pattern`: the pattern word is compared exactly (upper case).
fn parse_merge_cfa(args: &[String]) -> Result<Value> {
    if args.len() < 5 {
        return Err(Error::param("arguments", "Error, requires at least 4 arguments to specify the 4 files!"));
    }
    let pattern = match args[4].as_str() {
        "RGGB" => Bayer::Rggb,
        "BGGR" => Bayer::Bggr,
        "GBRG" => Bayer::Gbrg,
        "GRBG" => Bayer::Grbg,
        _ => return Err(Error::param("bayerpattern", "Invalid Bayer matrix specified!")),
    };
    ser(&MergeParams { files: [args[0].clone(), args[1].clone(), args[2].clone(), args[3].clone()], pattern })
}

fn exec_merge_cfa(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let mp: MergeParams = de(v)?;
    let find = |f: &String| super::io::find_input(e, &super::io::expand_home(f)).map_err(|_| Error::param("files", "Error loading files!"));
    let paths = mp.files.iter().map(find).collect::<Result<Vec<_>>>()?;
    let imgs = crate::parx::tasks(&paths, |path| astrot_io::load(path)).into_iter().collect::<Result<Vec<_>>>()?;
    let out = merge_cfa([&imgs[0], &imgs[1], &imgs[2], &imgs[3]], mp.pattern)?;
    let msg = format!("Bayer pattern produced: 1 layer, {}x{} pixels", out.width(), out.height());
    e.image = Some(out);
    e.image_path = None;
    e.history.clear();
    Ok(Outcome { messages: vec![format!("Reconstructing {} Bayer matrix.", mp.pattern.name()), msg], data: None })
}

// ------------------------------------------------------------------------- sequence commands

#[derive(Debug, Serialize, Deserialize)]
struct SeqCfaParams {
    seq: String,
    prefix: String,
    #[serde(default)]
    upscale: bool,
    #[serde(default = "no_resample")]
    resample: Resample,
}

fn no_resample() -> Resample {
    Resample::None
}

/// Parser shared by `seqextract_Green` and `seqextract_Ha`: `-prefix=` (and `-upscale` for
/// Ha); any other word is an error ("Unknown parameter").
fn parse_seq_extract(args: &[String], default_prefix: &str, allow_upscale: bool, usage: &str) -> Result<Value> {
    let seq = args.first().ok_or_else(|| crate::words::usage_err(usage))?.clone();
    let mut prefix = default_prefix.to_string();
    let mut upscale = false;
    for a in &args[1..] {
        if let Some(v) = a.strip_prefix("-prefix=") {
            if v.is_empty() {
                return Err(Error::param("prefix", format!("Missing argument to {a}, aborting.")));
            }
            prefix = v.to_string();
        } else if allow_upscale && a.starts_with("-upscale") {
            upscale = true;
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&SeqCfaParams { seq, prefix, upscale, resample: Resample::None })
}

fn parse_seq_extract_green(args: &[String]) -> Result<Value> {
    parse_seq_extract(args, "Green_", false, "seqextract_Green sequencename [-prefix=]")
}

fn parse_seq_extract_ha(args: &[String]) -> Result<Value> {
    parse_seq_extract(args, "Ha_", true, "seqextract_Ha sequencename [-prefix=] [-upscale]")
}

/// `seqsplit_cfa sequencename [-prefix=]`: outputs `<prefix>0_` to `<prefix>3_` (default
/// prefix `CFA`). The engine crashes on `-prefix=` (it frees a string literal); AstroT uses
/// the given prefix.
fn parse_seq_split_cfa(args: &[String]) -> Result<Value> {
    parse_seq_extract(args, "CFA", false, "seqsplit_cfa sequencename [-prefix=]")
}

/// `seqextract_HaOIII sequencename [-resample=]`: only the second word is examined, the value
/// is read in any case, and the outputs are always `Ha_` and `OIII_`.
fn parse_seq_extract_ha_oiii(args: &[String]) -> Result<Value> {
    let seq = args.first().ok_or_else(|| crate::words::usage_err("seqextract_HaOIII sequencename [-resample=ha|oiii]"))?.clone();
    let resample = parse_resample_word(args.get(1))?;
    ser(&SeqCfaParams { seq, prefix: String::new(), upscale: false, resample })
}

fn load_cfa_sequence(e: &Engine, name: &str) -> Result<astrot_seq::Sequence> {
    let seq = super::sequence::load_sequence(e, name)?;
    if seq.nb_layers > 1 {
        return Err(Error::param("sequence", "This command can only be used on CFA (monochrome) sequences"));
    }
    Ok(seq)
}

fn exec_seq_extract_green(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqCfaParams = de(v)?;
    let seq = load_cfa_sequence(e, &p.seq)?;
    let job = SeqJob {
        description: "Extract Green",
        prefixes: vec![p.prefix.clone()],
        seq_for: Some(0),
        stop_on_error: true,
        format: seqproc::data_type_format,
    };
    seqproc::run(e, &seq, &job, &mut |_, img| {
        let pat = validated_bayer(&img).ok_or_else(|| Error::param("image", "Extract Green: unsupported Bayer pattern."))?;
        Ok(vec![extract_green(&img, pat)?])
    })
}

fn exec_seq_extract_ha(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqCfaParams = de(v)?;
    let seq = load_cfa_sequence(e, &p.seq)?;
    let job = SeqJob {
        description: "Extract Ha",
        prefixes: vec![p.prefix.clone()],
        seq_for: Some(0),
        stop_on_error: true,
        format: seqproc::data_type_format,
    };
    seqproc::run(e, &seq, &job, &mut |_, img| {
        let pat = validated_bayer(&img).ok_or_else(|| Error::param("image", "Extract Ha: unsupported Bayer pattern."))?;
        Ok(vec![extract_ha(&img, pat, p.upscale)?])
    })
}

fn exec_seq_extract_ha_oiii(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqCfaParams = de(v)?;
    let seq = load_cfa_sequence(e, &p.seq)?;
    let job = SeqJob {
        description: "Extract Ha and OIII",
        prefixes: vec!["Ha_".into(), "OIII_".into()],
        seq_for: None,
        stop_on_error: true,
        format: seqproc::data_type_format,
    };
    seqproc::run(e, &seq, &job, &mut |_, img| {
        let pat = validated_bayer(&img).ok_or_else(|| Error::param("image", "Extract HaOIII: unsupported Bayer pattern."))?;
        let (ha, oiii, _) = extract_ha_oiii(&img, pat, p.resample)?;
        Ok(vec![ha, oiii])
    })
}

fn exec_seq_split_cfa(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqCfaParams = de(v)?;
    let seq = load_cfa_sequence(e, &p.seq)?;
    let job = SeqJob {
        description: "Split CFA",
        prefixes: crate::parx::collect_range(4, |k| format!("{}{k}_", p.prefix)),
        seq_for: None,
        stop_on_error: true,
        format: seqproc::data_type_format,
    };
    seqproc::run(e, &seq, &job, &mut |_, img| Ok(split_cfa(&img)?.into_iter().collect()))
}

#[derive(Debug, Serialize, Deserialize)]
struct SeqMergeParams {
    #[serde(deserialize_with = "crate::commands::de_files4")]
    seqs: [String; 4],
    pattern: Bayer,
    prefix: String,
}

/// `seqmerge_cfa s0 s1 s2 s3 pattern [-prefixout=]` (default output prefix `mCFA_`). the engine
/// tests `-outprefix=` and keeps the text after its eighth character; AstroT accepts both
/// spellings with their documented meaning.
fn parse_seq_merge_cfa(args: &[String]) -> Result<Value> {
    if args.len() < 5 {
        return Err(crate::words::usage_err(
            "seqmerge_cfa sequencename0 sequencename1 sequencename2 sequencename3 bayerpattern [-prefixout=]",
        ));
    }
    let pattern = match args[4].as_str() {
        "RGGB" => Bayer::Rggb,
        "BGGR" => Bayer::Bggr,
        "GBRG" => Bayer::Gbrg,
        "GRBG" => Bayer::Grbg,
        _ => return Err(Error::param("bayerpattern", "Invalid Bayer matrix specified!")),
    };
    let mut prefix = "mCFA_".to_string();
    for a in &args[5..] {
        if let Some(v) = a.strip_prefix("-prefixout=").or_else(|| a.strip_prefix("-outprefix=")) {
            if v.is_empty() {
                return Err(Error::param("prefixout", format!("Missing argument to {a}, aborting.")));
            }
            prefix = v.to_string();
        } else {
            return Err(Error::param("arguments", format!("Unknown parameter {a}, aborting.")));
        }
    }
    ser(&SeqMergeParams { seqs: [args[0].clone(), args[1].clone(), args[2].clone(), args[3].clone()], pattern, prefix })
}

fn exec_seq_merge_cfa(e: &mut Engine, v: &Value) -> Result<Outcome> {
    let p: SeqMergeParams = de(v)?;
    let seqs: Vec<astrot_seq::Sequence> = p.seqs.iter().map(|s| load_cfa_sequence(e, s)).collect::<Result<_>>()?;
    let s0 = &seqs[0];
    let matches = seqs
        .iter()
        .all(|s| s.rx == s0.rx && s.ry == s0.ry && s.nb_layers == s0.nb_layers && s.bitpix == s0.bitpix && s.number == s0.number);
    if !matches {
        return Err(Error::param("sequence", "Error: sequences don't match (dimensions, bitdepth, number of images must all be the same)"));
    }
    let job = SeqJob {
        description: "Merge CFA",
        prefixes: vec![p.prefix.clone()],
        seq_for: Some(0),
        stop_on_error: true,
        format: seqproc::data_type_format,
    };
    let others: Vec<&astrot_seq::Sequence> = seqs[1..].iter().collect();
    seqproc::run(e, s0, &job, &mut |i, img0| {
        let mut rest = Vec::with_capacity(3);
        for s in &others {
            rest.push(s.load_image(i)?);
        }
        Ok(vec![merge_cfa([&img0, &rest[0], &rest[1], &rest[2]], p.pattern)?])
    })
}

// ------------------------------------------------------------------------- registry

pub(super) fn specs() -> Vec<CommandSpec> {
    let single = |name, usage, summary, parse, exec, records| CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins: &[Origin::Engine],
        needs_image: true,
        records_history: records,
        parse,
        exec,
        params: &[],
    };
    let seq = |name, usage, summary, parse, exec| CommandSpec {
        name,
        aliases: &[],
        usage,
        summary,
        origins: &[Origin::Engine],
        needs_image: false,
        records_history: false,
        parse,
        exec,
        params: &[],
    };
    let mut merge = single(
        "merge_cfa",
        "merge_cfa file_CFA0 file_CFA1 file_CFA2 file_CFA3 bayerpattern",
        "Rebuild a Bayer mosaic from four sub-images (the inverse of split_cfa); the result becomes the loaded image",
        parse_merge_cfa,
        exec_merge_cfa,
        false,
    );
    merge.needs_image = false;
    vec![
        single(
            "split_cfa",
            "split_cfa",
            "Split a CFA image into its four Bayer sub-images CFA0_ to CFA3_ (half size)",
            parse_ignore,
            exec_split_cfa,
            false,
        ),
        single(
            "extract_green",
            "extract_Green",
            "Save the green channel of a CFA image (mean of the two green samples of each cell) as Green_<name>",
            parse_ignore,
            exec_extract_green,
            false,
        ),
        single(
            "extract_ha",
            "extract_Ha [-upscale]",
            "Save the red (H-alpha) samples of a CFA image as Ha_<name> (half size)",
            parse_extract_ha,
            exec_extract_ha,
            false,
        ),
        single(
            "extract_haoiii",
            "extract_HaOIII [-resample=ha|oiii]",
            "Save Ha_<name> (red samples) and OIII_<name> (green and scaled blue samples, interpolated at red sites) from a CFA image",
            parse_extract_ha_oiii,
            exec_extract_ha_oiii,
            false,
        ),
        merge,
        seq(
            "seqsplit_cfa",
            "seqsplit_cfa sequencename [-prefix=]",
            "split_cfa on every selected image of a sequence (outputs CFA0_ to CFA3_)",
            parse_seq_split_cfa,
            exec_seq_split_cfa,
        ),
        seq(
            "seqextract_green",
            "seqextract_Green sequencename [-prefix=]",
            "extract_Green on every selected image of a sequence (prefix Green_)",
            parse_seq_extract_green,
            exec_seq_extract_green,
        ),
        seq(
            "seqextract_ha",
            "seqextract_Ha sequencename [-prefix=] [-upscale]",
            "extract_Ha on every selected image of a sequence (prefix Ha_)",
            parse_seq_extract_ha,
            exec_seq_extract_ha,
        ),
        seq(
            "seqextract_haoiii",
            "seqextract_HaOIII sequencename [-resample=ha|oiii]",
            "extract_HaOIII on every selected image of a sequence (prefixes Ha_ and OIII_)",
            parse_seq_extract_ha_oiii,
            exec_seq_extract_ha_oiii,
        ),
        seq(
            "seqmerge_cfa",
            "seqmerge_cfa sequencename0 sequencename1 sequencename2 sequencename3 bayerpattern [-prefixout=]",
            "merge_cfa on the images of four sequences (prefix mCFA_)",
            parse_seq_merge_cfa,
            exec_seq_merge_cfa,
        ),
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn cfa(w: usize, h: usize, pattern: &str, f: impl Fn(usize) -> f32) -> Image {
        let mut img = Image::from_planar(w, h, 1, (0..w * h).map(f).collect()).unwrap();
        img.meta.set("BAYERPAT", CardValue::Str(pattern.into()), "");
        img.meta.source_format = Some(SampleFormat::F32);
        img
    }

    #[test]
    fn the_solution_follows_the_extracted_pixels() {
        let (w, h) = (10usize, 8usize);
        let mut img = Image::new(w, h, 1).unwrap();
        for (i, v) in img.data_mut().iter_mut().enumerate() {
            *v = 0.1 + (i % 7) as f32 * 0.05;
        }
        for (k, v) in [
            ("CRVAL1", 83.0),
            ("CRVAL2", 22.0),
            ("CRPIX1", 4.0),
            ("CRPIX2", 3.0),
            ("CD1_1", -3e-4),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 3e-4),
        ] {
            img.meta.set(k, CardValue::Real(v), "");
        }
        img.meta.set("BAYERPAT", CardValue::Str("BGGR".into()), "");
        let at = |i: &Image| ["CRPIX1", "CRPIX2", "CD2_2"].map(|k| i.meta.get_f64(k).unwrap_or(f64::NAN));
        let near = |i: &Image, want: [f64; 3]| {
            let got = at(i);
            assert!(got.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9), "{got:?} instead of {want:?}");
        };
        // the pixel (4, 3) is the second column and the first row of the cell (2, 2)
        let split = split_cfa(&img).unwrap();
        near(&split[1], [2.0, 2.0, 6e-4]);
        near(&split[2], [2.5, 1.5, 6e-4]);
        near(&extract_green(&img, Bayer::Bggr).unwrap(), [2.25, 1.75, 6e-4]);
        near(&extract_ha(&img, Bayer::Bggr, false).unwrap(), [2.0, 1.5, 6e-4]);
        near(&extract_ha(&img, Bayer::Bggr, true).unwrap(), [3.5, 2.5, 3e-4]);
        let (ha, oiii, _) = extract_ha_oiii(&img, Bayer::Bggr, Resample::None).unwrap();
        near(&ha, [2.0, 1.5, 6e-4]);
        near(&oiii, [4.0, 3.0, 3e-4]);
        near(&merge_cfa([&split[0], &split[1], &split[2], &split[3]], Bayer::Bggr).unwrap(), [4.0, 3.0, 3e-4]);
    }

    #[test]
    fn split_order_and_odd_sizes() {
        // 5x3: the last column and row are dropped, like the engine's `< rx - 1` loops.
        let img = cfa(5, 3, "RGGB", |v| v as f32);
        let s = split_cfa(&img).unwrap();
        assert_eq!(s[0].data(), &[0.0, 2.0]);
        assert_eq!(s[1].data(), &[1.0, 3.0]);
        assert_eq!(s[2].data(), &[5.0, 7.0]);
        assert_eq!(s[3].data(), &[6.0, 8.0]);
        assert_eq!((s[0].width(), s[0].height()), (2, 1));
        assert_eq!(s[2].meta.get_str("FILTER"), Some("CFA2"));
        assert!(s[0].meta.get_str("BAYERPAT").is_none());
    }

    #[test]
    fn pattern_orientation_and_offsets() {
        let mut img = cfa(4, 4, "RGGB", |_| 0.0);
        assert_eq!(validated_bayer(&img), Some(Bayer::Rggb));
        img.meta.set("ROWORDER", CardValue::Str("BOTTOM-UP".into()), "");
        assert_eq!(validated_bayer(&img), Some(Bayer::Gbrg));
        let mut odd = cfa(4, 5, "RGGB", |_| 0.0);
        odd.meta.set("ROWORDER", CardValue::Str("BOTTOM-UP".into()), "");
        assert_eq!(validated_bayer(&odd), Some(Bayer::Rggb));
        let mut off = cfa(4, 4, "RGGB", |_| 0.0);
        off.meta.set("XBAYROFF", CardValue::Int(1), "");
        assert_eq!(validated_bayer(&off), Some(Bayer::Grbg));
        off.meta.set("YBAYROFF", CardValue::Int(1), "");
        assert_eq!(validated_bayer(&off), Some(Bayer::Bggr));
        let none = cfa(4, 4, "XXXX", |_| 0.0);
        assert_eq!(validated_bayer(&none), None);
    }

    #[test]
    fn green_and_ha_pick_the_right_sites() {
        let img = cfa(4, 2, "RGGB", |i| i as f32 / 10.0);
        let g = extract_green(&img, Bayer::Rggb).unwrap();
        // cells: (0,1,4,5) and (2,3,6,7): greens 1 and 4, 3 and 6
        assert_eq!(g.data(), &[(0.1f32 + 0.4) * 0.5, (0.3f32 + 0.6) * 0.5]);
        let g2 = extract_green(&img, Bayer::Grbg).unwrap();
        assert_eq!(g2.data(), &[(0.0f32 + 0.5) * 0.5, (0.2f32 + 0.7) * 0.5]);
        let ha = extract_ha(&img, Bayer::Bggr, false).unwrap();
        assert_eq!(ha.data(), &[0.5, 0.7]);
        assert_eq!(ha.meta.get_str("FILTER"), Some("Ha"));
    }

    #[test]
    fn green_on_words_uses_integer_division() {
        let mut img = Image::from_planar(2, 2, 1, vec![0.0, 3.0 / 65535.0, 4.0 / 65535.0, 0.0]).unwrap();
        img.meta.source_format = Some(SampleFormat::U16);
        let g = extract_green(&img, Bayer::Rggb).unwrap();
        assert_eq!(robust::word_of(g.data()[0]), 3);
        assert_eq!(g.meta.source_format, Some(SampleFormat::U16));
    }

    #[test]
    fn merge_inverts_split() {
        let img = cfa(6, 4, "GBRG", |i| (i as f32 * 0.37).fract());
        let s = split_cfa(&img).unwrap();
        let m = merge_cfa([&s[0], &s[1], &s[2], &s[3]], Bayer::Gbrg).unwrap();
        assert_eq!(m.data(), img.data());
        assert_eq!(m.meta.get_str("BAYERPAT"), Some("GBRG"));
    }

    #[test]
    fn ha_oiii_keeps_greens_and_interpolates_red_sites() {
        let img = cfa(6, 4, "RGGB", |i| 0.1 + 0.01 * i as f32);
        let (ha, oiii, cropped) = extract_ha_oiii(&img, Bayer::Rggb, Resample::None).unwrap();
        assert!(cropped.is_none());
        assert_eq!((ha.width(), ha.height()), (3, 2));
        assert_eq!((oiii.width(), oiii.height()), (6, 4));
        assert_eq!(oiii.data()[1], img.data()[1]);
        assert_eq!(oiii.data()[6], img.data()[6]);
        assert!(oiii.data()[0] > 0.0);
        let odd = cfa(7, 5, "RGGB", |i| 0.1 + 0.01 * i as f32);
        let (_, o2, c2) = extract_ha_oiii(&odd, Bayer::Rggb, Resample::None).unwrap();
        let c2 = c2.unwrap();
        assert_eq!((c2.width(), c2.height()), (6, 4));
        // the engine drops the first memory row and the last column.
        assert_eq!(c2.data()[0], odd.data()[7]);
        assert_eq!((o2.width(), o2.height()), (6, 4));
    }

    #[test]
    fn interpolation_weights_match_plan_at_a_corner() {
        let o = vec![0.0f32, 2.0, 0.0, 0.0, 4.0, 6.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        // corner (0,0) of a 4x4: right (2.0 * S), below (4.0 * S), diagonal 6.0
        let v = interp_at(&o, 0, 4, 4);
        let expect = ((2.0f32 * SQRTF_2) + 4.0 * SQRTF_2 + 6.0) / (SQRTF_2 + SQRTF_2 + 1.0);
        assert_eq!(v, expect);
    }
}
