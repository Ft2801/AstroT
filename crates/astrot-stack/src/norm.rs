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

use astrot_core::{Error, Result};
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
    let offset0: Vec<f64> = (0..layers).map(|l| c.offset[l][ref_idx]).collect();
    let mul0: Vec<f64> = (0..layers).map(|l| c.mul[l][ref_idx]).collect();
    let scale0: Vec<f64> = (0..layers).map(|l| c.scale[l][ref_idx]).collect();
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
    use astrot_core::{Image, SampleFormat};
    use astrot_fits::write_image;
    use astrot_seq::seqfile::{RegParam, SeqType};

    fn frame(dir: &std::path::Path, name: &str, off: f64) {
        let (w, h) = (16usize, 16usize);
        let mut data = vec![0.0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                data[y * w + x] = (0.2 + 0.02 * x as f64 + 0.01 * y as f64 + off) as f32;
            }
        }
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
            let mut data = vec![0.0f32; w * h];
            for y in 0..h {
                for x in 0..w {
                    data[y * w + x] = ((0.2 + 0.02 * x as f64 + 0.01 * y as f64) * gain) as f32;
                }
            }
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
        if a[col * nb + col] == 0.0 {
            return None;
        }
        let piv = a[col * nb + col];
        for row in col + 1..nb {
            let f = a[row * nb + col] / piv;
            if f != 0.0 {
                for cc in col + 1..nb {
                    a[row * nb + cc] -= f * a[col * nb + cc];
                }
            }
            a[row * nb + col] = f;
        }
    }
    // Forward substitution Ly = b, then back substitution Ux = y.
    let mut y = b.to_vec();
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

