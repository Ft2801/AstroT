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
//
// This file reproduces the behaviour of OpenCV 4.5.3 (hosted at
// https://github.com/opencv/opencv), which is licensed under Apache-2.0.
// Original copyright (C) 2000-2021 Intel Corporation, NVIDIA Corporation,
// Itseez Inc. and contributors.
//
// This file reproduces the mathematics of the glibc libm (hosted at
// https://www.gnu.org/software/libc/), which is licensed under
// LGPL-2.1-or-later.  Original copyright (C) the Free Software Foundation.
// -----------------------------------------------------------------------------

use std::cmp::Ordering;

use astrot_cv::ptsetreg::{P2, P3};

use crate::PsfStar;

const AT_TRIANGLE_RADIUS: f64 = 0.002;
const AT_MATCH_RADIUS: f64 = 5.0;
const AT_MATCH_MAXDIST: f64 = 50.0;
const AT_MATCH_NBRIGHT: i32 = 20;
const AT_MATCH_RATIO: f64 = 0.9;
const AT_MATCH_REQUIRE_LINEAR: usize = 3;
const AT_MATCH_STARTN_LINEAR: usize = 6;
const AT_MATCH_PERCENTILE: f64 = 0.35;
const AT_MATCH_NSIGMA: f64 = 10.0;
const AT_MATCH_MAXITER: usize = 5;
const AT_MATCH_HALTSIGMA: f64 = 0.1;
const AT_MATCH_MINVOTES: i32 = 2;
const ONE_STDEV_PERCENTILE: f64 = 0.683;
const MATRIX_TOL: f64 = 1.0e-4;
/// `NB_OF_MATCHING_TRY`.
const NB_OF_MATCHING_TRY: i32 = 3;
/// `MIN_RATIO_INLIERS` (percent).
pub const MIN_RATIO_INLIERS: i32 = 30;

/// `transformation_type` of the engine's registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transformation {
    Shift,
    Similarity,
    Affine,
    Homography,
}

impl Transformation {
    /// `get_min_requires_stars`.
    pub fn min_stars(self) -> usize {
        if self == Transformation::Homography { 4 } else { 3 }
    }

    /// `describe_transformation_type`.
    pub fn describe(self) -> &'static str {
        match self {
            Transformation::Shift => "shift-only (2 degrees)",
            Transformation::Similarity => "similarity (4 degrees)",
            Transformation::Affine => "affine (6 degrees)",
            Transformation::Homography => "homography (8 degrees)",
        }
    }

    fn model_name(self) -> &'static str {
        match self {
            Transformation::Shift => "shift",
            Transformation::Similarity => "similarity",
            Transformation::Affine => "affine",
            Transformation::Homography => "homography",
        }
    }
}

/// the engine's `Homography`: the matrix and the matching statistics.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Homography {
    /// Row-major `h00 .. h22`.
    pub h: [f64; 9],
    pub pair_matched: i32,
    pub inliers: i32,
}

#[derive(Debug, Clone, Copy)]
struct SStar {
    id: i32,
    index: i32,
    x: f64,
    y: f64,
    mag: f64,
    match_id: i32,
}

#[derive(Debug, Clone, Copy)]
struct Triangle {
    a_length: f64,
    ba: f64,
    ca: f64,
    a_index: i32,
    b_index: i32,
    c_index: i32,
}

#[derive(Debug, Clone, Copy, Default)]
struct Trans {
    x00: f64,
    x10: f64,
    x01: f64,
    y00: f64,
    y10: f64,
    y01: f64,
}

fn cmp_f64(a: f64, b: f64) -> Ordering {
    if a > b {
        Ordering::Greater
    } else if a < b {
        Ordering::Less
    } else {
        Ordering::Equal
    }
}

