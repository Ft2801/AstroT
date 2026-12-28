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
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
// -----------------------------------------------------------------------------

use rayon::prelude::*;

use crate::border::bayerborder_demosaic;
use crate::{CfArray, Error, Rgb, cmax, fc, lim01, sqr, validate_bayer_cfa};

const TILE_BORDER: isize = 9;
const RCD_BORDER: isize = 9;
const TS: isize = 194;
const TSN: isize = TS - 2 * TILE_BORDER;
const EPS: f32 = 1e-5;
const EPSSQ: f32 = 1e-10;
const SCALE: f32 = 65536.0;

/// One sample, or four samples of consecutive output pixels side by side, for the per-pixel
/// formulas of steps 3 and 4: every lane performs the very operations of the scalar formula in
/// the same order (single precision, no fused operation), so the vector form changes no bit.
trait Lane:
    Copy + std::ops::Add<Output = Self> + std::ops::Sub<Output = Self> + std::ops::Mul<Output = Self> + std::ops::Div<Output = Self>
{
    /// Output pixels per call.
    const N: usize;
    fn splat(v: f32) -> Self;
    fn abs(self) -> Self;
    /// `if a < b { x } else { y }`.
    fn select_lt(a: Self, b: Self, x: Self, y: Self) -> Self;
    /// `buf[i + k]` for each lane `k`.
    fn load1(buf: &[f32], i: usize) -> Self;
    /// `buf[i + 2 * k]` for each lane `k` (the pixels of one colour along a row).
    fn load2(buf: &[f32], i: usize) -> Self;
    /// `buf[i + 2 * k] = lane k`.
    fn store2(self, buf: &mut [f32], i: usize);
    /// `buf[i + k] = lane k`.
    fn store1(self, buf: &mut [f32], i: usize);
}

impl Lane for f32 {
    const N: usize = 1;
    fn splat(v: f32) -> Self {
        v
    }
    fn abs(self) -> Self {
        f32::abs(self)
    }
    fn select_lt(a: Self, b: Self, x: Self, y: Self) -> Self {
        if a < b { x } else { y }
    }
    fn load1(buf: &[f32], i: usize) -> Self {
        buf[i]
    }
    fn load2(buf: &[f32], i: usize) -> Self {
        buf[i]
    }
    fn store2(self, buf: &mut [f32], i: usize) {
        buf[i] = self;
    }
    fn store1(self, buf: &mut [f32], i: usize) {
        buf[i] = self;
    }
}

#[cfg(target_arch = "x86_64")]
#[derive(Clone, Copy)]
struct Quad(safe_arch::m128);

#[cfg(target_arch = "x86_64")]
impl std::ops::Add for Quad {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Quad(safe_arch::add_m128(self.0, o.0))
    }
}

#[cfg(target_arch = "x86_64")]
impl std::ops::Sub for Quad {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Quad(safe_arch::sub_m128(self.0, o.0))
    }
}

#[cfg(target_arch = "x86_64")]
impl std::ops::Mul for Quad {
    type Output = Self;
    fn mul(self, o: Self) -> Self {
        Quad(safe_arch::mul_m128(self.0, o.0))
    }
}

#[cfg(target_arch = "x86_64")]
impl std::ops::Div for Quad {
    type Output = Self;
    fn div(self, o: Self) -> Self {
        Quad(safe_arch::div_m128(self.0, o.0))
    }
}

#[cfg(target_arch = "x86_64")]
fn four(buf: &[f32], i: usize) -> safe_arch::m128 {
    let s = &buf[i..i + 4];
    safe_arch::m128::from_array([s[0], s[1], s[2], s[3]])
}

