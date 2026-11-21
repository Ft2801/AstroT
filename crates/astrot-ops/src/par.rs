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
// This file is original AstroT code (Copyright (C) 2026 Fabio Tempera); it
// reproduces no third-party source, only the behaviour the applications it
// replaces expose.
// -----------------------------------------------------------------------------

//! The per-pixel loops of the operations, run on every core. Each pixel is computed from its own
//! samples only, so the result does not depend on the split: it is the same, bit for bit, as the
//! loop over the pixels one after the other (the engines run these loops under OpenMP).

use rayon::prelude::*;

/// Samples per block handed to a core.
pub const BLOCK: usize = 1 << 14;

/// `f` over every sample of a plane.
pub fn map_plane(plane: &mut [f32], f: impl Fn(f32) -> f32 + Sync + Send) {
    crate::parx::chunks_mut(&mut plane[..], BLOCK, |block| {
        crate::parx::each_mut(&mut (block)[..], |v| {
            *v = f(*v);
        });
    });
}

/// `f` over every pixel of three planes: the pixel goes in as `[r, g, b]` and comes out the same
/// way. The index of the pixel is given too, for the operations that read a mask or a map.
pub fn map_rgb(r: &mut [f32], g: &mut [f32], b: &mut [f32], f: impl Fn(usize, [f32; 3]) -> [f32; 3] + Sync + Send) {
    r.par_chunks_mut(BLOCK).zip(g.par_chunks_mut(BLOCK)).zip(b.par_chunks_mut(BLOCK)).enumerate().for_each(|(k, ((r, g), b))| {
        crate::parx::simd(|| {
            let base = k * BLOCK;
            for i in 0..r.len() {
                let out = f(base + i, [r[i], g[i], b[i]]);
                r[i] = out[0];
                g[i] = out[1];
                b[i] = out[2];
            }
        })
    });
}

/// `f` over every row of a plane `width` samples wide: the row index and the row.
pub fn rows_mut(plane: &mut [f32], width: usize, f: impl Fn(usize, &mut [f32]) + Sync + Send) {
    if width == 0 {
        return;
    }
    plane.par_chunks_mut(width).enumerate().for_each(|(y, row)| f(y, row));
}

/// `f` for every index `0..n`, collected in order.
pub fn collect<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync + Send) -> Vec<T> {
    (0..n).into_par_iter().map(f).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parallel_loop_gives_the_sequential_result() {
        let n = 3 * BLOCK + 17;
        let mut r: Vec<f32> = (0..n).map(|i| i as f32 / n as f32).collect();
        let mut g = r.clone();
        let mut b = r.clone();
        let want: Vec<[f32; 3]> = (0..n).map(|i| [r[i].sqrt(), g[i] * 0.5 + i as f32, b[i].powf(1.7)]).collect();
        map_rgb(&mut r, &mut g, &mut b, |i, p| [p[0].sqrt(), p[1] * 0.5 + i as f32, p[2].powf(1.7)]);
        for i in 0..n {
            assert_eq!([r[i], g[i], b[i]], want[i]);
        }
    }
}
