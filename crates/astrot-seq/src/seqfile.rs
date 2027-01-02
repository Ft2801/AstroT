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

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use astrot_core::{Error, Result};

use astrot_core::cfmt::fmt_g;

/// Format version written by the engine (`CURRENT_SEQFILE_VERSION`).
pub const SEQFILE_VERSION: i32 = 8;

/// Sequence storage type (`T` line).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SeqType {
    /// One FITS file per image (no `T` line).
    #[default]
    Regular,
    /// SER video (`TS`).
    Ser,
    /// FITS cube sequence (`TF`).
    FitSeq,
}

/// Per-image parameters (`I` line).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImgParam {
    pub filenum: i32,
    pub incl: bool,
    /// Width and height, only stored for variable-size sequences.
    pub rx: i32,
    pub ry: i32,
}

/// Registration data of one image on one layer (`R` line, version 4 and later).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegParam {
    pub fwhm: f32,
    pub weighted_fwhm: f32,
    pub roundness: f32,
    pub quality: f64,
    pub background_lvl: f32,
    pub number_of_stars: i32,
    /// Homography, row-major `h00 h01 h02 h10 h11 h12 h20 h21 h22`.
    pub h: [f64; 9],
    /// Median ratio of the fitted fluxes with the reference over the noise, for the PSF
    /// weighting (`P` terms of format 8).
    pub psf_flux: f32,
    /// Median ratio of the amplitudes with the reference over the noise.
    pub psf_mean_flux: f32,
}

impl Default for RegParam {
    fn default() -> Self {
        Self {
            fwhm: 0.0,
            weighted_fwhm: 0.0,
            roundness: 0.0,
            quality: 0.0,
            background_lvl: 0.0,
            number_of_stars: 0,
            h: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            psf_flux: 0.0,
            psf_mean_flux: 0.0,
        }
    }
}

/// `guess_transform_from_H`: the `transformation_type` of a homography (null -2, identity -1,
/// shift 0, similarity 1, affine 2, homography 3).
pub fn guess_transform_from_h(h: &[f64; 9]) -> i32 {
    let eps = f64::EPSILON;
    let s = h[0] + h[1] + h[2] + h[3] + h[4] + h[5] + h[6] + h[7] + h[8];
    if s.abs() < eps {
        return -2;
    }
    if h[6].abs() > eps || h[7].abs() > eps {
        return 3;
    }
    if (h[0] - 1.0).abs() < eps && (h[4] - 1.0).abs() < eps && h[3].abs() < eps && h[1].abs() < eps {
        if h[2].abs() > eps || h[5].abs() > eps {
            return 0;
        }
        return -1;
    }
    if (h[3] - h[0] + h[1] + h[4]).abs() < eps {
        return 1;
    }
    2
}

impl RegParam {
    /// the engine `translation_from_H`: `(h02, h12)`.
    pub fn translation(&self) -> (f64, f64) {
        (self.h[2], self.h[5])
    }
    /// `true` when the homography is a pure translation (the engine `guess_transform_from_H` shift).
    pub fn is_shift_only(&self) -> bool {
        let h = &self.h;
        (h[0] - 1.0).abs() < 1e-9
            && h[1].abs() < 1e-9
            && h[3].abs() < 1e-9
            && (h[4] - 1.0).abs() < 1e-9
            && h[6].abs() < 1e-12
            && h[7].abs() < 1e-12
    }
}

/// Cached statistics of one image layer (`M` line): the engine's `imstats`, see
/// [`astrot_stats::imstats::ImStats`]. Values equal to [`astrot_stats::robust::NULL_STATS`] were not computed.
/// Units follow the engine: ADU for 8/16-bit sequences, `[0, 1]` for float ones.
pub type SeqStats = astrot_stats::imstats::ImStats;

/// `NULL_STATS`: a statistic of an overlap not computed yet.
pub const NULL_OVERLAP_STAT: f32 = -999999.0;

/// `overlap_stats_t`: the statistics of the common area of two frames, on one layer. They live in
/// the `O` lines of the sequence file, in single precision.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlapStats {
    /// Frames of the pair (-1: no data yet).
    pub i: i32,
    pub j: i32,
    pub corner_i: (i32, i32),
    pub corner_j: (i32, i32),
    pub size: (i32, i32),
    pub nij: u64,
    pub medij: f32,
    pub medji: f32,
    pub madij: f32,
    pub madji: f32,
    pub locij: f32,
    pub locji: f32,
    pub scaij: f32,
    pub scaji: f32,
}

impl Default for OverlapStats {
    fn default() -> Self {
        let n = NULL_OVERLAP_STAT;
        Self {
            i: -1,
            j: -1,
            corner_i: (0, 0),
            corner_j: (0, 0),
            size: (0, 0),
            nij: 0,
            medij: n,
            medji: n,
            madij: n,
            madji: n,
            locij: n,
            locji: n,
            scaij: n,
            scaji: n,
        }
    }
}

/// `get_ijth_pair_index`.
pub fn pair_index(number: i32, i: i32, j: i32) -> usize {
    (i64::from(i) * (2 * i64::from(number) - i64::from(i) - 1) / 2 + i64::from(j) - i64::from(i) - 1) as usize
}

/// The shortest text that gives this very number, in its precision, when the file is read back:
/// what is worked out from a sequence just measured is then what comes from its file.
fn exact<T: Copy + std::fmt::Debug + Into<f64>>(v: T) -> String {
    if v.into().is_finite() { format!("{v:?}").trim_end_matches(".0").to_string() } else { fmt_g(v.into()) }
}

