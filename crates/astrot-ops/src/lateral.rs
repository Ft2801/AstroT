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

//! Lateral colour: a lens draws red and blue at a slightly different scale from green, so the
//! stars far from the centre get a red edge on one side and a blue one on the other. The shift of
//! a channel is measured on the stars and described as a common shift plus a change of scale that
//! varies with the distance from the centre, which is how such a lens behaves.

/// The displacement of a channel from the reference one: `shift + p (scale + cubic |p|^2)`, with
/// `p` the position from the centre in units of the half diagonal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadialShift {
    pub center: (f64, f64),
    pub radius: f64,
    pub shift: (f64, f64),
    pub scale: f64,
    pub cubic: f64,
}

/// What a fit has found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadialFit {
    pub model: RadialShift,
    pub stars: usize,
    /// Root mean square of the shifts on the stars used, and of what the model leaves.
    pub before: f64,
    pub after: f64,
}

impl RadialShift {
    /// The displacement at a position of the reference channel.
    pub fn at(&self, x: f64, y: f64) -> (f64, f64) {
        let (px, py) = ((x - self.center.0) / self.radius, (y - self.center.1) / self.radius);
        let k = self.cubic.mul_add(px.mul_add(px, py * py), self.scale);
        (px.mul_add(k, self.shift.0), py.mul_add(k, self.shift.1))
    }
}

/// A star of the reference channel and the same one in the other channel.
pub type Pair = ((f64, f64), (f64, f64));

/// The pairs of the stars of two channels: the nearest one within `reach` pixels, when no other
/// star is nearly as near.
pub fn pairs(reference: &[(f64, f64)], other: &[(f64, f64)], reach: f64) -> Vec<Pair> {
    let cell = |v: f64| (v / reach).floor() as i64;
    let mut grid: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    for (i, s) in other.iter().enumerate() {
        grid.entry((cell(s.0), cell(s.1))).or_default().push(i);
    }
    let mut out = Vec::new();
    for r in reference {
        let (mut best, mut second) = ((f64::MAX, 0usize), f64::MAX);
        for dy in -1..=1 {
            for dx in -1..=1 {
                for &i in grid.get(&(cell(r.0) + dx, cell(r.1) + dy)).into_iter().flatten() {
                    let d = (other[i].0 - r.0).hypot(other[i].1 - r.1);
                    if d < best.0 {
                        second = best.0;
                        best = (d, i);
                    } else {
                        second = second.min(d);
                    }
                }
            }
        }
        if best.0 <= reach && second > (2.0 * best.0).max(3.0) {
            out.push((*r, other[best.1]));
        }
    }
    out
}

/// The least squares solution of four unknowns, `None` when the stars do not fix them.
fn solve4(mut a: [[f64; 5]; 4]) -> Option<[f64; 4]> {
    for i in 0..4 {
        let p = (i..4).max_by(|&x, &y| a[x][i].abs().total_cmp(&a[y][i].abs()))?;
        if a[p][i].abs() < 1e-9 {
            return None;
        }
        a.swap(i, p);
        let pivot = a[i];
        for (r, row) in a.iter_mut().enumerate() {
            if r != i {
                let k = row[i] / pivot[i];
                for (v, q) in row.iter_mut().zip(pivot) {
                    *v -= k * q;
                }
            }
        }
    }
    Some([a[0][4] / a[0][0], a[1][4] / a[1][1], a[2][4] / a[2][2], a[3][4] / a[3][3]])
}

/// The fewest stars a fit accepts.
pub const MIN_STARS: usize = 12;

/// The model of the shifts of the pairs (reference, other), without the pairs that disagree.
pub fn fit(pairs: &[Pair], width: usize, height: usize) -> Option<RadialFit> {
    let center = (width as f64 / 2.0, height as f64 / 2.0);
    let radius = center.0.hypot(center.1);
    let mut used: Vec<_> = pairs.to_vec();
    let mut model = RadialShift { center, radius, shift: (0.0, 0.0), scale: 0.0, cubic: 0.0 };
    for round in 0..8 {
        if used.len() < MIN_STARS {
            return None;
        }
        let mut m = [[0.0f64; 5]; 4];
        for (r, o) in &used {
            let (px, py) = ((r.0 - center.0) / radius, (r.1 - center.1) / radius);
            let q = px.mul_add(px, py * py);
            for (row, d) in [([1.0, 0.0, px, px * q], o.0 - r.0), ([0.0, 1.0, py, py * q], o.1 - r.1)] {
                for i in 0..4 {
                    for j in 0..4 {
                        m[i][j] += row[i] * row[j];
                    }
                    m[i][4] += row[i] * d;
                }
            }
        }
        let [tx, ty, scale, cubic] = solve4(m)?;
        model = RadialShift { center, radius, shift: (tx, ty), scale, cubic };
        let left = |(r, o): &Pair| {
            let d = model.at(r.0, r.1);
            (o.0 - r.0 - d.0).hypot(o.1 - r.1 - d.1)
        };
        let mut all: Vec<f64> = used.iter().map(left).collect();
        all.sort_by(f64::total_cmp);
        let limit = (3.0 * all[all.len() / 2]).max(0.02);
        let n = used.len();
        if round < 7 {
            used.retain(|p| left(p) <= limit);
        }
        if used.len() == n {
            break;
        }
    }
    let rms =
        |f: &dyn Fn(&Pair) -> (f64, f64)| (used.iter().map(f).map(|(x, y)| x.mul_add(x, y * y)).sum::<f64>() / used.len() as f64).sqrt();
    let before = rms(&|(r, o)| (o.0 - r.0, o.1 - r.1));
    let after = rms(&|(r, o)| {
        let d = model.at(r.0, r.1);
        (o.0 - r.0 - d.0, o.1 - r.1 - d.1)
    });
    Some(RadialFit { model, stars: used.len(), before, after })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_shift_of_a_lens_is_found_among_wrong_pairs() {
        let (w, h) = (1200, 800);
        let truth = RadialShift { center: (600.0, 400.0), radius: 600f64.hypot(400.0), shift: (0.4, -0.7), scale: 1.5, cubic: 0.9 };
        let reference: Vec<(f64, f64)> =
            (0..200u32).map(|i| (f64::from(i * 7919 % 1180) + 10.0, f64::from(i * 104_729 % 780) + 10.0)).collect();
        let mut other: Vec<(f64, f64)> = reference.iter().map(|r| (r.0 + truth.at(r.0, r.1).0, r.1 + truth.at(r.0, r.1).1)).collect();
        for s in other.iter_mut().step_by(9) {
            s.0 += 2.5;
        }
        let f = fit(&pairs(&reference, &other, 6.0), w, h).unwrap();
        for p in [(5.0, 5.0), (1195.0, 5.0), (600.0, 400.0), (300.0, 790.0)] {
            let (a, b) = (truth.at(p.0, p.1), f.model.at(p.0, p.1));
            assert!((a.0 - b.0).hypot(a.1 - b.1) < 0.02, "{a:?} {b:?}");
        }
        assert!(f.before > 1.0 && f.after < 0.02, "{f:?}");
        assert!(fit(&pairs(&reference[..5], &other[..5], 6.0), w, h).is_none());
    }
}
