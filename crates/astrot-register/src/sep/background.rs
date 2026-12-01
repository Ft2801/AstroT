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
// This file is derived from SEP (https://github.com/sep-developers/sep),
// background.c and util.c, Copyright 1993-2011 Emmanuel Bertin (IAP/CNRS/UPMC)
// and 2014 the SEP developers, licensed under LGPL-3.0-or-later.  Modified by
// Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! `sep.Background`: the background map of SEP 1.4.1, a sigma-clipped mode estimate in a grid
//! of boxes, median filtered and interpolated with bicubic splines. Every expression keeps the
//! precision the C source gives it (`float` here, `double` there), so the maps match bit for bit.

use rayon::prelude::*;

/// `BIG` is a `double` literal: compared as a double, stored as a float where a float holds it.
const BIG: f64 = 1e30;
const FBIG: f32 = 1e30;
const BACK_MINGOODFRAC: f64 = 0.5;
const QUANTIF_NSIGMA: i64 = 5;
const QUANTIF_NMAXLEVELS: i32 = 4096;
const QUANTIF_AMIN: i64 = 4;
const EPS: f64 = 1e-4;

/// Statistics of one box of the grid (`backstruct`).
#[derive(Clone, Default)]
struct Mesh {
    mean: f32,
    sigma: f32,
    histo: Vec<i64>,
    nlevels: i32,
    qzero: f32,
    qscale: f32,
    npix: i64,
}

/// A background map (`sep_bkg`).
#[derive(Clone, Debug)]
pub struct Background {
    pub w: usize,
    pub h: usize,
    pub nx: usize,
    pub ny: usize,
    pub bw: usize,
    pub bh: usize,
    /// `globalback`
    pub global: f32,
    /// `globalrms`
    pub globalrms: f32,
    back: Vec<f32>,
    dback: Vec<f32>,
    sigma: Vec<f32>,
    dsigma: Vec<f32>,
}

/// The options of `sep.Background(data, mask, maskthresh, bw, bh, fw, fh, fthresh)`.
#[derive(Clone, Copy, Debug)]
pub struct BackgroundOptions {
    pub bw: usize,
    pub bh: usize,
    pub fw: usize,
    pub fh: usize,
    pub fthresh: f32,
    pub maskthresh: f32,
}

impl Default for BackgroundOptions {
    fn default() -> Self {
        Self { bw: 64, bh: 64, fw: 3, fh: 3, fthresh: 0.0, maskthresh: 0.0 }
    }
}

/// `fqmedian`: the median of the values, sorted in place (`qsort` with a `double` comparison).
pub(crate) fn fqmedian(ra: &mut [f32]) -> f32 {
    ra.sort_by(|a, b| crate::parx::cmp_nan_last(f64::from(*a), f64::from(*b)));
    let n = ra.len();
    if n < 2 {
        ra.first().copied().unwrap_or(0.0)
    } else if n & 1 == 1 {
        ra[n / 2]
    } else {
        (f64::from(ra[n / 2 - 1] + ra[n / 2]) / 2.0) as f32
    }
}

