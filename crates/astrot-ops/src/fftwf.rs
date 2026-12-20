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

//! The single precision Fourier transforms of the engine, planned the way the reference plans
//! them with FFTW: a session sets the threads and imports the wisdom, the plans of the
//! deconvolution images are made with the wisdom only or measured (`img_t::fft`), the others
//! estimated (`fft::c2c`, `fourier_transform`). Without the library the same transforms run on
//! the radix passes of [`crate::pocketfft`].

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub use astrot_fftw::{AlignedBuf, C32};

use crate::pocketfft::{self, Cx};

/// `FFTW_FORWARD` / `FFTW_BACKWARD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dir {
    /// The forward transform (exponent `-1`), unscaled.
    Forward,
    /// The backward transform (exponent `+1`), unscaled.
    Backward,
}

impl Dir {
    fn sign(self) -> i32 {
        match self {
            Self::Forward => astrot_fftw::FORWARD,
            Self::Backward => astrot_fftw::BACKWARD,
        }
    }
}

/// How a plan is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Planning {
    /// `FFTW_ESTIMATE`.
    Estimate,
    /// `FFTW_WISDOM_ONLY`, then the flags of `core.fftwf_strategy` (`FFTW_MEASURE` by default)
    /// when the wisdom has no plan for the problem
    /// (`img_t::fft` / `img_t::ifft` of the reference).
    WisdomOrMeasure,
}

/// The planner flags of the measured plans (`core.fftwf_strategy`: the raw FFTW flags, 0 =
/// `FFTW_MEASURE` by default).
static STRATEGY: AtomicU32 = AtomicU32::new(astrot_fftw::MEASURE);
/// The time limit of the planner in seconds (`core.fftw_timelimit`, 60 by default), as bits.
static TIMELIMIT: AtomicU64 = AtomicU64::new(0x404E_0000_0000_0000);
/// Whether the plans use the threads of the session (`core.fftw_multithreaded`, on by default).
static MULTITHREADED: AtomicBool = AtomicBool::new(true);

/// The planner preferences: the flags of the measured plans, the time limit and the threads.
/// Read by the next [`Session::begin`] and by every plan made afterwards.
pub fn configure(strategy: u32, timelimit: f64, multithreaded: bool) {
    STRATEGY.store(strategy, Ordering::Relaxed);
    TIMELIMIT.store(timelimit.to_bits(), Ordering::Relaxed);
    MULTITHREADED.store(multithreaded, Ordering::Relaxed);
}

/// The wisdom file of AstroT.
fn own_wisdom() -> Option<PathBuf> {
    astrot_core::dirs::cache_home().map(|d| d.join("astrot").join("fftw_threaded.wisdom"))
}

/// The wisdom file of the reference (`fftw_threaded.wisdom` in the cache directory of
/// GLib: the Internet cache on Windows, `$XDG_CACHE_HOME` or `~/.cache` elsewhere), read in
/// place of AstroT's own when it exists, so the plans the reference measured are the ones used.
fn reference_wisdom() -> Option<PathBuf> {
    const NAME: &str = "siril_fftw_threaded.wisdom";
    if cfg!(windows) {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
        Some(local.join("Microsoft").join("Windows").join("INetCache").join(NAME))
    } else {
        astrot_core::dirs::cache_home().map(|d| d.join(NAME))
    }
}

/// A run of transforms: the threads of the plans and the time limit of the planner are set,
/// the wisdom is imported, and written back when the session ends.
#[derive(Debug)]
pub struct Session {
    active: bool,
}

impl Session {
    /// `fftwf_plan_with_nthreads(threads)` (one thread when the multithreaded preference is
    /// off), `fftwf_set_timelimit` with the preference (60 s by default) and the import of the
    /// wisdom. Without the library the session does nothing.
    pub fn begin(threads: usize) -> Self {
        if !astrot_fftw::available() {
            return Self { active: false };
        }
        astrot_fftw::set_timelimit(f64::from_bits(TIMELIMIT.load(Ordering::Relaxed)));
        if threads > 1 && MULTITHREADED.load(Ordering::Relaxed) {
            astrot_fftw::plan_with_nthreads(threads);
        } else {
            astrot_fftw::plan_with_nthreads(1);
        }
        // the planner keeps an entry it already has over an imported one, so only one file is
        // read: the reference's when there is one (its measured plans are the ones to use, and
        // they are written back into AstroT's file), AstroT's otherwise
        let imported = match reference_wisdom().filter(|p| p.is_file()) {
            Some(path) => astrot_fftw::import_wisdom(&path),
            None => own_wisdom().is_some_and(|p| astrot_fftw::import_wisdom(&p)),
        };
        if !imported {
            astrot_fftw::import_system_wisdom();
        }
        Self { active: true }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.active
            && let Some(path) = own_wisdom()
        {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            astrot_fftw::export_wisdom(&path);
        }
    }
}