/// `get_stars`: list of the stars with their index as id.
fn get_stars(s: &[PsfStar]) -> Vec<SStar> {
    s.iter().enumerate().map(|(i, p)| SStar { id: i as i32, index: -1, x: p.xpos, y: p.ypos, mag: p.mag, match_id: -1 }).collect()
}

/// `list_to_array`: a copy with `match_id` set to the position.
fn list_to_array(list: &[SStar]) -> Vec<SStar> {
    list.iter().enumerate().map(|(i, s)| SStar { index: -1, match_id: i as i32, ..*s }).collect()
}

/// `calc_distances` for the first `n` stars.
fn calc_distances(a: &[SStar], n: usize) -> Vec<f64> {
    let mut m = vec![0f64; n * n];
    for i in 0..n.saturating_sub(1) {
        for j in i + 1..n {
            let dx = a[i].x - a[j].x;
            let dy = a[i].y - a[j].y;
            let d = (dx * dx + dy * dy).sqrt();
            m[i * n + j] = d;
            m[j * n + i] = d;
        }
    }
    m
}

/// `set_triangle`.
fn set_triangle(a: &[SStar], s1: usize, s2: usize, s3: usize, d: &[f64], n: usize) -> Triangle {
    let d12 = d[s1 * n + s2];
    let d23 = d[s2 * n + s3];
    let d13 = d[s1 * n + s3];
    let (st1, st2, st3) = (a[s1].index, a[s2].index, a[s3].index);
    let (ai, al, bi, b, ci, c);
    if d12 >= d23 && d12 >= d13 {
        ai = st3;
        al = d12;
        if d23 >= d13 {
            (bi, b, ci, c) = (st1, d23, st2, d13);
        } else {
            (bi, b, ci, c) = (st2, d13, st1, d23);
        }
    } else if d23 > d12 && d23 >= d13 {
        ai = st1;
        al = d23;
        if d12 > d13 {
            (bi, b, ci, c) = (st3, d12, st2, d13);
        } else {
            (bi, b, ci, c) = (st2, d13, st3, d12);
        }
    } else {
        // (d13 > d12) && (d13 > d23): the remaining case of a valid triangle
        ai = st2;
        al = d13;
        if d12 > d23 {
            (bi, b, ci, c) = (st3, d12, st1, d23);
        } else {
            (bi, b, ci, c) = (st1, d23, st3, d12);
        }
    }
    let (ba, ca) = if al > 0.0 { (b / al, c / al) } else { (1.0, 1.0) };
    Triangle { a_length: al, ba, ca, a_index: ai, b_index: bi, c_index: ci }
}

/// `stars_to_triangles`: sorts the whole array by magnitude, then triangles of the first
/// `nbright` stars.
fn stars_to_triangles(a: &mut [SStar], nbright: usize) -> Vec<Triangle> {
    let nbright = nbright.min(a.len());
    a.sort_by(|p, q| cmp_f64(p.mag, q.mag));
    for (i, s) in a.iter_mut().enumerate() {
        s.index = i as i32;
    }
    let d = calc_distances(a, nbright);
    let mut t = Vec::with_capacity(nbright * nbright.saturating_sub(1) * nbright.saturating_sub(2) / 6);
    for i in 0..nbright.saturating_sub(2) {
        for j in i + 1..nbright - 1 {
            for k in j + 1..nbright {
                t.push(set_triangle(a, i, j, k, &d, nbright));
            }
        }
    }
    t
}

/// `prune_triangle_array`: sort by `ba` and keep the triangles before the last one with
/// `ba <= AT_MATCH_RATIO` (the engine keeps `i`, not `i + 1`, triangles). Returns the new count.
fn prune_triangle_array(t: &mut [Triangle]) -> i64 {
    t.sort_by(|p, q| cmp_f64(p.ba, q.ba));
    let mut i = t.len() as i64 - 1;
    while i >= 0 {
        if t[i as usize].ba <= AT_MATCH_RATIO {
            break;
        }
        i -= 1;
    }
    i
}