fn parse_overlap_line(rest: &str) -> Option<OverlapStats> {
    let w: Vec<&str> = rest.split_whitespace().collect();
    if w.len() != 17 {
        return None;
    }
    let int = |k: usize| w[k].parse::<i32>().ok();
    let real = |k: usize| w[k].parse::<f32>().ok();
    Some(OverlapStats {
        i: int(0)?,
        j: int(1)?,
        corner_i: (int(2)?, int(3)?),
        corner_j: (int(4)?, int(5)?),
        size: (int(6)?, int(7)?),
        nij: w[8].parse().ok()?,
        medij: real(9)?,
        medji: real(10)?,
        madij: real(11)?,
        madji: real(12)?,
        locij: real(13)?,
        locji: real(14)?,
        scaij: real(15)?,
        scaji: real(16)?,
    })
}

/// An engine sequence.
#[derive(Debug, Clone, PartialEq)]
pub struct Sequence {
    /// Directory holding the `.seq` file and the images.
    pub dir: PathBuf,
    /// Sequence name as written in the `S` line (file prefix, relative to `dir`).
    pub name: String,
    pub beg: i32,
    pub number: i32,
    pub selnum: i32,
    /// Number of digits of the image index in file names (`<= 1`: no padding).
    pub fixed: i32,
    /// Reference image index, -1 when unset.
    pub reference_image: i32,
    pub version: i32,
    pub is_variable: bool,
    pub fz: bool,
    pub is_drizzle: bool,
    pub seq_type: SeqType,
    /// Layers per image, -1 when not yet known.
    pub nb_layers: i32,
    pub imgparam: Vec<ImgParam>,
    /// Registration data per layer (`None`: no data for that layer).
    pub regparam: Vec<Option<Vec<RegParam>>>,
    /// Cached statistics per layer and image.
    pub stats: Vec<Vec<Option<SeqStats>>>,
    /// Statistics of the overlaps per layer and pair of frames (empty: never computed).
    pub ostats: Vec<Vec<OverlapStats>>,
    /// Lines this implementation does not interpret (distortion `D`, CFA backups), kept verbatim.
    pub extra_lines: Vec<String>,
    /// External reference (`E` line, version 1.5 of the engine, `register -extref=`): whether the sequence is
    /// registered against an image outside of it.
    pub ext_ref: bool,
    /// Path of the external reference image (spaces allowed).
    pub ext_ref_path: Option<String>,
    /// Pixel dimensions of the external reference image.
    pub ext_ref_rx: u32,
    /// Pixel dimensions of the external reference image.
    pub ext_ref_ry: u32,
    // Runtime information filled by `check_basic_data` (not stored in the file).
    pub rx: usize,
    pub ry: usize,
    pub bitpix: i64,
}

fn perr(line: &str) -> Error {
    Error::format("Sequence", format!("format error: {}", line.trim_end()))
}

/// `disto_source` in the main header of the engine: the index stored in the `D` line of a sequence file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistoSource {
    /// No distortion.
    Undef,
    /// Distortion from the reference image (register `-disto=image`).
    Image,
    /// Distortion from a given FITS/WCS file (`-disto=file`).
    File,
    /// Distortion from the master files template (Preferences/Preprocessing).
    Master,
    /// Distortion stored in the header of each frame of the sequence (sequence plate solve).
    Files,
    /// Comet registration: velocity stored, used by applyreg to reframe the WCS.
    FileComet,
}

impl DistoSource {
    fn from_index(i: i32) -> Option<Self> {
        match i {
            0 => Some(Self::Undef),
            1 => Some(Self::Image),
            2 => Some(Self::File),
            3 => Some(Self::Master),
            4 => Some(Self::Files),
            5 => Some(Self::FileComet),
            _ => None,
        }
    }
    fn index(self) -> i32 {
        match self {
            Self::Undef => 0,
            Self::Image => 1,
            Self::File => 2,
            Self::Master => 3,
            Self::Files => 4,
            Self::FileComet => 5,
        }
    }
}

/// The distilled content of a sequence file `D` line (`seq->distoparam[layer]`).
#[derive(Debug, Clone, PartialEq)]
pub struct DistoParam {
    pub source: DistoSource,
    /// File name for [`DistoSource::File`] and [`DistoSource::Master`].
    pub filename: Option<String>,
    /// Pixel-per-hour velocity for [`DistoSource::FileComet`].
    pub velocity: Option<(f32, f32)>,
}

/// The first word of `text` and the rest: a file path at the end of a line may have spaces.
fn word(text: &str) -> (&str, &str) {
    let text = text.trim();
    text.split_once(char::is_whitespace).map_or((text, ""), |(first, rest)| (first, rest.trim_start()))
}

/// Parse a `D` line (`readseqfile` of `io/seqfile.c`). `line` starts at the `D`.
fn parse_disto_line(line: &str) -> Option<(usize, DistoParam)> {
    let c = line.chars().nth(1)?;
    let layer = if c == '*' { 0usize } else { c.to_digit(10)? as usize };
    let (index, rest) = word(line.get(3..)?);
    let index: i32 = index.parse().ok()?;
    let source = DistoSource::from_index(index)?;
    let mut p = DistoParam { source, filename: None, velocity: None };
    match source {
        DistoSource::File | DistoSource::Master => {
            if rest.is_empty() {
                return None;
            }
            p.filename = Some(rest.to_string());
        }
        DistoSource::FileComet => {
            let (vx, rest) = word(rest);
            let (vy, rest) = word(rest);
            p.velocity = Some((vx.parse().ok()?, vy.parse().ok()?));
            if !rest.is_empty() {
                p.filename = Some(rest.to_string());
            }
        }
        _ => {}
    }
    Some((layer, p))
}