#[cfg(target_arch = "x86_64")]
impl Lane for Quad {
    const N: usize = 4;
    fn splat(v: f32) -> Self {
        Quad(safe_arch::set_splat_m128(v))
    }
    fn abs(self) -> Self {
        // `fabsf` clears the sign bit.
        Quad(safe_arch::bitand_m128(self.0, safe_arch::set_splat_m128(f32::from_bits(0x7fff_ffff))))
    }
    fn select_lt(a: Self, b: Self, x: Self, y: Self) -> Self {
        let m = safe_arch::cmp_lt_mask_m128(a.0, b.0);
        Quad(safe_arch::bitor_m128(safe_arch::bitand_m128(m, x.0), safe_arch::bitandnot_m128(m, y.0)))
    }
    fn load1(buf: &[f32], i: usize) -> Self {
        Quad(four(buf, i))
    }
    fn load2(buf: &[f32], i: usize) -> Self {
        // the even samples of `buf[i..i + 8]`
        Quad(safe_arch::shuffle_abi_f32_all_m128::<0b10_00_10_00>(four(buf, i), four(buf, i + 4)))
    }
    fn store2(self, buf: &mut [f32], i: usize) {
        let a = self.0.to_array();
        buf[i] = a[0];
        buf[i + 2] = a[1];
        buf[i + 4] = a[2];
        buf[i + 6] = a[3];
    }
    fn store1(self, buf: &mut [f32], i: usize) {
        buf[i..i + 4].copy_from_slice(&self.0.to_array());
    }
}

/// The widest lane of the target.
#[cfg(target_arch = "x86_64")]
type Wide = Quad;
#[cfg(not(target_arch = "x86_64"))]
type Wide = f32;

/// The tiles of the row above that a worker filters before its own row (see `rcd_demosaic`).
const WARM_TILES: isize = 2;

/// Room after every tile buffer for the last vector loads of a row.
const PAD: usize = 8;

/// `intp(a, b, c)`: `a * (b - c) + c`.
#[inline(always)]
fn intp_l<L: Lane>(a: L, b: L, c: L) -> L {
    a * (b - c) + c
}

/// `fabs(0.5 - central) < fabs(0.5 - neigh) ? neigh : central`.
#[inline(always)]
fn discriminate<L: Lane>(central: L, neigh: L) -> L {
    let half = L::splat(0.5);
    L::select_lt((half - central).abs(), (half - neigh).abs(), neigh, central)
}

/// Step 2: the low pass filter at the red or blue site `indx`.
#[inline(always)]
fn low_pass<L: Lane>(cfa: &[f32], indx: isize) -> L {
    let w1 = TS;
    let a = |d: isize| L::load2(cfa, (indx + d) as usize);
    a(0) + L::splat(0.5) * (a(-w1) + a(w1) + a(-1) + a(1)) + L::splat(0.25) * (a(-w1 - 1) + a(-w1 + 1) + a(w1 - 1) + a(w1 + 1))
}

/// Step 4.0: the squared P and Q diagonal high pass filters at `indx`.
#[inline(always)]
fn diagonal_hpf<L: Lane>(cfa: &[f32], indx: isize) -> (L, L) {
    let (w1, w2, w3) = (TS, 2 * TS, 3 * TS);
    let a = |d: isize| L::load2(cfa, (indx + d) as usize);
    let (three, six) = (L::splat(3.0), L::splat(6.0));
    let p = ((a(-w3 - 3) - a(-w1 - 1)) - a(w1 + 1) + a(w3 + 3)) - three * (a(-w2 - 2) + a(w2 + 2)) + six * a(0);
    let q = ((a(-w3 + 3) - a(-w1 + 1)) - a(w1 - 1) + a(w3 - 3)) - three * (a(-w2 + 2) + a(w2 - 2)) + six * a(0);
    (p * p, q * q)
}

