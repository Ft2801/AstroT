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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Error, Result, SampleFormat};
use astrot_seq::{Frame, Sequence, StatsLevel, frame_stats};

use crate::{Normalization, Weighting};

/// Per layer, per stacked frame coefficients (`norm_coeff`).
#[derive(Debug, Clone, PartialEq)]
pub struct Coeffs {
    pub offset: Vec<Vec<f64>>,
    pub mul: Vec<Vec<f64>>,
    pub scale: Vec<Vec<f64>>,
}

impl Coeffs {
    pub fn identity(layers: usize, frames: usize) -> Self {
        Self { offset: vec![vec![0.0; frames]; layers], mul: vec![vec![1.0; frames]; layers], scale: vec![vec![1.0; frames]; layers] }
    }
}

/// Compute normalisation coefficients for the frames `indices` (sequence indices) against
/// `ref_image`. Statistics are taken from the `.seq` cache when complete and stored back
/// otherwise; the returned flag says whether the sequence file needs saving.
pub fn compute_normalization(
    seq: &mut Sequence,
    indices: &[usize],
    ref_image: usize,
    norm: Normalization,
    lite: bool,
    equalize_rgb: bool,
    reglayer: Option<usize>,
) -> Result<(Coeffs, bool)> {
    let layers = seq.nb_layers.max(1) as usize;
    let frames = indices.len();
    let mut c = Coeffs::identity(layers, frames);
    if norm == Normalization::None {
        return Ok((c, false));
    }
    let ref_idx = indices.iter().position(|&i| i == ref_image).ok_or_else(|| {
        Error::param("reference image", "The reference image is not in the selected set of images. Please choose another reference image.")
    })?;
    let level = if lite { StatsLevel::LiteNorm } else { StatsLevel::Norm };
    let mut updated = false;
    // compute_normalization: the statistics of the frames are computed by parallel workers
    // (`com.max_thread`), then stored in the sequence in order.
    let seq_shared: &Sequence = seq;
    let workers = astrot_seq::parallel::max_threads().min(indices.len()).max(1);
    let done = std::sync::atomic::AtomicUsize::new(0);
    let all_stats = astrot_seq::parallel::map_ordered(indices, workers, |&idx| {
        let stats = frame_stats(seq_shared, idx, level);
        let k = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        astrot_core::live::progress_fraction(k as f64 / indices.len().max(1) as f64);
        stats
    });
    for ((k, &idx), result) in indices.iter().enumerate().zip(all_stats) {
        let (stats, computed) =
            result.map_err(|e| Error::format("normalisation", format!("Normalization failed. Check image {} first: {e}", idx + 1)))?;
        if computed {
            seq.set_stats(idx, &stats);
            updated = true;
        }
        for (layer, st) in stats.iter().enumerate().take(layers) {
            let scale_est = if lite { 1.5 * st.mad } else { st.scale };
            let loc_est = if lite { st.median } else { st.location };
            match norm {
                Normalization::AdditiveScaling => {
                    c.scale[layer][k] = scale_est;
                    c.offset[layer][k] = loc_est;
                }
                Normalization::Additive => c.offset[layer][k] = loc_est,
                Normalization::MultiplicativeScaling => {
                    c.scale[layer][k] = scale_est;
                    c.mul[layer][k] = loc_est;
                }
                Normalization::Multiplicative => c.mul[layer][k] = loc_est,
                Normalization::None => {}
            }
        }
    }
    // compute_factors_from_estimators
    let offset0: Vec<f64> = crate::parx::collect_range(layers, |l| c.offset[l][ref_idx]);
    let mul0: Vec<f64> = crate::parx::collect_range(layers, |l| c.mul[l][ref_idx]);
    let scale0: Vec<f64> = crate::parx::collect_range(layers, |l| c.scale[l][ref_idx]);
    let reg = reglayer.unwrap_or(1);
    for layer in 0..layers {
        let reflayer = if equalize_rgb { reg.min(layers - 1) } else { layer };
        for i in 0..frames {
            match norm {
                Normalization::AdditiveScaling => {
                    c.scale[layer][i] = if c.scale[layer][i] == 0.0 { 1.0 } else { scale0[reflayer] / c.scale[layer][i] };
                    c.offset[layer][i] = c.scale[layer][i] * c.offset[layer][i] - offset0[reflayer];
                }
                Normalization::Additive => {
                    c.offset[layer][i] = c.scale[layer][i] * c.offset[layer][i] - offset0[reflayer];
                }
                Normalization::MultiplicativeScaling => {
                    c.scale[layer][i] = if c.scale[layer][i] == 0.0 { 1.0 } else { scale0[reflayer] / c.scale[layer][i] };
                    c.mul[layer][i] = if c.mul[layer][i] == 0.0 { 1.0 } else { mul0[reflayer] / c.mul[layer][i] };
                }
                Normalization::Multiplicative => {
                    c.mul[layer][i] = if c.mul[layer][i] == 0.0 { 1.0 } else { mul0[reflayer] / c.mul[layer][i] };
                }
                Normalization::None => {}
            }
        }
    }
    Ok((c, updated))
}

#[cfg(test)]
mod overlap_tests {
    use super::*;
    use astrot_core::Image;
    use astrot_fits::write_image;
    use astrot_seq::seqfile::{RegParam, SeqType};

    fn frame(dir: &std::path::Path, name: &str, off: f64) {
        let (w, h) = (16usize, 16usize);
        // A flat level: any common area of the frames measures it, wherever the shifts put it.
        let data = vec![(0.2 + off) as f32; w * h];
        let mut img = Image::from_planar(w, h, 1, data).expect("frame");
        img.meta.source_format = Some(SampleFormat::F32);
        write_image(dir.join(name), &img, SampleFormat::F32).expect("written");
    }