/// `find_ba_triangle`: binary search of the first triangle with `ba >= ba0` (approximately).
fn find_ba_triangle(t: &[Triangle], num: usize, ba0: f64) -> usize {
    let mut top = 0usize;
    let mut bottom = num.saturating_sub(1);
    while bottom - top > 2 {
        let mid = (top + bottom) / 2;
        if t[mid].ba < ba0 {
            top = mid;
        } else {
            bottom = mid;
        }
    }
    if t[top].ba < ba0 { bottom } else { top }
}

/// `make_vote_matrix` (no rotation constraint).
#[allow(clippy::too_many_arguments)]
fn make_vote_matrix(
    ta: &[Triangle],
    nta: usize,
    tb: &[Triangle],
    ntb: usize,
    nbright: usize,
    max_radius: f64,
    min_scale: f64,
    max_scale: f64,
) -> Vec<i32> {
    let mut vote = vec![0i32; nbright * nbright];
    let rad2 = max_radius * max_radius;
    let nb = nbright as i32;
    for tbj in tb.iter().take(ntb) {
        if tbj.a_index >= nb || tbj.b_index >= nb || tbj.c_index >= nb {
            continue;
        }
        let (ba_b, ca_b) = (tbj.ba, tbj.ca);
        let ba_min = ba_b - max_radius;
        let ba_max = ba_b + max_radius;
        let start = find_ba_triangle(ta, nta, ba_min);
        for tai in ta.iter().take(nta).skip(start) {
            if tai.a_index >= nb || tai.b_index >= nb || tai.c_index >= nb {
                continue;
            }
            let (ba_a, ca_a) = (tai.ba, tai.ca);
            if ba_a > ba_max {
                break;
            }
            if (ba_a - ba_b) * (ba_a - ba_b) + (ca_a - ca_b) * (ca_a - ca_b) < rad2 {
                if min_scale != -1.0 {
                    let ratio = tai.a_length / tbj.a_length;
                    if ratio < min_scale || ratio > max_scale {
                        continue;
                    }
                }
                vote[tai.a_index as usize * nbright + tbj.a_index as usize] += 1;
                vote[tai.b_index as usize * nbright + tbj.b_index as usize] += 1;
                vote[tai.c_index as usize * nbright + tbj.c_index as usize] += 1;
            }
        }
    }
    vote
}

/// `top_vote_getters`.
fn top_vote_getters(vote: &[i32], num: usize) -> (Vec<i32>, Vec<i32>, Vec<i32>) {
    let mut wv = vec![0i32; num];
    let mut wa = vec![-1i32; num];
    let mut wb = vec![-1i32; num];
    for i in 0..num {
        for j in 0..num {
            let v = vote[i * num + j];
            if v > wv[num - 1] {
                for k in 0..num {
                    if v > wv[k] {
                        let mut l = num as i64 - 2;
                        while l >= k as i64 {
                            let lu = l as usize;
                            wv[lu + 1] = wv[lu];
                            wa[lu + 1] = wa[lu];
                            wb[lu + 1] = wb[lu];
                            l -= 1;
                        }
                        wv[k] = v;
                        wa[k] = i as i32;
                        wb[k] = j as i32;
                        break;
                    }
                }
            }
        }
    }
    (wv, wa, wb)
}

