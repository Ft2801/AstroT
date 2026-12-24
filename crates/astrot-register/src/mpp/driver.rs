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

use rayon::prelude::*;

use super::align::{align_average_frame_streamed, align_global_from_provider};
use super::ap::{MppAps, ap_create_grid, blur_mean_frame_for_ap};
use super::config::MppConfig;
use super::rank::{blur_mono_for_align, rank_average_brightness, rank_score_normalized};
use super::shift::{FrameOffset, MppShifts, shift_field_smooth, shift_frame_offsets};
use super::stack::{
    ApQualities, ApUse, ap_compute_frame_qualities_streamed, stack_apply_shifts_streamed, stack_compute_shifts_streamed,
    stack_merge_alignment_point_buffers, stack_selection_weight,
};
use super::warp_stack::{DerotMapProvider, WarpStackResult, stack_warp_apply_streamed};

/// Reads one frame through the reader shared by the streaming passes. A poisoned lock is
/// reported as a missing frame, the same way an unreadable file is.
fn read_locked<R: FnMut(usize) -> Option<Vec<u16>>>(reader: &std::sync::Mutex<R>, i: usize) -> Option<Vec<u16>> {
    match reader.lock() {
        Ok(mut read) => read(i),
        Err(_) => None,
    }
}

pub const USHORT_IMG: i32 = 20;

