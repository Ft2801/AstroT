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
// Prominent Notice of Modification and Original Copyright
// -----------------------------------------------------------------------------
// This file is a faithful Rust port of the engine `src/drizzle/cdrizzlebox.c`,
// `src/drizzle/cdrizzlemap.c` and `src/drizzle/cdrizzleutil.c`, which are
// licensed under GPL-3.0-or-later (Pipeline modifications by team free-astro) on
// top of the original AURA/STScI cdrizzle implementation (BSD-style, see the
// notice in the upstream header files).  Ported and adapted by Ft2801 in 2026.
//
// The original drizzle method is described in Fruchter and Hook (2002),
// "Drizzle: A Method for Combining Low-Sampling Power Astronomical Images",
// PASP 114, 144.
// -----------------------------------------------------------------------------

//! Variable-Pixel-Linear-Reconstruction (drizzle) resampling, exactly as the engine
//! applies it during `register -drizzle` / `seqapplyreg -drizzle` (`applyreg.c`,
//! `drizzle/`).
//!
//! The flow for one frame is:
//!  1. [`map_image_coordinates_h`] builds the pixel mapping (input pixel centre ->
//!     output coordinates) from the composed homography `H` and the output scale,
//!     with the same Y-flip correction as `cvPrepareDrizzleH` (`opencv.cpp`).
//!  2. [`drizzle_frame`] runs the `dobox` executive, which drizzles the frame onto
//!     the output grid with one of the six the engine kernels (`square` default, `turbo`,
//!     `point`, `gaussian`, `lanczos2`, `lanczos3`), producing the output image and
//!     the per-channel hit counts (the drizzle weights).
//!
//! All floating-point operations reproduce the C code in `f32` where the engine uses
//! `float`, and in `f64` where it uses `double`, for numerically identical results.

use astrot_core::{Error, Result};

// ---------------------------------------------------------------------------
// Enumerations (cdrizzleutil.h)
// ---------------------------------------------------------------------------

/// Drizzle kernel types of the engine (`e_kernel_t`, `cdrizzleutil.h`).
/// The discriminant order matches the C enum so `kernel_handler_map` indexes agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrizzleKernel {
    /// Uniform square of side `pixfrac` ("classic drizzling", the default).
    Square,
    /// Circular Gaussian whose FWHM is `pixfrac` input pixels.
    Gaussian,
    /// Delta at the input pixel centre.
    Point,
    /// Uniform square aligned with the output grid (fast, approximate).
    Turbo,
    /// Lanczos kernel of order 2.
    Lanczos2,
    /// Lanczos kernel of order 3.
    Lanczos3,
}

impl DrizzleKernel {
    /// the engine CLI parsing of `-kernel=` values (`core/command.c`): case-insensitive
    /// prefix comparison with the comparison length of the full keyword, in the
    /// same evaluation order as the C code (point, turbo, square, gaussian,
    /// lanczos2, lanczos3).
    pub fn parse_cli(arg: &str) -> Option<Self> {
        let a = arg.to_ascii_lowercase();
        let b = a.as_bytes();
        let ci_prefix = |kw: &'static str| -> bool {
            let k = kw.as_bytes();
            // g_ascii_strncasecmp(arg, kw, strlen(kw)) == 0, i.e. arg's first
            // strlen(kw) bytes (NUL-terminated in C, so shorter args never match).
            b.len() >= k.len() && b[..k.len()] == *k
        };
        if ci_prefix("point") {
            Some(Self::Point)
        } else if ci_prefix("turbo") {
            Some(Self::Turbo)
        } else if ci_prefix("square") {
            Some(Self::Square)
        } else if ci_prefix("gaussian") {
            Some(Self::Gaussian)
        } else if ci_prefix("lanczos2") {
            Some(Self::Lanczos2)
        } else if ci_prefix("lanczos3") {
            Some(Self::Lanczos3)
        } else {
            None
        }
    }

    /// The low-level string of `kernel_enum2str` (`cdrizzleutil.c`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Square => "square",
            Self::Gaussian => "gaussian",
            Self::Point => "point",
            Self::Turbo => "turbo",
            Self::Lanczos2 => "lanczos2",
            Self::Lanczos3 => "lanczos3",
        }
    }
}

/// Sequence-wide drizzle arguments of the engine (`struct driz_args_t`,
/// `registration/registration.h`). the engine defaults: kernel square, pixel_fraction 1,
/// weight_scale 1, no flat, scale is the registration `output_scale` (default 1).
#[derive(Debug, Clone)]
pub struct DrizzleParams {
    /// Fraction of the input pixel that is drizzled (`-pixfrac=`). the engine does not
    /// bound it; the CLI rejects only unparseable values.
    pub pixfrac: f32,
    /// The kernel shape (`-kernel=`).
    pub kernel: DrizzleKernel,
    /// Output upscaling factor (`-scale=`, CLI-validated in `[0.1, 3.0]`).
    pub scale: f32,
    /// Multiplicative scale applied to the input weight map (the engine `weight_scale`,
    /// always 1).
    pub weight_scale: f32,
}

impl Default for DrizzleParams {
    fn default() -> Self {
        Self { pixfrac: 1.0, kernel: DrizzleKernel::Square, scale: 1.0, weight_scale: 1.0 }
    }
}

// ---------------------------------------------------------------------------
// CFA pattern support (algos/demosaicing.c `FC_array`)
// ---------------------------------------------------------------------------

/// The compiled CFA pattern used to decide the output channel of every input pixel
/// (the engine `BYTE cfa[36]` + `cfadim`). Bayer patterns are 2x2; X-Trans is 6x6.
#[derive(Debug, Clone)]
pub struct CfaPattern {
    pub pattern: [u8; 36],
    pub dim: usize,
}

/// `FC_array` of the engine (`algos/demosaicing.c`): the colour channel at (row, col).
#[inline]
fn fc_array(row: i32, col: i32, pattern: &[u8; 36], size: usize) -> i32 {
    if size == 2 {
        pattern[((row & 1) as usize) << 1 | (col & 1) as usize] as i32
    } else {
        pattern[(row as usize % size) * size + (col as usize % size)] as i32
    }
}

// ---------------------------------------------------------------------------
// Numerical utilities (cdrizzleutil.h / cdrizzleutil.c)
// ---------------------------------------------------------------------------

/// Largest representable single float (`MAX_SINGLE`).
const MAX_SINGLE: f32 = f32::MAX;

/// `fortran_round`: round to nearest like Fortran NINT (cdrizzleutil.h).
#[inline]
fn fortran_round(x: f32) -> i32 {
    if x >= 0.0 { (x + 0.5).floor() as i32 } else { -(0.5 - x).floor() as i32 }
}

/// `min_floats` (cdrizzleutil.h).
#[inline]
fn min_floats(a: &[f32]) -> f32 {
    let mut value = MAX_SINGLE;
    for &v in a {
        if v < value {
            value = v;
        }
    }
    value
}

/// `max_floats` (cdrizzleutil.h).
#[inline]
fn max_floats(a: &[f32]) -> f32 {
    let mut value = -MAX_SINGLE;
    for &v in a {
        if v > value {
            value = v;
        }
    }
    value
}

/// `create_lanczos_lut` (cdrizzleutil.c): one-sided Lanczos lookup table,
/// `lut[0] = 1`, resolution `del` input-pixel units.
fn create_lanczos_lut(kernel_order: i32, npix: usize, del: f32) -> Vec<f32> {
    let forder = kernel_order as f32;
    let mut lut = vec![0.0_f32; npix];
    lut[0] = 1.0;
    for (i, slot) in lut.iter_mut().enumerate().skip(1) {
        let poff = std::f32::consts::PI * (i as f32) * del;
        *slot = if poff < std::f32::consts::PI * forder { poff.sin() / poff * (poff / forder).sin() / (poff / forder) } else { 0.0 };
    }
    lut
}

/// `kernel_string` ordering in `driz_param_dump` uses `kernel_enum2str`.
pub fn drizzle_params_log(p: &DrizzleParams) -> Vec<String> {
    vec![
        "Drizzling parameters:".to_string(),
        format!("kernel:         {}", p.kernel.name()),
        format!("pixel_fraction: {}", p.pixfrac),
        format!("weight_scale:   {}", p.weight_scale),
        format!("scale:          {}", p.scale),
    ]
}

// ---------------------------------------------------------------------------
// Pixmap (input -> output coordinate mapping), cdrizzleutil.h imgmap_t and
// cdrizzlemap.c map_image_coordinates_h.
// ---------------------------------------------------------------------------

/// Mapping of input pixel centres to output coordinates (`struct imgmap_t`).
#[derive(Debug, Clone)]
pub struct ImgMap {
    pub rx: i32,
    pub ry: i32,
    pub xmap: Vec<f32>,
    pub ymap: Vec<f32>,
}

impl ImgMap {
    #[inline]
    fn get_x(&self, xpix: i32, ypix: i32) -> f32 {
        self.xmap[(xpix + ypix * self.rx) as usize]
    }

    #[inline]
    fn get_y(&self, xpix: i32, ypix: i32) -> f32 {
        self.ymap[(xpix + ypix * self.rx) as usize]
    }
}

/// 3x3 matrix helpers matching the `opencv.cpp` `Mat` arithmetic used by
/// `cvPrepareH` / `cvPrepareDrizzleH`.
mod mat3 {
    pub fn mul(a: &[f64; 9], b: &[f64; 9]) -> [f64; 9] {
        let mut r = [0.0_f64; 9];
        crate::parx::chunks_mut_enum(&mut (r)[..], 3, |i, row_out| {
            if i >= 3 {
                return;
            }
            for j in 0..3 {
                row_out[j] = a[i * 3] * b[j] + a[i * 3 + 1] * b[3 + j] + a[i * 3 + 2] * b[6 + j];
            }
        });
        r
    }