/// Step 3: green at the red or blue site `indx` (`lpindx` in the low pass buffer).
#[inline(always)]
fn green_at_rb<L: Lane>(cfa: &[f32], lpf: &[f32], vh_dir: &[f32], indx: isize, lpindx: isize) -> L {
    let (w1, w2, w3, w4) = (TS, 2 * TS, 3 * TS, 4 * TS);
    let eps = L::splat(EPS);
    let a = |d: isize| L::load2(cfa, (indx + d) as usize);
    let cfai = a(0);
    let n_grad = eps + ((a(-w1) - a(w1)).abs() + (cfai - a(-w2)).abs()) + ((a(-w1) - a(-w3)).abs() + (a(-w2) - a(-w4)).abs());
    let s_grad = eps + ((a(-w1) - a(w1)).abs() + (cfai - a(w2)).abs()) + ((a(w1) - a(w3)).abs() + (a(w2) - a(w4)).abs());
    let w_grad = eps + ((a(-1) - a(1)).abs() + (cfai - a(-2)).abs()) + ((a(-1) - a(-3)).abs() + (a(-2) - a(-4)).abs());
    let e_grad = eps + ((a(-1) - a(1)).abs() + (cfai - a(2)).abs()) + ((a(1) - a(3)).abs() + (a(2) - a(4)).abs());
    let lp = |d: isize| L::load1(lpf, (lpindx + d) as usize);
    let lpfi = lp(0);
    let n_est = a(-w1) * (lpfi + lpfi) / (eps + lpfi + lp(-w1));
    let s_est = a(w1) * (lpfi + lpfi) / (eps + lpfi + lp(w1));
    let w_est = a(-1) * (lpfi + lpfi) / (eps + lpfi + lp(-1));
    let e_est = a(1) * (lpfi + lpfi) / (eps + lpfi + lp(1));
    let v_est = (s_grad * n_est + n_grad * s_est) / (n_grad + s_grad);
    let h_est = (w_grad * e_est + e_grad * w_est) / (e_grad + w_grad);
    let vh = |d: isize| L::load2(vh_dir, (indx + d) as usize);
    let central = vh(0);
    let neigh = L::splat(0.25) * ((vh(-w1 - 1) + vh(-w1 + 1)) + (vh(w1 - 1) + vh(w1 + 1)));
    intp_l(discriminate(central, neigh), h_est, v_est)
}

/// Step 4.2: the colour `rc` at the opposite colour's site `indx`.
#[inline(always)]
fn rb_at_br<L: Lane>(pq_dir: &[f32], rc: &[f32], rg: &[f32], indx: isize, pq_at: [isize; 3]) -> L {
    let (w1, w2, w3) = (TS, 2 * TS, 3 * TS);
    let eps = L::splat(EPS);
    let pq = |i: isize| L::load1(pq_dir, i as usize);
    let [pqindx, pqindx2, pqindx3] = pq_at;
    let central = pq(pqindx);
    let neigh = L::splat(0.25) * (pq(pqindx2) + pq(pqindx2 + 1) + pq(pqindx3) + pq(pqindx3 + 1));
    let disc = discriminate(central, neigh);
    let rc = |d: isize| L::load2(rc, (indx + d) as usize);
    let rg = |d: isize| L::load2(rg, (indx + d) as usize);
    let nw_grad = eps + (rc(-w1 - 1) - rc(w1 + 1)).abs() + (rc(-w1 - 1) - rc(-w3 - 3)).abs() + (rg(0) - rg(-w2 - 2)).abs();
    let ne_grad = eps + (rc(-w1 + 1) - rc(w1 - 1)).abs() + (rc(-w1 + 1) - rc(-w3 + 3)).abs() + (rg(0) - rg(-w2 + 2)).abs();
    let sw_grad = eps + (rc(-w1 + 1) - rc(w1 - 1)).abs() + (rc(w1 - 1) - rc(w3 - 3)).abs() + (rg(0) - rg(w2 - 2)).abs();
    let se_grad = eps + (rc(-w1 - 1) - rc(w1 + 1)).abs() + (rc(w1 + 1) - rc(w3 + 3)).abs() + (rg(0) - rg(w2 + 2)).abs();
    let nw_est = rc(-w1 - 1) - rg(-w1 - 1);
    let ne_est = rc(-w1 + 1) - rg(-w1 + 1);
    let sw_est = rc(w1 - 1) - rg(w1 - 1);
    let se_est = rc(w1 + 1) - rg(w1 + 1);
    let p_est = (nw_grad * se_est + se_grad * nw_est) / (nw_grad + se_grad);
    let q_est = (ne_grad * sw_est + sw_grad * ne_est) / (ne_grad + sw_grad);
    rg(0) + intp_l(disc, q_est, p_est)
}

