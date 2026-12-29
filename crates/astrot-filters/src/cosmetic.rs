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

use astrot_stats::robust::{quickmedian_f32, quickmedian_u16, round_to_word};

/// C `max(a, b)` macro: `a > b ? a : b`.
#[inline]
fn cmax(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

/// C `min(a, b)` macro: `a < b ? a : b`.
#[inline]
fn cmin(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

/// `inInterval`: true when `val` lies in `[low, high]`.
#[inline]
fn in_interval(val: f32, low: f32, high: f32) -> bool {
    val == cmin(cmax(val, low), high)
}

/// `median24`: mean of the 12th and 13th order statistics, in single precision.
fn median24(v: &mut [f32; 24]) -> f32 {
    crate::parx::sort_total(&mut v[..]);
    (v[11] + v[12]) / 2.0
}

/// `getMedian5x5_float`: median of the 5x5 neighbourhood (same-colour 9x9 for CFA data)
/// clipped to the image, centre excluded.
fn median5x5_clipped(buf: &[f32], xx: i64, yy: i64, w: i64, h: i64, is_cfa: bool) -> f32 {
    let step = if is_cfa { 2 } else { 1 };
    let radius = 2 * step;
    let mut v: Vec<f32> = Vec::with_capacity(24);
    let mut y = yy - radius;
    while y <= yy + radius {
        if y >= 0 && y < h {
            let mut x = xx - radius;
            while x <= xx + radius {
                if x >= 0 && x < w && (x != xx || y != yy) {
                    v.push(buf[(x + y * w) as usize]);
                }
                x += step;
            }
        }
        y += step;
    }
    quickmedian_f32(&mut v) as f32
}

/// `getAverage3x3_float`: mean of the 8 neighbours (same colour for CFA data) clipped to the
/// image. The C code starts from `-centre` and adds the centre back, in loop order.
fn average3x3_f32(buf: &[f32], xx: i64, yy: i64, w: i64, h: i64, is_cfa: bool) -> f32 {
    let step = if is_cfa { 2 } else { 1 };
    let radius = step;
    let mut n: i32 = -1;
    let mut value = -buf[(xx + yy * w) as usize];
    let mut y = yy - radius;
    while y <= yy + radius {
        if y >= 0 && y < h {
            let mut x = xx - radius;
            while x <= xx + radius {
                if x >= 0 && x < w {
                    value += buf[(x + y * w) as usize];
                    n += 1;
                }
                x += step;
            }
        }
        y += step;
    }
    if n == 0 { 0.0 } else { value / n as f32 }
}

/// `getAverage3x3_ushort`: mean of the neighbours (centre excluded) as a float.
fn average3x3_u16(buf: &[u16], xx: i64, yy: i64, w: i64, h: i64, is_cfa: bool) -> f32 {
    let step = if is_cfa { 2 } else { 1 };
    let radius = step;
    let mut value = 0f32;
    let mut n: i32 = 0;
    let mut y = yy - radius;
    while y <= yy + radius {
        let mut x = xx - radius;
        while x <= xx + radius {
            if y >= 0 && y < h && x >= 0 && x < w && (x != xx || y != yy) {
                value += f32::from(buf[(x + y * w) as usize]);
                n += 1;
            }
            x += step;
        }
        y += step;
    }
    if n == 0 { 0.0 } else { value / n as f32 }
}

/// `get_median_float` / `get_median_ushort` with `radius = 2` and the centre excluded.
fn neighbour_median<T: Copy + PartialOrd>(buf: &[T], xx: i64, yy: i64, w: i64, h: i64, is_cfa: bool, med: fn(&mut [T]) -> f64) -> f64 {
    let (step, radius) = if is_cfa { (2, 4) } else { (1, 2) };
    let mut v: Vec<T> = Vec::with_capacity(25);
    let mut y = yy - radius;
    while y <= yy + radius {
        let mut x = xx - radius;
        while x <= xx + radius {
            if y >= 0 && y < h && x >= 0 && x < w && (x != xx || y != yy) {
                v.push(buf[(x + y * w) as usize]);
            }
            x += step;
        }
        y += step;
    }
    med(&mut v)
}

/// Pixels changed by one `autoDetect` pass: `(index, new value)`, plus the counts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Detection {
    pub changes: Vec<(usize, f32)>,
    pub cold: u64,
    pub hot: u64,
}

/// `autoDetect` on the float copy `temp` of one plane. `bkg` and `avg_dev` are the plane's
/// median and average absolute deviation from the engine's statistics (ADU for WORD data),
/// `sig = [cold_sigma, hot_sigma]` (`-1` disables a side), `amount` the correction strength.
#[allow(clippy::too_many_arguments)]
pub fn auto_detect(
    temp: &[f32],
    w: usize,
    h: usize,
    bkg: f32,
    avg_dev: f32,
    sig: [f64; 2],
    amount: f64,
    is_cfa: bool,
    is_float: bool,
) -> Detection {
    let f0 = amount as f32;
    let f1 = 1.0 - f0;
    let k1 = avg_dev;
    let k2 = k1 / 2.0;
    let k3 = (sig[1] * f64::from(k1)) as f32;
    let k4 = cmax(k1, k3);
    let k = (f64::from(avg_dev) * sig[0]) as f32;
    let do_hot = sig[1] != -1.0;
    let do_cold = sig[0] != -1.0;
    let cold_val = if do_cold { bkg - k } else { 0.0 };
    let hot_val = if do_hot {
        bkg + k1
    } else if is_float {
        1.0
    } else {
        65535.0
    };
    let step: i64 = if is_cfa { 2 } else { 1 };
    let radius = 2 * step;
    let (wi, hi) = (w as i64, h as i64);
    let row_fn = |y: i64| -> (usize, usize, Vec<(usize, f32)>) {
        crate::parx::simd(|| {
            let mut hot = 0usize;
            let mut cold = 0usize;
            let mut changes = Vec::new();
            for x in 0..wi {
                let idx = (x + y * wi) as usize;
                let pixel = temp[idx];
                if in_interval(pixel, cold_val, hot_val) {
                    continue;
                }
                let m = if y >= radius && y < hi - radius && x >= radius && x < wi - radius {
                    let mut v = [0f32; 24];
                    let mut nbm = 0;
                    let mut i = -radius;
                    while i <= radius {
                        let mut j = -radius;
                        while j <= radius {
                            if i != 0 || j != 0 {
                                v[nbm] = temp[((y + i) * wi + x + j) as usize];
                                nbm += 1;
                            }
                            j += step;
                        }
                        i += step;
                    }
                    // With 13 of the 24 neighbours on one side of a level the median is on that side
                    // too: most of the pixels are settled by a count.
                    let above = v.iter().fold(0u32, |n, &v| n + u32::from(v + k4 >= pixel));
                    let below = v.iter().fold(0u32, |n, &v| n + u32::from(v <= pixel + k));
                    let may_be_hot = do_hot && pixel > hot_val && above < 13;
                    let may_be_cold = do_cold && pixel < cold_val && below < 13;
                    if !may_be_hot && !may_be_cold {
                        continue;
                    }
                    median24(&mut v)
                } else {
                    median5x5_clipped(temp, x, y, wi, hi, is_cfa)
                };
                if do_hot && pixel > hot_val && pixel > m + k4 {
                    let a = average3x3_f32(temp, x, y, wi, hi, is_cfa);
                    if a < m + k2 {
                        hot += 1;
                        changes.push((idx, a * f0 + pixel * f1));
                    }
                } else if do_cold && pixel < cold_val && pixel + k < m {
                    cold += 1;
                    changes.push((idx, m * f0 + pixel * f1));
                }
            }
            (hot, cold, changes)
        })
    };
    let rows: Vec<_> = if w * h < crate::parx::MIN_LEN {
        (0..hi).map(row_fn).collect()
    } else {
        use rayon::prelude::*;
        (0..hi).into_par_iter().map(row_fn).collect()
    };
    let mut det = Detection::default();
    for (hot, cold, changes) in rows {
        det.hot += hot as u64;
        det.cold += cold as u64;
        det.changes.extend(changes);
    }
    det
}

/// Apply a detection to a float plane.
pub fn apply_detection_f32(buf: &mut [f32], det: &Detection) {
    for &(i, v) in &det.changes {
        buf[i] = v;
    }
}

/// Apply a detection to a WORD plane: the float result is converted like the C assignment
/// to `unsigned short` (truncation).
pub fn apply_detection_u16(buf: &mut [u16], det: &Detection) {
    for &(i, v) in &det.changes {
        buf[i] = v as u16;
    }
}

/// Kind of a deviant pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Defect {
    Hot,
    Cold,
}

