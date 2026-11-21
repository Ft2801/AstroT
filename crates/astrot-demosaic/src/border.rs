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
// This file is derived from or incorporates code from librtprocess (hosted at
// https://github.com/CarVac/librtprocess), which is licensed under
// GPL-3.0-or-later.  Original copyright (C) the RawTherapee contributors.
// -----------------------------------------------------------------------------

//! librtprocess `bayerborder_demosaic`: the frame of `lborders` pixels around the image is
//! interpolated from the 3 x 3 neighbourhood average of each colour.
//!
//! The C++ checks only three of the four bounds in each loop (the fourth cannot be exceeded for
//! images wider and taller than the border); the reads go through the flat row-major buffer as
//! the C++ pointer arithmetic does, so even degenerate sizes behave the same without reading
//! outside the buffer.

use crate::{CfArray, Error, Rgb, fc, validate_bayer_cfa};

/// Fill the border of `out` (see the module documentation).
pub fn bayerborder_demosaic(width: usize, height: usize, lborders: usize, raw: &[f32], out: &mut Rgb, cfa: &CfArray) -> Result<(), Error> {
    if !validate_bayer_cfa(3, cfa) {
        return Err(Error::WrongCfa);
    }
    let (w, h, bord) = (width as isize, height as isize, lborders as isize);
    let flat = |i: isize, j: isize| -> f32 {
        let k = i * w + j;
        if k >= 0 { raw.get(k as usize).copied().unwrap_or(0.0) } else { 0.0 }
    };
    let cell = |i: isize, j: isize, low_side: bool, out: &mut Rgb| {
        let mut sum = [0.0f32; 6];
        for i1 in i - 1..i + 2 {
            for j1 in j - 1..j + 2 {
                let inside = i1 > -1 && i1 < h && if low_side { j1 > -1 } else { j1 < w };
                if inside {
                    let c = fc(cfa, i1, j1) as usize;
                    sum[c] += flat(i1, j1);
                    sum[c + 3] += 1.0;
                }
            }
        }
        if i < 0 || j < 0 || i >= h || j >= w {
            return;
        }
        let k = (i * w + j) as usize;
        let v = flat(i, j);
        match fc(cfa, i, j) {
            1 => {
                out.red[k] = sum[0] / sum[3];
                out.green[k] = v;
                out.blue[k] = sum[2] / sum[5];
            }
            c => {
                out.green[k] = sum[1] / sum[4];
                if c == 0 {
                    out.red[k] = v;
                    out.blue[k] = sum[2] / sum[5];
                } else {
                    out.red[k] = sum[0] / sum[3];
                    out.blue[k] = v;
                }
            }
        }
    };
    crate::parx::simd(|| {
        for i in 0..h {
            for j in 0..bord {
                cell(i, j, true, out);
            }
            for j in w - bord..w {
                cell(i, j, false, out);
            }
        }
    });
    for i in 0..bord {
        for j in bord..w - bord {
            cell(i, j, true, out);
        }
    }
    for i in h - bord..h {
        for j in bord..w - bord {
            cell(i, j, false, out);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_averages() {
        // 4 x 4 RGGB mosaic with distinct values; check the top-left red site and its green.
        let raw: Vec<f32> = (0..16).map(|v| v as f32 * 10.0).collect();
        let mut out = Rgb::new(4, 4);
        let cfa = [[0, 1], [1, 2]];
        assert!(bayerborder_demosaic(4, 4, 2, &raw, &mut out, &cfa).is_ok());
        // (0,0) is red: green = mean of (0,1) and (1,0) = (10 + 40) / 2, blue = (1,1) = 50.
        assert_eq!(out.red[0], 0.0);
        assert_eq!(out.green[0], 25.0);
        assert_eq!(out.blue[0], 50.0);
    }
}