/// The step 4.3 discrimination at the green site `indx`.
#[inline(always)]
fn green_disc<L: Lane>(vh_dir: &[f32], indx: isize) -> L {
    let w1 = TS;
    let vh = |d: isize| L::load2(vh_dir, (indx + d) as usize);
    let central = vh(0);
    let neigh = L::splat(0.25) * ((vh(-w1 - 1) + vh(-w1 + 1)) + (vh(w1 - 1) + vh(w1 + 1)));
    discriminate(central, neigh)
}

/// Step 4.3: the colour of `p` at the green site `indx`, from the green plane `g`.
#[inline(always)]
fn rb_at_green<L: Lane>(p: &[f32], g: &[f32], disc: L, indx: isize) -> L {
    let (w1, w2, w3) = (TS, 2 * TS, 3 * TS);
    let eps = L::splat(EPS);
    let g = |d: isize| L::load2(g, (indx + d) as usize);
    let rgb1 = g(0);
    let n1 = eps + (rgb1 - g(-w2)).abs();
    let s1 = eps + (rgb1 - g(w2)).abs();
    let w1v = eps + (rgb1 - g(-2)).abs();
    let e1 = eps + (rgb1 - g(2)).abs();
    let (rgb1mw1, rgb1pw1, rgb1m1, rgb1p1) = (g(-w1), g(w1), g(-1), g(1));
    let p = |d: isize| L::load2(p, (indx + d) as usize);
    let sn_abs = (p(-w1) - p(w1)).abs();
    let ew_abs = (p(-1) - p(1)).abs();
    let n_grad = n1 + sn_abs + (p(-w1) - p(-w3)).abs();
    let s_grad = s1 + sn_abs + (p(w1) - p(w3)).abs();
    let w_grad = w1v + ew_abs + (p(-1) - p(-3)).abs();
    let e_grad = e1 + ew_abs + (p(1) - p(3)).abs();
    let n_est = p(-w1) - rgb1mw1;
    let s_est = p(w1) - rgb1pw1;
    let w_est = p(-1) - rgb1m1;
    let e_est = p(1) - rgb1p1;
    let v_est = (n_grad * s_est + s_grad * n_est) / (n_grad + s_grad);
    let h_est = (e_grad * w_est + w_grad * e_est) / (e_grad + w_grad);
    rgb1 + intp_l(disc, h_est, v_est)
}

/// The rows `bounds` of a plane `width` samples wide, each with the index of its first row.
fn rows_of<'a>(plane: &'a mut [f32], bounds: &[(usize, usize)], width: usize) -> Vec<(usize, &'a mut [f32])> {
    let mut rest = plane;
    let mut pos = 0usize;
    let mut parts = Vec::with_capacity(bounds.len());
    for &(a, b) in bounds {
        let a = a.max(pos);
        let b = b.max(a);
        let (_, tail) = std::mem::take(&mut rest).split_at_mut((a - pos) * width);
        let (mid, tail) = tail.split_at_mut((b - a) * width);
        parts.push((a, mid));
        rest = tail;
        pos = b;
    }
    parts
}

/// Demosaic `raw` (values in [0, 65535]) with RCD.
pub fn rcd_demosaic(width: usize, height: usize, raw: &[f32], cfarray: &CfArray) -> Result<Rgb, Error> {
    rcd_demosaic_with(width, height, raw, cfarray, true)
}