/// Format a `D` line (`writeseqfile`). `c` is the layer char (digit or `*`).
fn format_disto_line(c: char, p: &DistoParam) -> String {
    match p.source {
        DistoSource::File | DistoSource::Master => {
            format!("D{c} {} {}", p.source.index(), p.filename.as_deref().unwrap_or(""))
        }
        DistoSource::FileComet => {
            let (vx, vy) = p.velocity.unwrap_or((0.0, 0.0));
            format!("D{c} {} {:.3} {:.3} {}", p.source.index(), vx, vy, p.filename.as_deref().unwrap_or(""))
        }
        s => format!("D{c} {}", s.index()),
    }
}

fn parse_s_line(rest: &str) -> Option<(String, Vec<i32>)> {
    let rest = rest.trim_start();
    let (name, tail) = if let Some(r) = rest.strip_prefix('\'') {
        // the name may have an apostrophe of its own: what follows it are numbers only
        let end = r.rfind('\'')?;
        (r[..end].to_string(), &r[end + 1..])
    } else {
        let mut it = rest.splitn(2, char::is_whitespace);
        let n = it.next()?.to_string();
        (n, it.next().unwrap_or(""))
    };
    let nums: Vec<i32> = tail.split_whitespace().map_while(|t| t.parse::<i32>().ok()).collect();
    Some((name, nums))
}

impl Sequence {
    /// A new, empty regular sequence of `number` images numbered from `beg`.
    pub fn new_regular(dir: impl Into<PathBuf>, name: impl Into<String>, beg: i32, number: i32, fixed: i32) -> Self {
        let imgparam = (0..number).map(|i| ImgParam { filenum: beg + i, incl: true, rx: 0, ry: 0 }).collect();
        Self {
            dir: dir.into(),
            name: name.into(),
            beg,
            number,
            selnum: number,
            fixed,
            reference_image: -1,
            version: SEQFILE_VERSION,
            is_variable: false,
            fz: false,
            is_drizzle: false,
            seq_type: SeqType::Regular,
            nb_layers: -1,
            imgparam,
            regparam: Vec::new(),
            stats: Vec::new(),
            ostats: Vec::new(),
            extra_lines: Vec::new(),
            ext_ref: false,
            ext_ref_path: None,
            ext_ref_rx: 0,
            ext_ref_ry: 0,
            rx: 0,
            ry: 0,
            bitpix: 0,
        }
    }

    /// Path of the `.seq` file.
    pub fn seq_path(&self) -> PathBuf {
        self.dir.join(format!("{}.seq", self.name))
    }

    /// The `D` line of one layer (`seq->distoparam[layer]`): the layer char is the digit of a
    /// colour layer or `*` for a CFA sequence opened as monochrome (mapped to layer 0 here).
    pub fn distoparam(&self, layer: usize) -> Option<DistoParam> {
        for l in &self.extra_lines {
            if l.starts_with('D')
                && let Some((lay, p)) = parse_disto_line(l)
                && lay == layer
            {
                return Some(p);
            }
        }
        None
    }

    /// Set or clear the `D` line of one layer (`writeseqfile` emits one per layer, before its
    /// `R` data).
    pub fn set_distoparam(&mut self, layer: usize, p: Option<DistoParam>) {
        self.extra_lines.retain(|l| !(l.starts_with('D') && parse_disto_line(l).is_some_and(|(lay, _)| lay == layer)));
        if let Some(p) = p {
            let c = if self.nb_layers == 1 { '*' } else { char::from_digit(layer as u32, 10).unwrap_or('*') };
            let pos = self.extra_lines.iter().position(|l| l.starts_with('D')).unwrap_or(self.extra_lines.len());
            self.extra_lines.insert(pos, format_disto_line(c, &p));
        }
    }

    /// Read a `.seq` file (`path` may omit the extension).
    pub fn read(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let path: PathBuf = if path.extension().and_then(|e| e.to_str()) == Some("seq") {
            path.to_path_buf()
        } else {
            PathBuf::from(format!("{}.seq", path.display()))
        };
        let text = std::fs::read_to_string(&path).map_err(|e| Error::io(&path, e))?;
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        Self::parse(&text, dir)
    }