/// `gauss_matrix` (`num = 3`, `maxtol = MATRIX_TOL`) with `gauss_pivot`; the C index loops are
/// kept as they are for auditability.
#[allow(clippy::needless_range_loop)]
fn gauss_matrix(m: &mut [[f64; 3]; 3], v: &mut [f64; 3]) -> bool {
    let num = 3;
    let maxtol = MATRIX_TOL;
    let mut big = [0f64; 3];
    for i in 0..num {
        big[i] = m[i][0].abs();
        for j in 1..num {
            if m[i][j].abs() > big[i] {
                big[i] = m[i][j].abs();
            }
        }
        if big[i] == 0.0 {
            return false;
        }
    }
    for i in 0..num - 1 {
        // gauss_pivot
        let mut pivot_row = i;
        let mut b = (m[i][i] / big[i]).abs();
        for r in i + 1..num {
            let other = (m[r][i] / big[r]).abs();
            if other > b {
                b = other;
                pivot_row = r;
            }
        }
        if pivot_row != i {
            for col in i..num {
                let t = m[pivot_row][col];
                m[pivot_row][col] = m[i][col];
                m[i][col] = t;
            }
            v.swap(pivot_row, i);
            big.swap(pivot_row, i);
        }
        if (m[i][i] / big[i]).abs() < maxtol {
            return false;
        }
        for j in i + 1..num {
            let factor = m[j][i] / m[i][i];
            for k in i + 1..num {
                m[j][k] -= factor * m[i][k];
            }
            v[j] -= factor * v[i];
        }
    }
    if (m[num - 1][num - 1] / big[num - 1]).abs() < maxtol {
        return false;
    }
    let mut sol = [0f64; 3];
    sol[num - 1] = v[num - 1] / m[num - 1][num - 1];
    for i in (0..num - 1).rev() {
        let mut sum = 0.0;
        for j in i + 1..num {
            sum += m[i][j] * sol[j];
        }
        sol[i] = (v[i] - sum) / m[i][i];
    }
    *v = sol;
    true
}

/// `calc_trans_linear`.
fn calc_trans_linear(nbright: usize, a: &[SStar], b: &[SStar], wa: &[i32], wb: &[i32], trans: &mut Trans) -> bool {
    let (mut s00, mut s10, mut s01, mut s20, mut s11, mut s02) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut xp00, mut yp00, mut xp10, mut yp10, mut xp01, mut yp01) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for i in 0..nbright {
        if wa[i] < 0 || wb[i] < 0 {
            continue;
        }
        let s1 = &a[wa[i] as usize];
        let s2 = &b[wb[i] as usize];
        s00 += 1.0;
        s10 += s1.x;
        s01 += s1.y;
        s20 += s1.x * s1.x;
        s11 += s1.x * s1.y;
        s02 += s1.y * s1.y;
        xp00 += s2.x;
        xp10 += s2.x * s1.x;
        xp01 += s2.x * s1.y;
        yp00 += s2.y;
        yp10 += s2.y * s1.x;
        yp01 += s2.y * s1.y;
    }
    let matrix = [[s00, s10, s01], [s10, s20, s11], [s01, s11, s02]];
    let mut m = matrix;
    let mut v = [xp00, xp10, xp01];
    if !gauss_matrix(&mut m, &mut v) {
        return false;
    }
    let mut m = matrix;
    let mut w = [yp00, yp10, yp01];
    if !gauss_matrix(&mut m, &mut w) {
        return false;
    }
    *trans = Trans { x00: v[0], x10: v[1], x01: v[2], y00: w[0], y10: w[1], y01: w[2] };
    true
}

fn trans_coords(s: &SStar, t: &Trans) -> (f64, f64) {
    (t.x00 + t.x10 * s.x + t.x01 * s.y, t.y00 + t.y10 * s.x + t.y01 * s.y)
}

/// `find_percentile` on a sorted array.
fn find_percentile(a: &[f64], num: usize, perc: f64) -> f64 {
    let mut index = (num as f64 * perc + 0.5).floor() as usize;
    if index >= num {
        index = num - 1;
    }
    a[index]
}