pub fn mpp_bitdepth_from_fits_bitpix(bitpix: i32) -> i32 {
    if bitpix == 8 { 8 } else { 16 }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MemMode {
    Cached,
    HalfCached,
    PartialCached,
    Streaming,
}

#[derive(Clone, Copy, Debug)]
pub struct MemPick {
    pub mode: MemMode,
    pub threads: usize,
    pub cached_count: usize,
    pub blurred_count: usize,
}

/// Port of mpp_pick_memory_mode. `budget_bytes` is the configured memory cap
/// (the engine: get_max_memory_in_MB() x MB).
#[allow(clippy::too_many_arguments)]
pub fn pick_memory_mode(
    n: usize,
    rx: usize,
    ry: usize,
    channels: usize,
    bytes_per_sample: usize,
    cached_copies: usize,
    half_cached_copies: usize,
    max_threads: usize,
    per_thread_in_flight: usize,
    output_bytes: u64,
    budget_bytes: u64,
    stage_name: &str,
    log: &mut dyn FnMut(&str),
) -> Result<MemPick, String> {
    if n == 0 || rx == 0 || ry == 0 || channels < 1 || max_threads < 1 || per_thread_in_flight < 1 || bytes_per_sample < 1 {
        return Err("EINVAL".into());
    }
    let per_frame = (rx * ry * channels * bytes_per_sample) as u64;
    let blurred_per_frame = (rx * ry * channels * 2) as u64;
    let budget = budget_bytes;
    let per_thread_bytes = per_thread_in_flight as u64 * per_frame;

    let best_threads_for = |tier_persistent: u64| -> usize {
        let fixed = tier_persistent + output_bytes;
        if fixed >= budget {
            return 0;
        }
        let headroom = budget - fixed;
        let max_t_fit = headroom / per_thread_bytes;
        if max_t_fit < 1 {
            return 0;
        }
        std::cmp::min(max_threads as u64, max_t_fit) as usize
    };
    let persistent_for = |copies: usize| -> u64 {
        if copies == 0 {
            return 0;
        }
        n as u64 * per_frame + (copies as u64).saturating_sub(1) * n as u64 * blurred_per_frame
    };
    let cached_persistent = persistent_for(cached_copies);
    let half_persistent = persistent_for(half_cached_copies);

    let mut picked: Option<(MemMode, usize, usize, usize, u64)> = None;

    if cached_copies > 0 {
        let t = best_threads_for(cached_persistent);
        if t > 0 {
            picked = Some((MemMode::Cached, t, n, n, cached_persistent + t as u64 * per_thread_bytes + output_bytes));
        }
    }
    if picked.is_none() && half_cached_copies > 0 {
        let t = best_threads_for(half_persistent);
        if t > 0 {
            let mut k_blur = 0usize;
            let mut bytes = half_persistent + t as u64 * per_thread_bytes + output_bytes;
            if cached_copies >= 2 {
                let fixed = bytes;
                if budget > fixed {
                    let headroom = budget - fixed;
                    let k_fit = headroom / blurred_per_frame;
                    if k_fit >= 1 {
                        k_blur = std::cmp::min(n as u64, k_fit) as usize;
                        bytes += k_blur as u64 * blurred_per_frame;
                    }
                }
            }
            picked = Some((MemMode::HalfCached, t, n, k_blur, bytes));
        }
    }
    if picked.is_none() && half_cached_copies > 0 {
        let fixed = max_threads as u64 * per_thread_bytes + output_bytes;
        if budget > fixed {
            let headroom = budget - fixed;
            let per_cached_frame = half_cached_copies as u64 * per_frame;
            let k_fit = headroom / per_cached_frame;
            if k_fit >= 1 {
                let k = std::cmp::min((n - 1) as u64, k_fit) as usize;
                if k >= 1 {
                    picked = Some((
                        MemMode::PartialCached,
                        max_threads,
                        k,
                        0,
                        half_cached_copies as u64 * k as u64 * per_frame + max_threads as u64 * per_thread_bytes + output_bytes,
                    ));
                }
            }
        }
    }
    if picked.is_none() {
        let t = best_threads_for(0);
        if t > 0 {
            picked = Some((MemMode::Streaming, t, 0, 0, t as u64 * per_thread_bytes + output_bytes));
        }
    }
    let (mode, t, k, k_blur, bytes) = match picked {
        Some(p) => p,
        None => {
            let need = per_thread_bytes + output_bytes;
            log(&format!(
                "{stage_name}: not enough memory - even a single in-flight frame \
                 ({need} bytes for {rx}x{ry}x{channels}) exceeds the {budget} byte budget. \
                 Use a smaller crop or increase the memory ratio in Preferences."
            ));
            return Err("ENOMEM".into());
        }
    };
    let dropped_tier = cached_copies > 0 && mode != MemMode::Cached;
    let clamped_threads = t < max_threads;
    if dropped_tier {
        let name = match mode {
            MemMode::PartialCached => format!("partial-cached mode, {k}/{n} frames cached"),
            MemMode::HalfCached if k_blur > 0 => {
                format!("half-cached mode + {k_blur}/{n} blurred top-up")
            }
            m => format!("{m:?} mode"),
        };
        log(&format!("{stage_name}: {name}, {t} thread(s) ({bytes} bytes used, {budget} available)"));
    } else if clamped_threads {
        log(&format!("{stage_name}: {t}/{max_threads} threads ({bytes} used, {budget} available)"));
    }
    Ok(MemPick { mode, threads: t, cached_count: k, blurred_count: k_blur })
}

/// mpp_analysis_in_flight_slots: peak_bpp 8 mono / 14 CFA / 18 RGB.
pub fn analysis_in_flight_slots(peak_bpp: i32, bitdepth: i32) -> usize {
    let bps = if bitdepth == 8 { 1 } else { 2 };
    ((peak_bpp + bps - 1) / bps) as usize
}

/// Analysis cache attached to a run (top-K-by-quality raw analysis frames).
#[derive(Debug)]
pub struct RunCache {
    pub raw_frames: Vec<Option<Vec<u16>>>,
    pub populated_count: usize,
    /// The frames through [`blur_mono_for_align`] that the analysis already made for the global
    /// alignment: the per-AP qualities and the shifts of Stage B read them instead of blurring
    /// the same frames twice more (same samples, so the same results bit for bit).
    pub blurred_frames: Vec<Option<Vec<u16>>>,
}

/// Fully populated MPP run (mirror of mpp_run_t, owned). Frame geometry
/// helpers and all stored fields follow the C++ run layout.
#[derive(Debug)]
pub struct MppRun {
    pub cfg: MppConfig,
    pub num_frames: usize,
    pub frame_rows: usize,
    pub frame_cols: usize,
    pub num_layers: usize,
    pub bitdepth: i32,
    pub quality: Vec<f64>,
    pub frame_brightness: Vec<f64>,
    pub included: Vec<u8>,
    /// 2*N (dy, dx) content-translation per frame, to-align convention.
    pub global_shifts: Vec<(f64, f64)>,
    pub best_frame_idx: i32,
    pub patch_yxyx: [i32; 4],
    pub intersection: [i32; 4],
    /// Mean (reference) frame over the intersection, CV_32S equivalent.
    pub mean_frame_i32: Vec<i32>,
    pub aps: MppAps,
    pub stack_size: usize,
    pub taper: i32,
    pub selected_per_ap: usize,
    pub best_frame_indices: Option<Vec<i32>>, // M rows x selected_per_ap
    pub shifts: Option<Box<MppShifts>>,
    pub cache: Option<RunCache>,
    /// AP editor bookkeeping (mirrors mpp_aps.user_edited).
    pub user_edited: i32,
}

/// register_stack_size_from_cfg: round-up % of N; explicit number wins.
pub fn register_stack_size_from_cfg(cfg: &MppConfig, n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    let s = if cfg.alignment_points_frame_number > 0 {
        cfg.alignment_points_frame_number as usize
    } else {
        ((n as f64 * cfg.alignment_points_frame_percent as f64 / 100.0).ceil() as i64).max(1) as usize
    };
    s.min(n)
}

/// stack_size_from_cfg: STACK-time per-AP target (stack controls).
pub fn stack_size_from_cfg(cfg: &MppConfig, n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    let s = if cfg.stack_frame_number > 0 {
        cfg.stack_frame_number as usize
    } else {
        ((n as f64 * cfg.stack_frame_percent as f64 / 100.0).ceil() as i64).max(1) as usize
    };
    s.min(n)
}

impl MppRun {
    /// apq_from_run: reconstruct ApQualities. The row stride of
    /// best_frame_indices is the BAKED selected_per_ap, NOT the current
    /// stack_size; the taper is re-clamped against the new target and the
    /// baked stride (taper = min(run.taper, stack_size/2, stack_size-1,
    /// stride-stack_size)); selection weights re-derive from rank.
    pub fn apq(&self) -> ApQualities {
        let mut out = ApQualities { stack_size: self.stack_size, ..Default::default() };
        let stride = self.selected_per_ap;
        let m = self.aps.records.len();
        let n = self.num_frames;
        if stride == 0 || m == 0 {
            return out;
        }
        let bfi = match &self.best_frame_indices {
            Some(b) => b,
            None => return out,
        };
        let ss = self.stack_size as i32;
        out.taper = self.taper.min(ss / 2).min(ss - 1).min(stride as i32 - ss).max(0);
        let use_rows = stride.min(self.stack_size + out.taper.max(0) as usize);
        out.best_frame_indices = Vec::with_capacity(m);
        out.used_alignment_points = vec![Vec::new(); n];
        for a in 0..m {
            let mut row: Vec<usize> = Vec::with_capacity(use_rows);
            for k in 0..use_rows {
                let f = bfi[a * stride + k];
                row.push(f.max(0) as usize);
            }
            for (k, &f) in row.iter().enumerate() {
                let w = stack_selection_weight(k as i32, ss, out.taper);
                if w > 0.0 && f < n {
                    out.used_alignment_points[f].push(ApUse { ap: a, weight: w });
                }
            }
            out.best_frame_indices.push(row);
        }
        out
    }

    /// offsets_from_run: dy = intersection[0] - global_shifts[i].0,
    /// dx = intersection[2] - global_shifts[i].1.
    pub fn offsets(&self) -> Vec<FrameOffset> {
        shift_frame_offsets(&self.global_shifts, self.intersection)
    }

    /// mean_frame_from_run: CV_32S -> f32 (exact conversion).
    pub fn mean_frame_f32(&self) -> Vec<f32> {
        crate::parx::map_collect(&self.mean_frame_i32[..], |&v| v as f32)
    }

    pub fn mean_frame_dims(&self) -> (usize, usize) {
        ((self.intersection[3] - self.intersection[2]).max(0) as usize, (self.intersection[1] - self.intersection[0]).max(0) as usize)
    }

    /// Snapshot of the AP grid (mpp_aps_snapshot).
    pub fn aps_snapshot(&self) -> MppAps {
        MppAps { records: self.aps.records.clone(), dropped_dim: self.aps.dropped_dim, dropped_structure: self.aps.dropped_structure }
    }
}

/// seed_from_regdata: first layer with any non-zero translation wins; entries
/// are (dy, dx) to-align (the caller does translation_from_H → sign swap).
pub fn seed_from_translations(layers: &[Vec<(f64, f64)>]) -> Vec<(f64, f64)> {
    for rp in layers {
        if rp.is_empty() {
            continue;
        }
        let mut any = false;
        let mut seed = Vec::with_capacity(rp.len());
        for &(dx, dy) in rp {
            if dx != 0.0 || dy != 0.0 {
                any = true;
            }
            seed.push((dy, dx));
        }
        if any {
            return seed;
        }
    }
    Vec::new()
}

pub type ProgressFn<'a> = dyn FnMut(f64, Option<&str>) + Send + 'a;
pub type LogFn<'a> = dyn FnMut(&str) + 'a;

const MPP_PROG_READ_END: f64 = 0.60;

/// The progress of a stage whose workers take the frames in any order: each frame counts once, when
/// a worker takes it, and the report moves by one percent at a time.
struct FrameCount<'a, 'b> {
    total: usize,
    seen: Vec<std::sync::atomic::AtomicBool>,
    state: std::sync::Mutex<(usize, usize, &'a mut ProgressFn<'b>)>,
}

impl<'a, 'b> FrameCount<'a, 'b> {
    /// `used`: the frames the stage reads.
    fn new(used: &[bool], progress: &'a mut ProgressFn<'b>) -> Self {
        Self {
            total: used.iter().filter(|&&u| u).count().max(1),
            seen: used.iter().map(|_| std::sync::atomic::AtomicBool::new(false)).collect(),
            state: std::sync::Mutex::new((0, 0, progress)),
        }
    }

    fn take(&self, frame: usize) {
        if self.seen.get(frame).is_none_or(|s| s.swap(true, std::sync::atomic::Ordering::Relaxed)) {
            return;
        }
        let Ok(mut s) = self.state.lock() else { return };
        s.0 += 1;
        let percent = (s.0 * 100 / self.total).min(100);
        if percent > s.1 {
            s.1 = percent;
            (s.2)(percent as f64 / 100.0, None);
        }
    }
}

/// The frames at least one alignment point uses, among those of the sequence that are included.
fn frames_used(apqs: &[&ApQualities], included: &[u8]) -> Vec<bool> {
    included
        .iter()
        .enumerate()
        .map(|(f, &i)| i != 0 && apqs.iter().any(|q| q.used_alignment_points.get(f).is_some_and(|u| !u.is_empty())))
        .collect()
}

/// Stage A: mpp_analyze. `read_analysis` returns the mono analysis frame
/// (u16; 8-bit sources arrive with 0..255 content, upscaling happens in
/// blur_mono_for_align per cfg.bitdepth - the C++ narrowing to CV_8U is a
/// storage detail only). Returns Err("EINTR" / "EIO" / "ENOMEM" / "ENODATA").
#[allow(clippy::too_many_arguments)]
pub fn mpp_analyze(
    num_frames: usize,
    cfg: &MppConfig,
    included: &[u8],
    frame_cols: usize,
    frame_rows: usize,
    num_layers: usize,
    peak_bpp: i32,
    max_mem_bytes: u64,
    max_threads: usize,
    read_analysis: impl Fn(usize) -> Option<Vec<u16>> + Sync + Send,
    progress: &mut ProgressFn,
    log: &mut LogFn,
    seed: &[f64],
) -> Result<MppRun, String> {
    let n = num_frames;
    if n == 0 {
        return Err("ENODATA".into());
    }
    if included.len() != n {
        return Err("EINVAL".into());
    }
    let n_included = included.iter().filter(|&&b| b != 0).count();
    if n_included == 0 {
        log("Analyze: every frame is excluded - include at least one frame in the frame selector.");
        return Err("ENODATA".into());
    }
    if n_included < n {
        log(&format!("mpp: {} of {} frames excluded by the frame selector; analysing the remaining {}", n - n_included, n, n_included));
    }

    let bps = if cfg.bitdepth == 8 { 1usize } else { 2 };
    let pick = pick_memory_mode(
        n,
        frame_cols,
        frame_rows,
        1,
        bps,
        2,
        1,
        max_threads.max(1),
        analysis_in_flight_slots(peak_bpp, cfg.bitdepth),
        0,
        max_mem_bytes,
        "Analyze",
        log,
    )?;
    let blurred_count = pick.blurred_count;
    // The fast profile with the blur of every frame kept: the qualities of the points and their
    // shifts read the blurs, and only the reference frame needs the frames themselves (a few,
    // read again from the capture). Keeping them too would double the memory of the analysis,
    // and past the memory of the machine the system pages the caches out.
    let raw_unneeded = cfg.alignment_points_method == 1 && !cfg.alignment_points_refine_reference && blurred_count >= n;
    let cached_count = if raw_unneeded { 0 } else { pick.cached_count };

    let any_cache = cached_count > 0;
    let any_blur = blurred_count > 0;
    let mut analysis_frames: Vec<Option<Vec<u16>>> = if any_cache { vec![None; n] } else { Vec::new() };
    let mut blurred_frames: Vec<Option<Vec<u16>>> = if any_blur { vec![None; n] } else { Vec::new() };
    let mut q_rank = vec![0.0f64; n];
    let mut frame_brightness = vec![0.0f64; n];

    // Rolling min-heap of (quality, idx) implementing offer_to_cache.
    let mut heap: Vec<(f64, usize)> = Vec::new();
    macro_rules! offer_to_cache {
        ($idx:expr, $q:expr, $mono:expr) => {
            if any_cache {
                if heap.len() < cached_count {
                    analysis_frames[$idx] = Some($mono);
                    heap.push(($q, $idx));
                } else {
                    let mut top = 0usize;
                    for (i, e) in heap.iter().enumerate() {
                        if e.0 < heap[top].0 || (e.0 == heap[top].0 && e.1 < heap[top].1) {
                            top = i;
                        }
                    }
                    if $q > heap[top].0 {
                        let evict = heap[top].1;
                        heap.remove(top);
                        analysis_frames[evict] = None;
                        analysis_frames[$idx] = Some($mono);
                        heap.push(($q, $idx));
                    }
                }
            }
        };
    }

    // Pass 1 - parallel read + (slotted blur) + rank + brightness in deterministic batches.
    // the reader is reentrant (a pool of open files): every core reads its own frames
    let batch = (max_threads.max(1) * 4).clamp(8, 64);
    for start in (0..n).step_by(batch) {
        let end = (start + batch).min(n);
        type FrameRead = (usize, Vec<u16>, Option<Vec<u16>>, f64, f64);
        let chunk_res: Vec<Option<FrameRead>> = (start..end)
            .into_par_iter()
            .map(|i| {
                let mono = read_analysis(i)?;
                let blur = if any_blur && i < blurred_count { Some(blur_mono_for_align(&mono, frame_cols, frame_rows, cfg)) } else { None };
                // the rank reuses the blur of the alignment when there is one (same samples)
                let b = rank_average_brightness(&mono, cfg);
                let q = match &blur {
                    Some(bl) => super::rank::rank_score_normalized_blurred(bl, frame_cols, frame_rows, b, cfg),
                    None => rank_score_normalized(&mono, frame_cols, frame_rows, cfg),
                };
                Some((i, mono, blur, q, b))
            })
            .collect();
        for item in chunk_res {
            let Some((i, mono, blur, q, b)) = item else {
                return Err("EIO".into());
            };
            if let Some(bf) = blur {
                blurred_frames[i] = Some(bf);
            }
            q_rank[i] = q;
            frame_brightness[i] = b;
            offer_to_cache!(i, q, mono);
        }
        progress(MPP_PROG_READ_END * end as f64 / n as f64, None);
    }

    // Unified providers for passes 2/3. The C++ provider closure re-reads
    // frames on cache miss; the reader is FnMut so it sits behind a Mutex,
    // which makes both closures Fn + Sync (sequential access is all the
    // Rust port uses them for, but the stack/align APIs declare Sync
    // bounds because the engine calls them from OpenMP workers).
    let analysis_frames_ref = &analysis_frames;
    let blurred_frames_ref = &blurred_frames;
    let raw_provider = |i: usize| -> Option<Vec<u16>> {
        if any_cache
            && i < analysis_frames_ref.len()
            && let Some(m) = &analysis_frames_ref[i]
        {
            return Some(m.clone());
        }
        read_analysis(i)
    };
    let blurred_provider = |i: usize| -> Option<Vec<u16>> {
        if any_blur
            && i < blurred_frames_ref.len()
            && let Some(b) = &blurred_frames_ref[i]
        {
            return Some(b.clone());
        }
        if any_cache
            && i < analysis_frames_ref.len()
            && let Some(m) = &analysis_frames_ref[i]
        {
            return Some(blur_mono_for_align(m, frame_cols, frame_rows, cfg));
        }
        read_analysis(i).map(|m| blur_mono_for_align(&m, frame_cols, frame_rows, cfg))
    };

    progress(MPP_PROG_READ_END, Some("Analyze: aligning frames globally"));

    // Masked quality for selection.
    let mut q_rank_sel = q_rank.clone();
    if n_included < n {
        crate::parx::each_mut_enum(&mut q_rank_sel[..n], |i, q_rank_sel_at| {
            if included[i] == 0 {
                (*q_rank_sel_at) = -1.0;
            }
        });
    }
    // seed: &[f64] flattened (dy,dx) pairs; empty = none.
    let seed_pairs: Vec<(f64, f64)> = seed.as_chunks::<2>().0.iter().map(|c| (c[0], c[1])).collect();
    let seed_opt: Option<&[(f64, f64)]> = if cfg.align_frames_seed_from_regdata && seed_pairs.len() == n {
        if !seed_pairs.is_empty() {
            log("mpp: seeding global alignment from existing registration data");
        }
        Some(&seed_pairs)
    } else {
        None
    };
    let align = align_global_from_provider(&blurred_provider, n, frame_cols, frame_rows, &q_rank_sel, cfg, seed_opt);
    // Stage B reads these blurs again: they stay with the run (no new peak of memory, the
    // analysis held them all until here).
    let kept_blur = std::mem::take(&mut blurred_frames);
    if align.oom {
        return Err("ENOMEM".into());
    }
    if align.best_frame_idx < 0 {
        return Err("EINTR".into());
    }

    progress(0.90, Some("Analyze: building reference frame"));
    // C++ align_average_frame(rows, cols): the port's signature takes
    // (provider, n, frame_h, frame_w) - the align module's own convention.
    let avg = align_average_frame_streamed(&raw_provider, n, frame_rows, frame_cols, &q_rank_sel, &align.shifts, cfg, included);
    let (mw, mh) = (avg.width, avg.height);
    if mw == 0 || mh == 0 {
        return Err("EINTR".into());
    }
    // f32 mean -> CV_32S (cv::convertTo rounding = cvRound).
    // f32 mean -> CV_32S: cv::convertTo rounds with cvRound (round half to
    // even). f64::round_ties_even matches bit-for-bit here.
    let mean_i32: Vec<i32> = crate::parx::map_collect(&avg.mean_frame[..], |&v| (v as f64).round_ties_even() as i32);
    progress(1.0, Some("Analyze: placing alignment points"));
    let mean_blurred = blur_mean_frame_for_ap(&mean_i32, mw, mh, cfg);
    let aps = ap_create_grid(&mean_blurred, mw, mh, cfg);
    if aps.records.is_empty() {
        return Err("ENODATA".into());
    }

    let stack_size = register_stack_size_from_cfg(cfg, n_included);
    let mut run = MppRun {
        cfg: cfg.clone(),
        num_frames: n,
        frame_rows,
        frame_cols,
        num_layers,
        bitdepth: cfg.bitdepth,
        quality: q_rank,
        frame_brightness,
        included: included.to_vec(),
        global_shifts: align.shifts.clone(),
        best_frame_idx: align.best_frame_idx,
        patch_yxyx: align.patch_yxyx,
        intersection: avg.intersection,
        mean_frame_i32: mean_i32,
        aps,
        stack_size,
        taper: 0,
        selected_per_ap: 0,
        best_frame_indices: None,
        shifts: None,
        cache: None,
        user_edited: 0,
    };
    let populated = if any_cache { analysis_frames.iter().filter(|m| m.is_some()).count() } else { 0 };
    let has_blur = kept_blur.iter().any(Option::is_some);
    if populated > 0 || has_blur {
        let raw_frames = if populated > 0 { analysis_frames } else { Vec::new() };
        run.cache = Some(RunCache { raw_frames, populated_count: populated, blurred_frames: kept_blur });
    }
    Ok(run)
}

/// mpp_recompute_qualities: fills best_frame_indices / stack_size / taper /
/// selected_per_ap from the cache or a pre-read pass.
#[allow(clippy::too_many_arguments)]
pub fn mpp_recompute_qualities(
    run: &mut MppRun,
    read_analysis: impl FnMut(usize) -> Option<Vec<u16>> + Send,
    max_mem_bytes: u64,
    max_threads: usize,
    peak_bpp: i32,
    progress: &mut ProgressFn,
    log: &mut LogFn,
) -> Result<(), String> {
    if run.best_frame_indices.is_some() {
        return Ok(());
    }
    let mut read_analysis = read_analysis;
    let run_cfg = run.cfg.clone();
    let n = run.num_frames;
    let bps = if run_cfg.bitdepth == 8 { 1usize } else { 2 };
    let (w, h) = (run.frame_cols, run.frame_rows);

    let did_read_pass = run.cache.is_none();
    if did_read_pass {
        let pick = pick_memory_mode(
            n,
            w,
            h,
            1,
            bps,
            1,
            1,
            max_threads.max(1),
            analysis_in_flight_slots(peak_bpp, run_cfg.bitdepth),
            0,
            max_mem_bytes,
            "Register (per-AP quality refresh)",
            log,
        )?;
        let fresh_count = pick.cached_count;
        log(&format!("mpp: computing per-AP frame qualities (reading {n} frames)"));
        progress(0.0, Some("Register: reading frames for per-AP ranking"));
        if fresh_count > 0 {
            let mut vec: Vec<Option<Vec<u16>>> = vec![None; n];
            for (i, slot) in vec.iter_mut().enumerate().take(fresh_count) {
                let mono = read_analysis(i).ok_or("EIO")?;
                *slot = Some(mono);
                progress(0.5 * (i + 1) as f64 / fresh_count as f64, None);
            }
            run.cache = Some(RunCache { raw_frames: vec, populated_count: fresh_count, blurred_frames: Vec::new() });
        }
    } else {
        let populated = run.cache.as_ref().map(|c| c.populated_count).unwrap_or(0);
        log(&format!("mpp: computing per-AP frame qualities ({populated}/{n} frames already cached)"));
    }

    let qual_base = if did_read_pass { 0.5 } else { 0.0 };
    progress(qual_base, Some("Register: computing per-AP qualities"));
    let offsets = run.offsets();
    let incl = run.included.clone();
    let aps_snapshot = run.aps_snapshot();
    let apq = {
        let cache_ptr = run.cache.as_ref();
        let reader = std::sync::Mutex::new(read_analysis);
        let provider = |i: usize| -> Option<Vec<u16>> {
            if let Some(cache) = cache_ptr
                && i < cache.raw_frames.len()
                && let Some(m) = &cache.raw_frames[i]
            {
                return Some(m.clone());
            }
            read_locked(&reader, i)
        };
        let blurred = cache_ptr.map(|c| &c.blurred_frames[..]);
        ap_compute_frame_qualities_streamed(&provider, blurred, n, w, h, &run.frame_brightness, &aps_snapshot, &offsets, &run_cfg, &incl)
    };
    progress(1.0, None);
    if apq.stack_size == 0 {
        return Err("EINTR".into());
    }
    let stack_size = if apq.stack_size > 0 { apq.stack_size } else { run.stack_size };
    let selected = if !apq.best_frame_indices.is_empty() { apq.best_frame_indices[0].len() } else { stack_size };
    let m = apq.best_frame_indices.len();
    let mut bfi = vec![-1i32; m * selected];
    for (a, row) in apq.best_frame_indices.iter().enumerate() {
        for k in 0..selected {
            bfi[a * selected + k] = row.get(k).map(|&v| v as i32).unwrap_or(-1);
        }
    }
    run.best_frame_indices = Some(bfi);
    run.stack_size = stack_size;
    run.taper = apq.taper;
    run.selected_per_ap = selected;
    log(&format!("mpp: per-AP qualities computed for {} APs", run.aps.records.len()));
    Ok(())
}

/// Stage B: mpp_compute_shifts (pass 1, shift-field smoothing, optional
/// refined-reference pass 2).
pub fn mpp_compute_shifts(
    run: &mut MppRun,
    read_analysis: impl FnMut(usize) -> Option<Vec<u16>> + Send,
    progress: &mut ProgressFn,
    log: &mut LogFn,
) -> Result<(), String> {
    let read_analysis = read_analysis;
    let cfg = run.cfg.clone();
    let n = run.num_frames;
    let (w, h) = (run.frame_cols, run.frame_rows);
    let apq = run.apq();
    let offsets = run.offsets();
    let mean_f32 = run.mean_frame_f32();
    // mean-frame dims (intersection extent)
    let (mw, _mh) = run.mean_frame_dims();
    let incl = run.included.clone();

    if let Some(cache) = run.cache.as_ref()
        && cache.populated_count > 0
    {
        log(&format!("Register: re-using Stage A analysis cache ({}/{} frames in memory)", cache.populated_count, n));
    }
    progress(0.0, Some("Register: correlating per-AP boxes"));

    // Provider: analysis cache or fresh read, then blur (contract of
    // stack_compute_shifts_streamed: provider hands out blurred frames).
    let cache_ptr = run.cache.as_ref();
    let reader = std::sync::Mutex::new(read_analysis);
    // Cache blurred frames for Stage B when refining reference so Pass 2 never re-blurs or re-reads.
    let blur_slots: Vec<std::sync::Mutex<Option<Vec<u16>>>> =
        if cfg.alignment_points_refine_reference { (0..n).map(|_| std::sync::Mutex::new(None)).collect() } else { Vec::new() };
    let count = FrameCount::new(&frames_used(&[&apq], &incl), &mut *progress);
    let blurred_provider = |f: usize| -> Option<Vec<u16>> {
        count.take(f);
        if let Some(b) = cache_ptr.and_then(|c| c.blurred_frames.get(f)).and_then(Option::as_ref) {
            return Some(b.clone());
        }
        if !blur_slots.is_empty()
            && f < blur_slots.len()
            && let Ok(guard) = blur_slots[f].lock()
            && let Some(cached) = &*guard
        {
            return Some(cached.clone());
        }
        let mono =
            if let Some(cache) = cache_ptr { if f < cache.raw_frames.len() { cache.raw_frames[f].clone() } else { None } } else { None };
        let mono = match mono {
            Some(m) => Some(m),
            None => read_locked(&reader, f),
        };
        let blurred = mono.map(|m| blur_mono_for_align(&m, w, h, &cfg))?;
        if !blur_slots.is_empty()
            && f < blur_slots.len()
            && let Ok(mut guard) = blur_slots[f].lock()
        {
            *guard = Some(blurred.clone());
        }
        Some(blurred)
    };

    let shifts = stack_compute_shifts_streamed(&blurred_provider, n, w, h, &mean_f32, mw, &run.aps, &apq, &offsets, &cfg, Some(&incl))
        .ok_or("ENOMEM")?;
    let mut shifts = shifts;
    if shifts.failure_counter == -1 {
        return Err("EINTR".into());
    }

    if cfg.alignment_points_smooth_radius > 0.0 && run.aps.records.len() >= 5 {
        log(&format!("Register: smoothing the per-AP shift field (radius {:.1} grid steps)", cfg.alignment_points_smooth_radius));
    }
    shift_field_smooth(&mut shifts, &run.aps, &cfg, Some(&incl));
    if cfg.alignment_points_fill_failed {
        super::shift::shift_field_fill_failed(&mut shifts, &run.aps, &cfg, Some(&incl));
    }

    // Optional pass 2 against the refined reference.
    if cfg.alignment_points_refine_reference {
        match build_refined_reference(run, &cfg, &apq, &offsets, &shifts, &reader, log) {
            Ok(Some((refined_f32, refined_w, k_ref))) => {
                log(&format!(
                    "Register: refined reference stacked from the top {k_ref} frames per alignment point - re-measuring shifts against it"
                ));
                let shifts2 = stack_compute_shifts_streamed(
                    &blurred_provider,
                    n,
                    w,
                    h,
                    &refined_f32,
                    refined_w,
                    &run.aps,
                    &apq,
                    &offsets,
                    &cfg,
                    Some(&incl),
                );
                match shifts2 {
                    Some(mut s2) => {
                        if s2.failure_counter == -1 {
                            return Err("EINTR".into());
                        }
                        shift_field_smooth(&mut s2, &run.aps, &cfg, Some(&incl));
                        shifts = s2;
                    }
                    None => {
                        log("Register: refined pass ran out of memory - keeping first-pass shifts");
                    }
                }
            }
            Ok(None) => {
                log("Register: refinement reference build failed - keeping first-pass shifts");
            }
            Err(e) => return Err(e),
        }
    }

    run.shifts = Some(Box::new(shifts));
    Ok(())
}

/// build_refined_reference: hard top-K trim of the baked selection, weight 1,
/// stack at pass-1 shifts, merge onto the mean canvas at the trimmed offset.
/// Returns the f32 canvas (+ width) and the effective K; None = keep pass 1.
fn build_refined_reference(
    run: &MppRun,
    cfg: &MppConfig,
    apq: &ApQualities,
    offsets: &[FrameOffset],
    pass1: &MppShifts,
    reader: &std::sync::Mutex<impl FnMut(usize) -> Option<Vec<u16>> + Send>,
    _log: &mut LogFn,
) -> Result<Option<(Vec<f32>, usize, usize)>, String> {
    let n = run.num_frames;
    let m = run.aps.records.len();
    let n_included = run.included.iter().filter(|&&b| b != 0).count();
    if n_included == 0 || m == 0 {
        return Ok(None);
    }
    let mut k = if cfg.alignment_points_reference_frames > 0 {
        cfg.alignment_points_reference_frames as usize
    } else {
        n_included.div_ceil(20).clamp(8, 32)
    };
    k = k.min(n_included);

    let mut apq_ref = ApQualities {
        taper: 0,
        best_frame_indices: vec![Vec::new(); m],
        used_alignment_points: vec![Vec::new(); n],
        ..ApQualities::default()
    };
    let mut included_ref = vec![0u8; n];
    let mut max_rows = 0usize;
    for a in 0..m {
        let row = &apq.best_frame_indices[a];
        let kk = row.len().min(k);
        max_rows = max_rows.max(kk);
        for &f in row.iter().take(kk) {
            if f >= n {
                continue;
            }
            apq_ref.best_frame_indices[a].push(f);
            apq_ref.used_alignment_points[f].push(ApUse { ap: a, weight: 1.0 });
            included_ref[f] = 1;
        }
    }
    if max_rows == 0 {
        return Ok(None);
    }
    apq_ref.stack_size = k.min(max_rows);

    let mut sorted_idx: Vec<usize> = (0..n).filter(|&f| run.included[f] != 0).collect();
    crate::parx::sort_stable(&mut sorted_idx[..], |&a, &b| crate::parx::cmp_nan_last(run.quality[b], run.quality[a]));
    for i in 0..apq_ref.stack_size.min(sorted_idx.len()) {
        included_ref[sorted_idx[i]] = 1;
    }

    // Raw unblurred analysis provider.
    let cache_ptr = run.cache.as_ref();
    let raw_provider = |f: usize| -> Option<Vec<u16>> {
        if let Some(cache) = cache_ptr
            && f < cache.raw_frames.len()
            && let Some(m) = &cache.raw_frames[f]
        {
            return Some(m.clone());
        }
        read_locked(reader, f)
    };

    // The reference lives in mean-frame coordinates - never upscaled.
    let mut cfg_ref = cfg.clone();
    cfg_ref.output_scale = 1.0;

    let loop_out = stack_apply_shifts_streamed(
        &raw_provider,
        n,
        run.frame_cols,
        run.frame_rows,
        1,
        &run.aps,
        &apq_ref,
        Some(pass1),
        offsets,
        &run.frame_brightness,
        &sorted_idx,
        run.intersection,
        &cfg_ref,
        Some(&included_ref),
    );
    if loop_out.oom {
        return Err("ENOMEM".into());
    }
    if loop_out.cancelled || loop_out.state.dim_y == 0 {
        return Err("EINTR".into());
    }
    let (merged, mw_out, mh_out, _c) = stack_merge_alignment_point_buffers(&loop_out.state, &loop_out.border, &run.aps, &cfg_ref);

    // Paint the merged u16 reference onto the f32 mean canvas at (y0, x0).
    let mut canvas = run.mean_frame_f32();
    let (cw, ch) = run.mean_frame_dims();
    let y0 = loop_out.border.y_low.max(0) as usize;
    let x0 = loop_out.border.x_low.max(0) as usize;
    let hh = mh_out.min(ch.saturating_sub(y0));
    let ww = mw_out.min(cw.saturating_sub(x0));
    if hh == 0 || ww == 0 {
        return Ok(None);
    }
    crate::parx::chunks_exact_mut_enum(&mut canvas[y0 * cw..(y0 + hh) * cw], cw, |y, row| {
        let srow = &merged[y * mw_out..y * mw_out + ww];
        for x in 0..ww {
            row[x0 + x] = srow[x] as f32;
        }
    });
    Ok(Some((canvas, cw, apq_ref.stack_size)))
}

/// Stacked output: interleaved (row-major, channel-innermost) u16 buffer and
/// geometry - mirrors what mpp_stack_apply packs into the output fits before
/// its USHORT/float32 conversion.
#[derive(Debug)]
pub struct StackOutput {
    pub width: usize,
    pub height: usize,
    pub channels: usize,
    pub data_u16: Vec<u16>,
    pub output_32bit: bool,
}

/// Stage C: mpp_stack_apply. `read_full` returns one frame as planar per-frame
/// channels of u16 (1 or 3 channels), following the engine's read_full_frame -
/// CFA inputs arrive already debayered to 3 channels by the engine reader.
/// `inclusion_refresh`: live sequence inclusion; the run's included[] is
/// ANDed with it in place (upstream semantics).
#[allow(clippy::too_many_arguments)]
pub fn mpp_stack_apply(
    run: &mut MppRun,
    is_cfa: bool,
    cfg_override: Option<&MppConfig>,
    live_included: Option<&[u8]>,
    read_full: impl Fn(usize) -> Option<Vec<u16>> + Sync,
    frame_src_w: usize,
    frame_src_h: usize,
    num_channels_full: usize,
    derot: Option<DerotMapProvider>,
    max_threads: usize,
    progress: &mut ProgressFn,
    log: &mut LogFn,
) -> Result<StackOutput, String> {
    if run.shifts.is_none() || run.best_frame_indices.is_none() {
        return Err("EINVAL".into());
    }
    // Stack-time cfg overrides (stack tab) never touch run.cfg.
    let cfg = cfg_override.cloned().unwrap_or_else(|| run.cfg.clone());

    // Drop the analysis cache - Stage C can't consume it.
    run.cache = None;

    // Refresh inclusion from the live frame selector.
    if let Some(live) = live_included
        && live.len() == run.num_frames
    {
        let mut dropped = 0;
        for (i, keep) in run.included.iter_mut().enumerate().take(run.num_frames) {
            let newval = (*keep).min(live[i]);
            if *keep != 0 && newval == 0 {
                dropped += 1;
            }
            *keep = newval;
        }
        if dropped > 0 {
            log(&format!(
                "Stack (mpp): {dropped} frame(s) excluded in the frame selector since registration - dropping them from the stack"
            ));
        }
    }

    // Stack-tab per-AP top-K overrides. Compare against `selected_per_ap`
    // (the baked row stride of `best_frame_indices`), not `stack_size`, so
    // multiple Stage C passes on one `MppRun` (e.g. `-keeps=5,10,20,40`) can
    // step through increasing shares without truncating against the prior run.
    let n = run.num_frames;
    if n > 0 {
        let target = stack_size_from_cfg(&cfg, n);
        let max_baked = run.selected_per_ap.max(run.stack_size);
        if target > max_baked {
            log(&format!(
                "Stack (mpp): requested {target} top-quality frames per AP but registration baked {max_baked} - keeping {max_baked}. Re-register with a higher Register percent to raise the ceiling."
            ));
            run.stack_size = max_baked;
        } else {
            run.stack_size = target;
        }
        if run.stack_size < n {
            if run.taper > 0 {
                log(&format!(
                    "Stack (mpp): per-AP frame selection active - {}/{} frames per AP, soft taper ±{}.",
                    run.stack_size, n, run.taper
                ));
            } else {
                log(&format!("Stack (mpp): per-AP top-K filter active - {}/{} frames per AP.", run.stack_size, n));
            }
        }
    }

    let apq = run.apq();
    let offsets = run.offsets();

    let mut sorted_idx: Vec<usize> = (0..n).filter(|&i| run.included[i] != 0).collect();
    crate::parx::sort_stable(&mut sorted_idx[..], |&a, &b| crate::parx::cmp_nan_last(run.quality[b], run.quality[a]));

    let mut channels = num_channels_full.max(1);
    if is_cfa {
        channels = 3;
    }
    let engine_name = match cfg.stack_method {
        super::config::MppStackMethod::Warp => "warp-field",
        _ => "patch-mosaic",
    };
    log(&format!("Stack (mpp): {engine_name} engine, {max_threads} thread(s), parallel frame reads"));
    progress(0.0, Some("Stack: accumulating frames"));

    let w = frame_src_w;
    let h = frame_src_h;
    let count = FrameCount::new(&frames_used(&[&apq], &run.included), &mut *progress);
    let read_full = |f: usize| -> Option<Vec<u16>> {
        count.take(f);
        read_full(f)
    };
    match cfg.stack_method {
        super::config::MppStackMethod::Warp => {
            let wr: WarpStackResult = stack_warp_apply_streamed(
                &read_full,
                n,
                w,
                h,
                channels,
                &run.aps,
                &apq,
                run.shifts.as_deref(),
                &offsets,
                &run.frame_brightness,
                &sorted_idx,
                run.intersection,
                &cfg,
                Some(&run.included.clone()),
                max_threads,
                derot,
            );
            if wr.oom {
                return Err("ENOMEM".into());
            }
            if wr.cancelled || wr.image.is_empty() {
                return Err("EINTR".into());
            }
            Ok(StackOutput {
                width: wr.width,
                height: wr.height,
                channels: wr.num_layers,
                data_u16: wr.image,
                output_32bit: cfg.output_32bit,
            })
        }
        _ => {
            let incl = run.included.clone();
            let loop_out = stack_apply_shifts_streamed(
                &read_full,
                n,
                w,
                h,
                channels,
                &run.aps,
                &apq,
                run.shifts.as_deref(),
                &offsets,
                &run.frame_brightness,
                &sorted_idx,
                run.intersection,
                &cfg,
                Some(&incl),
            );
            if loop_out.oom {
                return Err("ENOMEM".into());
            }
            if loop_out.cancelled || loop_out.state.dim_y == 0 {
                return Err("EINTR".into());
            }
            let (img, ow, oh, oc) = stack_merge_alignment_point_buffers(&loop_out.state, &loop_out.border, &run.aps, &cfg);
            Ok(StackOutput { width: ow, height: oh, channels: oc, data_u16: img, output_32bit: cfg.output_32bit })
        }
    }
}

/// Stage C of several shares in one pass (the fast profile, warp engine): one configuration per
/// share, each frame read and warped once ([`super::warp_multi::stack_warp_apply_multi`]).
/// Returns, per share, the frames per point and the stack.
#[allow(clippy::too_many_arguments)]
pub fn mpp_stack_apply_multi(
    run: &mut MppRun,
    is_cfa: bool,
    cfgs: &[MppConfig],
    live_included: Option<&[u8]>,
    read_full: impl Fn(usize) -> Option<Vec<u16>> + Sync,
    read_rect: Option<super::warp_multi::RectFrameProvider<'_>>,
    frame_src_w: usize,
    frame_src_h: usize,
    num_channels_full: usize,
    derot: Option<DerotMapProvider>,
    max_threads: usize,
    progress: &mut ProgressFn,
    log: &mut LogFn,
) -> Result<Vec<(usize, StackOutput)>, String> {
    if run.shifts.is_none() || run.best_frame_indices.is_none() || cfgs.is_empty() {
        return Err("EINVAL".into());
    }
    run.cache = None;
    if let Some(live) = live_included
        && live.len() == run.num_frames
    {
        for (i, keep) in run.included.iter_mut().enumerate().take(run.num_frames) {
            *keep = (*keep).min(live[i]);
        }
    }
    let n = run.num_frames;
    let max_baked = run.selected_per_ap.max(run.stack_size);
    let mut apqs = Vec::with_capacity(cfgs.len());
    let mut sizes = Vec::with_capacity(cfgs.len());
    for cfg in cfgs {
        let target = stack_size_from_cfg(cfg, n);
        run.stack_size = target.min(max_baked);
        sizes.push(run.stack_size);
        apqs.push(run.apq());
    }
    let offsets = run.offsets();
    let mut sorted_idx: Vec<usize> = (0..n).filter(|&i| run.included[i] != 0).collect();
    crate::parx::sort_stable(&mut sorted_idx[..], |&a, &b| crate::parx::cmp_nan_last(run.quality[b], run.quality[a]));
    let channels = if is_cfa { 3 } else { num_channels_full.max(1) };
    log(&format!("Stack (mpp): warp-field engine, {} shares in one pass, {max_threads} thread(s)", cfgs.len()));
    progress(0.0, Some("Stack: accumulating frames"));
    let all: Vec<&ApQualities> = apqs.iter().collect();
    let count = FrameCount::new(&frames_used(&all, &run.included), progress);
    let read_full = |f: usize| -> Option<Vec<u16>> {
        count.take(f);
        read_full(f)
    };
    let counted = |f: usize, rect: [usize; 4], full: bool, out: &mut super::warp_multi::RectFrame| -> bool {
        count.take(f);
        read_rect.is_some_and(|r| r(f, rect, full, out))
    };
    let read_rect: Option<super::warp_multi::RectFrameProvider<'_>> = if read_rect.is_some() { Some(&counted) } else { None };
    let results = super::warp_multi::stack_warp_apply_multi(
        &read_full,
        read_rect,
        n,
        frame_src_w,
        frame_src_h,
        channels,
        &run.aps,
        &apqs,
        run.shifts.as_deref(),
        &offsets,
        &run.frame_brightness,
        &sorted_idx,
        run.intersection,
        &cfgs[0],
        Some(&run.included.clone()),
        max_threads,
        derot,
    );
    let mut out = Vec::with_capacity(results.len());
    for ((wr, cfg), size) in results.into_iter().zip(cfgs).zip(sizes) {
        if wr.image.is_empty() {
            return Err("EINTR".into());
        }
        out.push((
            size,
            StackOutput { width: wr.width, height: wr.height, channels: wr.num_layers, data_u16: wr.image, output_32bit: cfg.output_32bit },
        ));
    }
    Ok(out)
}