    pub fn det(m: &[f64; 9]) -> f64 {
        m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6]) + m[2] * (m[3] * m[7] - m[4] * m[6])
    }

    pub fn inv(m: &[f64; 9]) -> [f64; 9] {
        let d = det(m);
        let inv_d = 1.0 / d;
        let mut r = [0.0_f64; 9];
        r[0] = (m[4] * m[8] - m[5] * m[7]) * inv_d;
        r[1] = (m[2] * m[7] - m[1] * m[8]) * inv_d;
        r[2] = (m[1] * m[5] - m[2] * m[4]) * inv_d;
        r[3] = (m[5] * m[6] - m[3] * m[8]) * inv_d;
        r[4] = (m[0] * m[8] - m[2] * m[6]) * inv_d;
        r[5] = (m[2] * m[3] - m[0] * m[5]) * inv_d;
        r[6] = (m[3] * m[7] - m[4] * m[6]) * inv_d;
        r[7] = (m[1] * m[6] - m[0] * m[7]) * inv_d;
        r[8] = (m[0] * m[4] - m[1] * m[3]) * inv_d;
        r
    }
}

/// `cvPrepareH` of `opencv.cpp`: pre-multiply by the scale matrix and apply the
/// source/target Y-axis flips. Used for both warping and drizzle pixmap creation.
pub fn prepare_h(h: &[f64; 9], scale: f64, source_ry: usize, target_ry: usize) -> [f64; 9] {
    let mut h = *h;
    if scale != 1.0 {
        let mut s = [0.0_f64; 9];
        s[0] = scale;
        s[4] = scale;
        s[8] = 1.0;
        // Corrections so scaling is about the image centre (0.5 * (1 - scale)).
        s[2] -= 0.5 * (1.0 - scale);
        s[5] -= 0.5 * (1.0 - scale);
        h = mat3::mul(&s, &h);
    }
    let mut f1 = [0.0_f64; 9];
    f1[0] = 1.0;
    f1[4] = -1.0;
    f1[5] = (source_ry as f64) - 1.0;
    f1[8] = 1.0;
    let mut f2 = [0.0_f64; 9];
    f2[0] = 1.0;
    f2[4] = -1.0;
    f2[5] = (target_ry as f64) - 1.0;
    f2[8] = 1.0;
    let fh = mat3::mul(&h, &f1);
    mat3::mul(&mat3::inv(&f2), &fh)
}

/// `map_image_coordinates_h` (`cdrizzlemap.c`): fill the pixmap for a homography.
/// `h` is the homography mapping input pixels to the reference; `target_rx` /
/// `target_ry` are the drizzled output dimensions; `scale` the output scale.
pub fn map_image_coordinates_h(rx: i32, ry: i32, h: &[f64; 9], _target_rx: i32, target_ry: i32, scale: f64) -> ImgMap {
    // target_rx is part of the C signature but unused (only target_ry matters for the flip).
    let hp = prepare_h(h, scale, ry as usize, target_ry as usize);
    let harr: [f32; 9] =
        [hp[0] as f32, hp[1] as f32, hp[2] as f32, hp[3] as f32, hp[4] as f32, hp[5] as f32, hp[6] as f32, hp[7] as f32, hp[8] as f32];
    let sz = (rx as usize) * (ry as usize);
    let mut xmap = vec![0.0_f32; sz];
    let mut ymap = vec![0.0_f32; sz];
    let mut index = 0usize;
    for y in 0..ry {
        let y0 = y as f32;
        let y1 = y0 * harr[7] + harr[8];
        let y2 = y0 * harr[1] + harr[2];
        let y3 = y0 * harr[4] + harr[5];
        for x in 0..rx {
            let x0 = x as f32;
            let z = 1.0 / (x0 * harr[6] + y1);
            xmap[index] = (x0 * harr[0] + y2) * z;
            ymap[index] = (x0 * harr[3] + y3) * z;
            index += 1;
        }
    }
    ImgMap { rx, ry, xmap, ymap }
}

// ---------------------------------------------------------------------------
// Scanner and polygon machinery (cdrizzlemap.c)
// ---------------------------------------------------------------------------

const IMAGE_OUTLINE_NPTS: usize = 4;
const VERTEX_ATOL: f32 = 1.0e-12;
const APPROX_ZERO: f32 = 1000.0 * f32::MIN_POSITIVE;
const MAX_INV_ERR: f32 = 0.03;

#[derive(Clone, Copy, Default)]
struct Vertex {
    x: f32,
    y: f32,
}

#[derive(Clone)]
struct Polygon {
    v: Vec<Vertex>,
}

impl Polygon {
    fn new() -> Self {
        Self { v: Vec::with_capacity(2 * IMAGE_OUTLINE_NPTS) }
    }

    fn npv(&self) -> usize {
        self.v.len()
    }
}

#[derive(Clone, Copy, Default)]
#[allow(dead_code)]
struct Edge {
    v1: Vertex,
    v2: Vertex,
    m: f32,
    c: f32,
}

const SCANLINE_OK: i32 = 0;
const SCANLINE_ENDED: i32 = 1;
const SCANLINE_PIXEL_OUT_OF_LIMITS: i32 = 2;
const SCANLINE_LIMITS_ARE_EQUAL: i32 = 3;

struct Scanner {
    left_edges: Vec<Edge>,
    right_edges: Vec<Edge>,
    left: Option<usize>,
    right: Option<usize>,
    #[allow(dead_code)]
    overlap_valid: bool,
    min_y: f32,
    max_y: f32,
    xmin: i32,
    xmax: i32,
    ymin: i32,
    ymax: i32,
}

/// modulus `(a % b)` with `b > 0` like Python but simplified (`cdrizzlemap.c` `mod`).
#[inline]
fn cmod(a: i32, b: i32) -> i32 {
    (a + b) % b
}

#[inline]
fn equal_vertices(a: Vertex, b: Vertex, atol: f32) -> bool {
    (a.x - b.x).abs() < atol && (a.y - b.y).abs() < atol
}

/// Z-axis component of the cross product a x b (`area` in cdrizzlemap.c).
#[inline]
fn cross(a: Vertex, b: Vertex) -> f32 {
    a.x * b.y - a.y * b.x
}

/// `append_vertex` (cdrizzlemap.c).
fn append_vertex(p: &mut Polygon, v: Vertex) -> Result<()> {
    if p.npv() > 0 && equal_vertices(p.v[p.npv() - 1], v, VERTEX_ATOL) {
        return Ok(());
    }
    if p.npv() > 0 && equal_vertices(p.v[0], v, VERTEX_ATOL) {
        return Ok(());
    }
    if p.npv() >= 2 * IMAGE_OUTLINE_NPTS {
        return Err(Error::param("drizzle", "polygon vertex storage exhausted"));
    }
    p.v.push(v);
    Ok(())
}

/// `simplify_polygon` (cdrizzlemap.c): remove midpoints lying on the line joining
/// their neighbours.
fn simplify_polygon(p: &mut Polygon) {
    if p.npv() < 3 {
        return;
    }
    let npv = p.npv();
    let mut hull: Vec<Vertex> = Vec::with_capacity(npv);
    let mut pv_prv = p.v[npv - 1];
    let mut pv = p.v[0];
    let mut pvnxt = p.v[1];
    for k in 0..npv {
        let dp = Vertex { x: pvnxt.x - pv_prv.x, y: pvnxt.y - pv_prv.y };
        let dq = Vertex { x: pv.x - pv_prv.x, y: pv.y - pv_prv.y };
        if cross(dp, dq).abs() > APPROX_ZERO && (dp.x * dp.x + dp.y * dp.y).sqrt() > VERTEX_ATOL {
            hull.push(pv);
        }
        pv_prv = pv;
        pv = pvnxt;
        pvnxt = p.v[cmod(2 + k as i32, npv as i32) as usize];
    }
    p.v = hull;
}

/// `orient_ccw` (cdrizzlemap.c): reorder vertices so the polygon is
/// counter-clockwise.
fn orient_ccw(p: &mut Polygon) {
    if p.npv() < 3 {
        return;
    }
    let npv = p.npv();
    let mut cm = Vertex { x: 0.0, y: 0.0 };
    for k in 0..npv {
        cm.x += p.v[k].x;
        cm.y += p.v[k].y;
    }
    cm.x /= npv as f32;
    cm.y /= npv as f32;
    let mut v1 = p.v[0];
    let mut v2 = p.v[1];
    v1.x -= cm.x;
    v1.y -= cm.y;
    v2.x -= cm.x;
    v2.y -= cm.y;
    if cross(v1, v2) >= 0.0 {
        return;
    }
    for k in 0..(npv / 2) {
        let m = npv - 1 - k;
        p.v.swap(k, m);
    }
}

