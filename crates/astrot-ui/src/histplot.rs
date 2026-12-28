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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! The histograms of the dialogs, counted finely and drawn one column per screen pixel.
//!
//! The counts come in 65536 bins over [0, 1], so the few hundredths a linear frame occupies
//! still hold hundreds of bins. Seen through a transfer function, every bin spreads its count
//! over the whole interval its two edges map to: a strong stretch widens the dark bins into a
//! smooth slope instead of a comb of isolated spikes. A column adds the counts that fall in it.

use egui::{Color32, Painter, Pos2, Rect, Stroke};

/// The bins of the histograms the dialogs draw.
pub(crate) const BINS: usize = 65536;

/// The samples of a transfer function the plot reads, linearly interpolated between them.
const LUT_SAMPLES: usize = 4097;

/// The counts of each plane of `image` in [`BINS`] bins over [0, 1], the nearest bin of every
/// sample; samples outside the range land in the end bins and non-finite ones are left out.
pub(crate) fn counts(image: &astrot_core::Image) -> Vec<Vec<f32>> {
    let scale = (BINS - 1) as f32;
    crate::parx::tasks(&image.planes().collect::<Vec<_>>()[..], |plane| {
        crate::parx::histogram(plane, BINS, |v| v.is_finite().then(|| ((v.clamp(0.0, 1.0) * scale).round() as usize).min(BINS - 1)))
            .into_iter()
            .map(|c| c as f32)
            .collect()
    })
}

/// The counts of `bins` in `cols` columns spread over the input `range`, after the transfer
/// function `lut` when there is one. A bin `i` stands for the values around `i / (n - 1)`; its
/// count is shared among the columns its mapped interval covers, in proportion to the overlap.
pub(crate) fn columns(bins: &[f32], lut: Option<&dyn Fn(f64) -> f64>, range: (f64, f64), cols: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; cols];
    let n = bins.len();
    let span = range.1 - range.0;
    if n < 2 || cols == 0 || span <= 0.0 || !span.is_finite() {
        return out;
    }
    let table: Option<Vec<f64>> = lut.map(|f| (0..LUT_SAMPLES).map(|k| f(k as f64 / (LUT_SAMPLES - 1) as f64).clamp(0.0, 1.0)).collect());
    let map = |x: f64| match &table {
        None => x,
        Some(t) => {
            let at = x.clamp(0.0, 1.0) * (LUT_SAMPLES - 1) as f64;
            let k = (at as usize).min(LUT_SAMPLES - 2);
            let frac = at - k as f64;
            t[k] + (t[k + 1] - t[k]) * frac
        }
    };
    let last = (n - 1) as f64;
    let width = cols as f64;
    let to_col = |y: f64| (y - range.0) / span * width;
    for (i, &v) in bins.iter().enumerate() {
        if v <= 0.0 {
            continue;
        }
        let lo = ((i as f64 - 0.5) / last).max(0.0);
        let hi = ((i as f64 + 0.5) / last).min(1.0);
        let (a, b) = (to_col(map(lo)), to_col(map(hi)));
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        if b - a < 1e-9 {
            // the whole bin on one value: the column of that value, the right edge included
            if (0.0..=width).contains(&a) {
                out[(a as usize).min(cols - 1)] += v;
            }
            continue;
        }
        let (s, e) = (a.max(0.0), b.min(width));
        if s >= e {
            continue;
        }
        let density = v as f64 / (b - a);
        let first = s as usize;
        let end = (e.ceil() as usize).min(cols);
        for (c, slot) in out.iter_mut().enumerate().take(end).skip(first) {
            let overlap = e.min(c as f64 + 1.0) - s.max(c as f64);
            if overlap > 0.0 {
                *slot += (density * overlap) as f32;
            }
        }
    }
    out
}

/// The height of a column on the scale of the plot: linear, or `ln(1 + count)`.
pub(crate) fn scaled(v: f32, log: bool) -> f32 {
    if log { (1.0 + v.max(0.0)).ln() } else { v.max(0.0) }
}

/// Draws the columns of one channel from the bottom of `rect`, their heights divided by `peak`:
/// a translucent fill under an outline.
pub(crate) fn paint(p: &Painter, rect: Rect, heights: &[f32], peak: f32, colour: Color32, fill_alpha: u8, outline: Option<Stroke>) {
    if peak <= 0.0 || heights.is_empty() {
        return;
    }
    let h = rect.height();
    let step = rect.width() / heights.len() as f32;
    let top = |v: f32| rect.max.y - (v / peak).clamp(0.0, 1.0) * h;
    // one band from the bottom to the tops of the columns: no seam between two columns
    if fill_alpha > 0 {
        let fill = Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), fill_alpha);
        let mut mesh = egui::Mesh::default();
        for (i, v) in heights.iter().enumerate() {
            for x in [rect.min.x + i as f32 * step, rect.min.x + (i + 1) as f32 * step] {
                let base = mesh.vertices.len() as u32;
                mesh.colored_vertex(Pos2::new(x, top(*v)), fill);
                mesh.colored_vertex(Pos2::new(x, rect.max.y), fill);
                if base >= 2 {
                    mesh.add_triangle(base - 2, base - 1, base);
                    mesh.add_triangle(base - 1, base + 1, base);
                }
            }
        }
        p.add(egui::Shape::mesh(mesh));
    }
    if let Some(stroke) = outline {
        let line: Vec<Pos2> = heights.iter().enumerate().map(|(i, v)| Pos2::new(rect.min.x + (i as f32 + 0.5) * step, top(*v))).collect();
        p.add(egui::Shape::line(line, stroke));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A strong stretch of a few dark bins gives a continuous slope: no column between the
    /// first and the last one it reaches is left empty.
    #[test]
    fn a_stretched_histogram_has_no_gaps() {
        let mut bins = vec![0.0f32; BINS];
        for b in bins.iter_mut().take(200).skip(20) {
            *b = 100.0;
        }
        let lut = |x: f64| (x * 300.0).min(1.0);
        let cols = columns(&bins, Some(&lut), (0.0, 1.0), 500);
        let first = cols.iter().position(|v| *v > 0.0).unwrap_or(0);
        let last = cols.iter().rposition(|v| *v > 0.0).unwrap_or(0);
        assert!(last > first + 100, "the stretch spreads the counts: {first}..{last}");
        assert!(cols[first + 1..last].iter().all(|v| *v > 0.0), "no empty column inside the stretched range");
        let total: f32 = cols.iter().sum();
        assert!((total - 18000.0).abs() < 1.0, "the counts are kept: {total}");
    }

    /// Without a transfer function the columns add the bins they hold.
    #[test]
    fn the_columns_add_their_bins() {
        let bins = vec![1.0f32; BINS];
        let cols = columns(&bins, None, (0.0, 1.0), 256);
        let total: f32 = cols.iter().sum();
        assert!((total - BINS as f32).abs() < 1.0);
        let (lo, hi) = cols[1..255].iter().fold((f32::MAX, 0.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
        assert!(hi - lo < 1.0, "a flat histogram stays flat: {lo}..{hi}");
    }

    /// A zoomed view keeps only the counts inside its range.
    #[test]
    fn a_zoomed_view_keeps_its_range() {
        let mut bins = vec![0.0f32; BINS];
        bins[BINS / 4] = 10.0;
        bins[3 * BINS / 4] = 20.0;
        let cols = columns(&bins, None, (0.0, 0.5), 100);
        assert!((cols.iter().sum::<f32>() - 10.0).abs() < 1e-3);
        assert!(cols[50] > 0.0 || cols[49] > 0.0);
    }
}