type Key = (usize, usize, usize, Dir, Planning);

/// The plans already made, one per problem, as the reference keeps them (`make_plan` caches
/// them, and a measured plan lands in the wisdom the next `FFTW_WISDOM_ONLY` finds).
fn plans() -> &'static Mutex<HashMap<Key, Arc<astrot_fftw::Plan>>> {
    static PLANS: std::sync::OnceLock<Mutex<HashMap<Key, Arc<astrot_fftw::Plan>>>> = std::sync::OnceLock::new();
    PLANS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn plan_for(h: usize, w: usize, d: usize, dir: Dir, planning: Planning, buf: &mut AlignedBuf) -> Option<Arc<astrot_fftw::Plan>> {
    if !astrot_fftw::available() {
        return None;
    }
    let key = (h, w, d, dir, planning);
    let mut map = plans().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(p) = map.get(&key) {
        return Some(Arc::clone(p));
    }
    let made = match planning {
        Planning::Estimate => astrot_fftw::Plan::many_2d_in_place(h, w, d, buf, dir.sign(), astrot_fftw::ESTIMATE),
        Planning::WisdomOrMeasure => astrot_fftw::Plan::many_2d_in_place(h, w, d, buf, dir.sign(), astrot_fftw::WISDOM_ONLY)
            .or_else(|| astrot_fftw::Plan::many_2d_in_place(h, w, d, buf, dir.sign(), STRATEGY.load(Ordering::Relaxed))),
    }?;
    let made = Arc::new(made);
    map.insert(key, Arc::clone(&made));
    Some(made)
}

/// The unscaled in-place transform of the `d` interleaved channels of an `h` x `w` plane
/// (`fftwf_plan_many_dft` with the layout of the reference's images).
pub fn many_2d(buf: &mut AlignedBuf, h: usize, w: usize, d: usize, dir: Dir, planning: Planning) {
    if let Some(plan) = plan_for(h, w, d, dir, planning, buf)
        && plan.run_in_place(buf)
    {
        return;
    }
    fallback_many(buf, h, w, d, dir);
}

fn fallback_many(buf: &mut [C32], h: usize, w: usize, d: usize, dir: Dir) {
    // the backward transform is the forward one of the conjugate, conjugated
    let sign = if dir == Dir::Forward { 1.0 } else { -1.0 };
    for c in 0..d {
        let mut plane: Vec<Cx<f32>> = (0..h * w).map(|i| Cx::new(buf[i * d + c].re, sign * buf[i * d + c].im)).collect();
        pocketfft::fft2(&mut plane, w, h, true);
        for (i, v) in plane.iter().enumerate() {
            buf[i * d + c] = C32::new(v.r, sign * v.i);
        }
    }
}

/// `fftwf_plan_dft_2d(h, w, input, output, sign, FFTW_ESTIMATE)` and its execution: the
/// unscaled out-of-place transform of a plane (`fourier_transform` of the reference).
pub fn dft_2d(input: &[C32], h: usize, w: usize, dir: Dir) -> Vec<C32> {
    if astrot_fftw::available() {
        let mut src = AlignedBuf::zeroed(h * w);
        let mut dst = AlignedBuf::zeroed(h * w);
        if let Some(plan) = astrot_fftw::Plan::dft_2d(h, w, &mut src, &mut dst, dir.sign(), astrot_fftw::ESTIMATE) {
            src.copy_from_slice(input);
            if plan.run(&mut src, &mut dst) {
                return dst.to_vec();
            }
        }
    }
    let mut buf = AlignedBuf::from_slice(input);
    fallback_many(&mut buf, h, w, 1, dir);
    buf.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fallback_goes_back_and_forth() {
        let (h, w) = (6, 10);
        let input: Vec<C32> = (0..h * w).map(|i| C32::new(i as f32, (i % 3) as f32)).collect();
        let mut buf = AlignedBuf::from_slice(&input);
        fallback_many(&mut buf, h, w, 1, Dir::Forward);
        assert!((buf[0].re - (0..60).sum::<usize>() as f32).abs() < 1e-3);
        fallback_many(&mut buf, h, w, 1, Dir::Backward);
        for (a, b) in buf.iter().zip(&input) {
            assert!((a.re / 60.0 - b.re).abs() < 1e-4 && (a.im / 60.0 - b.im).abs() < 1e-4);
        }
    }
}