/// `backstat`: the clipped mean and sigma of each box of one row of boxes.
#[allow(clippy::too_many_arguments)]
fn backstat(meshes: &mut [Mesh], buf: &[f32], wbuf: Option<&[f32]>, bufsize: usize, w: usize, bw0: usize, maskthresh: f32) {
    let h = bufsize / w;
    let step = (2.0 / std::f64::consts::PI).sqrt() * QUANTIF_NSIGMA as f64 / QUANTIF_AMIN as f64;
    let n = meshes.len();
    let work = |(m, bm): (usize, &mut Mesh)| {
        let bw = if m == n - 1 && w % bw0 != 0 { w % bw0 } else { bw0 };
        let start = m * bw0;
        let ok = |i: usize| wbuf.is_none_or(|wb| wb[i] <= maskthresh);
        let (mut mean, mut sigma, mut npix) = (0.0f64, 0.0f64, 0i64);
        crate::parx::simd(|| {
            for y in 0..h {
                for x in 0..bw {
                    let i = start + y * w + x;
                    let pix = f64::from(buf[i]);
                    if ok(i) && pix > -BIG {
                        mean += pix;
                        sigma += pix * pix;
                        npix += 1;
                    }
                }
            }
        });
        if (npix as f32) < ((bw * h) as f64 * BACK_MINGOODFRAC) as f32 {
            bm.mean = -FBIG;
            bm.sigma = -FBIG;
            return;
        }
        mean /= npix as f64;
        let sig = sigma / npix as f64 - mean * mean;
        sigma = if sig > 0.0 { sig.sqrt() } else { 0.0 };
        let lcut = (mean - 2.0 * sigma) as f32;
        let hcut = (mean + 2.0 * sigma) as f32;
        mean = 0.0;
        sigma = 0.0;
        npix = 0;
        crate::parx::simd(|| {
            for y in 0..h {
                for x in 0..bw {
                    let i = start + y * w + x;
                    let p = buf[i];
                    if ok(i) && p <= hcut && p >= lcut {
                        let pix = f64::from(p);
                        mean += pix;
                        sigma += pix * pix;
                        npix += 1;
                    }
                }
            }
        });
        bm.npix = npix;
        mean /= npix as f64;
        let sig = sigma / npix as f64 - mean * mean;
        let sigma = if sig > 0.0 { sig.sqrt() } else { 0.0 };
        bm.mean = mean as f32;
        bm.sigma = sigma as f32;
        bm.nlevels = ((step * npix as f64 + 1.0) as i32).min(QUANTIF_NMAXLEVELS);
        bm.qscale = if sigma > 0.0 { ((2 * QUANTIF_NSIGMA) as f64 * sigma / f64::from(bm.nlevels)) as f32 } else { 1.0 };
        bm.qzero = (mean - QUANTIF_NSIGMA as f64 * sigma) as f32;
    };
    if bufsize >= crate::parx::MIN_LEN {
        meshes.par_iter_mut().enumerate().for_each(work);
    } else {
        meshes.iter_mut().enumerate().for_each(work);
    }
}

/// `backhisto`: the histogram of each box of one row of boxes.
#[allow(clippy::too_many_arguments)]
fn backhisto(meshes: &mut [Mesh], buf: &[f32], wbuf: Option<&[f32]>, bufsize: usize, w: usize, bw0: usize, maskthresh: f32) {
    let h = bufsize / w;
    let n = meshes.len();
    let work = |(m, bm): (usize, &mut Mesh)| {
        if f64::from(bm.mean) <= -BIG {
            return;
        }
        let bw = if m == n - 1 && w % bw0 != 0 { w % bw0 } else { bw0 };
        let start = m * bw0;
        let nlevels = i64::from(bm.nlevels);
        let qscale = bm.qscale;
        let cste = (0.499999 - f64::from(bm.qzero / qscale)) as f32;
        crate::parx::simd(|| {
            for y in 0..h {
                for x in 0..bw {
                    let i = start + y * w + x;
                    let bin = (buf[i] / qscale + cste) as i64;
                    if wbuf.is_none_or(|wb| wb[i] <= maskthresh) && bin < nlevels && bin >= 0 {
                        bm.histo[bin as usize] += 1;
                    }
                }
            }
        });
    };
    if bufsize >= crate::parx::MIN_LEN {
        meshes.par_iter_mut().enumerate().for_each(work);
    } else {
        meshes.iter_mut().enumerate().for_each(work);
    }
}