/// `compute_overlap`: common rectangle of sequence frames `i` and `j` given their native
/// registrations; returns the top-left corners in each frame's coordinates, or `None` when
/// the frames do not overlap.
fn compute_overlap(seq: &Sequence, i: usize, j: usize, reglayer: usize) -> Option<((usize, usize), (usize, usize))> {
    let size = |k: usize| {
        if seq.is_variable { (seq.imgparam[k].rx.max(1) as i64, seq.imgparam[k].ry.max(1) as i64) } else { (seq.rx as i64, seq.ry as i64) }
    };
    let t = |k: usize| {
        seq.regparam.get(reglayer).and_then(Option::as_ref).and_then(|v| v.get(k)).map_or((0.0, 0.0), astrot_seq::RegParam::translation)
    };
    let (dxi, dyi) = t(i);
    let (dxj, dyj) = t(j);
    let dx = (dxj - dxi).round() as i64;
    let dy = (dyi - dyj).round() as i64;
    let (rxi, ryi) = size(i);
    let (rxj, ryj) = size(j);
    let (x_tli, y_tli) = (dx.max(0), dy.max(0));
    let (x_bri, y_bri) = (rxi.min(dx + rxj), ryi.min(dy + ryj));
    if x_tli < x_bri && y_tli < y_bri {
        Some(((x_tli as usize, y_tli as usize), ((-dx).max(0) as usize, (-dy).max(0) as usize)))
    } else {
        None
    }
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
    let regl = reglayer.unwrap_or(1);
    let mut mij = vec![vec![vec![0.0f64; frames]; frames]; layers];
    let mut sij = vec![vec![vec![0.0f64; frames]; frames]; layers];
    let mut nij = vec![vec![vec![0u64; frames]; frames]; layers];
    // `#pragma omp parallel for`: the overlaps of the pairs of frames are measured by parallel
    // workers; each one fills its own cells of the matrices.
    let pairs: Vec<(usize, usize)> = (0..frames).flat_map(|pi| (pi + 1..frames).map(move |pj| (pi, pj))).collect();
    let workers = astrot_seq::parallel::parallel_images(2 * astrot_seq::parallel::image_mb(seq.rx, seq.ry, layers, 4), pairs.len());
    type PairCells = (usize, usize, Vec<(usize, u64, f64, f64, f64, f64)>);
    let measured = astrot_seq::parallel::map_ordered(&pairs, workers, |&(pi, pj)| -> Result<PairCells> {
        let mut cells = Vec::new();
        let (i, j) = (indices[pi], indices[pj]);
        let Some(((xi, yi), (xj, yj))) = compute_overlap(seq, i, j, regl) else { return Ok((pi, pj, cells)) };
        let mut fi = Frame::open_sequence(seq, i)
            .map_err(|e| Error::format("overlap normalization", format!("Normalization failed. Check image {} first: {e}", i + 1)))?;
        let mut fj = Frame::open_sequence(seq, j)
            .map_err(|e| Error::format("overlap normalization", format!("Normalization failed. Check image {} first: {e}", i + 1)))?;
        // Overlap rectangle extent (identical in both frames by construction).
        let sz = |k: usize| {
            if seq.is_variable { (i64::from(seq.imgparam[k].rx), i64::from(seq.imgparam[k].ry)) } else { (seq.rx as i64, seq.ry as i64) }
        };
        let t = |k: usize| {
            seq.regparam.get(regl).and_then(Option::as_ref).and_then(|v| v.get(k)).map_or((0.0, 0.0), astrot_seq::RegParam::translation)
        };
        let (dxi, dyi) = t(i);
        let (dxj, dyj) = t(j);
        let dx = (dxj - dxi).round() as i64;
        let dy = (dyi - dyj).round() as i64;
        let (ow, oh) = {
            let (rxi, ryi) = sz(i);
            let (rxj, ryj) = sz(j);
            let (x_bri, y_bri) = (rxi.min(dx + rxj), ryi.min(dy + ryj));
            ((x_bri - xi as i64) as usize, (y_bri - yi as i64) as usize)
        };
        if fi.height() < yi + oh || fi.width() < xi + ow || fj.height() < yj + oh || fj.width() < xj + ow {
            return Ok((pi, pj, cells));
        }
        for n in 0..layers {
            let mut datai: Vec<f32> = Vec::with_capacity(ow * oh);
            let mut dataj: Vec<f32> = Vec::with_capacity(ow * oh);
            let (rows_i, rows_j) = (fi.read_rows_f32(n, yi, oh)?, fj.read_rows_f32(n, yj, oh)?);
            let (wi, wj) = (fi.width(), fj.width());
            for row in 0..oh {
                let (ri, rj) = (&rows_i[row * wi..(row + 1) * wi], &rows_j[row * wj..(row + 1) * wj]);
                for px in 0..ow {
                    let (vi, vj) = (ri[xi + px], rj[xj + px]);
                    if vi == 0.0 || vj == 0.0 {
                        continue;
                    }
                    datai.push(vi);
                    dataj.push(vj);
                }
            }
            let nij_pair = datai.len();
            if nij_pair > 3 {
                let medi = astrot_stats::robust::histogram_median_f32(&datai) as f32;
                let medj = astrot_stats::robust::histogram_median_f32(&dataj) as f32;
                let madi = astrot_stats::robust::mad_f32(&datai, f64::from(medi)) as f32;
                let madj = astrot_stats::robust::mad_f32(&dataj, f64::from(medj)) as f32;
                if lite {
                    cells.push((n, nij_pair as u64, f64::from(medi), f64::from(medj), f64::from(madi), f64::from(madj)));
                } else {
                    let li = astrot_stats::robust::ikss_lite(&mut datai, medi, madi).ok_or_else(|| {
                        Error::format("overlap normalization", format!("Normalization failed on overlap of images {} and {}", i + 1, j + 1))
                    })?;
                    let lj = astrot_stats::robust::ikss_lite(&mut dataj, medj, madj).ok_or_else(|| {
                        Error::format("overlap normalization", format!("Normalization failed on overlap of images {} and {}", i + 1, j + 1))
                    })?;
                    cells.push((n, nij_pair as u64, li.0, lj.0, li.1, lj.1));
                }
            }
        }
        Ok((pi, pj, cells))
    });
    for pair in measured {
        let (pi, pj, cells) = pair?;
        for (n, count, mi, mj, si, sj) in cells {
            nij[n][pi][pj] = count;
            nij[n][pj][pi] = count;
            mij[n][pi][pj] = mi;
            mij[n][pj][pi] = mj;
            sij[n][pi][pj] = si;
            sij[n][pj][pi] = sj;
        }
    }
    let index: Vec<usize> = (0..frames).filter(|&k| k != ref_idx).collect();
    if matches!(norm, Normalization::MultiplicativeScaling | Normalization::AdditiveScaling) {
        for n in 0..layers {
            let solved = solve_overlap_coeffs(frames, &index, ref_idx, &nij[n], &sij[n], false)
                .ok_or_else(|| Error::format("overlap normalization", "singular overlap system for the scale estimate"))?;
            for (k, &pos) in index.iter().enumerate() {
                c.scale[n][pos] = solved[k];
            }
            // Re-normalize the location matrix by the scales found at this step.
            for ii in 0..frames {
                for jj in 0..frames {
                    mij[n][ii][jj] *= c.scale[n][ii];
                }
            }
        }
    }
    if matches!(norm, Normalization::Additive | Normalization::AdditiveScaling) {
        for n in 0..layers {
            let solved = solve_overlap_coeffs(frames, &index, ref_idx, &nij[n], &mij[n], true)
                .ok_or_else(|| Error::format("overlap normalization", "singular overlap system for the offset estimate"))?;
            for (k, &pos) in index.iter().enumerate() {
                c.offset[n][pos] = -solved[k];
            }
        }
    }
    if matches!(norm, Normalization::Multiplicative) {
        for n in 0..layers {
            let solved = solve_overlap_coeffs(frames, &index, ref_idx, &nij[n], &mij[n], false)
                .ok_or_else(|| Error::format("overlap normalization", "singular overlap system for the gain estimate"))?;
            for (k, &pos) in index.iter().enumerate() {
                c.mul[n][pos] = solved[k];
            }
        }
    }
    Ok((c, false))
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