/// [`rcd_demosaic`] with every row of tiles started from clean buffers, as the first one: the
/// warm-up tiles only reproduce, bit for bit, what the narrower last tiles of the sequential
/// reference read past their edges, and cost a third more work on a small image.
pub fn rcd_demosaic_cold(width: usize, height: usize, raw: &[f32], cfarray: &CfArray) -> Result<Rgb, Error> {
    rcd_demosaic_with(width, height, raw, cfarray, false)
}

fn rcd_demosaic_with(width: usize, height: usize, raw: &[f32], cfarray: &CfArray, warm: bool) -> Result<Rgb, Error> {
    if !validate_bayer_cfa(3, cfarray) {
        return Err(Error::WrongCfa);
    }
    if raw.len() != width * height {
        return Err(Error::Size);
    }
    let (w, h) = (width as isize, height as isize);
    let num_th = h / TSN + isize::from(h % TSN != 0);
    let num_tw = w / TSN + isize::from(w % TSN != 0);
    let (w1, w2, w3) = (TS, 2 * TS, 3 * TS);
    let tsz = (TS * TS) as usize;
    let mut out = Rgb::new(width, height);
    let u = |i: isize| i as usize;
    // librtprocess `#pragma omp for schedule(dynamic)`: the tiles are independent. Every row of
    // tiles is filtered by one worker, with its own buffers, into its own rows of the output
    // (the inner rows of consecutive tile rows follow each other without overlapping).
    // Where the output of the tile that starts at `start` ends: at the first sample of the next
    // tile, or at the border of the image. A last tile narrower than its border has none, and the
    // tile before it, which reaches the end of the image too, goes on up to that border.
    let own_end = |start: isize, size: isize| (start + TSN + TILE_BORDER).min(size - RCD_BORDER);
    let bounds: Vec<(usize, usize)> = (0..num_th)
        .map(|tr| {
            let row_start = tr * TSN;
            let first = row_start + if tr == 0 { RCD_BORDER } else { TILE_BORDER };
            let last = own_end(row_start, h);
            // a last row of tiles may lie wholly inside the bottom border
            let first = first.min(h);
            (u(first), u(last.min(h).max(first)))
        })
        .collect();
    let (reds, greens, blues) =
        (rows_of(&mut out.red, &bounds, width), rows_of(&mut out.green, &bounds, width), rows_of(&mut out.blue, &bounds, width));
    let jobs: Vec<_> = reds.into_iter().zip(greens.into_iter().zip(blues)).enumerate().map(|(tr, job)| (tr as isize, job)).collect();
    jobs.into_par_iter().for_each(|(tr, ((first_row, out_red), ((_, out_green), (_, out_blue))))| {
        crate::parx::simd(|| {
            let mut cfa = vec![0.0f32; tsz + PAD];
            let mut rgb = [vec![0.0f32; tsz + PAD], vec![0.0f32; tsz + PAD], vec![0.0f32; tsz + PAD]];
            let mut vh_dir = vec![0.0f32; tsz + PAD];
            // `PQ_Dir` and `lpf` share one buffer in the C++ (their lifetimes do not overlap).
            let mut pq_dir = vec![0.0f32; tsz / 2 + PAD];
            let mut p_hpf = vec![0.0f32; tsz / 2 + PAD];
            let mut q_hpf = vec![0.0f32; tsz / 2 + PAD];
            let mut buffer_v = [vec![0.0f32; (TS - 8) as usize], vec![0.0f32; (TS - 8) as usize], vec![0.0f32; (TS - 8) as usize]];
            let mut buffer_h = vec![0.0f32; (TS - 6) as usize];
            // The reference runs the tiles one after the other in the same buffers, and the edges
            // of the narrower last tiles read what the tiles before them left there. A worker first
            // filters the last tiles of the row above, without output, to start from that state.
            let warm_from = if tr > 0 && warm { (num_tw - WARM_TILES).max(0) } else { num_tw };
            let order = (warm_from..num_tw).map(|tc| (tr - 1, tc, false)).chain((0..num_tw).map(|tc| (tr, tc, true)));
            for (tr, tc, emit) in order {
                let row_start = tr * TSN;
                let row_end = (row_start + TS).min(h);
                if row_start + RCD_BORDER == row_end - RCD_BORDER {
                    continue;
                }
                let col_start = tc * TSN;
                let col_end = (col_start + TS).min(w);
                if col_start + RCD_BORDER == col_end - RCD_BORDER {
                    continue;
                }
                let tile_rows = (row_end - row_start).min(TS);
                let tile_cols = (col_end - col_start).min(TS);

                for row in row_start..row_end {
                    let c0 = fc(cfarray, row, col_start) as usize;
                    let c1 = fc(cfarray, row, col_start + 1) as usize;
                    let n = u(col_end - col_start);
                    let at = u((row - row_start) * TS);
                    let src = &raw[u(row * w + col_start)..u(row * w + col_start) + n];
                    for (d, &x) in cfa[at..at + n].iter_mut().zip(src) {
                        *d = lim01(x / SCALE);
                    }
                    rgb[c1][at..at + n].copy_from_slice(&cfa[at..at + n]);
                    rgb[c0][at..at + n].copy_from_slice(&cfa[at..at + n]);
                }

                // Step 1.1: square of the vertical colour difference high pass filter (rows 3, 4).
                let vhp = |cfa: &[f32], indx: isize| -> f32 {
                    sqr(((cfa[u(indx - w3)] - cfa[u(indx - w1)]) - cfa[u(indx + w1)] + cfa[u(indx + w3)])
                        - 3.0 * (cfa[u(indx - w2)] + cfa[u(indx + w2)])
                        + 6.0 * cfa[u(indx)])
                };
                for row in 3..(tile_rows - 3).min(5) {
                    for col in 4..tile_cols - 4 {
                        buffer_v[u(row - 3)][u(col - 4)] = vhp(&cfa, row * TS + col);
                    }
                }

                // Step 1.2: vertical and horizontal directional discrimination strength, on whole
                // rows of slices (the loops vectorise, each sample keeping its own operations).
                let (mut v0, mut v1, mut v2) = (0usize, 1usize, 2usize);
                let line = |r: isize| &cfa[u(r * TS)..u(r * TS + TS)];
                for row in 4..tile_rows - 4 {
                    {
                        let l = line(row);
                        let n = u((tile_cols - 6).max(0));
                        let (m3, m1, p1, p3) = (&l[0..n], &l[2..2 + n], &l[4..4 + n], &l[6..6 + n]);
                        let (m2, p2, c0) = (&l[1..1 + n], &l[5..5 + n], &l[3..3 + n]);
                        for (k, out) in buffer_h[..n].iter_mut().enumerate() {
                            *out = sqr(((m3[k] - m1[k]) - p1[k] + p3[k]) - 3.0 * (m2[k] + p2[k]) + 6.0 * c0[k]);
                        }
                    }
                    {
                        let n = u((tile_cols - 8).max(0));
                        let r = row + 1;
                        let cut = |r: isize| &cfa[u(r * TS + 4)..u(r * TS + 4) + n];
                        let (m3, m1, p1, p3) = (cut(r - 3), cut(r - 1), cut(r + 1), cut(r + 3));
                        let (m2, p2, c0) = (cut(r - 2), cut(r + 2), cut(r));
                        for (k, out) in buffer_v[v2][..n].iter_mut().enumerate() {
                            *out = sqr(((m3[k] - m1[k]) - p1[k] + p3[k]) - 3.0 * (m2[k] + p2[k]) + 6.0 * c0[k]);
                        }
                    }
                    {
                        let n = u((tile_cols - 8).max(0));
                        let (b0, b1, b2) = (&buffer_v[v0][..n], &buffer_v[v1][..n], &buffer_v[v2][..n]);
                        let (h0, h1, h2) = (&buffer_h[0..n], &buffer_h[1..1 + n], &buffer_h[2..2 + n]);
                        let at = u(row * TS + 4);
                        for (k, out) in vh_dir[at..at + n].iter_mut().enumerate() {
                            let v_stat = cmax(EPSSQ, b0[k] + b1[k] + b2[k]);
                            let h_stat = cmax(EPSSQ, h0[k] + h1[k] + h2[k]);
                            *out = v_stat / (v_stat + h_stat);
                        }
                    }
                    // rotate from (row0, row1, row2) to (row1, row2, row0)
                    std::mem::swap(&mut v0, &mut v2);
                    std::mem::swap(&mut v0, &mut v1);
                }

                // Step 2: low pass filter at the red and blue sites (half-resolution buffer).
                let step = 2 * Wide::N as isize;
                for row in 2..tile_rows - 2 {
                    let mut col = 2 + (fc(cfarray, row, 0) & 1) as isize;
                    let mut indx = row * TS + col;
                    let mut lpindx = indx / 2;
                    while col < tile_cols - 2 {
                        if col + step - 2 < tile_cols - 2 {
                            low_pass::<Wide>(&cfa, indx).store1(&mut pq_dir, u(lpindx));
                            col += step;
                            indx += step;
                            lpindx += step / 2;
                        } else {
                            pq_dir[u(lpindx)] = low_pass::<f32>(&cfa, indx);
                            col += 2;
                            indx += 2;
                            lpindx += 1;
                        }
                    }
                }

                // Step 3: green at the red and blue sites, a vector of them at a time.
                for row in 4..tile_rows - 4 {
                    let mut col = 4 + (fc(cfarray, row, 0) & 1) as isize;
                    let mut indx = row * TS + col;
                    let mut lpindx = indx / 2;
                    while col < tile_cols - 4 {
                        if col + step - 2 < tile_cols - 4 {
                            green_at_rb::<Wide>(&cfa, &pq_dir, &vh_dir, indx, lpindx).store2(&mut rgb[1], u(indx));
                            col += step;
                            indx += step;
                            lpindx += step / 2;
                        } else {
                            rgb[1][u(indx)] = green_at_rb::<f32>(&cfa, &pq_dir, &vh_dir, indx, lpindx);
                            col += 2;
                            indx += 2;
                            lpindx += 1;
                        }
                    }
                }

                // Step 4.0: square of the P/Q diagonal colour difference high pass filter.
                for row in 3..tile_rows - 3 {
                    let mut col = 3;
                    let mut indx = row * TS + col;
                    let mut indx2 = indx / 2;
                    while col < tile_cols - 3 {
                        if col + step - 2 < tile_cols - 3 {
                            let (pv, qv): (Wide, Wide) = diagonal_hpf(&cfa, indx);
                            pv.store1(&mut p_hpf, u(indx2));
                            qv.store1(&mut q_hpf, u(indx2));
                            col += step;
                            indx += step;
                            indx2 += step / 2;
                        } else {
                            let (pv, qv): (f32, f32) = diagonal_hpf(&cfa, indx);
                            p_hpf[u(indx2)] = pv;
                            q_hpf[u(indx2)] = qv;
                            col += 2;
                            indx += 2;
                            indx2 += 1;
                        }
                    }
                }

                // Step 4.1: P/Q diagonal discrimination strength.
                for row in 4..tile_rows - 4 {
                    let mut col = 4 + (fc(cfarray, row, 0) & 1) as isize;
                    let indx = row * TS + col;
                    let mut indx2 = indx / 2;
                    let mut indx3 = (indx - w1 - 1) / 2;
                    let mut indx4 = (indx + w1 - 1) / 2;
                    while col < tile_cols - 4 {
                        let p_stat = cmax(EPSSQ, p_hpf[u(indx3)] + p_hpf[u(indx2)] + p_hpf[u(indx4 + 1)]);
                        let q_stat = cmax(EPSSQ, q_hpf[u(indx3 + 1)] + q_hpf[u(indx2)] + q_hpf[u(indx4)]);
                        pq_dir[u(indx2)] = p_stat / (p_stat + q_stat);
                        col += 2;
                        indx2 += 1;
                        indx3 += 1;
                        indx4 += 1;
                    }
                }

                // Step 4.2: red and blue at the blue and red sites, a vector of them at a time.
                for row in 4..tile_rows - 4 {
                    let mut col = 4 + (fc(cfarray, row, 0) & 1) as isize;
                    let mut indx = row * TS + col;
                    let c = (2 - fc(cfarray, row, col)) as usize;
                    let mut pq_at = [indx / 2, (indx - w1 - 1) / 2, (indx + w1 - 1) / 2];
                    while col < tile_cols - 4 {
                        let n = if col + step - 2 < tile_cols - 4 {
                            let v: Wide = rb_at_br(&pq_dir, &rgb[c], &rgb[1], indx, pq_at);
                            v.store2(&mut rgb[c], u(indx));
                            Wide::N as isize
                        } else {
                            let v: f32 = rb_at_br(&pq_dir, &rgb[c], &rgb[1], indx, pq_at);
                            rgb[c][u(indx)] = v;
                            1
                        };
                        col += 2 * n;
                        indx += 2 * n;
                        for k in &mut pq_at {
                            *k += n;
                        }
                    }
                }

                // Step 4.3: red and blue at the green sites, a vector of them at a time.
                for row in 4..tile_rows - 4 {
                    let mut col = 4 + (fc(cfarray, row, 1) & 1) as isize;
                    let mut indx = row * TS + col;
                    while col < tile_cols - 4 {
                        if col + step - 2 < tile_cols - 4 {
                            let disc: Wide = green_disc(&vh_dir, indx);
                            for c in [0usize, 2] {
                                let v: Wide = rb_at_green(&rgb[c], &rgb[1], disc, indx);
                                v.store2(&mut rgb[c], u(indx));
                            }
                            col += step;
                            indx += step;
                        } else {
                            let disc: f32 = green_disc(&vh_dir, indx);
                            for c in [0usize, 2] {
                                let v: f32 = rb_at_green(&rgb[c], &rgb[1], disc, indx);
                                rgb[c][u(indx)] = v;
                            }
                            col += 2;
                            indx += 2;
                        }
                    }
                }

                // The outermost tiles use the RCD border, the inner ones the tile border.
                let first_vertical = row_start + if tr == 0 { RCD_BORDER } else { TILE_BORDER };
                let last_vertical = own_end(row_start, h);
                let first_horizontal = col_start + if tc == 0 { RCD_BORDER } else { TILE_BORDER };
                let last_horizontal = own_end(col_start, w);
                if !emit || last_horizontal <= first_horizontal {
                    continue;
                }
                let n = u(last_horizontal - first_horizontal);
                for row in first_vertical..last_vertical {
                    let idx = u((row - row_start) * TS + first_horizontal - col_start);
                    let k = (u(row) - first_row) * width + u(first_horizontal);
                    for (plane, dst) in [&mut *out_red, &mut *out_green, &mut *out_blue].into_iter().enumerate() {
                        for (o, &v) in dst[k..k + n].iter_mut().zip(&rgb[plane][idx..idx + n]) {
                            *o = cmax(0.0, v * SCALE);
                        }
                    }
                }
            }
        })
    });
    bayerborder_demosaic(width, height, RCD_BORDER as usize, raw, &mut out, cfarray)?;
    Ok(out)
}