/// `backguess`: the mode and the sigma of a box from its histogram.
fn backguess(bkg: &Mesh) -> (f32, f32) {
    if f64::from(bkg.mean) <= -BIG {
        return (-FBIG, -FBIG);
    }
    let histo = &bkg.histo;
    let nlevelsm1 = i64::from(bkg.nlevels) - 1;
    let (mut lcut, mut hcut) = (0i64, nlevelsm1);
    let mut sig = 10.0 * nlevelsm1 as f64;
    let mut sig1 = 1.0f64;
    let mut mea = f64::from(bkg.mean);
    let mut med = mea;
    let mut n = 100;
    while n > 0 && sig >= 0.1 && (sig / sig1 - 1.0).abs() > EPS {
        n -= 1;
        sig1 = sig;
        let mut sum: u64 = 0;
        mea = 0.0;
        sig = 0.0;
        let (mut lowsum, mut highsum): (u64, u64) = (0, 0);
        let mut hilow = lcut;
        let mut hihigh = hcut;
        for i in lcut..=hcut {
            if lowsum < highsum {
                lowsum = lowsum.wrapping_add(histo[hilow as usize] as u64);
                hilow += 1;
            } else {
                highsum = highsum.wrapping_add(histo[hihigh as usize] as u64);
                hihigh -= 1;
            }
            let pix = histo[i as usize];
            sum = sum.wrapping_add(pix as u64);
            let dpix = pix as f64 * i as f64;
            mea += dpix;
            sig += dpix * i as f64;
        }
        med = if hihigh >= 0 {
            // The C reads one bin past the end when the low pointer ran out; that bin is zero.
            let lo = histo.get(hilow as usize).copied().unwrap_or(0);
            let hi = histo[hihigh as usize];
            hihigh as f64 + 0.5 + (highsum as f64 - lowsum as f64) / (2.0 * (if lo > hi { lo } else { hi }) as f64)
        } else {
            0.0
        };
        if sum != 0 {
            mea /= sum as f64;
            sig = sig / sum as f64 - mea * mea;
        }
        sig = if sig > 0.0 { sig.sqrt() } else { 0.0 };
        let ftemp = med - 3.0 * sig;
        lcut = if ftemp > 0.0 { (if ftemp > 0.0 { ftemp + 0.5 } else { ftemp - 0.5 }) as i64 } else { 0 };
        let ftemp = med + 3.0 * sig;
        hcut = if ftemp < nlevelsm1 as f64 { (if ftemp > 0.0 { ftemp + 0.5 } else { ftemp - 0.5 }) as i64 } else { nlevelsm1 };
    }
    let (qzero, qscale) = (f64::from(bkg.qzero), f64::from(bkg.qscale));
    let mean = if sig.abs() > 0.0 {
        // `fabs(sigma / (sig * qscale) - 1) < 0.0` never holds.
        if ((mea - med) / sig).abs() < 0.3 { qzero + (2.5 * med - 1.5 * mea) * qscale } else { qzero + med * qscale }
    } else {
        qzero + mea * qscale
    };
    (mean as f32, (sig * qscale) as f32)
}

/// `filterback`: bad boxes replaced by their nearest good ones, the map median filtered, the
/// global level and rms taken as the medians of the maps.
fn filterback(bkg: &mut Background, fw: usize, fh: usize, fthresh: f64) {
    let (nx, ny, np) = (bkg.nx as i64, bkg.ny as i64, (bkg.nx * bkg.ny) as i64);
    let npx = (fw / 2) as i64;
    let npy = (fh / 2) as i64 * nx;
    let back = &mut bkg.back;
    let sigma = &mut bkg.sigma;
    let mut back2 = vec![0.0f32; np as usize];
    let mut sigma2 = vec![0.0f32; np as usize];
    let mut i = 0usize;
    for py in 0..ny {
        for px in 0..nx {
            back2[i] = back[i];
            if f64::from(back2[i]) <= -BIG {
                let (mut d2min, mut nmin, mut val, mut sval) = (FBIG, 0i32, 0.0f32, 0.0f32);
                let mut j = 0usize;
                for y in 0..ny {
                    for x in 0..nx {
                        if f64::from(back[j]) > -BIG {
                            let d2 = (x - px) as f32 * (x - px) as f32 + ((y - py) * (y - py)) as f32;
                            if d2 < d2min {
                                val = back[j];
                                sval = sigma[j];
                                nmin = 1;
                                d2min = d2;
                            } else if d2 == d2min {
                                val += back[j];
                                sval += sigma[j];
                                nmin += 1;
                            }
                        }
                        j += 1;
                    }
                }
                back2[i] = if nmin != 0 { val / nmin as f32 } else { 0.0 };
                sigma[i] = if nmin != 0 { sval / nmin as f32 } else { 1.0 };
            }
            i += 1;
        }
    }
    back.copy_from_slice(&back2);
    let mut bmask = Vec::new();
    let mut smask = Vec::new();
    let mut py = 0i64;
    while py < np {
        let npy2 = (np - py - nx).min(npy).min(py);
        for px in 0..nx {
            let npx2 = (nx - px - 1).min(npx).min(px);
            bmask.clear();
            smask.clear();
            let mut dpy = -npy2;
            while dpy <= npy2 {
                let y = py + dpy;
                for dpx in -npx2..=npx2 {
                    let x = px + dpx;
                    bmask.push(back[(x + y) as usize]);
                    smask.push(sigma[(x + y) as usize]);
                }
                dpy += nx;
            }
            let k = (px + py) as usize;
            let med = fqmedian(&mut bmask);
            if f64::from(med - back[k]).abs() >= fthresh {
                back2[k] = med;
                sigma2[k] = fqmedian(&mut smask);
            } else {
                back2[k] = back[k];
                sigma2[k] = sigma[k];
            }
        }
        py += nx;
    }
    back.copy_from_slice(&back2);
    bkg.global = fqmedian(&mut back2);
    sigma.copy_from_slice(&sigma2);
    bkg.globalrms = fqmedian(&mut sigma2);
    if bkg.globalrms <= 0.0 {
        // `sigma2` is sorted now: the median of its positive tail.
        let mut i = np;
        let mut t = np as usize;
        loop {
            if i == 0 {
                i = -1;
                break;
            }
            i -= 1;
            t -= 1;
            if sigma2[t] <= 0.0 {
                break;
            }
        }
        bkg.globalrms = if i >= 0 && i < np - 1 { fqmedian(&mut sigma2[(t + 1)..]) } else { 1.0 };
    }
}

