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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use astrot_core::{Card, CardValue};

/// The forward SIP distortion of a header, `dx = sum A[i][j] u^i v^j` and the same for `dy`.
#[derive(Debug, Clone, PartialEq)]
pub struct SipPolynomials {
    /// One row per power of `u`, each holding the coefficients of the powers of `v`.
    pub a: Vec<Vec<f64>>,
    pub b: Vec<Vec<f64>>,
    /// Reference pixel of the polynomials.
    pub crpix: (f64, f64),
    /// Order of the polynomial, the largest `i + j` of the cards.
    pub order: usize,
}

impl SipPolynomials {
    /// The SIP of a header, or `None` when the header has no `A_i_j` card, as the reference
    /// refuses to draw the pane in that case.
    pub fn from_cards(cards: &[Card]) -> Option<Self> {
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for c in cards {
            if let Some(rest) = c.key.strip_prefix("A_")
                && let Some((i, j)) = parse_pair(rest)
                && !pairs.contains(&(i, j))
            {
                pairs.push((i, j));
            }
        }
        if pairs.is_empty() {
            return None;
        }
        let order = pairs.iter().map(|(i, j)| i + j).max()?;
        let mut a = vec![vec![0.0f64; order + 1]; order + 1];
        let mut b = vec![vec![0.0f64; order + 1]; order + 1];
        for (i, j) in pairs {
            if let Some(v) = card_f64(cards, &format!("A_{i}_{j}")) {
                a[i][j] = v;
            }
            if let Some(v) = card_f64(cards, &format!("B_{i}_{j}")) {
                b[i][j] = v;
            }
        }
        let crpix = (card_f64(cards, "CRPIX1").unwrap_or(0.0), card_f64(cards, "CRPIX2").unwrap_or(0.0));
        Some(Self { a, b, crpix, order })
    }

    /// `eval_sip`: the displacement in pixels at `u = x - CRPIX1`, `v = y - CRPIX2`.
    pub fn eval(&self, u: f64, v: f64) -> (f64, f64) {
        let mut dx = 0.0;
        let mut dy = 0.0;
        for i in 0..=self.order {
            for j in 0..=(self.order - i) {
                if let (Some(a), Some(b)) = (self.a.get(i).and_then(|r| r.get(j)), self.b.get(i).and_then(|r| r.get(j))) {
                    if *a != 0.0 {
                        dx += a * u.powi(i as i32) * v.powi(j as i32);
                    }
                    if *b != 0.0 {
                        dy += b * u.powi(i as i32) * v.powi(j as i32);
                    }
                }
            }
        }
        (dx, dy)
    }

    /// The displacement of an image point, in pixels.
    pub fn at_point(&self, x: f64, y: f64) -> (f64, f64) {
        self.eval(x - self.crpix.0, y - self.crpix.1)
    }

    /// The largest displacement of the frame over a mesh of `n x n` sample points that span
    /// the whole width and height, as the grid of the pane samples it.
    pub fn displacement_grid(&self, w: usize, h: usize, n: usize) -> Vec<Displacement> {
        let n = n.max(1);
        let mut out = Vec::with_capacity(n * n);
        for j in 0..n {
            let y = if n == 1 { 0.0 } else { j as f64 * (h.saturating_sub(1)) as f64 / (n - 1) as f64 };
            for i in 0..n {
                let x = if n == 1 { 0.0 } else { i as f64 * (w.saturating_sub(1)) as f64 / (n - 1) as f64 };
                let (dx, dy) = self.at_point(x, y);
                out.push(Displacement { x, y, dx, dy, magnitude: (dx * dx + dy * dy).sqrt() });
            }
        }
        out
    }
}

/// The displacement of one point of the frame, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Displacement {
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub magnitude: f64,
}

/// One bar of a histogram: the left edge and the count.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bin {
    pub left: f64,
    pub right: f64,
    pub count: usize,
}