    fn moved(dx: f64, dy: f64) -> RegParam {
        let mut r = RegParam::default();
        r.h[2] = dx;
        r.h[5] = dy;
        r
    }

    /// `compute_normalization_overlaps`: three registered frames with additive level
    /// differences; the least-squares fit must recover exactly those levels.
    #[test]
    fn overlap_fit_recovers_additive_levels() {
        let dir = std::env::temp_dir().join(format!("astrot_overlap_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        frame(&dir, "s_00001.fit", 0.0);
        frame(&dir, "s_00002.fit", 0.05);
        frame(&dir, "s_00003.fit", -0.02);
        let mut seq = Sequence::new_regular(dir.clone(), "s_", 1, 3, 5);
        seq.seq_type = SeqType::Regular;
        seq.rx = 16;
        seq.ry = 16;
        seq.regparam = vec![Some(vec![moved(0.0, 0.0), moved(2.0, 0.0), moved(0.0, 3.0)])];
        let indices = vec![0, 1, 2];
        let (c, _) = compute_normalization_overlaps(&mut seq, &indices, 0, Normalization::Additive, true, Some(1))
            .expect("the overlap system solves");
        // Application form `val*scale - offset`: frame2 loses 0.05, frame3 gains 0.02.
        assert!((c.offset[0][0]).abs() < 1e-4, "reference offset {}", c.offset[0][0]);
        assert!((c.offset[0][1] - 0.05).abs() < 5e-3, "frame2 offset {}", c.offset[0][1]);
        assert!((c.offset[0][2] + 0.02).abs() < 5e-3, "frame3 offset {}", c.offset[0][2]);
        assert!(c.scale.iter().all(|l| l.iter().all(|&v| (v - 1.0).abs() < 1e-9)), "scales identity {:?}", c.scale);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// `compute_normalization_overlaps`, multiplicative variant: gains recovered by the fit.
    #[test]
    fn overlap_fit_recovers_multiplicative_gains() {
        let dir = std::env::temp_dir().join(format!("astrot_overlap_mul_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        let scaled = |dir: &std::path::Path, name: &str, gain: f64| {
            let (w, h) = (16usize, 16usize);
            let data = vec![(0.2 * gain) as f32; w * h];
            let mut img = Image::from_planar(w, h, 1, data).expect("frame");
            img.meta.source_format = Some(SampleFormat::F32);
            write_image(dir.join(name), &img, SampleFormat::F32).expect("written");
        };
        scaled(&dir, "s_00001.fit", 1.0);
        scaled(&dir, "s_00002.fit", 1.2);
        scaled(&dir, "s_00003.fit", 0.9);
        let mut seq = Sequence::new_regular(dir.clone(), "s_", 1, 3, 5);
        seq.seq_type = SeqType::Regular;
        seq.rx = 16;
        seq.ry = 16;
        seq.regparam = vec![Some(vec![moved(0.0, 0.0), moved(2.0, 0.0), moved(0.0, 3.0)])];
        let indices = vec![0, 1, 2];
        let (c, _) = compute_normalization_overlaps(&mut seq, &indices, 0, Normalization::Multiplicative, true, Some(1))
            .expect("the overlap system solves");
        // Application form `val*scale*mul` against the reference frame: 1/1.2 and 1/0.9.
        assert!((c.mul[0][0] - 1.0).abs() < 5e-3, "reference gain {}", c.mul[0][0]);
        assert!((c.mul[0][1] - 1.0 / 1.2).abs() < 5e-3, "frame2 gain {}", c.mul[0][1]);
        assert!((c.mul[0][2] - 1.0 / 0.9).abs() < 5e-3, "frame3 gain {}", c.mul[0][2]);
        std::fs::remove_dir_all(&dir).ok();
    }
}

#[cfg(test)]
mod weights_tests {
    use astrot_seq::seqfile::{RegParam, Sequence};

    use super::{Coeffs, compute_weights};
    use crate::Weighting;

    fn seq3(noise: &[f64; 3]) -> (Sequence, Coeffs, [f64; 3]) {
        let mut seq = Sequence::new_regular("/tmp/tstar_weights", "w", 1, 3, 1);
        seq.nb_layers = 1;
        let fwhm = [2.0_f32, 3.0, 4.0];
        let roundness = [0.8_f32, 0.9, 0.7];
        let stars = [10_i32, 20, 5];
        seq.regparam = vec![Some(
            (0..3)
                .map(|i| RegParam {
                    fwhm: fwhm[i],
                    weighted_fwhm: fwhm[i],
                    roundness: roundness[i],
                    number_of_stars: stars[i],
                    ..Default::default()
                })
                .collect(),
        )];
        seq.stats = vec![(0..3).map(|i| Some(astrot_stats::imstats::ImStats { bgnoise: noise[i], ..Default::default() })).collect()];
        (seq, Coeffs::identity(1, 3), [1.0; 3])
    }

    fn probe(seq: &Sequence, weighting: Weighting, stackcnt: &[f64; 3]) -> Vec<f64> {
        compute_weights(seq, &[0, 1, 2], weighting, &Coeffs::identity(1, 3), Some(0), stackcnt)
            .expect("weights")
            .expect("a weighting is produced")[0]
            .clone()
    }

    fn expect_proportional(a: &[f64], b: &[f64]) {
        let k = a[0] / b[0];
        for i in 1..a.len() {
            assert!((a[i] - k * b[i]).abs() < 1e-5, "{a:?} vs {b:?}");
        }
    }

    #[test]
    fn tstar_weightings_follow_the_reference_formulas() {
        let noise = [0.01_f64, 0.02, 0.03];
        let (seq, _, stackcnt) = seq3(&noise);

        // TStar `Weighting.cpp` Roundness: weight = max(0.1, roundness), mean-1 normalised.
        let w = probe(&seq, Weighting::Roundness, &stackcnt);
        expect_proportional(&w, &[0.8, 0.9, 0.7]);

        // TStar `Weighting.cpp` Quality with the composite score of
        // `StackingSequence::computeImageQuality`:
        // wFWHM(TStar) = fwhm / max(0.05, roundness);
        // quality = max(1, stars) / (max(0.05, wFWHM) * max(0.01, noise)); weight >= 0.01.
        let w = probe(&seq, Weighting::Quality, &stackcnt);
        let raw: Vec<f64> = [(2.0_f64, 0.8_f64, 10.0_f64, noise[0]), (3.0, 0.9, 20.0, noise[1]), (4.0, 0.7, 5.0, noise[2])]
            .iter()
            .map(|&(fwhm, rnd, stars, bg): &(f64, f64, f64, f64)| {
                let wf = fwhm / rnd.max(0.05);
                let q = stars.max(1.0) / (wf.max(0.05) * bg.max(0.01));
                q.max(0.01)
            })
            .collect();
        expect_proportional(&w, &raw);
    }
}

// ---------------------------------------------------------------------------
// Overlap statistics (`compute_normalization_overlaps`, `solve_overlap_coeffs`)
// ---------------------------------------------------------------------------
//
// the engine caches the pair statistics in the sequence (`seq->ostats`); the cache is an
// optimisation over identical computations, so this port computes them on the fly: the
// fitted coefficients are unchanged.

/// `gsl_linalg_LU_decomp`/`_LU_solve`: Gaussian elimination with partial pivoting.
fn lu_solve(nb: usize, a: &mut [f64], b: &[f64]) -> Option<Vec<f64>> {
    let mut y = b.to_vec();
    for col in 0..nb {
        let mut best = col;
        for row in col + 1..nb {
            if a[row * nb + col].abs() > a[best * nb + col].abs() {
                best = row;
            }
        }
        for cc in 0..nb {
            a.swap(col * nb + cc, best * nb + cc);
        }
        y.swap(col, best);
        if a[col * nb + col] == 0.0 {
            return None;
        }
        let piv = a[col * nb + col];
        // `LU_decomp_L2`: the column is scaled by the reciprocal of the pivot.
        let inverse = 1.0 / piv;
        for row in col + 1..nb {
            let f = if piv.abs() >= f64::MIN_POSITIVE { a[row * nb + col] * inverse } else { a[row * nb + col] / piv };
            for cc in col + 1..nb {
                a[row * nb + cc] -= f * a[col * nb + cc];
            }
            a[row * nb + col] = f;
        }
    }
    // Forward substitution Ly = b, then back substitution Ux = y.
    for i in 0..nb {
        for j in 0..i {
            y[i] -= a[i * nb + j] * y[j];
        }
    }
    for i in (0..nb).rev() {
        for j in i + 1..nb {
            y[i] -= a[i * nb + j] * y[j];
        }
        y[i] /= a[i * nb + i];
    }
    Some(y)
}

/// `solve_overlap_coeffs`: per-frame coefficients fitted by least squares over the pairs
/// sharing pixels with the reference image (`index` lists every position but the ref).
fn solve_overlap_coeffs(
    nb_frames: usize,
    index: &[usize],
    index_ref: usize,
    nij: &[Vec<u64>],
    mij: &[Vec<f64>],
    additive: bool,
) -> Option<Vec<f64>> {
    let nb = nb_frames - 1;
    let mut a = vec![0.0f64; nb * nb];
    let mut b = vec![0.0f64; nb];
    let mut c = 0usize;
    for (i, &ii) in index.iter().enumerate() {
        b[i] = if additive {
            nij[ii][index_ref] as f64 * (mij[index_ref][ii] - mij[ii][index_ref])
        } else {
            nij[ii][index_ref] as f64 * mij[index_ref][ii] * mij[ii][index_ref]
        };
        for &ij in index {
            if ii == ij {
                for k in 0..nb_frames {
                    if k != ii {
                        a[c] += if additive { nij[ii][k] as f64 } else { nij[ii][k] as f64 * mij[ii][k] * mij[ii][k] };
                    }
                }
            } else {
                a[c] = if additive { -(nij[ii][ij] as f64) } else { -(nij[ii][ij] as f64 * mij[ii][ij] * mij[ij][ii]) };
                if additive {
                    b[i] += nij[ii][ij] as f64 * (mij[ij][ii] - mij[ii][ij]);
                }
            }
            c += 1;
        }
    }
    lu_solve(nb, &mut a, &b)
}

/// The common rectangle of two frames: its corner in each frame, from the top, and its size.
struct Overlap {
    corner_i: (usize, usize),
    corner_j: (usize, usize),
    size: (usize, usize),
}

/// `compute_overlap`: common rectangle of sequence frames `i` and `j` given their native
/// registrations, or `None` when the frames do not overlap.
fn compute_overlap(seq: &Sequence, i: usize, j: usize, reglayer: usize) -> Option<Overlap> {
    let size = |k: usize| {
        if seq.is_variable { (i64::from(seq.imgparam[k].rx), i64::from(seq.imgparam[k].ry)) } else { (seq.rx as i64, seq.ry as i64) }
    };
    let t = |k: usize| {
        seq.regparam.get(reglayer).and_then(Option::as_ref).and_then(|v| v.get(k)).map_or((0.0, 0.0), astrot_seq::RegParam::translation)
    };
    // `translation_from_H`: dy is the opposite of the term of the homography.
    let (dxi, h12i) = t(i);
    let (dxj, h12j) = t(j);
    let dx = astrot_stats::robust::round_to_int(dxj - dxi) as i64;
    let dy = astrot_stats::robust::round_to_int(-h12i + h12j) as i64;
    let (rxi, ryi) = size(i);
    let (rxj, ryj) = size(j);
    let (x_tli, y_tli) = (dx.max(0), dy.max(0));
    let (x_bri, y_bri) = (rxi.min(dx + rxj), ryi.min(dy + ryj));
    if x_tli < x_bri && y_tli < y_bri {
        Some(Overlap {
            corner_i: (x_tli as usize, y_tli as usize),
            corner_j: ((-dx).max(0) as usize, (-dy).max(0) as usize),
            size: ((x_bri - x_tli) as usize, (y_bri - y_tli) as usize),
        })
    } else {
        None
    }
}

/// The area of a pair as `_compute_estimators_for_images` takes it: from the statistics of the
/// sequence when they know the pair, whatever the registration data says now.
fn overlap_of_pair(seq: &Sequence, i: usize, j: usize, reglayer: usize) -> (bool, Option<Overlap>) {
    let index = astrot_seq::pair_index(seq.number, i as i32, j as i32);
    if let Some(st) = seq.ostats.get(reglayer).and_then(|l| l.get(index)).filter(|st| st.i == i as i32 && st.j == j as i32) {
        let found = (st.size.0 > 0 && st.size.1 > 0).then_some(Overlap {
            corner_i: (st.corner_i.0 as usize, st.corner_i.1 as usize),
            corner_j: (st.corner_j.0 as usize, st.corner_j.1 as usize),
            size: (st.size.0 as usize, st.size.1 as usize),
        });
        return (true, found);
    }
    (false, compute_overlap(seq, i, j, reglayer))
}

/// `normalization_overlap_get_max_number_of_threads`: the workers the largest overlap leaves room
/// for, with its log.
fn overlap_workers(seq: &Sequence, indices: &[usize], layers: usize, reglayer: usize) -> Result<usize> {
    const MB: u64 = 1024 * 1024;
    let threads = astrot_seq::parallel::max_threads();
    let mut largest = 0u64;
    for (a, &i) in indices.iter().enumerate() {
        for &j in &indices[a + 1..] {
            if let Some(o) = overlap_of_pair(seq, i, j, reglayer).1 {
                largest = largest.max(o.size.0 as u64 * o.size.1 as u64);
            }
        }
    }
    let elem = if seq.bitpix == -32 { 4 } else { 2 };
    let per_pair = ((2 * layers as u64 * largest * elem + 2 * largest * 4) / MB).max(1);
    let workers = match astrot_seq::parallel::max_memory_mb() {
        Some(mb) if per_pair > mb => {
            return Err(Error::format(
                "overlap normalization",
                format!(
                    "Your system does not have enough memory to normalize images overlaps for stacking operation ({mb} MB free for {per_pair} MB required)"
                ),
            ));
        }
        Some(mb) => ((mb / per_pair) as usize).min(threads),
        None => threads,
    };
    astrot_core::live::log(&format!(
        "With the current memory and thread ({threads}) limits, up to {workers} thread(s) can be used for sequence overlaps normalization"
    ));
    Ok(workers.min(indices.len()).max(1))
}

/// `compute_normalization_overlaps`: per-frame normalization coefficients fitted by least
/// squares on the pair-wise overlap statistics. the engine only allows it with `-maximize` (the
/// caller enforces the gate); `equalizeRGB` has no overlap counterpart upstream.
pub fn compute_normalization_overlaps(
    seq: &mut Sequence,
    indices: &[usize],
    ref_image: usize,
    norm: Normalization,
    lite: bool,
    reglayer: Option<usize>,
) -> Result<(Coeffs, bool)> {
    let layers = seq.nb_layers.max(1) as usize;
    let frames = indices.len();
    let mut c = Coeffs::identity(layers, frames);
    if norm == Normalization::None || frames < 2 {
        return Ok((c, false));
    }
    let ref_idx = indices.iter().position(|&i| i == ref_image).ok_or_else(|| {
        Error::param("reference image", "The reference image is not in the selected set of images. Please choose another reference image.")
    })?;
    let regl = reglayer.unwrap_or(1).min(layers - 1);
    let mut updated = seq.alloc_ostats();
    let mut mij = vec![vec![vec![0.0f64; frames]; frames]; layers];
    let mut sij = vec![vec![vec![0.0f64; frames]; frames]; layers];
    let mut nij = vec![vec![vec![0u64; frames]; frames]; layers];
    // `#pragma omp parallel for`: the overlaps of the pairs of frames are measured by parallel
    // workers; each one gives back the statistics of its pair.
    let pairs: Vec<(usize, usize)> = (0..frames).flat_map(|pi| (pi + 1..frames).map(move |pj| (pi, pj))).collect();
    let workers = overlap_workers(seq, indices, layers, regl)?;
    let (done, total) = (std::sync::atomic::AtomicUsize::new(0), pairs.len() as f64);
    astrot_core::live::progress_fraction(0.0);
    let shared: &Sequence = seq;
    let measured = astrot_seq::parallel::map_ordered(&pairs, workers, |&(pi, pj)| -> Result<(Vec<astrot_seq::OverlapStats>, bool)> {
        let result = pair_statistics(shared, indices[pi], indices[pj], layers, regl, lite);
        let k = done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        astrot_core::live::progress_fraction(k as f64 / total);
        result
    });
    for (&(pi, pj), pair) in pairs.iter().zip(measured) {
        let (stats, changed) = pair?;
        updated |= changed;
        let index = astrot_seq::pair_index(seq.number, indices[pi] as i32, indices[pj] as i32);
        for (n, st) in stats.into_iter().enumerate() {
            seq.ostats[n][index] = st;
            if st.nij == 0 {
                continue;
            }
            nij[n][pi][pj] = st.nij;
            nij[n][pj][pi] = st.nij;
            if lite {
                mij[n][pi][pj] = f64::from(st.medij);
                mij[n][pj][pi] = f64::from(st.medji);
                sij[n][pi][pj] = f64::from(st.madij);
                sij[n][pj][pi] = f64::from(st.madji);
            } else {
                mij[n][pi][pj] = f64::from(st.locij);
                mij[n][pj][pi] = f64::from(st.locji);
                sij[n][pi][pj] = f64::from(st.scaij);
                sij[n][pj][pi] = f64::from(st.scaji);
            }
        }
    }
    let index: Vec<usize> = (0..frames).filter(|&k| k != ref_idx).collect();
    // A system without a solution: `gsl_linalg_LU_solve` fails and the reference goes on with the
    // uninitialised memory of its result, a different image at every run. It happens when frames
    // share no valid pixel, and in 16-bit mode when saturated pixels stop the reading of the
    // overlaps (`area_samples`). There is no result of the reference to follow: the overlaps are
    // measured on the real samples and the frames that share nothing with the others stay as they are.
    let (mut solved_layers, mut singular) = (Vec::with_capacity(layers), false);
    for n in 0..layers {
        let solved = solve_layer(norm, frames, &index, ref_idx, &nij[n], &mut mij[n].clone(), &sij[n]);
        singular |= solved.is_none();
        solved_layers.push(solved);
    }
    if singular {
        astrot_core::live::log(
            "Normalization on overlaps: the statistics of the sequence leave some frames without a solution, measuring the overlaps on their real samples",
        );
        let shared: &Sequence = seq;
        let measured = astrot_seq::parallel::map_ordered(&pairs, workers, |&(pi, pj)| {
            plain_pair_statistics(shared, indices[pi], indices[pj], layers, regl, lite)
        });
        let mut plain_n = vec![vec![vec![0u64; frames]; frames]; layers];
        let mut plain_m = vec![vec![vec![0.0f64; frames]; frames]; layers];
        let mut plain_s = vec![vec![vec![0.0f64; frames]; frames]; layers];
        for (&(pi, pj), pair) in pairs.iter().zip(measured) {
            for (n, count, mi, mj, si, sj) in pair? {
                plain_n[n][pi][pj] = count;
                plain_n[n][pj][pi] = count;
                plain_m[n][pi][pj] = mi;
                plain_m[n][pj][pi] = mj;
                plain_s[n][pi][pj] = si;
                plain_s[n][pj][pi] = sj;
            }
        }
        solved_layers = (0..layers).map(|n| Some(solve_connected(norm, frames, ref_idx, &plain_n[n], &plain_m[n], &plain_s[n]))).collect();
    }
    for (n, solved) in solved_layers.into_iter().enumerate() {
        let Some(layer) = solved else { continue };
        for (k, (scale, offset, mul)) in layer.into_iter().enumerate() {
            c.scale[n][k] = scale;
            c.offset[n][k] = offset;
            c.mul[n][k] = mul;
        }
    }
    Ok((c, updated))
}

/// The samples of an area as `readfits_partial_all_layers` gives them. That reader takes the type
/// of the file before the scaling of its header: an unsigned 16-bit file is read as signed values,
/// with 2^15 added afterwards. A value that does not fit stops the reading at the end of its row:
/// the rows left hold only the 2^15, and the layers after it nothing. 8-bit samples stay as they
/// are, in a 16-bit image. Rows from the bottom, the first ones of the file first.
fn area_samples(rows: &[f32], w: usize, x: usize, ow: usize, oh: usize, format: SampleFormat, stopped: &mut bool) -> Vec<f32> {
    let invnorm = (1.0f64 / 65535.0) as f32;
    let mut out = Vec::with_capacity(ow * oh);
    if format == SampleFormat::U16 {
        if *stopped {
            out.resize(ow * oh, 0.0);
            return out;
        }
        let mut overflow = false;
        for row in rows.chunks_exact(w).take(oh) {
            if overflow {
                out.extend(std::iter::repeat_n(32768.0 * invnorm, ow));
                continue;
            }
            for &v in &row[x..x + ow] {
                let word = (f64::from(v) * 65535.0).round() as u32;
                overflow |= word > 32767;
                out.push((word.min(32767) + 32768) as f32 * invnorm);
            }
        }
        *stopped = overflow;
        return out;
    }
    for row in rows.chunks_exact(w).take(oh) {
        if format == SampleFormat::U8 {
            out.extend(row[x..x + ow].iter().map(|&v| (v * 255.0).round() * invnorm));
        } else {
            out.extend_from_slice(&row[x..x + ow]);
        }
    }
    out
}

/// The end of `compute_normalization_overlaps` on a layer: (scale, offset, mul) of each stacked
/// frame, or `None` when a system has no solution.
fn solve_layer(
    norm: Normalization,
    frames: usize,
    index: &[usize],
    ref_idx: usize,
    nij: &[Vec<u64>],
    mij: &mut [Vec<f64>],
    sij: &[Vec<f64>],
) -> Option<Vec<(f64, f64, f64)>> {
    let mut out = vec![(1.0, 0.0, 1.0); frames];
    if matches!(norm, Normalization::MultiplicativeScaling | Normalization::AdditiveScaling) {
        let solved = solve_overlap_coeffs(frames, index, ref_idx, nij, sij, false)?;
        for (k, &pos) in index.iter().enumerate() {
            out[pos].0 = solved[k];
        }
        // Re-normalize the location matrix by the scales found at this step.
        for ii in 0..frames {
            for jj in 0..frames {
                mij[ii][jj] *= out[ii].0;
            }
        }
    }
    if matches!(norm, Normalization::Additive | Normalization::AdditiveScaling) {
        let solved = solve_overlap_coeffs(frames, index, ref_idx, nij, mij, true)?;
        for (k, &pos) in index.iter().enumerate() {
            out[pos].1 = -solved[k];
        }
    }
    if matches!(norm, Normalization::Multiplicative) {
        let solved = solve_overlap_coeffs(frames, index, ref_idx, nij, mij, false)?;
        for (k, &pos) in index.iter().enumerate() {
            out[pos].2 = solved[k];
        }
    }
    Some(out)
}

/// [`solve_layer`] on the frames connected to the reference by shared pixels; the others keep the
/// neutral coefficients, since nothing relates them to the reference.
fn solve_connected(
    norm: Normalization,
    frames: usize,
    ref_idx: usize,
    nij: &[Vec<u64>],
    mij: &[Vec<f64>],
    sij: &[Vec<f64>],
) -> Vec<(f64, f64, f64)> {
    let mut connected = vec![false; frames];
    connected[ref_idx] = true;
    let mut stack = vec![ref_idx];
    while let Some(k) = stack.pop() {
        for other in 0..frames {
            if !connected[other] && nij[k][other] > 0 {
                connected[other] = true;
                stack.push(other);
            }
        }
    }
    let kept: Vec<usize> = (0..frames).filter(|&k| connected[k]).collect();
    let pick = |m: &[Vec<f64>]| -> Vec<Vec<f64>> { kept.iter().map(|&a| kept.iter().map(|&b| m[a][b]).collect()).collect() };
    let n_kept: Vec<Vec<u64>> = kept.iter().map(|&a| kept.iter().map(|&b| nij[a][b]).collect()).collect();
    let reference = kept.iter().position(|&k| k == ref_idx).unwrap_or(0);
    let index: Vec<usize> = (0..kept.len()).filter(|&k| k != reference).collect();
    let mut out = vec![(1.0, 0.0, 1.0); frames];
    if let Some(solved) = solve_layer(norm, kept.len(), &index, reference, &n_kept, &mut pick(mij), &pick(sij)) {
        for (k, coeffs) in solved.into_iter().enumerate() {
            out[kept[k]] = coeffs;
        }
    }
    out
}

/// One measured channel of a pair of frames: its index, the samples and the four statistics.
type PairArea = (usize, u64, f64, f64, f64, f64);

/// The statistics of a pair of frames on their real samples.
fn plain_pair_statistics(seq: &Sequence, i: usize, j: usize, layers: usize, regl: usize, lite: bool) -> Result<Vec<PairArea>> {
    let mut cells = Vec::new();
    let Some(o) = compute_overlap(seq, i, j, regl) else { return Ok(cells) };
    let check = |e: Error| Error::format("overlap normalization", format!("Normalization failed. Check image {} first: {e}", i + 1));
    let mut fi = Frame::open_sequence(seq, i).map_err(check)?;
    let mut fj = Frame::open_sequence(seq, j).map_err(check)?;
    let ((xi, yi), (xj, yj), (ow, oh)) = (o.corner_i, o.corner_j, o.size);
    let (first_i, first_j) = (fi.height() - yi - oh, fj.height() - yj - oh);
    let (wi, wj) = (fi.width(), fj.width());
    for n in 0..layers {
        let (rows_i, rows_j) = (fi.read_rows_f32(n, first_i, oh)?, fj.read_rows_f32(n, first_j, oh)?);
        let (mut datai, mut dataj) = (Vec::with_capacity(ow * oh), Vec::with_capacity(ow * oh));
        for row in 0..oh {
            let (ri, rj) = (&rows_i[row * wi..(row + 1) * wi], &rows_j[row * wj..(row + 1) * wj]);
            for px in 0..ow {
                let (vi, vj) = (ri[xi + px], rj[xj + px]);
                if vi != 0.0 && vj != 0.0 {
                    datai.push(vi);
                    dataj.push(vj);
                }
            }
        }
        if datai.len() > 3 {
            let medi = astrot_stats::robust::histogram_median_f32(&datai) as f32;
            let medj = astrot_stats::robust::histogram_median_f32(&dataj) as f32;
            let madi = astrot_stats::robust::mad_f32(&datai, f64::from(medi)) as f32;
            let madj = astrot_stats::robust::mad_f32(&dataj, f64::from(medj)) as f32;
            let count = datai.len() as u64;
            if lite {
                cells.push((n, count, f64::from(medi), f64::from(medj), f64::from(madi), f64::from(madj)));
            } else {
                let li = astrot_stats::robust::ikss_lite(&mut datai, medi, madi).unwrap_or((f64::from(medi), f64::from(madi)));
                let lj = astrot_stats::robust::ikss_lite(&mut dataj, medj, madj).unwrap_or((f64::from(medj), f64::from(madj)));
                cells.push((n, count, li.0, lj.0, li.1, lj.1));
            }
        }
    }
    Ok(cells)
}

/// `_compute_estimators_for_images`: the statistics of a pair of frames on every layer, what the
/// sequence does not have yet read from the images, and whether anything changed.
fn pair_statistics(
    seq: &Sequence,
    i: usize,
    j: usize,
    layers: usize,
    regl: usize,
    lite: bool,
) -> Result<(Vec<astrot_seq::OverlapStats>, bool)> {
    use astrot_seq::NULL_OVERLAP_STAT as NULL;
    let index = astrot_seq::pair_index(seq.number, i as i32, j as i32);
    let mut stats: Vec<astrot_seq::OverlapStats> = (0..layers).map(|n| seq.ostats[n][index]).collect();
    let (was_cached, area) = overlap_of_pair(seq, i, j, regl);
    let mut changed = false;
    if !was_cached {
        changed = true;
        for st in &mut stats {
            st.i = i as i32;
            st.j = j as i32;
            if let Some(o) = &area {
                st.corner_i = (o.corner_i.0 as i32, o.corner_i.1 as i32);
                st.corner_j = (o.corner_j.0 as i32, o.corner_j.1 as i32);
                st.size = (o.size.0 as i32, o.size.1 as i32);
            }
        }
    }
    let Some(o) = area else { return Ok((stats, changed)) };
    let needs_lite = |st: &astrot_seq::OverlapStats| !was_cached || [st.madij, st.medij, st.madji, st.medji].contains(&NULL);
    let needs_detail = |st: &astrot_seq::OverlapStats| !lite && (!was_cached || [st.locij, st.scaij, st.locji, st.scaji].contains(&NULL));
    if !stats.iter().any(|st| needs_lite(st) || needs_detail(st)) {
        return Ok((stats, changed));
    }
    changed = true;
    let check = |e: Error| Error::format("overlap normalization", format!("Normalization failed. Check image {} first: {e}", i + 1));
    let mut fi = Frame::open_sequence(seq, i).map_err(check)?;
    let mut fj = Frame::open_sequence(seq, j).map_err(check)?;
    let ((xi, yi), (xj, yj), (ow, oh)) = (o.corner_i, o.corner_j, o.size);
    if fi.height() < yi + oh || fi.width() < xi + ow || fj.height() < yj + oh || fj.width() < xj + ow {
        return Err(Error::format("overlap normalization", format!("Could not read overlap data between image {} and {}", i + 1, j + 1)));
    }
    // The areas are counted from the top of the frames, the rows of the files from the bottom.
    let (first_i, first_j) = (fi.height() - yi - oh, fj.height() - yj - oh);
    let (wi, wj) = (fi.width(), fj.width());
    let (format_i, format_j) = (fi.format(), fj.format());
    let (mut stopped_i, mut stopped_j) = (false, false);
    let mut datai: Vec<f32> = Vec::with_capacity(ow * oh);
    let mut dataj: Vec<f32> = Vec::with_capacity(ow * oh);
    for (n, st) in stats.iter_mut().enumerate() {
        // Every layer is read, whatever is needed of it: an overflow stops the following ones.
        let (recalc_lite, recalc_detail) = (needs_lite(st), needs_detail(st));
        datai.clear();
        dataj.clear();
        let (rows_i, rows_j) = (fi.read_rows_f32(n, first_i, oh)?, fj.read_rows_f32(n, first_j, oh)?);
        let area_i = area_samples(&rows_i, wi, xi, ow, oh, format_i, &mut stopped_i);
        let area_j = area_samples(&rows_j, wj, xj, ow, oh, format_j, &mut stopped_j);
        if !recalc_lite && !recalc_detail {
            continue;
        }
        for (&vi, &vj) in area_i.iter().zip(&area_j) {
            if vi == 0.0 || vj == 0.0 {
                continue;
            }
            datai.push(vi);
            dataj.push(vj);
        }
        if datai.len() > 3 {
            st.nij = datai.len() as u64;
            if recalc_lite {
                st.medij = astrot_stats::robust::histogram_median_f32(&datai) as f32;
                st.medji = astrot_stats::robust::histogram_median_f32(&dataj) as f32;
                st.madij = astrot_stats::robust::mad_f32(&datai, f64::from(st.medij)) as f32;
                st.madji = astrot_stats::robust::mad_f32(&dataj, f64::from(st.medji)) as f32;
            }
            if recalc_detail {
                let (li, null_i) = astrot_stats::robust::ikss_lite_outcome(&mut datai, st.medij, st.madij);
                let (lj, null_j) = astrot_stats::robust::ikss_lite_outcome(&mut dataj, st.medji, st.madji);
                for _ in 0..u8::from(null_i) + u8::from(null_j) {
                    astrot_core::live::log("MAD is null. Statistics cannot be computed.");
                }
                st.locij = li.0 as f32;
                st.locji = lj.0 as f32;
                st.scaij = li.1 as f32;
                st.scaji = lj.1 as f32;
            }
        }
    }
    Ok((stats, changed))
}

/// Weights per layer and frame, normalised to a mean of 1 (`compute_*_weights`).
/// `stackcnt` holds the STACKCNT of each frame for [`Weighting::NbStack`].
pub fn compute_weights(
    seq: &Sequence,
    indices: &[usize],
    weighting: Weighting,
    coeffs: &Coeffs,
    reglayer: Option<usize>,
    stackcnt: &[f64],
) -> Result<Option<Vec<Vec<f64>>>> {
    let layers = seq.nb_layers.max(1) as usize;
    let n = indices.len();
    match weighting {
        Weighting::None => Ok(None),
        Weighting::NbStack => Ok(Some(vec![stackcnt.to_vec(); layers])),
        Weighting::Noise => {
            let mut w = vec![vec![0.0; n]; layers];
            for (layer, wl) in w.iter_mut().enumerate() {
                let mut norm = 0.0f64;
                for (i, &idx) in indices.iter().enumerate() {
                    let bg = seq
                        .stats
                        .get(layer)
                        .and_then(|v| v.get(idx))
                        .copied()
                        .flatten()
                        .map(|s| s.bgnoise)
                        .ok_or_else(|| Error::param("weight", "noise weighting needs the frame statistics (enable normalisation)"))?;
                    let ps = coeffs.scale[layer][i];
                    wl[i] = 1.0 / (ps * ps * bg * bg);
                    norm += wl[i];
                }
                norm /= n as f64;
                wl.iter_mut().for_each(|v| *v /= norm);
            }
            Ok(Some(w))
        }
        Weighting::Wfwhm => {
            let regs = reglayer.and_then(|l| seq.regparam.get(l).cloned().flatten()).ok_or_else(|| {
                Error::param("weight", "Sequence does not have registration info, cannot use weighing by wFWHM, aborting")
            })?;
            let (mut fmin, mut fmax) = (f64::MAX, -f64::MAX);
            for &idx in indices {
                let f = f64::from(regs[idx].weighted_fwhm);
                if f < fmin && f > 0.0 {
                    fmin = f;
                }
                if f > fmax {
                    fmax = f;
                }
            }
            let invdenom = 1.0 / (1.0 / (fmin * fmin) - 1.0 / (fmax * fmax));
            let invfwhmax2 = 1.0 / (fmax * fmax);
            let mut w = vec![vec![0.0; n]; layers];
            for wl in w.iter_mut() {
                let mut norm = 0.0f64;
                for (i, &idx) in indices.iter().enumerate() {
                    let f = f64::from(regs[idx].weighted_fwhm);
                    if f > 0.0 {
                        wl[i] = (1.0 / (f * f) - invfwhmax2) * invdenom;
                        norm += wl[i];
                    } else {
                        wl[i] = 0.0;
                    }
                }
                norm /= n as f64;
                if norm == 0.0 {
                    return Err(Error::param("weight", "wFWHM weights are all null"));
                }
                wl.iter_mut().for_each(|v| *v /= norm);
            }
            Ok(Some(w))
        }
        Weighting::Quality | Weighting::Roundness => {
            // The weighting stage (`Weighting.cpp`, GPL-3.0): the per-frame quality score of
            // `StackingSequence::computeImageQuality` is
            //   quality = max(1, starCount) / (max(0.05, wFWHM) * max(0.01, noise)),
            // with the composite ``wFWHM = avgFWHM / max(0.05, roundness)`` computed
            // from the 50 brightest stars; the weight is then max(0.01, quality), mean-1
            // normalised. Roundness weighting is max(0.1, roundness) with the same layout.
            let regs = reglayer.and_then(|l| seq.regparam.get(l).cloned().flatten()).ok_or_else(|| {
                Error::param("weight", "Sequence does not have registration info, cannot weigh by quality or roundness, aborting")
            })?;
            let mut w = vec![vec![0.0; n]; layers];
            for (layer, wl) in w.iter_mut().enumerate() {
                let mut norm = 0.0f64;
                for (i, &idx) in indices.iter().enumerate() {
                    let r = &regs[idx];
                    wl[i] = match weighting {
                        Weighting::Roundness => {
                            if r.weighted_fwhm <= 0.0 {
                                0.0
                            } else {
                                f64::from(r.roundness).max(0.1)
                            }
                        }
                        _ => {
                            if r.weighted_fwhm <= 0.0 || r.number_of_stars <= 0 {
                                0.0
                            } else {
                                let noise =
                                    seq.stats.get(layer).and_then(|v| v.get(idx)).copied().flatten().map(|s| s.bgnoise).ok_or_else(
                                        || Error::param("weight", "quality weighting needs the frame statistics (enable normalisation)"),
                                    )?;
                                let wfwhm_ratio = f64::from(r.fwhm) / f64::from(r.roundness).max(0.05);
                                let q = (r.number_of_stars as f64).max(1.0) / (wfwhm_ratio.max(0.05) * noise.max(0.01));
                                q.max(0.01)
                            }
                        }
                    };
                    norm += wl[i];
                }
                norm /= n as f64;
                if norm == 0.0 {
                    return Err(Error::param("weight", "weights are all null"));
                }
                wl.iter_mut().for_each(|v| *v /= norm);
            }
            Ok(Some(w))
        }
        Weighting::NbStars => {
            let regs = reglayer.and_then(|l| seq.regparam.get(l).cloned().flatten()).ok_or_else(|| {
                Error::param("weight", "Sequence does not have registration info, cannot use weighing by number of stars, aborting")
            })?;
            let (mut smin, mut smax) = (i32::MAX, 0i32);
            for &idx in indices {
                let s = regs[idx].number_of_stars;
                smin = smin.min(s);
                smax = smax.max(s);
            }
            let invdenom = if smax == smin { 1.0 } else { 1.0 / f64::from(smax - smin) };
            let mut w = vec![vec![0.0; n]; layers];
            for wl in w.iter_mut() {
                let mut norm = 0.0f64;
                for (i, &idx) in indices.iter().enumerate() {
                    wl[i] = if smax == smin {
                        1.0
                    } else {
                        let d = f64::from(regs[idx].number_of_stars - smin);
                        d * d * invdenom * invdenom
                    };
                    norm += wl[i];
                }
                norm /= n as f64;
                wl.iter_mut().for_each(|v| *v /= norm);
            }
            Ok(Some(w))
        }
    }
}