/// `makebackspline`: the second derivatives along y at the nodes of a map.
fn makebackspline(nx: usize, ny: usize, map: &[f32], dmap: &mut [f32]) {
    if ny <= 1 {
        for slot in &mut dmap[..nx] {
            *slot = 0.0;
        }
        return;
    }
    let mut u = vec![0.0f32; ny - 1];
    for x in 0..nx {
        dmap[x] = 0.0;
        u[0] = 0.0;
        let mut ui = 0usize;
        for y in 1..ny - 1 {
            let at = x + y * nx;
            let temp = -1.0f32 / (dmap[at - nx] + 4.0);
            dmap[at] = temp;
            let t = temp * (u[ui] - 6.0 * (map[at + nx] + map[at - nx] - 2.0 * map[at]));
            ui += 1;
            u[ui] = t;
        }
        let mut at = x + (ny - 1) * nx;
        dmap[at] = 0.0;
        for _ in 0..ny - 2 {
            let temp = dmap[at];
            at -= nx;
            dmap[at] = (f64::from(dmap[at] * temp + u[ui]) / 6.0) as f32;
            ui = ui.saturating_sub(1);
        }
    }
}

impl Background {
    /// `sep_background` on a float image (row-major, `w` by `h`), with an optional mask.
    pub fn new(data: &[f32], w: usize, h: usize, mask: Option<&[f32]>, opt: BackgroundOptions) -> Self {
        let (bw, bh) = (opt.bw, opt.bh);
        let maskthresh = if mask.is_some() { opt.maskthresh } else { 0.0 };
        let nx = ((w as i64 - 1) / bw as i64 + 1).max(1) as usize;
        let ny = ((h as i64 - 1) / bh as i64 + 1).max(1) as usize;
        let nb = nx * ny;
        let mut out = Background {
            w,
            h,
            nx,
            ny,
            bw,
            bh,
            global: 0.0,
            globalrms: 0.0,
            back: vec![0.0; nb],
            dback: vec![0.0; nb],
            sigma: vec![0.0; nb],
            dsigma: vec![0.0; nb],
        };
        let npix = w * h;
        let mut bufsize = w * bh;
        let mut meshes = vec![Mesh::default(); nx];
        let mut offset = 0usize;
        for j in 0..ny {
            if j == ny - 1 && npix % bufsize != 0 {
                bufsize = npix % bufsize;
            }
            let buf = &data[offset..offset + bufsize];
            let wbuf = mask.map(|m| &m[offset..offset + bufsize]);
            backstat(&mut meshes, buf, wbuf, bufsize, w, bw, maskthresh);
            for bm in &mut meshes {
                bm.histo = if f64::from(bm.mean) <= -BIG { Vec::new() } else { vec![0; bm.nlevels.max(0) as usize] };
            }
            backhisto(&mut meshes, buf, wbuf, bufsize, w, bw, maskthresh);
            for (m, bm) in meshes.iter_mut().enumerate() {
                let k = m + nx * j;
                let (b, s) = backguess(bm);
                out.back[k] = b;
                out.sigma[k] = s;
                bm.histo = Vec::new();
            }
            offset += bufsize;
        }
        filterback(&mut out, opt.fw, opt.fh, f64::from(opt.fthresh));
        let (back, sigma) = (out.back.clone(), out.sigma.clone());
        makebackspline(nx, ny, &back, &mut out.dback);
        makebackspline(nx, ny, &sigma, &mut out.dsigma);
        out
    }