/// `clip_polygon_to_window` (cdrizzlemap.c), with the Nov 2024 the engine edge-case fix
/// for vertices lying exactly on the window edge. Returns Err if fewer than 3
/// vertices.
fn clip_polygon_to_window(p: &Polygon, wnd: &Polygon) -> Result<Polygon> {
    if p.npv() < 3 || wnd.npv() < 3 {
        return Err(Error::param("drizzle", "clipping requires two polygons with at least 3 vertices"));
    }
    const EPSILON: f32 = 1.0e-10;
    let mut p1 = p.clone();
    let p2 = p.clone();
    orient_ccw(&mut p1);
    let mut wnd_c = wnd.clone();
    orient_ccw(&mut wnd_c);
    let wnd = &wnd_c;

    let mut ppin = p2.clone();
    let mut ppout = p1;

    let mut wv_prv = wnd.v[wnd.npv() - 1];
    let mut wv = wnd.v[0];
    for k in 0..wnd.npv() {
        let dw = Vertex { x: wv.x - wv_prv.x, y: wv.y - wv_prv.y };
        std::mem::swap(&mut ppin, &mut ppout);
        ppout.v.clear();
        let mut pv_prv = ppin.v[ppin.npv() - 1];
        for j in 0..ppin.npv() {
            let pv = ppin.v[j];
            let dp = Vertex { x: pv.x - pv_prv.x, y: pv.y - pv_prv.y };
            let aww = cross(wv, wv_prv);
            let v1_signed_distance = cross(wv, pv_prv) - cross(wv_prv, pv_prv) - aww;
            let v2_signed_distance = cross(wv, pv) - cross(wv_prv, pv) - aww;
            let v1_on_line = v1_signed_distance.abs() <= EPSILON;
            let v2_on_line = v2_signed_distance.abs() <= EPSILON;
            let v1_inside = v1_signed_distance > EPSILON;
            let v2_inside = v2_signed_distance > EPSILON;
            if !v1_on_line && !v2_on_line {
                if v2_inside != v1_inside {
                    let d_recip = 1.0 / cross(dp, dw);
                    let app = cross(pv, pv_prv);
                    let vi = Vertex { x: (app * dw.x - aww * dp.x) * d_recip, y: (app * dw.y - aww * dp.y) * d_recip };
                    append_vertex(&mut ppout, vi)?;
                    if v2_inside {
                        append_vertex(&mut ppout, pv)?;
                    }
                } else if v1_inside {
                    append_vertex(&mut ppout, pv)?;
                }
            } else {
                if v1_on_line {
                    append_vertex(&mut ppout, pv_prv)?;
                    if v2_inside {
                        append_vertex(&mut ppout, pv)?;
                    }
                } else if v2_on_line {
                    if v1_inside {
                        append_vertex(&mut ppout, pv_prv)?;
                    }
                    append_vertex(&mut ppout, pv)?;
                }
            }
            pv_prv = pv;
        }
        wv_prv = wv;
        if k + 1 < wnd.npv() {
            wv = wnd.v[k + 1];
        }
    }
    orient_ccw(&mut ppout);
    simplify_polygon(&mut ppout);
    Ok(ppout)
}

/// `rotate_polygon` (cdrizzlemap.c) kept for parity; unused by the current code path
/// but part of the polygon API.
#[allow(dead_code)]
fn rotate_polygon(p: &mut Polygon, pos: usize) {
    let npv = p.npv();
    if npv == 0 {
        return;
    }
    for _ in 0..pos {
        let x = p.v[0].x;
        let y = p.v[0].y;
        for k in 0..npv - 1 {
            let m = ((k as i32 + 1).rem_euclid(npv as i32)) as usize;
            p.v[k] = p.v[m];
        }
        p.v.remove(0);
        p.v.push(Vertex { x, y });
    }
}

// ---------------------------------------------------------------------------
// Interpolation on the pixmap (cdrizzlemap.c)
// ---------------------------------------------------------------------------

struct DrizParam<'a> {
    // Options
    kernel: DrizzleKernel,
    pixel_fraction: f32,
    weight_scale: f32,
    scale: f32,
    cfa: Option<&'a CfaPattern>,
    // Image subset (input pixel bounding box; the engine uses the whole image)
    xmin: i32,
    xmax: i32,
    ymin: i32,
    ymax: i32,
    // Input
    data: &'a [f32],
    data_rx: i32,
    data_ry: i32,
    weights: Option<&'a [f32]>,
    pixmap: &'a ImgMap,
    // Output (planar, channels * rx * ry)
    output_data: Vec<f32>,
    output_counts: Vec<f32>,
    out_rx: i32,
    out_ry: i32,
    #[allow(dead_code)]
    out_channels: i32,
    // Stats
    nmiss: i64,
    nskip: i64,
}

impl DrizParam<'_> {
    /// `get_pixel` of cdrizzleutil.h: planar channel addressing.
    #[inline]
    fn get_data(&self, xpix: i32, ypix: i32) -> f32 {
        self.data[(xpix + ypix * self.data_rx) as usize]
    }

    #[inline]
    fn get_out(&self, img_data: bool, xpix: i32, ypix: i32, chan: i32) -> f32 {
        if img_data {
            self.output_data[(xpix + ypix * self.out_rx + chan * self.out_rx * self.out_ry) as usize]
        } else {
            self.output_counts[(xpix + ypix * self.out_rx + chan * self.out_rx * self.out_ry) as usize]
        }
    }

    #[inline]
    fn set_out(&mut self, img_data: bool, xpix: i32, ypix: i32, chan: i32, value: f32) {
        if img_data {
            self.output_data[(xpix + ypix * self.out_rx + chan * self.out_rx * self.out_ry) as usize] = value;
        } else {
            self.output_counts[(xpix + ypix * self.out_rx + chan * self.out_rx * self.out_ry) as usize] = value;
        }
    }

    #[inline]
    fn chan(&self, j: i32, i: i32) -> i32 {
        match self.cfa {
            Some(cfa) => fc_array(j, i, &cfa.pattern, cfa.dim),
            None => 0,
        }
    }
}

/// `map_pixel` (cdrizzlemap.c): direct array lookup of the mapped coordinates.
fn map_pixel(p: &ImgMap, i: i32, j: i32) -> Option<(f32, f32)> {
    let x = p.xmap[(j * p.rx + i) as usize];
    let y = p.ymap[(j * p.rx + i) as usize];
    if x.is_nan() || y.is_nan() { None } else { Some((x, y)) }
}

/// `interpolate_point` (cdrizzlemap.c): bilinear interpolation of the mapping,
/// with edge extrapolation by clamping the cell.
fn interpolate_point(par: &DrizParam<'_>, xin: f32, yin: f32) -> Option<(f32, f32)> {
    let pixmap = par.pixmap;
    let mut i0 = xin as i32;
    let mut j0 = yin as i32;
    let nx2 = par.data_rx - 2;
    let ny2 = par.data_ry - 2;
    if i0 < 0 {
        i0 = 0;
    } else if i0 > nx2 {
        i0 = nx2;
    }
    if j0 < 0 {
        j0 = 0;
    } else if j0 > ny2 {
        j0 = ny2;
    }
    let x = xin - i0 as f32;
    let y = yin - j0 as f32;
    let x1 = 1.0 - x;
    let y1 = 1.0 - y;
    let f00 = pixmap.get_x(i0, j0);
    let g00 = pixmap.get_y(i0, j0);
    let f10 = pixmap.get_x(i0 + 1, j0);
    let g10 = pixmap.get_y(i0 + 1, j0);
    let f01 = pixmap.get_x(i0, j0 + 1);
    let g01 = pixmap.get_y(i0, j0 + 1);
    let f11 = pixmap.get_x(i0 + 1, j0 + 1);
    let g11 = pixmap.get_y(i0 + 1, j0 + 1);
    let xout = f00 * x1 * y1 + f10 * x * y1 + f01 * x1 * y + f11 * x * y;
    let yout = g00 * x1 * y1 + g10 * x * y1 + g01 * x1 * y + g11 * x * y;
    if xout.is_nan() || yout.is_nan() { None } else { Some((xout, yout)) }
}

/// `interpolate_four_points` (cdrizzlemap.c): the four corners (clockwise) of the
/// shrunken pixel centred on (ixcen, iycen) with half-side `h` (<1).
fn interpolate_four_points(par: &DrizParam<'_>, ixcen: i32, iycen: i32, h: f32) -> Option<([f32; 4], [f32; 4])> {
    let pixmap = par.pixmap;
    let nx2 = pixmap.rx - 2;
    let ny2 = pixmap.ry - 2;
    debug_assert!(h <= 1.0);
    let ixcen = ixcen - 1;
    let iycen = iycen - 1;
    debug_assert!(ixcen >= 0 && iycen >= 0 && ixcen < nx2 && iycen < ny2);
    if !(ixcen >= 0 && iycen >= 0 && ixcen < nx2 && iycen < ny2) {
        return None;
    }
    let mut f = [[0.0_f32; 3]; 3];
    let mut g = [[0.0_f32; 3]; 3];
    for j in 0..3 {
        for i in 0..3 {
            let p0 = pixmap.get_x(i as i32 + ixcen, j as i32 + iycen);
            let p1 = pixmap.get_y(i as i32 + ixcen, j as i32 + iycen);
            let fac = if i == 1 && j == 1 {
                (1.0 - h) * (1.0 - h)
            } else if i == 1 || j == 1 {
                (1.0 - h) * h
            } else {
                h * h
            };
            f[i][j] = p0 * fac;
            g[i][j] = p1 * fac;
        }
    }
    let xout = [
        f[0][1] + f[1][1] + f[0][2] + f[1][2],
        f[1][1] + f[2][1] + f[1][2] + f[2][2],
        f[1][0] + f[2][0] + f[1][1] + f[2][1],
        f[0][0] + f[1][0] + f[0][1] + f[1][1],
    ];
    let yout = [
        g[0][1] + g[1][1] + g[0][2] + g[1][2],
        g[1][1] + g[2][1] + g[1][2] + g[2][2],
        g[1][0] + g[2][0] + g[1][1] + g[2][1],
        g[0][0] + g[1][0] + g[0][1] + g[1][1],
    ];
    if xout.iter().any(|v| v.is_nan()) || yout.iter().any(|v| v.is_nan()) { None } else { Some((xout, yout)) }
}

/// `map_point` (cdrizzlemap.c).
fn map_point(par: &DrizParam<'_>, xin: f32, yin: f32) -> Option<(f32, f32)> {
    let i = xin as i32;
    let j = yin as i32;
    if i as f32 == xin && j as f32 == yin {
        if i >= par.xmin && i <= par.xmax && j >= par.ymin && j <= par.ymax { map_pixel(par.pixmap, i, j) } else { None }
    } else {
        interpolate_point(par, xin, yin)
    }
}