/// `find_deviant_pixels`: thresholds from the plane's median and sigma (STATS_BASIC), then
/// every pixel at or above the hot threshold or at or below the cold one, scanned in memory
/// order. Returns `(x, y_memory, kind)` triples.
pub fn deviant_pixels(
    values: &[f32],
    w: usize,
    h: usize,
    median: f64,
    sigma: f64,
    sig: [f64; 2],
    is_float: bool,
) -> Vec<(usize, usize, Defect)> {
    if sig[0] == -1.0 && sig[1] == -1.0 {
        return Vec::new();
    }
    let thres_cold = if sig[0] == -1.0 { -1.0 } else { cmax((median - sig[0] * sigma) as f32, 0.0) };
    let thres_hot =
        if sig[1] == -1.0 { 65535.0 + 1.0 } else { cmin((median + sig[1] * sigma) as f32, if is_float { 1.0 } else { 65535.0 }) };
    let row_fn = |y: usize| -> Vec<(usize, usize, Defect)> {
        crate::parx::simd(|| {
            let mut row = Vec::new();
            let base = y * w;
            for x in 0..w {
                let p = values[base + x];
                if p >= thres_hot {
                    row.push((x, y, Defect::Hot));
                } else if p <= thres_cold {
                    row.push((x, y, Defect::Cold));
                }
            }
            row
        })
    };
    let rows: Vec<Vec<(usize, usize, Defect)>> = if w * h < crate::parx::MIN_LEN {
        (0..h).map(row_fn).collect()
    } else {
        use rayon::prelude::*;
        (0..h).into_par_iter().map(row_fn).collect()
    };
    let total: usize = rows.iter().map(Vec::len).sum();
    let mut out = Vec::with_capacity(total);
    for row in rows {
        out.extend(row);
    }
    out
}