    /// `bkg_line_flt_internal`: one row of the bicubic interpolation of a map.
    fn line(&self, values: &[f32], dvalues: &[f32], y: usize, line: &mut [f32]) {
        let nbx = self.nx;
        let nby = self.ny;
        let (node, dnode): (Vec<f32>, Vec<f32>) = if nby > 1 {
            let mut dy = (f64::from(y as f32 / self.bh as f32) - 0.5) as f32;
            let mut yl = dy as i64;
            dy -= yl as f32;
            if yl < 0 {
                yl = 0;
                dy = (f64::from(dy) - 1.0) as f32;
            } else if yl >= nby as i64 - 1 {
                yl = if nby < 2 { 0 } else { nby as i64 - 2 };
                dy = (f64::from(dy) + 1.0) as f32;
            }
            let cdy = 1.0 - dy;
            let dy3 = dy * dy * dy - dy;
            let cdy3 = cdy * cdy * cdy - cdy;
            let ystep = nbx * yl as usize;
            let node: Vec<f32> = (0..nbx)
                .map(|x| {
                    cdy * values[ystep + x] + dy * values[ystep + nbx + x] + cdy3 * dvalues[ystep + x] + dy3 * dvalues[ystep + nbx + x]
                })
                .collect();
            let mut dnode = vec![0.0f32; nbx];
            if nbx > 1 {
                let mut u = vec![0.0f32; nbx - 1];
                let mut ui = 0usize;
                let mut d = 0usize;
                for nodep in 1..nbx - 1 {
                    let temp = -1.0f32 / (dnode[d] + 4.0);
                    d += 1;
                    dnode[d] = temp;
                    let t = temp * (u[ui] - 6.0 * (node[nodep + 1] + node[nodep - 1] - 2.0 * node[nodep]));
                    ui += 1;
                    u[ui] = t;
                }
                d += 1;
                dnode[d] = 0.0;
                for _ in 0..nbx - 2 {
                    let temp = dnode[d];
                    d -= 1;
                    dnode[d] = (f64::from(dnode[d] * temp + u[ui]) / 6.0) as f32;
                    ui = ui.saturating_sub(1);
                }
            }
            (node, dnode)
        } else {
            (values.to_vec(), dvalues.to_vec())
        };
        if nbx > 1 {
            let nx = self.bw;
            let xstep = (1.0 / nx as f64) as f32;
            let changepoint = nx / 2;
            let mut dx = (xstep - 1.0) / 2.0;
            let dx0 = ((nx + 1) % 2) as f32 * xstep / 2.0;
            let (mut lo, mut xnode) = (0usize, 0usize);
            let mut i = 0usize;
            for out in line.iter_mut().take(self.w) {
                if i == changepoint && xnode > 0 && xnode < nbx - 1 {
                    lo += 1;
                    dx = dx0;
                }
                let cdx = 1.0 - dx;
                *out = cdx * (node[lo] + (cdx * cdx - 1.0) * dnode[lo]) + dx * (node[lo + 1] + (dx * dx - 1.0) * dnode[lo + 1]);
                if i == nx {
                    xnode += 1;
                    i = 0;
                }
                i += 1;
                dx += xstep;
            }
        } else {
            for out in line.iter_mut().take(self.w) {
                *out = node[0];
            }
        }
    }

    /// `back()`: the background map at every pixel.
    pub fn back(&self) -> Vec<f32> {
        self.map(&self.back, &self.dback)
    }

    /// `rms()`: the noise map at every pixel.
    pub fn rms(&self) -> Vec<f32> {
        self.map(&self.sigma, &self.dsigma)
    }

    fn map(&self, values: &[f32], dvalues: &[f32]) -> Vec<f32> {
        let mut out = vec![0.0f32; self.w * self.h];
        if self.w > 0 && self.h > 0 {
            crate::parx::chunks_exact_mut_enum(&mut out, self.w, |y, row| {
                self.line(values, dvalues, y, row);
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_frame_has_a_flat_background() {
        let data = vec![0.25f32; 200 * 150];
        let b = Background::new(&data, 200, 150, None, BackgroundOptions::default());
        assert!(b.back().iter().all(|v| (*v - 0.25).abs() < 1e-6));
        assert!((b.global - 0.25).abs() < 1e-6);
    }

    #[test]
    fn the_median_of_an_even_count_is_the_mean_of_the_middle_pair() {
        assert_eq!(fqmedian(&mut [3.0, 1.0, 2.0, 4.0]), 2.5);
        assert_eq!(fqmedian(&mut [5.0]), 5.0);
        // Must not panic when NaN samples are mixed with finite values.
        let mut with_nan = [3.0, f32::NAN, 1.0, 2.0, f32::NAN, 4.0, 0.5];
        let m = fqmedian(&mut with_nan);
        assert_eq!(m, 3.0);
    }
}