    /// Parse `.seq` text; `dir` is the folder the file lives in.
    pub fn parse(text: &str, dir: PathBuf) -> Result<Self> {
        let mut seq: Option<Sequence> = None;
        let mut version = -1;
        let mut img_i = 0usize;
        let mut reg_i: Vec<usize> = Vec::new();
        for line in text.lines() {
            let Some(first) = line.chars().next() else { continue };
            match first {
                '#' => continue,
                'S' => {
                    if seq.is_some() {
                        return Err(perr(line));
                    }
                    let (name, n) = parse_s_line(&line[1..]).ok_or_else(|| perr(line))?;
                    if n.len() < 5 {
                        return Err(perr(line));
                    }
                    version = n.get(5).copied().unwrap_or(-1);
                    if version < 0 || (version >= 6 && n.len() < 9) {
                        return Err(perr(line));
                    }
                    if n[1] <= 0 {
                        return Err(Error::format("Sequence", "sequence is empty"));
                    }
                    let mut s = Sequence::new_regular(dir.clone(), name, n[0], n[1], n[3]);
                    s.selnum = n[2];
                    s.reference_image = n[4];
                    s.version = version;
                    s.is_variable = n.get(6).copied().unwrap_or(0) != 0;
                    s.fz = n.get(7).copied().unwrap_or(0) != 0;
                    s.is_drizzle = n.get(8).copied().unwrap_or(0) != 0;
                    for p in &mut s.imgparam {
                        p.filenum = 0;
                        p.incl = false;
                    }
                    seq = Some(s);
                }
                'T' => {
                    let s = seq.as_mut().ok_or_else(|| perr(line))?;
                    s.seq_type = match line.chars().nth(1) {
                        Some('S') => SeqType::Ser,
                        Some('F') => SeqType::FitSeq,
                        Some('A') => return Err(Error::unsupported("sequence", "AVI film sequences")),
                        _ => return Err(perr(line)),
                    };
                }
                'L' => {
                    let s = seq.as_mut().ok_or_else(|| perr(line))?;
                    if line.chars().nth(1) == Some(' ') {
                        let n: i32 = line[2..].trim().parse().map_err(|_| perr(line))?;
                        s.nb_layers = n;
                        if n >= 1 {
                            s.regparam = vec![None; n as usize];
                            s.stats = vec![vec![None; s.number as usize]; n as usize];
                            reg_i = vec![0; n as usize];
                        }
                    }
                }
                'I' => {
                    let s = seq.as_mut().ok_or_else(|| perr(line))?;
                    let toks: Vec<&str> = line[1..].split(|c: char| c.is_whitespace() || c == ',').filter(|t| !t.is_empty()).collect();
                    if toks.len() < 2 || img_i >= s.imgparam.len() {
                        return Err(perr(line));
                    }
                    let p = &mut s.imgparam[img_i];
                    p.filenum = toks[0].parse().map_err(|_| perr(line))?;
                    p.incl = toks[1].parse::<i32>().map_err(|_| perr(line))? != 0;
                    if version >= 4 && s.is_variable {
                        if toks.len() < 4 {
                            return Err(perr(line));
                        }
                        p.rx = toks[2].parse().map_err(|_| perr(line))?;
                        p.ry = toks[3].parse().map_err(|_| perr(line))?;
                    }
                    img_i += 1;
                }
                'R' => {
                    let s = seq.as_mut().ok_or_else(|| perr(line))?;
                    let layer_c = line.chars().nth(1).ok_or_else(|| perr(line))?;
                    if layer_c == '*' {
                        s.extra_lines.push(line.to_string());
                        continue;
                    }
                    let layer = layer_c.to_digit(10).ok_or_else(|| perr(line))? as usize;
                    if layer >= s.regparam.len() {
                        return Err(perr(line));
                    }
                    if version < 4 {
                        return Err(Error::unsupported("sequence", format!("registration data of format version {version}")));
                    }
                    let toks: Vec<&str> = line[2..].split_whitespace().collect();
                    if toks.len() < 16 || toks[6] != "H" {
                        return Err(perr(line));
                    }
                    let f = |i: usize| toks[i].parse::<f64>().map_err(|_| perr(line));
                    let single = |i: usize| toks[i].parse::<f32>().map_err(|_| perr(line));
                    let mut h = [0.0f64; 9];
                    for (k, hk) in h.iter_mut().enumerate() {
                        *hk = f(7 + k)?;
                    }
                    // format 8 ends the line with `P psf_flux psf_mean_flux`
                    let (psf_flux, psf_mean_flux) = if version >= 8 {
                        if toks.len() < 19 || toks[16] != "P" {
                            return Err(perr(line));
                        }
                        (single(17)?, single(18)?)
                    } else {
                        (0.0, 0.0)
                    };
                    let r = RegParam {
                        fwhm: single(0)?,
                        weighted_fwhm: single(1)?,
                        roundness: single(2)?,
                        quality: f(3)?,
                        background_lvl: single(4)?,
                        number_of_stars: toks[5].parse().map_err(|_| perr(line))?,
                        h,
                        psf_flux,
                        psf_mean_flux,
                    };
                    let n = s.number as usize;
                    let regs = s.regparam[layer].get_or_insert_with(|| vec![RegParam::default(); n]);
                    let i = reg_i[layer];
                    if i >= n {
                        return Err(perr(line));
                    }
                    regs[i] = r;
                    reg_i[layer] += 1;
                }
                'M' => {
                    let s = seq.as_mut().ok_or_else(|| perr(line))?;
                    let layer_c = line.chars().nth(1).ok_or_else(|| perr(line))?;
                    if layer_c == '*' {
                        s.extra_lines.push(line.to_string());
                        continue;
                    }
                    let layer = layer_c.to_digit(10).ok_or_else(|| perr(line))? as usize;
                    let rest = line.get(2..).ok_or_else(|| perr(line))?;
                    let rest = rest.strip_prefix('-').ok_or_else(|| perr(line))?;
                    let toks: Vec<&str> = rest.split_whitespace().collect();
                    if toks.len() < 15 {
                        return Err(perr(line));
                    }
                    let idx: usize = toks[0].parse().map_err(|_| perr(line))?;
                    let g = |i: usize| toks[i].parse::<f64>().map_err(|_| perr(line));
                    let st = SeqStats {
                        total: toks[1].parse().map_err(|_| perr(line))?,
                        ngoodpix: toks[2].parse().map_err(|_| perr(line))?,
                        mean: g(3)?,
                        median: g(4)?,
                        sigma: g(5)?,
                        avg_dev: g(6)?,
                        mad: g(7)?,
                        sqrtbwmv: g(8)?,
                        location: g(9)?,
                        scale: g(10)?,
                        min: g(11)?,
                        max: g(12)?,
                        norm_value: g(13)?,
                        bgnoise: g(14)?,
                    };
                    // Master io/seqfile.c: stats that cannot be stored (CFA opened as mono,
                    // bogus layer/image index) are dropped rather than erroring the whole file.
                    if layer < s.stats.len() && idx < s.stats[layer].len() {
                        s.stats[layer][idx] = Some(st);
                    }
                }
                'E' => {
                    // External reference, `readseqfile` (io/seqfile.c): "E path active rx ry".
                    // The path may contain spaces: parse the three trailing unsigned ints and
                    // take everything before them as the path.
                    let s = seq.as_mut().ok_or_else(|| perr(line))?;
                    let rest = line[1..].trim();
                    let bytes = rest.as_bytes();
                    let mut ends = [0usize; 3];
                    let mut starts = [0usize; 3];
                    let mut p = rest.len();
                    let mut fields = 0usize;
                    while p > 0 && fields < 3 {
                        while p > 0 && bytes[p - 1].is_ascii_whitespace() {
                            p -= 1;
                        }
                        ends[fields] = p;
                        while p > 0 && !bytes[p - 1].is_ascii_whitespace() {
                            p -= 1;
                        }
                        starts[fields] = p;
                        fields += 1;
                    }
                    // Walking from the end: fields 0/1/2 are ry, rx and active respectively.
                    if fields != 3 {
                        return Err(perr(line));
                    }
                    let (ra, rxr, ryr) = (&rest[starts[2]..ends[2]], &rest[starts[1]..ends[1]], &rest[starts[0]..ends[0]]);
                    let active: u32 = ra.parse().map_err(|_| perr(line))?;
                    let ref_rx: u32 = rxr.parse().map_err(|_| perr(line))?;
                    let ref_ry: u32 = ryr.parse().map_err(|_| perr(line))?;
                    let path = rest[..starts[2]].trim_end();
                    if path.is_empty() {
                        return Err(perr(line));
                    }
                    s.ext_ref_path = Some(path.to_string());
                    s.ext_ref_rx = ref_rx;
                    s.ext_ref_ry = ref_ry;
                    s.ext_ref = active != 0;
                }
                'O' => {
                    let s = seq.as_mut().ok_or_else(|| perr(line))?;
                    let layer = line[1..2.min(line.len())].parse::<usize>().map_err(|_| perr(line))?;
                    let stat = parse_overlap_line(line.get(3..).unwrap_or_default()).ok_or_else(|| perr(line))?;
                    s.alloc_ostats();
                    let index = pair_index(s.number, stat.i, stat.j);
                    if let Some(slot) = s.ostats.get_mut(layer).and_then(|l| l.get_mut(index)) {
                        *slot = stat;
                    }
                }
                'D' => {
                    if let Some(s) = seq.as_mut() {
                        if parse_disto_line(line).is_none() && !line.starts_with('#') {
                            return Err(perr(line));
                        }
                        s.extra_lines.push(line.to_string());
                    }
                }
                _ => {}
            }
        }
        let s = seq.ok_or_else(|| Error::format("Sequence", "missing S line"))?;
        if img_i != s.imgparam.len() {
            return Err(Error::format("Sequence", format!("{} images declared, {img_i} I lines", s.number)));
        }
        Ok(s)
    }