/// `iter_trans` (linear). The winner arrays are compacted in place as in the C code.
#[allow(clippy::too_many_arguments)]
fn iter_trans(
    nbright: usize,
    a: &[SStar],
    b: &[SStar],
    wv: &mut [i32],
    wa: &mut [i32],
    wb: &mut [i32],
    recalc: bool,
    trans: &mut Trans,
) -> bool {
    if nbright < AT_MATCH_REQUIRE_LINEAR {
        return false;
    }
    let initial_pairs = if recalc { nbright } else { AT_MATCH_STARTN_LINEAR };
    if !calc_trans_linear(initial_pairs, a, b, wa, wb, trans) {
        return false;
    }
    let mut nr = nbright;
    let max_dist2 = AT_MATCH_MAXDIST * AT_MATCH_MAXDIST;
    let mut is_ok = true;
    let mut dist2_sorted: Vec<f64> = Vec::new();
    let mut iters = 0;
    while iters < AT_MATCH_MAXITER {
        let mut nb = 0;
        let a_prime: Vec<(f64, f64)> = (0..nr).map(|i| trans_coords(&a[wa[i] as usize], trans)).collect();
        let mut dist2: Vec<f64> = (0..nr)
            .map(|i| {
                let sb = &b[wb[i] as usize];
                let xd = a_prime[i].0 - sb.x;
                let yd = a_prime[i].1 - sb.y;
                xd * xd + yd * yd
            })
            .collect();
        dist2_sorted = dist2.clone();
        dist2_sorted.sort_by(|p, q| cmp_f64(*p, *q));
        let mut i = 0usize;
        while i < nr {
            if dist2[i] > max_dist2 {
                for j in i + 1..nr {
                    wv[j - 1] = wv[j];
                    wa[j - 1] = wa[j];
                    wb[j - 1] = wb[j];
                    dist2[j - 1] = dist2[j];
                }
                nr -= 1;
                nb += 1;
            } else {
                i += 1;
            }
        }
        let sigma = if nr < 2 {
            if nr == 0 {
                return false;
            }
            0.0
        } else {
            find_percentile(&dist2_sorted, nr, AT_MATCH_PERCENTILE)
        };
        if sigma <= AT_MATCH_HALTSIGMA {
            is_ok = true;
        }
        let mut i = 0usize;
        while i < nr {
            if dist2[i] > AT_MATCH_NSIGMA * sigma {
                for j in i + 1..nr {
                    wv[j - 1] = wv[j];
                    wa[j - 1] = wa[j];
                    wb[j - 1] = wb[j];
                    dist2[j - 1] = dist2[j];
                }
                nr -= 1;
                nb += 1;
            } else {
                i += 1;
            }
        }
        if nb == 0 {
            is_ok = true;
        }
        if nr < AT_MATCH_REQUIRE_LINEAR {
            is_ok = false;
            break;
        }
        if !calc_trans_linear(nr, a, b, wa, wb, trans) {
            return false;
        }
        iters += 1;
        if is_ok {
            break;
        }
    }
    let _sig = if nr > 1 { find_percentile(&dist2_sorted, nr, ONE_STDEV_PERCENTILE) } else { 0.0 };
    is_ok
}

/// `atFindTrans` (linear, any rotation).
fn at_find_trans(list_a: &[SStar], list_b: &[SStar], nobj: i32, min_scale: f64, max_scale: f64, trans: &mut Trans) -> bool {
    let mut a = list_to_array(list_a);
    let mut b = list_to_array(list_b);
    let (na, nb) = (a.len(), b.len());
    let min = na.min(nb);
    let max = na.max(nb);
    if min < AT_MATCH_STARTN_LINEAR {
        return false;
    }
    let mut nbright = if nobj as i64 > max as i64 { max } else { nobj.max(0) as usize };
    if nbright < AT_MATCH_STARTN_LINEAR {
        nbright = AT_MATCH_STARTN_LINEAR;
    }
    let mut ta = stars_to_triangles(&mut a, na.min(nbright));
    let mut tb = stars_to_triangles(&mut b, nb.min(nbright));
    let nta = prune_triangle_array(&mut ta);
    let ntb = prune_triangle_array(&mut tb);
    if nta <= 0 || ntb <= 0 {
        return false;
    }
    let vote = make_vote_matrix(&ta, nta as usize, &tb, ntb as usize, nbright, AT_TRIANGLE_RADIUS, min_scale, max_scale);
    let (mut wv, mut wa, mut wb) = top_vote_getters(&vote, nbright);
    let mut nwin = nbright;
    for (i, v) in wv.iter().enumerate() {
        if *v < AT_MATCH_MINVOTES {
            nwin = i;
            break;
        }
    }
    iter_trans(nwin, &a, &b, &mut wv, &mut wa, &mut wb, false, trans)
}