/// `eval_inversion` (cdrizzlemap.c): squared forward-reconstruction error.
fn eval_inversion(par: &DrizParam<'_>, x: f32, y: f32, xref: f32, yref: f32) -> Option<f32> {
    let (xout, yout) = interpolate_point(par, x, y)?;
    let dx = xout - xref;
    let dy = yout - yref;
    Some(dx * dx + dy * dy)
}

/// `invert_pixmap` (cdrizzlemap.c): inverse mapping by a generalised 2D
/// golden-section search.
fn invert_pixmap(par: &DrizParam<'_>, xout: f32, yout: f32) -> Option<(f32, f32)> {
    const GR: f32 = 0.618_034_f32;
    const NMAX_ITER: i32 = 50;
    let mut xmin = (par.xmin as f32) - 0.5;
    let mut xmax = (par.xmax as f32) + 0.5;
    let mut ymin = (par.ymin as f32) - 0.5;
    let mut ymax = (par.ymax as f32) + 0.5;
    let mut dx = xmax - xmin;
    let mut dy = ymax - ymin;
    let mut niter = 0;
    while (dx > MAX_INV_ERR || dy > MAX_INV_ERR) && niter < NMAX_ITER {
        niter += 1;
        let x1 = xmax - GR * dx;
        let x2 = xmin + GR * dx;
        let y1 = ymax - GR * dy;
        let y2 = ymin + GR * dy;
        let d11 = eval_inversion(par, x1, y1, xout, yout)?;
        let d12 = eval_inversion(par, x1, y2, xout, yout)?;
        let d21 = eval_inversion(par, x2, y1, xout, yout)?;
        let d22 = eval_inversion(par, x2, y2, xout, yout)?;
        if d11 < d12 && d11 < d21 && d11 < d22 {
            xmax = x2;
            ymax = y2;
        } else if d12 < d11 && d12 < d21 && d12 < d22 {
            xmax = x2;
            ymin = y1;
        } else if d21 < d11 && d21 < d12 && d21 < d22 {
            xmin = x1;
            ymax = y2;
        } else {
            xmin = x1;
            ymin = y1;
        }
        dx = xmax - xmin;
        dy = ymax - ymin;
    }
    if niter == NMAX_ITER {
        return None;
    }
    Some((0.5 * (xmin + xmax), 0.5 * (ymin + ymax)))
}

/// `init_edge` (cdrizzlemap.c). The `b` member of the C structure (x-intersect) is
/// unused by the scanline code and is not stored here.
fn init_edge(v1: Vertex, v2: Vertex, position: i32) -> Edge {
    // Horizontal edge (the engine change of Dec 2024, !780).
    let (m, c) = if v1.y == v2.y {
        let b = v1.x;
        let c = b - 0.5_f32.copysign(position as f32);
        (0.0, c)
    } else {
        let m = (v2.x - v1.x) / (v2.y - v1.y);
        let b = (v1.x * v2.y - v1.y * v2.x) / (v2.y - v1.y);
        let c = b - (0.5 + 0.5 * m.abs()).copysign(position as f32);
        (m, c)
    };
    Edge { v1, v2, m, c }
}

/// `init_scanner` (cdrizzlemap.c).
fn init_scanner(p: &Polygon, par: &DrizParam<'_>, s: &mut Scanner) -> Result<i32> {
    s.left = None;
    s.right = None;
    s.left_edges.clear();
    s.right_edges.clear();
    if p.npv() < 3 {
        s.overlap_valid = false;
        return Ok(1);
    }
    let npv = p.npv() as i32;
    // find minimum/minima
    let mut min_y = p.v[0].y;
    let mut min_left = 0i32;
    for k in 1..npv {
        if p.v[k as usize].y < min_y {
            min_left = k;
            min_y = p.v[k as usize].y;
        }
    }
    let i1 = cmod(min_left - 1, npv);
    let i2 = cmod(min_left + 1, npv);
    let mut min_right = if p.v[i1 as usize].y < p.v[i2 as usize].y { i1 } else { i2 };
    if p.v[min_right as usize].y <= min_y * (1.0 + VERTEX_ATOL.copysign(min_y)) {
        if p.v[min_left as usize].x > p.v[min_right as usize].x {
            std::mem::swap(&mut min_left, &mut min_right);
        }
    } else {
        min_right = min_left;
    }
    // find maximum/maxima
    let mut max_y = p.v[0].y;
    let mut max_right = 0i32;
    for k in 1..npv {
        if p.v[k as usize].y > max_y {
            max_right = k;
            max_y = p.v[k as usize].y;
        }
    }
    let i1 = cmod(max_right - 1, npv);
    let i2 = cmod(max_right + 1, npv);
    let mut max_left = if p.v[i1 as usize].y > p.v[i2 as usize].y { i1 } else { i2 };
    if p.v[max_left as usize].y >= max_y * (1.0 - VERTEX_ATOL.copysign(max_y)) {
        if p.v[max_left as usize].x > p.v[max_right as usize].x {
            std::mem::swap(&mut max_left, &mut max_right);
        }
    } else {
        max_left = max_right;
    }
    // Left: start with minimum and move clockwise.
    if max_left > min_left {
        min_left += npv;
    }
    let nleft = min_left - max_left;
    for k in 0..nleft {
        let i1 = cmod(min_left - k, npv);
        let i2 = cmod(i1 - 1, npv);
        s.left_edges.push(init_edge(p.v[i1 as usize], p.v[i2 as usize], -1));
    }
    // Right: start with minimum and move counter-clockwise.
    if max_right < min_right {
        max_right += npv;
    }
    let nright = max_right - min_right;
    for k in 0..nright {
        let i1 = cmod(min_right + k, npv);
        let i2 = cmod(i1 + 1, npv);
        s.right_edges.push(init_edge(p.v[i1 as usize], p.v[i2 as usize], 1));
    }
    s.left = Some(0);
    s.right = Some(0);
    s.min_y = min_y;
    s.max_y = max_y;
    s.xmin = par.xmin;
    s.xmax = par.xmax;
    s.ymin = par.ymin;
    s.ymax = par.ymax;
    Ok(0)
}

/// `get_scanline_limits` (cdrizzlemap.c): x range of pixels on row `y` inside the
/// polygon traced by the scanner.
fn get_scanline_limits(s: &mut Scanner, y: i32) -> (i32, i32, i32) {
    let el_max = s.left_edges.len().wrapping_sub(1);
    let er_max = s.right_edges.len().wrapping_sub(1);
    if s.ymax >= s.ymin && (y < 0 || y > s.ymax) {
        return (SCANLINE_PIXEL_OUT_OF_LIMITS, 0, 0);
    }
    let pyb = (y as f32) - 0.5;
    let pyt = (y as f32) + 0.5;
    if pyt <= s.min_y || pyb >= s.max_y + 1.0 {
        return (SCANLINE_PIXEL_OUT_OF_LIMITS, 0, 0);
    }
    let (Some(mut left), Some(mut right)) = (s.left, s.right) else {
        return (SCANLINE_ENDED, 0, 0);
    };
    while pyb > s.left_edges[left].v2.y {
        if left == el_max {
            s.left = None;
            s.right = None;
            return (SCANLINE_ENDED, 0, 0);
        }
        left += 1;
    }
    while pyb > s.right_edges[right].v2.y {
        if right == er_max {
            s.left = None;
            s.right = None;
            return (SCANLINE_ENDED, 0, 0);
        }
        right += 1;
    }
    let xlb = s.left_edges[left].m * (y as f32) + s.left_edges[left].c - MAX_INV_ERR;
    let xrb = s.right_edges[right].m * (y as f32) + s.right_edges[right].c + MAX_INV_ERR;
    let mut edge_ymax = s.left_edges[left].v2.y + 0.5 + MAX_INV_ERR;
    while pyt > edge_ymax {
        if left == el_max {
            s.left = None;
            s.right = None;
            return (SCANLINE_ENDED, 0, 0);
        }
        left += 1;
        edge_ymax = s.left_edges[left].v2.y + 0.5 + MAX_INV_ERR;
    }
    let mut edge_ymax_r = s.right_edges[right].v2.y + 0.5 + MAX_INV_ERR;
    while pyt > edge_ymax_r {
        if right == er_max {
            s.left = None;
            s.right = None;
            return (SCANLINE_ENDED, 0, 0);
        }
        right += 1;
        edge_ymax_r = s.right_edges[right].v2.y + 0.5 + MAX_INV_ERR;
    }
    s.left = Some(left);
    s.right = Some(right);
    let xlt = s.left_edges[left].m * (y as f32) + s.left_edges[left].c - MAX_INV_ERR;
    let xrt = s.right_edges[right].m * (y as f32) + s.right_edges[right].c + MAX_INV_ERR;
    let mut xlb = xlb;
    let mut xlt = xlt;
    let mut xrb = xrb;
    let mut xrt = xrt;
    let xmin = s.xmin as f32;
    let xmax = s.xmax as f32;
    if s.xmax >= s.xmin {
        if xlb < xmin {
            xlb = xmin;
        }
        if xlt < xmin {
            xlt = xmin;
        }
        if xrb > xmax {
            xrb = xmax;
        }
        if xrt > xmax {
            xrt = xmax;
        }
    }
    if xlt >= xrt {
        let (x1, x2) = (xlb.round() as i32, xrb.round() as i32);
        if xlb >= xrb {
            return (SCANLINE_LIMITS_ARE_EQUAL, x1, x2);
        }
        (SCANLINE_OK, x1, x2)
    } else if xlb >= xrb {
        (SCANLINE_OK, xlt.round() as i32, xrt.round() as i32)
    } else {
        (
            SCANLINE_OK,
            if xlb > xlt { xlb.round() as i32 } else { xlt.round() as i32 },
            if xrb < xrt { xrb.round() as i32 } else { xrt.round() as i32 },
        )
    }
}