/// One plane under correction by a defect list.
#[derive(Debug)]
pub enum PlaneMut<'a> {
    F32(&'a mut [f32]),
    U16(&'a mut [u16]),
}

/// `cosmeticCorrOnePoint` at `(x, y)` (memory coordinates).
pub fn correct_point(plane: &mut PlaneMut, w: usize, h: usize, x: i64, y: i64, kind: Defect, is_cfa: bool) {
    let (wi, hi) = (w as i64, h as i64);
    if x < 0 || y < 0 || x >= wi || y >= hi {
        return;
    }
    let idx = (x + y * wi) as usize;
    match plane {
        PlaneMut::U16(buf) => {
            let v = match kind {
                Defect::Cold => neighbour_median(buf, x, y, wi, hi, is_cfa, quickmedian_u16) as u16,
                Defect::Hot => round_to_word(f64::from(average3x3_u16(buf, x, y, wi, hi, is_cfa))),
            };
            buf[idx] = v;
        }
        PlaneMut::F32(buf) => {
            let v = match kind {
                Defect::Cold => neighbour_median(buf, x, y, wi, hi, is_cfa, quickmedian_f32) as f32,
                Defect::Hot => average3x3_f32(buf, x, y, wi, hi, is_cfa),
            };
            buf[idx] = v;
        }
    }
}

/// [`correct_line`] with the CFA step.
pub fn correct_line_cfa(plane: &mut PlaneMut, w: usize, h: usize, row: i64, is_cfa: bool) {
    let (wi, hi) = (w as i64, h as i64);
    if row < 0 || row >= hi || w == 0 {
        return;
    }
    let r: i64 = if is_cfa { 2 } else { 1 };
    match plane {
        PlaneMut::F32(buf) => {
            let mut line = vec![0f32; w];
            crate::parx::each_mut_enum(&mut (line)[..], |xx, out| {
                let xx = xx as i64;
                let mut n = 0i32;
                let mut value = 0f32;
                let mut y = row - r;
                while y <= row + r {
                    if y != row {
                        let mut x = xx - r;
                        while x <= xx + r {
                            if y >= 0 && y < hi && x >= 0 && x < wi {
                                value += buf[(x + y * wi) as usize];
                                n += 1;
                            }
                            x += r;
                        }
                    }
                    y += r;
                }
                *out = if n == 0 { 0.0 } else { value / n as f32 };
            });
            buf[(row * wi) as usize..((row + 1) * wi) as usize].copy_from_slice(&line);
        }
        PlaneMut::U16(buf) => {
            let mut line = vec![0u16; w];
            crate::parx::each_mut_enum(&mut (line)[..], |xx, out| {
                let xx = xx as i64;
                let mut n = 0i32;
                let mut value = 0f32;
                let mut y = row - r;
                while y <= row + r {
                    if y != row {
                        let mut x = xx - r;
                        while x <= xx + r {
                            if y >= 0 && y < hi && x >= 0 && x < wi {
                                value += f32::from(buf[(x + y * wi) as usize]);
                                n += 1;
                            }
                            x += r;
                        }
                    }
                    y += r;
                }
                *out = if n == 0 { 0 } else { round_to_word(f64::from(value / n as f32)) };
            });
            buf[(row * wi) as usize..((row + 1) * wi) as usize].copy_from_slice(&line);
        }
    }
}

/// One entry of an engine defect list (`.lst` written by `find_hot` or by hand).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DefectLine {
    /// `P x y [H|C]`: one pixel, display coordinates (y from the top).
    Point { x: f64, y: f64, kind: Defect },
    /// `L y ...`: one row, display coordinate.
    Line { y: f64 },
    /// `C x ...`: one column.
    Column { x: f64 },
}