/// `atRecalcTrans` on two matched lists.
fn at_recalc_trans(list_a: &[SStar], list_b: &[SStar], trans: &mut Trans) -> bool {
    let a = list_to_array(list_a);
    let b = list_to_array(list_b);
    let min = a.len().min(b.len());
    if min < AT_MATCH_STARTN_LINEAR {
        return false;
    }
    let mut wv = vec![100i32; min];
    let mut wa: Vec<i32> = (0..min as i32).collect();
    let mut wb: Vec<i32> = (0..min as i32).collect();
    iter_trans(min, &a, &b, &mut wv, &mut wa, &mut wb, true, trans)
}

/// `atApplyTrans`.
fn at_apply_trans(list: &mut [SStar], t: &Trans) {
    for s in list.iter_mut() {
        let (x, y) = trans_coords(s, t);
        s.x = x;
        s.y = y;
    }
}

/// `double_sort_by_match_id`: sorts `a` by `match_id` and reorders `b` alike.
fn double_sort_by_match_id(a: &mut [SStar], b: &mut [SStar]) {
    for i in 0..a.len() {
        a[i].index = i as i32;
        b[i].index = i as i32;
    }
    a.sort_by_key(|p| p.match_id);
    let tmp: Vec<SStar> = a.iter().map(|s| b[s.index as usize]).collect();
    b.copy_from_slice(&tmp);
}

/// `remove_repeated_elements`: of consecutive elements with the same `match_id` in `a`, keeps
/// the pair with the smallest separation.
fn remove_repeated_elements(a: &mut Vec<SStar>, b: &mut Vec<SStar>) {
    let mut pos = 0usize;
    let mut last: Option<usize> = None;
    let dist = |p: &SStar, q: &SStar| (p.x - q.x) * (p.x - q.x) + (p.y - q.y) * (p.y - q.y);
    while pos < a.len() {
        match last {
            None => last = Some(pos),
            Some(l) if a[pos].match_id == a[l].match_id => {
                let thisdist = dist(&a[pos], &b[pos]);
                let lastdist = dist(&a[l], &b[l]);
                if thisdist < lastdist {
                    a.remove(pos - 1);
                    b.remove(pos - 1);
                    last = Some(pos - 1);
                } else {
                    a.remove(pos);
                    b.remove(pos);
                }
                continue;
            }
            Some(_) => last = Some(pos),
        }
        pos += 1;
    }
}

/// `atMatchLists` + `match_arrays_slow`: the matched pairs (A, B), ordered by B position.
fn at_match_lists(list_a: &[SStar], list_b: &[SStar], radius: f64) -> (Vec<SStar>, Vec<SStar>) {
    let mut a = list_to_array(list_a);
    let mut b = list_to_array(list_b);
    for (s, l) in a.iter_mut().zip(list_a) {
        s.id = l.id;
    }
    for (s, l) in b.iter_mut().zip(list_b) {
        s.id = l.id;
    }
    let mut j = Vec::new();
    let mut k = Vec::new();
    if a.is_empty() || b.is_empty() {
        return (j, k);
    }
    a.sort_by(|p, q| cmp_f64(p.x, q.x));
    b.sort_by(|p, q| cmp_f64(p.x, q.x));
    let limit = radius * radius;
    for sa in &a {
        let (ax, ay) = (sa.x, sa.y);
        let (axm, axp, aym, ayp) = (ax - radius, ax + radius, ay - radius, ay + radius);
        for sb in &b {
            let (bx, by) = (sb.x, sb.y);
            if bx < axm || bx > axp || by < aym || by > ayp {
                continue;
            }
            let dx = ax - bx;
            let dy = ay - by;
            if dx * dx + dy * dy < limit {
                j.push(*sa);
                k.push(*sb);
            }
        }
    }
    double_sort_by_match_id(&mut j, &mut k);
    remove_repeated_elements(&mut j, &mut k);
    double_sort_by_match_id(&mut k, &mut j);
    remove_repeated_elements(&mut k, &mut j);
    double_sort_by_match_id(&mut j, &mut k);
    double_sort_by_match_id(&mut k, &mut j);
    // array_to_list keeps x, y, mag and id
    let strip = |v: Vec<SStar>| v.into_iter().map(|s| SStar { index: -1, match_id: -1, ..s }).collect::<Vec<_>>();
    (strip(j), strip(k))
}