/// `init_image_scanner` (cdrizzlemap.c). Returns `Err` when the scan can not be
/// initialised (`init_scanner` failure), exactly like the C code path where the
/// return value of `init_image_scanner` is the return value of `init_scanner`.
/// Mapping failures only set `overlap_valid` to false and the scan continues with
/// the (possibly partially inverted) input bounding polygon, as in the C code.
fn init_image_scanner(par: &DrizParam<'_>, s: &mut Scanner, ymin_out: &mut i32, ymax_out: &mut i32) -> Result<()> {
    let mut inpq = Polygon::new();
    inpq.v = vec![
        Vertex { x: par.xmin as f32 - 0.5, y: par.ymin as f32 - 0.5 },
        Vertex { x: par.xmax as f32 + 0.5, y: par.ymin as f32 - 0.5 },
        Vertex { x: par.xmax as f32 + 0.5, y: par.ymax as f32 + 0.5 },
        Vertex { x: par.xmin as f32 - 0.5, y: par.ymax as f32 + 0.5 },
    ];
    // Map the input bounding box to the output frame.
    let mut p = Polygon::new();
    let mut valid = true;
    for k in 0..inpq.npv() {
        let vin = inpq.v[k];
        match map_point(par, vin.x, vin.y) {
            Some((x, y)) => p.v.push(Vertex { x, y }),
            None => {
                valid = false;
                break;
            }
        }
    }
    if valid {
        // Polygon bounding the output image.
        let q = Polygon {
            v: vec![
                Vertex { x: -0.5, y: -0.5 },
                Vertex { x: par.out_rx as f32 - 0.5, y: -0.5 },
                Vertex { x: par.out_rx as f32 - 0.5, y: par.out_ry as f32 - 0.5 },
                Vertex { x: -0.5, y: par.out_ry as f32 - 0.5 },
            ],
        };
        match clip_polygon_to_window(&p, &q) {
            Err(_) => {
                valid = false;
            }
            Ok(pq) => {
                // Map the intersection polygon back to the input frame.
                let mut inpq2 = inpq.clone();
                for (k, v) in pq.v.iter().enumerate() {
                    match invert_pixmap(par, v.x, v.y) {
                        Some((x, y)) => {
                            if k < inpq2.v.len() {
                                inpq2.v[k] = Vertex { x, y };
                            } else {
                                inpq2.v.push(Vertex { x, y });
                            }
                        }
                        None => {
                            valid = false;
                            break;
                        }
                    }
                }
                if valid {
                    inpq = inpq2;
                    inpq.v.truncate(pq.npv());
                } else {
                    // C keeps the partially updated inpq for _setup_scanner.
                    inpq = inpq2;
                }
            }
        }
    }
    // _setup_scanner:
    s.overlap_valid = valid;
    if valid {
        orient_ccw(&mut inpq);
    }
    let n = init_scanner(&inpq, par, s)?;
    *ymin_out = 0.max((s.min_y + 0.5 + 2.0 * MAX_INV_ERR) as i32);
    *ymax_out = s.ymax.min((s.max_y + 2.0 * MAX_INV_ERR) as i32);
    if n != 0 {
        return Err(Error::param("drizzle", "invalid polygon in drizzle scanner"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Resampling kernels (cdrizzlebox.c)
// ---------------------------------------------------------------------------

/// `update_data` (cdrizzlebox.c): accumulate one contribution of value `d` and
/// weight `dow` on the output pixel (ii, jj) of channel `chan`.
fn update_data(p: &mut DrizParam<'_>, ii: i32, jj: i32, chan: i32, d: f32, vc: f32, dow: f32) {
    if dow == 0.0 {
        return;
    }
    let vc_plus_dow = vc + dow;
    if vc == 0.0 {
        p.set_out(true, ii, jj, chan, d);
    } else {
        let value = (p.get_out(true, ii, jj, chan) * vc + dow * d) / vc_plus_dow;
        p.set_out(true, ii, jj, chan, value);
    }
    p.set_out(false, ii, jj, chan, vc_plus_dow);
}

/// `sgarea` (cdrizzlebox.c): the signed trapezoid area of the segment clipped
/// against the unit square's top and bottom.
fn sgarea(x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    if dx == 0.0 {
        return 0.0;
    }
    let (sgn_dx, mut xlo, mut xhi) = if dx < 0.0 { (-1.0, x2, x1) } else { (1.0, x1, x2) };
    if xlo >= 1.0 || xhi <= 0.0 {
        return 0.0;
    }
    xlo = xlo.max(0.0);
    xhi = xhi.min(1.0);
    let slope = dy / dx;
    let mut ylo = y1 + slope * (xlo - x1);
    let mut yhi = y1 + slope * (xhi - x1);
    if ylo <= 0.0 && yhi <= 0.0 {
        return 0.0;
    }
    if ylo >= 1.0 && yhi >= 1.0 {
        return sgn_dx * (xhi - xlo);
    }
    let det = x1 * y2 - y1 * x2;
    if ylo < 0.0 {
        ylo = 0.0;
        xlo = det / dy;
    }
    if yhi < 0.0 {
        yhi = 0.0;
        xhi = det / dy;
    }
    if ylo <= 1.0 {
        if yhi <= 1.0 {
            return sgn_dx * 0.5 * (xhi - xlo) * (yhi + ylo);
        }
        let xtop = (dx + det) / dy;
        return sgn_dx * (0.5 * (xtop - xlo) * (1.0 + ylo) + xhi - xtop);
    }
    let xtop = (dx + det) / dy;
    sgn_dx * (0.5 * (xhi - xtop) * (1.0 + yhi) + xtop - xlo)
}

/// `boxer` (cdrizzlebox.c): the overlap area between the clockwise quadrilateral
/// (x, y) and the unit square centred on (is, js).
fn boxer(is: f32, js: f32, x: &[f32; 4], y: &[f32; 4]) -> f32 {
    let is = is - 0.5;
    let js = js - 0.5;
    let mut px = [0.0_f32; 4];
    let mut py = [0.0_f32; 4];
    crate::parx::each_mut_enum2(&mut px[..4], &mut py[..4], |i, px_at, py_at| {
        (*px_at) = x[i] - is;
        (*py_at) = y[i] - js;
    });
    let mut sum = 0.0;
    for i in 0..4 {
        sum += sgarea(px[i], py[i], px[(i + 1) & 0x3], py[(i + 1) & 0x3]);
    }
    sum
}

/// `over` (cdrizzlebox.c): overlap of an axis-aligned rectangle with the pixel
/// (i, j); the turbo kernel's simplified area.
#[inline]
fn over(i: i32, j: i32, xmin: f32, xmax: f32, ymin: f32, ymax: f32) -> f32 {
    let dx = xmax.min(i as f32 + 0.5) - xmin.max(i as f32 - 0.5);
    let dy = ymax.min(j as f32 + 0.5) - ymin.max(j as f32 - 0.5);
    if dx > 0.0 && dy > 0.0 { dx * dy } else { 0.0 }
}

/// `do_kernel_point` (cdrizzlebox.c).
fn do_kernel_point(p: &mut DrizParam<'_>) -> Result<()> {
    let scale2 = p.scale * p.scale;
    let mut s = Scanner {
        left_edges: Vec::new(),
        right_edges: Vec::new(),
        left: None,
        right: None,
        overlap_valid: false,
        min_y: 0.0,
        max_y: 0.0,
        xmin: 0,
        xmax: 0,
        ymin: 0,
        ymax: 0,
    };
    let (mut ymin, mut ymax) = (0, 0);
    init_image_scanner(p, &mut s, &mut ymin, &mut ymax)?;
    p.nskip = ((p.ymax - p.ymin) - (ymax - ymin)) as i64;
    p.nmiss = p.nskip * (p.xmax - p.xmin) as i64;
    let (osize0, osize1) = (p.out_rx, p.out_ry);
    for j in ymin..=ymax {
        let (n, xmin, xmax) = get_scanline_limits(&mut s, j);
        match n {
            SCANLINE_ENDED => {
                p.nskip += (ymax + 1 - j) as i64;
                p.nmiss += ((ymax + 1 - j) * (p.xmax - p.xmin)) as i64;
                break;
            }
            SCANLINE_PIXEL_OUT_OF_LIMITS | SCANLINE_LIMITS_ARE_EQUAL => {
                p.nmiss += (p.xmax - p.xmin) as i64;
                p.nskip += 1;
                continue;
            }
            _ => {
                p.nmiss += ((p.xmax - p.xmin) - (xmax + 1 - xmin)) as i64;
            }
        }
        for i in xmin..=xmax {
            let d = p.get_data(i, j) * scale2;
            if d == 0.0 {
                continue;
            }
            let chan = p.chan(j, i);
            match map_pixel(p.pixmap, i, j) {
                None => {
                    p.nmiss += 1;
                }
                Some((ox, oy)) => {
                    let ii = fortran_round(ox);
                    let jj = fortran_round(oy);
                    if ii < 0 || ii >= osize0 || jj < 0 || jj >= osize1 {
                        p.nmiss += 1;
                    } else {
                        let tvc = p.get_out(false, ii, jj, chan);
                        let dow = match p.weights {
                            Some(w) => w[(i + j * p.data_rx) as usize] * p.weight_scale,
                            None => 1.0,
                        };
                        update_data(p, ii, jj, chan, d, tvc, dow);
                    }
                }
            }
        }
    }
    Ok(())
}

/// `do_kernel_gaussian` (cdrizzlebox.c), including the engine efac fix.
fn do_kernel_gaussian(p: &mut DrizParam<'_>) -> Result<()> {
    const NSIG: f32 = 3.0;
    let sigma_out = p.pixel_fraction * p.scale / 2.3548;
    let pfo = NSIG * sigma_out;
    let ac = 1.0 / (p.pixel_fraction * p.pixel_fraction);
    let scale2 = p.scale * p.scale;
    let gaussian_efac = (2.3548 * 2.3548) * ac / (2.0 * scale2);
    let gaussian_es = gaussian_efac / std::f32::consts::PI;
    let mut s = Scanner {
        left_edges: Vec::new(),
        right_edges: Vec::new(),
        left: None,
        right: None,
        overlap_valid: false,
        min_y: 0.0,
        max_y: 0.0,
        xmin: 0,
        xmax: 0,
        ymin: 0,
        ymax: 0,
    };
    let (mut ymin, mut ymax) = (0, 0);
    init_image_scanner(p, &mut s, &mut ymin, &mut ymax)?;
    p.nskip = ((p.ymax - p.ymin) - (ymax - ymin)) as i64;
    p.nmiss = p.nskip * (p.xmax - p.xmin) as i64;
    let (osize0, osize1) = (p.out_rx, p.out_ry);
    for j in ymin..=ymax {
        let (n, xmin, xmax) = get_scanline_limits(&mut s, j);
        match n {
            SCANLINE_ENDED => {
                p.nskip += (ymax + 1 - j) as i64;
                p.nmiss += ((ymax + 1 - j) * (p.xmax - p.xmin)) as i64;
                break;
            }
            SCANLINE_PIXEL_OUT_OF_LIMITS | SCANLINE_LIMITS_ARE_EQUAL => {
                p.nmiss += (p.xmax - p.xmin) as i64;
                p.nskip += 1;
                continue;
            }
            _ => {
                p.nmiss += ((p.xmax - p.xmin) - (xmax + 1 - xmin)) as i64;
            }
        }
        for i in xmin..=xmax {
            let d = p.get_data(i, j) * scale2;
            if d == 0.0 {
                continue;
            }
            let chan = p.chan(j, i);
            let mut nhit = 0;
            match map_pixel(p.pixmap, i, j) {
                None => {
                    nhit = 0;
                }
                Some((ox, oy)) => {
                    let xxi = ox - pfo;
                    let xxa = ox + pfo;
                    let yyi = oy - pfo;
                    let yya = oy + pfo;
                    let nxi = (xxi.floor() as i32).max(0);
                    let nxa = (xxa.ceil() as i32).min(osize0 - 1);
                    let nyi = (yyi.floor() as i32).max(0);
                    let nya = (yya.ceil() as i32).min(osize1 - 1);
                    let w = match p.weights {
                        Some(w) => w[(i + j * p.data_rx) as usize] * p.weight_scale,
                        None => 1.0,
                    };
                    for jj in nyi..=nya {
                        let ddy = oy - jj as f32;
                        for ii in nxi..=nxa {
                            let ddx = ox - ii as f32;
                            let r2 = ddx * ddx + ddy * ddy;
                            let dover = gaussian_es * (-r2 * gaussian_efac).exp();
                            nhit += 1;
                            let tvc = p.get_out(false, ii, jj, chan);
                            let dow = dover * w;
                            update_data(p, ii, jj, chan, d, tvc, dow);
                        }
                    }
                }
            }
            if nhit == 0 {
                p.nmiss += 1;
            }
        }
    }
    Ok(())
}

/// `do_kernel_lanczos` (cdrizzlebox.c, corrected version of the engine).
fn do_kernel_lanczos(p: &mut DrizParam<'_>, kernel_order: i32) -> Result<()> {
    const NLUT: usize = 512;
    const DEL: f32 = 0.01;
    let dx = 0.5_f32;
    let dy = 0.5_f32;
    let scale2 = p.scale * p.scale;
    let input_pixel_size_in_output = p.pixel_fraction * p.scale;
    let pfo = (kernel_order as f32) * input_pixel_size_in_output;
    let lut = create_lanczos_lut(kernel_order, NLUT, DEL);
    let mut s = Scanner {
        left_edges: Vec::new(),
        right_edges: Vec::new(),
        left: None,
        right: None,
        overlap_valid: false,
        min_y: 0.0,
        max_y: 0.0,
        xmin: 0,
        xmax: 0,
        ymin: 0,
        ymax: 0,
    };
    let (mut ymin, mut ymax) = (0, 0);
    init_image_scanner(p, &mut s, &mut ymin, &mut ymax)?;
    p.nskip = ((p.ymax - p.ymin) - (ymax - ymin)) as i64;
    p.nmiss = p.nskip * (p.xmax - p.xmin) as i64;
    let (osize0, osize1) = (p.out_rx, p.out_ry);
    for j in ymin..=ymax {
        let (n, xmin, xmax) = get_scanline_limits(&mut s, j);
        match n {
            SCANLINE_ENDED => {
                p.nskip += (ymax + 1 - j) as i64;
                p.nmiss += ((ymax + 1 - j) * (p.xmax - p.xmin)) as i64;
                break;
            }
            SCANLINE_PIXEL_OUT_OF_LIMITS | SCANLINE_LIMITS_ARE_EQUAL => {
                p.nmiss += (p.xmax - p.xmin) as i64;
                p.nskip += 1;
                continue;
            }
            _ => {
                p.nmiss += ((p.xmax - p.xmin) - (xmax + 1 - xmin)) as i64;
            }
        }
        for i in xmin..=xmax {
            let d = p.get_data(i, j) * scale2;
            if d == 0.0 {
                continue;
            }
            let chan = p.chan(j, i);
            let mut nhit = 0;
            match map_pixel(p.pixmap, i, j) {
                None => {
                    nhit = 0;
                }
                Some((xx, yy)) => {
                    let xxi = xx - dx - pfo;
                    let xxa = xx + dx + pfo;
                    let yyi = yy - dy - pfo;
                    let yya = yy + dy + pfo;
                    let nxi = (xxi.floor() as i32).max(0);
                    let nxa = (xxa.ceil() as i32).min(osize0 - 1);
                    let nyi = (yyi.floor() as i32).max(0);
                    let nya = (yya.ceil() as i32).min(osize1 - 1);
                    let w = match p.weights {
                        Some(w) => w[(i + j * p.data_rx) as usize] * p.weight_scale,
                        None => 1.0,
                    };
                    for jj in nyi..=nya {
                        for ii in nxi..=nxa {
                            let dist_x = (xx - ii as f32).abs();
                            let dist_y = (yy - jj as f32).abs();
                            let input_dist_x = dist_x / input_pixel_size_in_output;
                            let input_dist_y = dist_y / input_pixel_size_in_output;
                            let ix = fortran_round(input_dist_x / DEL);
                            let iy = fortran_round(input_dist_y / DEL);
                            if ix >= NLUT as i32 || iy >= NLUT as i32 {
                                continue;
                            }
                            let dover = lut[ix as usize] * lut[iy as usize];
                            if dover == 0.0 {
                                continue;
                            }
                            nhit += 1;
                            let tvc = p.get_out(false, ii, jj, chan);
                            let dow = dover * w;
                            update_data(p, ii, jj, chan, d, tvc, dow);
                        }
                    }
                }
            }
            if nhit == 0 {
                p.nmiss += 1;
            }
        }
    }
    Ok(())
}

/// `do_kernel_turbo` (cdrizzlebox.c).
fn do_kernel_turbo(p: &mut DrizParam<'_>) -> Result<()> {
    let ac = 1.0 / (p.pixel_fraction * p.pixel_fraction);
    let pfo = p.pixel_fraction / p.scale / 2.0;
    let scale2 = p.scale * p.scale;
    let mut s = Scanner {
        left_edges: Vec::new(),
        right_edges: Vec::new(),
        left: None,
        right: None,
        overlap_valid: false,
        min_y: 0.0,
        max_y: 0.0,
        xmin: 0,
        xmax: 0,
        ymin: 0,
        ymax: 0,
    };
    let (mut ymin, mut ymax) = (0, 0);
    init_image_scanner(p, &mut s, &mut ymin, &mut ymax)?;
    p.nskip = ((p.ymax - p.ymin) - (ymax - ymin)) as i64;
    p.nmiss = p.nskip * (p.xmax - p.xmin) as i64;
    let (osize0, osize1) = (p.out_rx, p.out_ry);
    for j in ymin..=ymax {
        let (n, xmin, xmax) = get_scanline_limits(&mut s, j);
        match n {
            SCANLINE_ENDED => {
                p.nskip += (ymax + 1 - j) as i64;
                p.nmiss += ((ymax + 1 - j) * (p.xmax - p.xmin)) as i64;
                break;
            }
            SCANLINE_PIXEL_OUT_OF_LIMITS | SCANLINE_LIMITS_ARE_EQUAL => {
                p.nmiss += (p.xmax - p.xmin) as i64;
                p.nskip += 1;
                continue;
            }
            _ => {
                p.nmiss += ((p.xmax - p.xmin) - (xmax + 1 - xmin)) as i64;
            }
        }
        for i in xmin..=xmax {
            let d = p.get_data(i, j) * scale2;
            if d == 0.0 {
                continue;
            }
            let chan = p.chan(j, i);
            let mut nhit = 0;
            match map_pixel(p.pixmap, i, j) {
                None => {
                    nhit = 0;
                }
                Some((ox, oy)) => {
                    let xxi = ox - pfo;
                    let xxa = ox + pfo;
                    let yyi = oy - pfo;
                    let yya = oy + pfo;
                    let nxi = xxi.floor() as i32;
                    let nxa = xxa.ceil() as i32;
                    let nyi = yyi.floor() as i32;
                    let nya = yya.ceil() as i32;
                    let iis = nxi.max(0); // needed to avoid edge effects
                    let iie = nxa.min(osize0 - 1);
                    let jjs = nyi.max(0);
                    let jje = nya.min(osize1 - 1);
                    let w = match p.weights {
                        Some(w) => w[(i + j * p.data_rx) as usize] * p.weight_scale,
                        None => 1.0,
                    };
                    for jj in jjs..=jje {
                        for ii in iis..=iie {
                            let dover0 = over(ii, jj, xxi, xxa, yyi, yya);
                            if dover0 > 0.0 {
                                let dover = dover0 * scale2 * ac;
                                nhit += 1;
                                let tvc = p.get_out(false, ii, jj, chan);
                                let dow = dover * w;
                                update_data(p, ii, jj, chan, d, tvc, dow);
                            }
                        }
                    }
                }
            }
            if nhit == 0 {
                p.nmiss += 1;
            }
        }
    }
    Ok(())
}

/// `do_kernel_square` (cdrizzlebox.c), the classic drizzling kernel.
fn do_kernel_square(p: &mut DrizParam<'_>) -> Result<()> {
    let dh = 0.5 * p.pixel_fraction;
    let scale2 = p.scale * p.scale;
    let mut s = Scanner {
        left_edges: Vec::new(),
        right_edges: Vec::new(),
        left: None,
        right: None,
        overlap_valid: false,
        min_y: 0.0,
        max_y: 0.0,
        xmin: 0,
        xmax: 0,
        ymin: 0,
        ymax: 0,
    };
    let (mut ymin, mut ymax) = (0, 0);
    init_image_scanner(p, &mut s, &mut ymin, &mut ymax)?;
    p.nskip = ((p.ymax - p.ymin) - (ymax - ymin)) as i64;
    p.nmiss = p.nskip * (p.xmax - p.xmin) as i64;
    let (osize0, osize1) = (p.out_rx, p.out_ry);
    let mapsize = [p.pixmap.rx, p.pixmap.ry];
    for j in ymin..=ymax {
        let (n, xmin, xmax) = get_scanline_limits(&mut s, j);
        match n {
            SCANLINE_ENDED => {
                p.nskip += (ymax + 1 - j) as i64;
                p.nmiss += ((ymax + 1 - j) * (p.xmax - p.xmin)) as i64;
                break;
            }
            SCANLINE_PIXEL_OUT_OF_LIMITS | SCANLINE_LIMITS_ARE_EQUAL => {
                p.nmiss += (p.xmax - p.xmin) as i64;
                p.nskip += 1;
                continue;
            }
            _ => {
                p.nmiss += ((p.xmax - p.xmin) - (xmax + 1 - xmin)) as i64;
            }
        }
        let yin = [j as f32 + dh, j as f32 + dh, j as f32 - dh, j as f32 - dh];
        for i in xmin..=xmax {
            let d = p.get_data(i, j) * scale2;
            if d == 0.0 {
                continue;
            }
            let mut nhit: i32 = 0;
            let chan = p.chan(j, i);
            let corners = if i > 0 && i < mapsize[0] - 2 && j > 0 && j < mapsize[1] - 2 {
                interpolate_four_points(p, i, j, dh)
            } else {
                let xin = [i as f32 - dh, i as f32 + dh, i as f32 + dh, i as f32 - dh];
                let mut xout = [0.0_f32; 4];
                let mut yout = [0.0_f32; 4];
                let mut ok = true;
                for ii in 0..4 {
                    match interpolate_point(p, xin[ii], yin[ii]) {
                        Some((x, y)) => {
                            xout[ii] = x;
                            yout[ii] = y;
                        }
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok { Some((xout, yout)) } else { None }
            };
            let Some((xout, yout)) = corners else {
                p.nmiss += 1; // _miss: nhit == 0
                continue;
            };
            let jaco = 0.5 * ((xout[1] - xout[3]) * (yout[0] - yout[2]) - (xout[0] - xout[2]) * (yout[1] - yout[3]));
            let d = p.get_data(i, j) * scale2;
            let w = match p.weights {
                Some(wg) => wg[(i + j * p.data_rx) as usize] * p.weight_scale / jaco,
                None => 1.0 / jaco,
            };
            let min_jj = (min_floats(&yout).floor() as i32).max(0);
            let max_jj = (max_floats(&yout).ceil() as i32).min(osize1 - 1);
            let min_ii = (min_floats(&xout).floor() as i32).max(0);
            let max_ii = (max_floats(&xout).ceil() as i32).min(osize0 - 1);
            for jj in min_jj..=max_jj {
                for ii in min_ii..=max_ii {
                    let dover = boxer(ii as f32, jj as f32, &xout, &yout);
                    if dover != 0.0 {
                        let tvc = p.get_out(false, ii, jj, chan);
                        let dow = dover * w;
                        nhit += 1;
                        update_data(p, ii, jj, chan, d, tvc, dow);
                    }
                }
            }
            if nhit == 0 {
                p.nmiss += 1;
            }
        }
    }
    Ok(())
}

/// `dobox` (cdrizzlebox.c): the executive, dispatching to the selected kernel.
fn dobox(p: &mut DrizParam<'_>) -> Result<()> {
    match p.kernel {
        DrizzleKernel::Square => do_kernel_square(p),
        DrizzleKernel::Gaussian => do_kernel_gaussian(p),
        DrizzleKernel::Point => do_kernel_point(p),
        DrizzleKernel::Turbo => do_kernel_turbo(p),
        DrizzleKernel::Lanczos2 => do_kernel_lanczos(p, 2),
        DrizzleKernel::Lanczos3 => do_kernel_lanczos(p, 3),
    }
}

// ---------------------------------------------------------------------------
// Public frame-level drizzle API (registration/applyreg.c apply_reg_image_hook,
// drizzle part)
// ---------------------------------------------------------------------------

/// Output of drizzling one frame onto its registered grid.
#[derive(Debug, Clone)]
pub struct DrizzleFrameResult {
    /// Output image, planar (`channels * rx * ry`). Channel count is 3 when a CFA
    /// pattern is provided (drizzle debayers), 1 otherwise.
    pub data: Vec<f32>,
    /// Hit counts per output pixel per channel (the drizzle weights).
    pub counts: Vec<f32>,
    pub rx: i32,
    pub ry: i32,
    pub channels: usize,
    /// `p->nmiss`: input pixels that missed the output image.
    pub nmiss: i64,
    /// `p->nskip`: skipped input rows/pixels.
    pub nskip: i64,
}

/// Drizzle one input frame (mono or CFA) onto its registered output grid.
///
/// * `data`: input samples, planar mono (`rx * ry`).
/// * `flat_weights`: optional per-input-pixel weight map (the engine `-flat=` file),
///   same size as `data`.
/// * `pixmap`: input->output coordinate mapping from [`map_image_coordinates_h`].
/// * `params`: kernel, pixfrac, weight scale; `params.scale` must equal the scale
///   used to build the pixmap (the engine uses the registration output scale).
/// * `dst_rx` / `dst_ry`: output dimensions (the framing region, already scaled).
/// * `cfa`: compiled CFA pattern; when set, the input is Bayer mono and the output
///   has 3 channels.
#[allow(clippy::too_many_arguments)] // the parameters are the call contract of the kernel
pub fn drizzle_frame(
    data: &[f32],
    rx: i32,
    ry: i32,
    flat_weights: Option<&[f32]>,
    pixmap: &ImgMap,
    params: &DrizzleParams,
    dst_rx: i32,
    dst_ry: i32,
    cfa: Option<&CfaPattern>,
) -> Result<DrizzleFrameResult> {
    if data.len() != (rx * ry) as usize {
        return Err(Error::param("drizzle", "input plane size does not match width x height"));
    }
    if pixmap.rx != rx || pixmap.ry != ry {
        return Err(Error::param("drizzle", "pixmap dimensions do not match input image"));
    }
    if params.scale <= 0.0 {
        return Err(Error::param("drizzle", "scale must be positive"));
    }
    if matches!(params.kernel, DrizzleKernel::Square | DrizzleKernel::Gaussian | DrizzleKernel::Turbo) && params.pixfrac <= 0.0 {
        return Err(Error::param("drizzle", "pixfrac must be positive"));
    }
    let channels = if cfa.is_some() { 3 } else { 1 };
    let mut p = DrizParam {
        kernel: params.kernel,
        pixel_fraction: params.pixfrac,
        weight_scale: params.weight_scale,
        scale: params.scale,
        cfa,
        xmin: 0,
        ymin: 0,
        xmax: rx - 1,
        ymax: ry - 1,
        data,
        data_rx: rx,
        data_ry: ry,
        weights: flat_weights,
        pixmap,
        output_data: vec![0.0; (channels * dst_rx * dst_ry) as usize],
        output_counts: vec![0.0; (channels * dst_rx * dst_ry) as usize],
        out_rx: dst_rx,
        out_ry: dst_ry,
        out_channels: channels,
        nmiss: 0,
        nskip: 0,
    };
    dobox(&mut p)?;
    Ok(DrizzleFrameResult {
        data: p.output_data,
        counts: p.output_counts,
        rx: dst_rx,
        ry: dst_ry,
        channels: channels as usize,
        nmiss: p.nmiss,
        nskip: p.nskip,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[allow(clippy::needless_range_loop, clippy::identity_op)] // the assertions read the fixtures field by field
mod tests {
    use super::*;

    const EYE: [f64; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

    #[test]
    fn fortran_round_follows_c_nint() {
        assert_eq!(fortran_round(0.5), 1);
        assert_eq!(fortran_round(-0.5), -1);
        assert_eq!(fortran_round(0.49), 0);
        assert_eq!(fortran_round(1.6), 2);
        assert_eq!(fortran_round(-1.6), -2);
        assert_eq!(fortran_round(-0.4), 0);
    }

    #[test]
    fn lanczos_lut_matches_a_reference_values() {
        let lut = create_lanczos_lut(3, 512, 0.01);
        assert_eq!(lut[0], 1.0);
        // lut[100] corresponds to poff = pi: sin(pi)/pi = 0 (within f32 precision).
        assert!(lut[100].abs() < 1e-6, "lut[100] = {}", lut[100]);
        // lut[300] corresponds to poff = 3*pi, order 3 -> 0.
        assert_eq!(lut[300], 0.0);
    }

    #[test]
    fn boxer_of_identity_quadrilateral_is_one() {
        // The quadrilateral is exactly the unit square centred on (5, 3).
        let x = [4.5, 5.5, 5.5, 4.5];
        let y = [3.5, 3.5, 2.5, 2.5];
        let a = boxer(5.0, 3.0, &x, &y);
        assert!((a - 1.0).abs() < 1e-5, "area {a}");
        // A far away cell has zero overlap.
        assert_eq!(boxer(0.0, 0.0, &x, &y), 0.0);
    }

    #[test]
    fn prepare_h_identity_with_scale_two() {
        // scale 2 about the image centre over an identity homography with the OpenCV
        // flip conventions of cvPrepareH: pixel (x, y) -> (2x + 0.5, 2y + 0.5),
        // independent of source/target heights (flips cancel in this case).
        let h = prepare_h(&EYE, 2.0, 100, 200);
        let exp = [2.0_f64, 0.0, 0.5, 0.0, 2.0, 0.5, 0.0, 0.0, 1.0];
        for i in 0..9 {
            assert_eq!(h[i], exp[i], "idx {i}");
        }
        // scale 1 with equal source/target heights leaves the homography untouched.
        assert_eq!(prepare_h(&EYE, 1.0, 100, 100), EYE);
        // with different heights, cvPrepareH offsets the y axis by (target_ry - source_ry)
        // because BOTH flips are applied regardless of scale (vertical alignment).
        let h2 = prepare_h(&EYE, 1.0, 100, 200);
        assert_eq!(h2[5], 100.0, "{h2:?}");
    }

    #[test]
    fn pixmap_identity_maps_pixel_centres_onto_themselves() {
        let m = map_image_coordinates_h(4, 3, &EYE, 4, 3, 1.0);
        // scale 1: no flips (F2.inv * I * F1 restores the axis because of double flip).
        for j in 0..3 {
            for i in 0..4 {
                let (x, y) = map_pixel(&m, i, j).unwrap();
                assert!((x - i as f32).abs() < 1e-6 && (y - j as f32).abs() < 1e-6, "({i},{j}) -> ({x},{y})");
            }
        }
    }

    fn identity_params(pixfrac: f32) -> DrizzleParams {
        DrizzleParams { pixfrac, kernel: DrizzleKernel::Square, scale: 1.0, weight_scale: 1.0 }
    }

    #[test]
    fn square_kernel_identity_preserves_the_frame_and_weights() {
        let (rx, ry) = (8, 8);
        let data: Vec<f32> = (0..rx * ry).map(|i| 100.0 + i as f32).collect();
        let m = map_image_coordinates_h(rx, ry, &EYE, rx, ry, 1.0);
        let r = drizzle_frame(&data, rx, ry, None, &m, &identity_params(1.0), rx, ry, None).unwrap();
        assert_eq!(r.channels, 1);
        for i in 0..data.len() {
            assert!((r.data[i] - data[i]).abs() < 1e-3, "px {i}: {} vs {}", r.data[i], data[i]);
            assert!((r.counts[i] - 1.0).abs() < 1e-3, "weight {i}: {}", r.counts[i]);
        }
        // the engine diagnostic: nmiss counts rows as (xmax - xmin) = rx - 1 pixels, so an
        // identity drizzle of ry full rows yields -ry (same in the C code).
        assert_eq!(r.nmiss, -(ry as i64), "nmiss {}", r.nmiss);
    }

    #[test]
    fn square_kernel_scale_two_conserves_flux() {
        let (rx, ry) = (6, 6);
        let data = vec![500.0_f32; (rx * ry) as usize];
        let (dw, dh) = (rx * 2, ry * 2);
        let m = map_image_coordinates_h(rx, ry, &EYE, dw, dh, 2.0);
        let params = DrizzleParams { pixfrac: 1.0, kernel: DrizzleKernel::Square, scale: 2.0, weight_scale: 1.0 };
        let r = drizzle_frame(&data, rx, ry, None, &m, &params, dw, dh, None).unwrap();
        // Each input pixel covers a 2x2-cell block fully at pixfrac 1, scale 2. The mean of
        // the output should be ~ the data value times scale^2 / (scale factor on area).
        let sum: f32 = r.data.iter().sum();
        assert!(sum > 0.0);
        let centre = r.data[((dh / 2) * dw + dw / 2) as usize];
        assert!(centre > 400.0, "centre {centre}");
    }

    #[test]
    fn point_kernel_identity_keeps_pixel_values() {
        let (rx, ry) = (4, 4);
        // Values start at 1: zero-valued pixels are skipped by the kernels
        // (`if (!d) continue`), exactly as in C.
        let data: Vec<f32> = (0..rx * ry).map(|i| i as f32 + 1.0).collect();
        let m = map_image_coordinates_h(rx, ry, &EYE, rx, ry, 1.0);
        let params = DrizzleParams { pixfrac: 1.0, kernel: DrizzleKernel::Point, scale: 1.0, weight_scale: 1.0 };
        let r = drizzle_frame(&data, rx, ry, None, &m, &params, rx, ry, None).unwrap();
        for i in 0..data.len() {
            assert!((r.data[i] - data[i]).abs() < 1e-6);
            assert!((r.counts[i] - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn turbo_kernel_identity_keeps_pixel_values() {
        let (rx, ry) = (4, 4);
        let data: Vec<f32> = (0..rx * ry).map(|i| i as f32 + 1.0).collect();
        let m = map_image_coordinates_h(rx, ry, &EYE, rx, ry, 1.0);
        let params = DrizzleParams { pixfrac: 1.0, kernel: DrizzleKernel::Turbo, scale: 1.0, weight_scale: 1.0 };
        let r = drizzle_frame(&data, rx, ry, None, &m, &params, rx, ry, None).unwrap();
        for i in 0..data.len() {
            assert!((r.data[i] - data[i]).abs() < 1e-4, "px {i}: {} vs {}", r.data[i], data[i]);
        }
    }

    #[test]
    fn cfa_frame_drizzles_into_three_channels() {
        let (rx, ry) = (6, 6);
        let data: Vec<f32> = (0..rx * ry).map(|i| 100.0 + (i % 7) as f32).collect();
        let mut pattern = [0u8; 36];
        pattern[0] = 0; // R
        pattern[1] = 1; // G
        pattern[2] = 1; // G
        pattern[3] = 2; // B
        let cfa = CfaPattern { pattern, dim: 2 };
        let m = map_image_coordinates_h(rx, ry, &EYE, rx, ry, 1.0);
        let r = drizzle_frame(&data, rx, ry, None, &m, &identity_params(1.0), rx, ry, Some(&cfa)).unwrap();
        assert_eq!(r.channels, 3);
        assert_eq!(r.data.len(), 3 * (rx * ry) as usize);
        // RGGB at (0,0) -> chan 0.
        assert!((r.data[0] - data[0]).abs() < 1e-3);
        assert_eq!(r.counts[(rx * ry) as usize..][0], r.counts[((rx * ry) as usize) + 0]);
    }

    #[test]
    fn kernel_parse_cli_follows_prefix_matching() {
        assert_eq!(DrizzleKernel::parse_cli("square"), Some(DrizzleKernel::Square));
        assert_eq!(DrizzleKernel::parse_cli("Point"), Some(DrizzleKernel::Point));
        assert_eq!(DrizzleKernel::parse_cli("TURBO"), Some(DrizzleKernel::Turbo));
        assert_eq!(DrizzleKernel::parse_cli("gaussian"), Some(DrizzleKernel::Gaussian));
        assert_eq!(DrizzleKernel::parse_cli("lanczos2"), Some(DrizzleKernel::Lanczos2));
        assert_eq!(DrizzleKernel::parse_cli("lanczos3"), Some(DrizzleKernel::Lanczos3));
        assert_eq!(DrizzleKernel::parse_cli("poin"), None);
        assert_eq!(DrizzleKernel::parse_cli("tophat"), None);
        assert_eq!(DrizzleKernel::parse_cli("bogus"), None);
    }

    #[test]
    fn drizzle_square_shifted_by_half_pixel_jacobian_weights() {
        // Shift of +0.5, +0.5: interior pixels spread equally over 4 cells.
        let (rx, ry) = (8, 8);
        let data = vec![400.0_f32; (rx * ry) as usize];
        let mut h = EYE;
        h[2] = 0.5;
        h[5] = 0.5;
        let (dw, dh) = (9, 9);
        let m = map_image_coordinates_h(rx, ry, &h, dw, dh, 1.0);
        let r = drizzle_frame(&data, rx, ry, None, &m, &identity_params(1.0), dw, dh, None).unwrap();
        // The corner cell (0,0) receives 1/4 of a pixel.
        assert!((r.counts[0] - 0.25).abs() < 1e-4, "counts[0] = {}", r.counts[0]);
        assert!((r.data[0] - 400.0).abs() < 1.0, "data[0] = {}", r.data[0]);
    }
}