    /// Serialise exactly like the engine's `writeseqfile`.
    pub fn to_text(&self) -> String {
        let mut o = String::new();
        o.push_str("#Pipeline sequence file. Contains list of images, selection, registration data and statistics\n");
        o.push_str(
            "#S 'sequence_name' start_index nb_images nb_selected fixed_len reference_image version variable_size fz_flag drizzle\n",
        );
        let _ = writeln!(
            o,
            "S '{}' {} {} {} {} {} {} {} {} {}",
            self.name,
            self.beg,
            self.number,
            self.selnum,
            self.fixed,
            self.reference_image,
            SEQFILE_VERSION,
            i32::from(self.is_variable),
            i32::from(self.fz),
            i32::from(self.is_drizzle)
        );
        match self.seq_type {
            SeqType::Regular => {}
            SeqType::Ser => o.push_str("TS\n"),
            SeqType::FitSeq => o.push_str("TF\n"),
        }
        let _ = writeln!(o, "L {}", self.nb_layers);
        for p in &self.imgparam {
            if self.is_variable {
                let _ = writeln!(o, "I {} {} {},{}", p.filenum, i32::from(p.incl), p.rx, p.ry);
            } else {
                let _ = writeln!(o, "I {} {}", p.filenum, i32::from(p.incl));
            }
        }
        if let Some(path) = &self.ext_ref_path {
            // Master writeseqfile: the E line comes right after the selection block.
            let _ = writeln!(o, "E {} {} {} {}", path, i32::from(self.ext_ref), self.ext_ref_rx, self.ext_ref_ry);
        }
        for layer in 0..self.nb_layers.max(0) as usize {
            for l in &self.extra_lines {
                let matches_layer = l.starts_with('D')
                    && match l.chars().nth(1) {
                        // `*` marks the single layer of a CFA sequence opened as monochrome
                        Some('*') => layer == 0,
                        Some(c) => c.to_digit(10) == Some(layer as u32),
                        None => false,
                    };
                if matches_layer {
                    o.push_str(l);
                    o.push('\n');
                }
            }
            if let Some(Some(regs)) = self.regparam.get(layer) {
                for r in regs {
                    let h: Vec<String> = crate::parx::map_collect(&r.h[..], |v| exact(*v));
                    let _ = writeln!(
                        o,
                        "R{} {} {} {} {} {} {} H {} P {} {}",
                        layer,
                        exact(r.fwhm),
                        exact(r.weighted_fwhm),
                        exact(r.roundness),
                        exact(r.quality),
                        exact(r.background_lvl),
                        r.number_of_stars,
                        h.join(" "),
                        exact(r.psf_flux),
                        exact(r.psf_mean_flux)
                    );
                }
            }
            if let Some(stats) = self.stats.get(layer) {
                for (i, st) in stats.iter().enumerate() {
                    let Some(st) = st else { continue };
                    let _ = writeln!(
                        o,
                        "M{}-{} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
                        layer,
                        i,
                        st.total,
                        st.ngoodpix,
                        exact(st.mean),
                        exact(st.median),
                        exact(st.sigma),
                        exact(st.avg_dev),
                        exact(st.mad),
                        exact(st.sqrtbwmv),
                        exact(st.location),
                        exact(st.scale),
                        exact(st.min),
                        exact(st.max),
                        exact(st.norm_value),
                        exact(st.bgnoise)
                    );
                }
            }
        }
        for l in self.extra_lines.iter().filter(|l| !l.starts_with('D')) {
            o.push_str(l);
            o.push('\n');
        }
        for (layer, stats) in self.ostats.iter().enumerate() {
            for st in stats.iter().filter(|st| st.i != -1) {
                let g = exact::<f32>;
                let _ = writeln!(
                    o,
                    "O{layer} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
                    st.i,
                    st.j,
                    st.corner_i.0,
                    st.corner_i.1,
                    st.corner_j.0,
                    st.corner_j.1,
                    st.size.0,
                    st.size.1,
                    st.nij,
                    g(st.medij),
                    g(st.medji),
                    g(st.madij),
                    g(st.madji),
                    g(st.locij),
                    g(st.locji),
                    g(st.scaij),
                    g(st.scaji)
                );
            }
        }
        o
    }