/// `reset_A_coords`: original coordinates by id.
fn reset_a_coords(post: &mut [SStar], pre: &[SStar]) -> bool {
    for p in post.iter_mut() {
        match pre.iter().find(|q| q.id == p.id) {
            Some(q) => {
                p.x = q.x;
                p.y = q.y;
            }
            None => return false,
        }
    }
    true
}

/// `cvCalculH(img, ref, n, H, type, -0.5)`: OpenCV robust fit of the matched pairs.
fn cv_calcul_h(img: &[SStar], refs: &[SStar], ttype: Transformation) -> Option<Homography> {
    let off = -0.5f32;
    let n = refs.len();
    let p2 = |s: &SStar| -> P2 { [(s.x + f64::from(off)) as f32, (s.y + f64::from(off)) as f32] };
    let p3 = |s: &SStar| -> P3 { [(s.x + f64::from(off)) as f32, (s.y + f64::from(off)) as f32, 0.0] };
    let eye = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let nonzero = |v: &[f64]| v.iter().any(|x| *x != 0.0);
    let (h, mask) = match ttype {
        Transformation::Shift => {
            let a: Vec<P3> = img.iter().take(n).map(p3).collect();
            let b: Vec<P3> = refs.iter().map(p3).collect();
            // the engine passes CV_RANSAC (8) as the threshold and 3 as the confidence (-> 0.99).
            let r = astrot_cv::estimate_translation_3d(&a, &b, 8.0, 3.0)?;
            let mut h = eye;
            h[2] = r.model[0];
            h[5] = r.model[1];
            (h, r.mask)
        }
        Transformation::Similarity | Transformation::Affine => {
            let a: Vec<P2> = img.iter().take(n).map(p2).collect();
            let b: Vec<P2> = refs.iter().map(p2).collect();
            let r = if ttype == Transformation::Similarity {
                astrot_cv::estimate_affine_partial_2d(&a, &b, 3.0, 2000, 0.99, 10)?
            } else {
                astrot_cv::estimate_affine_2d(&a, &b, 3.0, 2000, 0.99, 10)?
            };
            if !nonzero(&r.model) {
                return None;
            }
            let mut h = eye;
            h[..6].copy_from_slice(&r.model[..6]);
            (h, r.mask)
        }
        Transformation::Homography => {
            let a: Vec<P2> = img.iter().take(n).map(p2).collect();
            let b: Vec<P2> = refs.iter().map(p2).collect();
            let r = astrot_cv::find_homography(&a, &b, 3.0, 2000, 0.995)?;
            if !nonzero(&r.model) {
                return None;
            }
            let mut h = [0f64; 9];
            h.copy_from_slice(&r.model[..9]);
            (h, r.mask)
        }
    };
    let inliers = mask.iter().filter(|&&m| m != 0).count() as i32;
    Some(Homography { h, pair_matched: 0, inliers })
}