/// The histogram of the displacements of the stars, `bins` bars over the range of the samples,
/// as the histogram of the pane (`np.histogram` over the arc second residuals).
pub fn histogram(values: &[f64], bins: usize) -> Vec<Bin> {
    let bins = bins.max(1);
    if values.is_empty() {
        return Vec::new();
    }
    let mut lo = values[0];
    let mut hi = values[0];
    for v in values {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    if hi <= lo || !hi.is_finite() || !lo.is_finite() {
        hi = lo + 1.0;
    }
    let step = (hi - lo) / bins as f64;
    let mut out: Vec<Bin> =
        crate::parx::collect_range(bins, |i| Bin { left: lo + i as f64 * step, right: lo + (i + 1) as f64 * step, count: 0 });
    for v in values {
        let idx = (((v - lo) / step) as usize).min(bins - 1);
        if let Some(b) = out.get_mut(idx) {
            b.count += 1;
        }
    }
    out
}

fn parse_pair(rest: &str) -> Option<(usize, usize)> {
    let (i, j) = rest.split_once('_')?;
    let i: usize = i.parse().ok()?;
    let j: usize = j.parse().ok()?;
    Some((i, j))
}

fn card_f64(cards: &[Card], key: &str) -> Option<f64> {
    cards.iter().find(|c| c.key.eq_ignore_ascii_case(key)).and_then(|c| match &c.value {
        CardValue::Int(v) => Some(*v as f64),
        CardValue::Real(v) => Some(*v),
        CardValue::Str(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cards(pairs: &[(&str, f64)]) -> Vec<Card> {
        pairs.iter().map(|(k, v)| Card::new(*k, CardValue::Real(*v), "")).collect()
    }

    #[test]
    fn a_quadratic_sip_is_evaluated_as_the_reference_does() {
        let c = cards(&[
            ("CRPIX1", 100.0),
            ("CRPIX2", 80.0),
            ("A_0_0", 0.0),
            ("A_1_0", 0.0),
            ("A_2_0", 1e-5),
            ("A_0_1", 0.0),
            ("A_0_2", -2e-5),
            ("A_1_1", 0.0),
            ("B_0_1", 3e-5),
            ("B_1_1", 1e-5),
        ]);
        let sip = SipPolynomials::from_cards(&c).expect("a sip");
        assert_eq!(sip.order, 2);
        let (dx, dy) = sip.at_point(110.0, 90.0);
        assert!((dx - (1e-5 * 100.0 - 2e-5 * 100.0)).abs() < 1e-12, "dx {dx}");
        assert!((dy - (3e-5 * 10.0 + 1e-5 * 10.0 * 10.0)).abs() < 1e-12, "dy {dy}");
    }

    #[test]
    fn a_header_without_sip_has_no_polynomials() {
        let c = cards(&[("CRPIX1", 1.0), ("CRPIX2", 1.0)]);
        assert!(SipPolynomials::from_cards(&c).is_none());
    }

    #[test]
    fn the_order_follows_the_largest_exponents_of_the_cards() {
        let c = cards(&[("A_0_0", 0.0), ("A_3_1", 2e-8), ("B_3_1", -1e-8)]);
        let sip = SipPolynomials::from_cards(&c).expect("a sip");
        assert_eq!(sip.order, 4);
        let (dx, dy) = sip.eval(1.0, 1.0);
        assert!((dx - 2e-8).abs() < 1e-15 && (dy + 1e-8).abs() < 1e-15);
    }

    #[test]
    fn the_grid_spans_the_frame() {
        let c = cards(&[("CRPIX1", 0.0), ("CRPIX2", 0.0), ("A_2_0", 1e-6)]);
        let sip = SipPolynomials::from_cards(&c).expect("a sip");
        let grid = sip.displacement_grid(100, 50, 3);
        assert_eq!(grid.len(), 9);
        assert!((grid[0].x).abs() < 1e-12 && (grid[0].y).abs() < 1e-12);
        let last = grid[8];
        assert!((last.x - 99.0).abs() < 1e-9 && (last.y - 49.0).abs() < 1e-9);
        assert!((last.magnitude - 1e-6 * 99.0 * 99.0).abs() < 1e-9, "{}", last.magnitude);
        assert_eq!(sip.displacement_grid(10, 10, 1).len(), 1);
    }

    #[test]
    fn the_histogram_covers_every_sample() {
        let values = [0.1, 0.2, 0.2, 0.9, 0.5];
        let bins = histogram(&values, 4);
        assert_eq!(bins.len(), 4);
        assert_eq!(bins.iter().map(|b| b.count).sum::<usize>(), values.len());
        assert!((bins[0].left - 0.1).abs() < 1e-12);
        assert!((bins[3].right - 0.9).abs() < 1e-12);
        let flat = histogram(&[0.3, 0.3], 3);
        assert_eq!(flat.iter().map(|b| b.count).sum::<usize>(), 2);
        assert!(histogram(&[], 5).is_empty());
    }
}