/// C `sscanf(line + 2, "%lf %lf %c", ...)` token count and values (missing values are 0).
fn scan_two_and_char(s: &str) -> (usize, f64, f64, Option<char>) {
    fn num(t: &str) -> Option<(f64, &str)> {
        let t = t.trim_start();
        let end = t
            .char_indices()
            .find(|(_, c)| !(c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E')))
            .map(|(i, _)| i)
            .unwrap_or(t.len());
        let cand = &t[..end];
        (1..=cand.len()).rev().find_map(|n| cand[..n].parse::<f64>().ok().map(|v| (v, &t[n..])))
    }
    let Some((a, rest)) = num(s) else { return (0, 0.0, 0.0, None) };
    let Some((b, rest)) = num(rest) else { return (1, a, 0.0, None) };
    match rest.trim_start().chars().next() {
        Some(c) => (3, a, b, Some(c)),
        None => (2, a, b, None),
    }
}

/// Parse a defect list like `apply_cosme_to_image`: `#` comments, `P`, `L` and `C` entries.
/// Returns the entries and the 1-based numbers of the malformed lines (the engine skips them and
/// reports an error at the end).
pub fn parse_defect_list(text: &str) -> (Vec<DefectLine>, Vec<usize>) {
    let mut out = Vec::new();
    let mut bad = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let n = i + 1;
        let body = line.get(2..).unwrap_or("");
        match line.chars().next() {
            Some('#') => {}
            Some('P') => {
                let (cnt, x, y, c) = scan_two_and_char(body);
                if cnt != 2 && cnt != 3 {
                    bad.push(n);
                    continue;
                }
                let kind = if cnt == 2 || c == Some('H') { Defect::Hot } else { Defect::Cold };
                out.push(DefectLine::Point { x, y, kind });
            }
            Some('L') | Some('C') => {
                let (cnt, v, _, _) = scan_two_and_char(body);
                if cnt != 2 && cnt != 3 {
                    bad.push(n);
                    continue;
                }
                out.push(if line.starts_with('L') { DefectLine::Line { y: v } } else { DefectLine::Column { x: v } });
            }
            _ => bad.push(n),
        }
    }
    (out, bad)
}

/// `check_for_cosme_file_sanity` (`src/core/preprocess.c`): the bad pixel map of
/// `calibrate -cc=bpm` is accepted only when every line starts with `P `, `C ` or `#`.
///
/// the engine's test repeats the `C ` prefix twice and never lists `L `, although
/// [`parse_defect_list`] (and `apply_cosme_to_image`) do handle `L` rows: a defect list
/// containing rows is therefore refused by `calibrate -cc=bpm` while `cosme` accepts it.
/// The prefix includes the space, so `P\t12 4` is rejected too. Quirks kept.
pub fn file_sanity(text: &str) -> bool {
    text.lines().all(|l| l.starts_with("P ") || l.starts_with("C ") || l.starts_with('#'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_and_median24() {
        assert!(in_interval(0.5, 0.1, 0.9));
        assert!(!in_interval(0.95, 0.1, 0.9));
        let mut v = [0f32; 24];
        for (i, x) in v.iter_mut().enumerate() {
            *x = (23 - i) as f32;
        }
        assert_eq!(median24(&mut v), 11.5);
    }

    #[test]
    fn hot_pixel_is_replaced_by_its_neighbour_mean() {
        let (w, h) = (7usize, 7usize);
        let mut temp = vec![0.1f32; w * h];
        temp[3 * w + 3] = 0.9;
        let det = auto_detect(&temp, w, h, 0.1, 0.01, [3.0, 3.0], 1.0, false, true);
        assert_eq!(det.hot, 1);
        assert_eq!(det.changes, vec![(3 * w + 3, average3x3_f32(&temp, 3, 3, 7, 7, false))]);
    }

    #[test]
    fn bad_pixel_map_sanity_refuses_rows() {
        // `calibrate -cc=bpm` accepts only `P `, `C ` and `#` lines: `L ` rows are rejected
        // even though `apply_cosme_to_image` would correct them (the engine quirk).
        assert!(file_sanity(""));
        assert!(file_sanity("# only a comment\n"));
        assert!(file_sanity("P 10 20 H\nP 3 4\nC 7 1\n"));
        assert!(!file_sanity("L 5 0.5 H\n"));
        assert!(!file_sanity("P 10 20\n\n"));
        assert!(!file_sanity("P\t10 20\n"));
        assert!(!file_sanity("X junk\n"));
    }

    #[test]
    fn both_sentinels_detect_nothing() {
        // `find_deviant_pixels` bails out when both sigmas are -1 (no hot, no cold)
        let v = vec![0.5f32; 16];
        assert!(deviant_pixels(&v, 4, 4, 0.5, 0.0, [-1.0, -1.0], true).is_empty());
        assert!(!deviant_pixels(&v, 4, 4, 0.5, 0.0, [3.0, 3.0], true).is_empty());
    }

    #[test]
    fn defect_list_parsing() {
        let (l, bad) = parse_defect_list("# c\nP 10 20 C\nP 3 4\nL 5 0.5 H\nC 7 1\nX junk\nP 1\n");
        assert_eq!(l.len(), 4);
        assert_eq!(l[0], DefectLine::Point { x: 10.0, y: 20.0, kind: Defect::Cold });
        assert_eq!(l[1], DefectLine::Point { x: 3.0, y: 4.0, kind: Defect::Hot });
        assert_eq!(l[2], DefectLine::Line { y: 5.0 });
        assert_eq!(l[3], DefectLine::Column { x: 7.0 });
        assert_eq!(bad, vec![6, 7]);
    }
}