    /// `alloc_ostats`, once, for all the images of the sequence. Returns whether it was needed.
    pub fn alloc_ostats(&mut self) -> bool {
        if !self.ostats.is_empty() {
            return false;
        }
        let n = i64::from(self.number.max(0));
        self.ostats = vec![vec![OverlapStats::default(); (n * (n - 1) / 2) as usize]; self.nb_layers.max(1) as usize];
        true
    }

    /// Write `<dir>/<name>.seq`.
    pub fn write(&self) -> Result<()> {
        let p = self.seq_path();
        astrot_core::textfile::write(&p, &self.to_text()).map_err(|e| Error::io(&p, e))
    }

    /// The `.ser` file of a SER sequence (the engine `ser_get_filename`: the base name plus the
    /// `.ser` extension, in the sequence directory).
    pub fn ser_file_path(&self) -> PathBuf {
        let film = self.dir.join(format!("{}.ser", self.name));
        // where the case of a name counts, the film of a capture program may be `NAME.SER`
        let capital = self.dir.join(format!("{}.SER", self.name));
        if !film.exists() && capital.exists() { capital } else { film }
    }

    /// Image file name without extension (the engine `fit_sequence_get_image_filename`).
    pub fn image_basename(&self, i: usize) -> Option<String> {
        let p = self.imgparam.get(i)?;
        Some(if self.fixed <= 1 {
            format!("{}{}", self.name, p.filenum)
        } else {
            format!("{}{:0width$}", self.name, p.filenum, width = self.fixed as usize)
        })
    }

    /// Existing image file of index `i`, trying the engine's FITS extensions in order. For a
    /// FITSEQ every frame points to the same container; `i` selects the image HDU separately.
    /// For a SER sequence every frame points to the SER container (the engine's
    /// `ser_sequence_get_image_filename`), `i` selecting the frame inside it.
    pub fn image_path(&self, i: usize) -> Option<PathBuf> {
        let base = match self.seq_type {
            SeqType::FitSeq => {
                self.imgparam.get(i)?;
                self.name.clone()
            }
            SeqType::Ser => {
                self.imgparam.get(i)?;
                let p = self.ser_file_path();
                return if p.exists() { Some(p) } else { None };
            }
            _ => self.image_basename(i)?,
        };
        let (packed, plain) = ([".fit.fz", ".fits.fz", ".fts.fz"], [".fit", ".fits", ".fts", ".FIT", ".FITS", ".FTS"]);
        // the other kind too: the flag of an older file may not tell that its frames are compressed
        let (first, second): (&[&str], &[&str]) = if self.fz { (&packed, &plain) } else { (&plain, &packed) };
        first.iter().chain(second).map(|e| self.dir.join(format!("{base}{e}"))).find(|p| p.exists())
    }

    /// The frames whose FITS file is damaged or cut short, as a copy that was interrupted leaves it: the
    /// commands go on with the others. They are deselected, the reference moves to a whole frame, and the
    /// lines for the log name them.
    pub fn leave_out_cut(&mut self) -> (Vec<usize>, Vec<String>) {
        if self.seq_type != SeqType::Regular {
            return (Vec::new(), Vec::new());
        }
        let frames: Vec<usize> = (0..self.imgparam.len()).collect();
        let cut_file = |&i: &usize| {
            let path = self.image_path(i)?;
            matches!(astrot_fits::FitsImageReader::open(&path), Err(Error::Format { .. })).then_some((i, path))
        };
        let found: Vec<(usize, PathBuf)> = crate::parallel::map_ordered(&frames, 16, cut_file).into_iter().flatten().collect();
        let mut log = Vec::with_capacity(found.len());
        for (i, path) in &found {
            self.imgparam[*i].incl = false;
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            log.push(format!("Warning: image {} is left out, its file {name} is incomplete", i + 1));
        }
        let cut: Vec<usize> = found.into_iter().map(|(i, _)| i).collect();
        if !cut.is_empty() {
            self.fix_selnum();
            if cut.contains(&self.find_refimage())
                && let Some(whole) = self.imgparam.iter().position(|p| p.incl)
            {
                self.reference_image = whole as i32;
                log.push(format!("Using image {} as the reference image", whole + 1));
            }
        }
        (cut, log)
    }