/// `new_star_match(s1, s2, n1, n2, nobj_override, min_scale, max_scale, H, NULL, FALSE, type, ...)`:
/// `s1` are the stars of the image, `s2` those of the reference.
pub fn new_star_match(
    s1: &[PsfStar],
    s2: &[PsfStar],
    nobj_override: i32,
    min_scale: f64,
    max_scale: f64,
    ttype: Transformation,
) -> Option<Homography> {
    if min_scale != -1.0 && max_scale != -1.0 && min_scale > max_scale {
        return None;
    }
    let mut nobj = AT_MATCH_NBRIGHT;
    if nobj_override > 0 {
        nobj = (s1.len().max(s2.len()) as i32).min(nobj_override);
    }
    let mut list_a = get_stars(s1);
    let list_a_copy = list_a.clone();
    let list_b = get_stars(s2);
    let mut trans = Trans::default();
    if !at_find_trans(&list_a, &list_b, nobj, min_scale, max_scale, &mut trans) {
        return None;
    }
    at_apply_trans(&mut list_a, &trans);
    let (mut ma, mb) = at_match_lists(&list_a, &list_b, AT_MATCH_RADIUS);
    if !reset_a_coords(&mut ma, &list_a_copy) {
        return None;
    }
    if !at_recalc_trans(&ma, &mb, &mut trans) {
        return None;
    }
    if !reset_a_coords(&mut list_a, &list_a_copy) {
        return None;
    }
    at_apply_trans(&mut list_a, &trans);
    let (mut ma, mb) = at_match_lists(&list_a, &list_b, AT_MATCH_RADIUS);
    let num_matches = ma.len() as i32;
    if !reset_a_coords(&mut ma, &list_a_copy) {
        return None;
    }
    if !at_recalc_trans(&ma, &mb, &mut trans) {
        return None;
    }
    let mut h = cv_calcul_h(&ma, &mb, ttype)?;
    h.pair_matched = num_matches;
    Some(h)
}

/// Outcome of `star_match_and_checks`: the transformation, or the message the engine logs when the
/// image is skipped.
#[derive(Debug, Clone, PartialEq)]
pub enum MatchOutcome {
    Matched { h: Homography, warning: Option<String> },
    Failed(String),
}

/// `star_match_and_checks(ref_stars, stars, ...)`.
pub fn star_match_and_checks(
    ref_stars: &[PsfStar],
    stars: &[PsfStar],
    ttype: Transformation,
    min_pairs: i32,
    filenum: i32,
) -> MatchOutcome {
    let (mut scale_min, mut scale_max) = (0.9, 1.1);
    let mut attempt = 1;
    let nobj = 0;
    let mut res = None;
    while res.is_none() && attempt < NB_OF_MATCHING_TRY {
        res = new_star_match(stars, ref_stars, nobj, scale_min, scale_max, ttype);
        if attempt == 1 {
            scale_min = -1.0;
            scale_max = -1.0;
        }
        attempt += 1;
    }
    let Some(h) = res else {
        return MatchOutcome::Failed(format!("Cannot perform star matching: try #{attempt}. Image {filenum} skipped"));
    };
    if h.inliers < min_pairs {
        return MatchOutcome::Failed(format!("Not enough star pairs ({}): Image {filenum} skipped", h.inliers));
    }
    let mut warning = None;
    if f64::from(h.inliers) / f64::from(h.pair_matched) < f64::from(MIN_RATIO_INLIERS) / 100.0 {
        if ttype == Transformation::Homography {
            warning = Some(format!(
                "Less than {MIN_RATIO_INLIERS}% star pairs kept by homography model, Image {filenum} may show important distortion"
            ));
        } else {
            return MatchOutcome::Failed(format!(
                "Less than {MIN_RATIO_INLIERS}% star pairs kept by {} model, it may be too rigid for your data: Image {filenum} skipped",
                ttype.model_name()
            ));
        }
    }
    MatchOutcome::Matched { h, warning }
}