    /// The line of the log for a frame whose own file cannot be read, on a disk that is still there:
    /// the work goes on without it. `None` for any other error.
    pub fn unreadable(&self, i: usize, e: &Error) -> Option<String> {
        if self.seq_type != SeqType::Regular {
            return None;
        }
        let path = self.image_path(i)?;
        let own = match e {
            Error::Io { path: at, .. } => at.file_name() == path.file_name(),
            Error::Format { .. } => true,
            _ => false,
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        own.then(|| format!("Warning: image {} is left out, its file {name} cannot be read", i + 1))
    }

    /// the engine `sequence_find_refimage`.
    pub fn find_refimage(&self) -> usize {
        if self.reference_image >= 0 && self.reference_image < self.number {
            return self.reference_image as usize;
        }
        let mut best: i64 = -1;
        for regs in self.regparam.iter().flatten() {
            let Some(first) = regs.first() else { continue };
            let (use_fwhm, mut best_val) = if first.fwhm > 0.0 {
                (true, 1_000_000.0f64)
            } else if first.quality > 0.0 {
                (false, 0.0f64)
            } else {
                continue;
            };
            for (image, r) in regs.iter().enumerate() {
                if !self.imgparam.get(image).map(|p| p.incl).unwrap_or(false) {
                    continue;
                }
                if use_fwhm && r.fwhm > 0.0 && f64::from(r.fwhm) < best_val {
                    best_val = f64::from(r.fwhm);
                    best = image as i64;
                } else if r.quality > 0.0 && r.quality > best_val {
                    best_val = r.quality;
                    best = image as i64;
                }
            }
        }
        if best == -1
            && self.selnum > 0
            && let Some(i) = self.imgparam.iter().position(|p| p.incl)
        {
            best = i as i64;
        }
        if best < 0 { 0 } else { best as usize }
    }

    /// the engine `get_registration_layer` (script mode): first layer holding registration data.
    pub fn registration_layer(&self) -> Option<usize> {
        self.regparam.iter().position(Option::is_some)
    }

    /// Recompute `selnum` from the inclusion flags (the engine `fix_selnum`).
    pub fn fix_selnum(&mut self) {
        self.selnum = self.imgparam.iter().filter(|p| p.incl).count() as i32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is read back from the file is, digit by digit, what was measured.
    #[test]
    fn the_measures_come_back_with_all_their_digits() {
        let mut s = Sequence::new_regular(std::path::PathBuf::from("."), "exact".to_string(), 1, 2, 1);
        s.nb_layers = 1;
        let third = |k: i32| 10f64.powi(k) / 3.0;
        let stats = SeqStats {
            total: 90,
            ngoodpix: 81,
            mean: third(0),
            median: third(-9),
            sigma: third(5),
            mad: third(20),
            location: 0.1 + 0.2,
            scale: -third(-3),
            min: 0.0,
            max: 65535.0,
            norm_value: 1.0,
            ..SeqStats::default()
        };
        let reg = RegParam {
            fwhm: 2.0f32 / 3.0,
            weighted_fwhm: 1e-7f32 / 3.0,
            quality: third(-2),
            h: [1.0 + 1e-13, third(-7), third(3), -third(-7), 1.0, -third(2), third(-12), 0.0, 1.0],
            ..RegParam::default()
        };
        s.stats = vec![vec![Some(stats), None]];
        s.regparam = vec![Some(vec![reg, RegParam::default()])];
        let back = Sequence::parse(&s.to_text(), ".".into()).unwrap();
        assert_eq!(back.stats[0][0], Some(stats));
        let read = back.regparam[0].as_ref().unwrap()[0];
        assert_eq!((read.h, read.quality, read.fwhm, read.weighted_fwhm), (reg.h, reg.quality, reg.fwhm, reg.weighted_fwhm));
    }

    #[test]
    fn disto_lines_round_trip() {
        let mut s = Sequence::new_regular(std::path::PathBuf::from("."), "distoround".to_string(), 1, 3, 1);
        s.nb_layers = 1;
        s.set_distoparam(0, Some(DistoParam { source: DistoSource::File, filename: Some("mastersolo.fit".to_string()), velocity: None }));
        assert_eq!(s.extra_lines, vec!["D* 2 mastersolo.fit".to_string()]);
        let p = s.distoparam(0).unwrap();
        assert_eq!(p.source, DistoSource::File);
        assert_eq!(p.filename.as_deref(), Some("mastersolo.fit"));
        s.set_distoparam(
            0,
            Some(DistoParam { source: DistoSource::FileComet, filename: Some("m.fit".to_string()), velocity: Some((1.2345, -0.5)) }),
        );
        assert_eq!(s.extra_lines, vec!["D* 5 1.235 -0.500 m.fit".to_string()]);
        let p = s.distoparam(0).unwrap();
        // %.3f of writeseqfile keeps three decimals
        assert_eq!(p.velocity, Some((1.235_f32, -0.5_f32)));
        assert_eq!(parse_disto_line("D1 4"), Some((1, DistoParam { source: DistoSource::Files, filename: None, velocity: None })));
        s.set_distoparam(0, None);
        assert!(s.distoparam(0).is_none());
    }

    const PIPELINE_SEQ: &str = "#Pipeline sequence file. Contains list of images, selection, registration data and statistics
#S 'sequence_name' start_index nb_images nb_selected fixed_len reference_image version variable_size fz_flag drizzle
S 'lf_' 1 3 3 5 -1 8 0 0 0
L 1
I 1 1
I 2 1
I 3 0
R0 2.5 2.6 0.9 0 0.1 120 H 1 0 3.5 0 1 -2 0 0 1 P 41.5 39.25
R0 2.4 2.5 0.91 0 0.1 125 H 1 0 0 0 1 0 0 0 1 P 40 40
R0 0 0 0 0 0 0 H 1 0 0 0 1 0 0 0 1 P 0 0
M0-0 768 768 0.195119 0.195816 0.0469824 -999999 0.0309794 -999999 0.195816 0.0469587 0.0374281 0.326846 1 0.0467828
";

    #[test]
    fn round_trips_a_sequence_file_byte_for_byte() {
        let s = Sequence::parse(PIPELINE_SEQ, PathBuf::from("/tmp")).unwrap_or_else(|_| Sequence::new_regular("/", "x", 1, 1, 5));
        assert_eq!(s.name, "lf_");
        assert_eq!((s.beg, s.number, s.selnum, s.fixed, s.reference_image), (1, 3, 3, 5, -1));
        assert!(!s.imgparam[2].incl);
        assert_eq!(s.regparam[0].as_ref().map(|r| r[0].translation()), Some((3.5, -2.0)));
        assert_eq!(s.stats[0][0].map(|m| m.median), Some(0.195816));
        assert_eq!(s.regparam[0].as_ref().map(|r| (r[0].psf_flux, r[0].psf_mean_flux)), Some((41.5, 39.25)));
        assert_eq!(s.to_text(), PIPELINE_SEQ);
        // format 6 has no PSF terms: they read as 0 and the file is written in format 8
        let old =
            PIPELINE_SEQ.replace(" -1 8 0 0 0", " -1 6 0 0 0").replace(" P 41.5 39.25", "").replace(" P 40 40", "").replace(" P 0 0", "");
        let s = Sequence::parse(&old, PathBuf::from("/tmp")).expect("format 6 parses");
        assert_eq!(s.regparam[0].as_ref().map(|r| (r[0].psf_flux, r[0].psf_mean_flux)), Some((0.0, 0.0)));
        // format 8 without its P terms is malformed
        assert!(Sequence::parse(&old.replace(" -1 6 0 0 0", " -1 8 0 0 0"), PathBuf::from("/tmp")).is_err());
        assert_eq!(s.image_basename(1).as_deref(), Some("lf_00002"));
        assert_eq!(s.find_refimage(), 1);
        assert_eq!(s.registration_layer(), Some(0));
    }

    #[test]
    fn rejects_malformed_files() {
        assert!(Sequence::parse("L 1\n", PathBuf::new()).is_err());
        assert!(Sequence::parse("S 'a' 1 0 0 5 -1 6 0 0 0\n", PathBuf::new()).is_err());
        assert!(Sequence::parse("S 'a' 1 2 2 5 -1 6 0 0 0\nL 1\nI 1 1\n", PathBuf::new()).is_err());
        // Master io/seqfile.c: more I lines than declared -> error.
        assert!(Sequence::parse("S 'a' 1 1 1 5 -1 6 0 0 0\nL 1\nI 1 1\nI 2 1\n", PathBuf::new()).is_err());
        // Malformed `E` lines (missing trailing ints/empty path) -> error.
        assert!(Sequence::parse("S 'a' 1 1 1 5 -1 6 0 0 0\nL 1\nI 1 1\nE ref.fit 1 250\n", PathBuf::new()).is_err());
        assert!(Sequence::parse("S 'a' 1 1 1 5 -1 6 0 0 0\nL 1\nI 1 1\nE  1 250 125\n", PathBuf::new()).is_err());
    }

    /// Master io/seqfile.c: stats whose image or layer index is out of range are dropped
    /// (CFA opened as mono, bogus layer number) instead of failing the whole parse.
    #[test]
    fn drops_out_of_range_stats_lines() {
        let s = Sequence::parse("S 'a' 1 1 1 5 -1 6 0 0 0\nL 1\nI 1 1\nM0-7 1 1 1 1 1 1 1 1 1 1 1 1 1 1\n", PathBuf::new())
            .expect("out-of-range stats index is tolerated");
        assert!(s.stats[0][0].is_none());
        // Valid stats of image 0 still land.
        let s = Sequence::parse(
            "S 'a' 1 2 2 5 -1 6 0 0 0\nL 1\nI 1 1\nI 2 1\nM0-0 1 1 1 1 1 1 1 1 1 1 1 1 1 1\nM0-7 1 1 1 1 1 1 1 1 1 1 1 1 1 1\n",
            PathBuf::new(),
        )
        .unwrap();
        assert!(s.stats[0][0].is_some() && s.stats[0][1].is_none());
    }

    /// `E` line of master writeseqfile/readseqfile: external reference, the path may
    /// contain spaces; the three trailing ints are active and the reference size.
    #[test]
    fn external_reference_line_round_trips() {
        let text = "S 'a' 1 1 1 5 -1 8 0 0 0\nL 1\nI 1 1\nE /home/me/my refs/ref frame.fit 1 250 125\n";
        let s = Sequence::parse(text, PathBuf::new()).expect("E line parses");
        assert!(s.ext_ref);
        assert_eq!(s.ext_ref_path.as_deref(), Some("/home/me/my refs/ref frame.fit"));
        assert_eq!((s.ext_ref_rx, s.ext_ref_ry), (250, 125));
        // Strip the two header lines (`to_text` always writes them).
        let full = s.to_text();
        let body = &full[full.find("\nS '").map(|i| i + 1).unwrap_or(0)..];
        assert_eq!(body, text);
        // Inactive flag.
        let text = "S 'a' 1 1 1 5 -1 6 0 0 0\nL 1\nI 1 1\nE ref.fit 0 250 125\n";
        let s = Sequence::parse(text, PathBuf::new()).unwrap();
        assert!(!s.ext_ref && s.ext_ref_path.as_deref() == Some("ref.fit"));
        // Without ext_ref_path no E line is written.
        let s = Sequence::parse("S 'a' 1 1 1 5 -1 6 0 0 0\nL 1\nI 1 1\n", PathBuf::new()).unwrap();
        assert!(!s.to_text().contains("\nE "));
    }
}
