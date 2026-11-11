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

pub fn circle_mask(radius: usize, feather: f64) -> (Vec<f32>, usize) {
    let r = radius.max(1);
    let side = 2 * r + 1;
    let mut mask = vec![0.0f32; side * side];
    let rf = r as f64;
    let inner = if feather <= 0.0 { rf } else { (rf * (1.0 - feather.clamp(0.0, 1.0))).max(0.5) };
    crate::parx::chunks_mut_enum(&mut (mask)[..], side, |y, row_out| {
        if y >= side {
            return;
        }
        for x in 0..side {
            let dx = x as f64 - rf;
            let dy = y as f64 - rf;
            let d = (dx * dx + dy * dy).sqrt();
            let value = if d <= inner {
                1.0
            } else if feather > 0.0 && d <= rf {
                ((rf - d) / (rf - inner).max(1e-6)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            row_out[x] = value as f32;
        }
    });
    (mask, side)
}

/// One dab of the clone stamp on a single plane, in place. Returns the number of pixels
/// whose weight was above zero.
#[allow(clippy::too_many_arguments)]
pub fn blend_clone_dab(
    plane: &mut [f32],
    w: usize,
    h: usize,
    target: (i64, i64),
    source: (i64, i64),
    radius: usize,
    feather: f64,
    opacity: f64,
) -> usize {
    if w == 0 || h == 0 || plane.len() < w * h {
        return 0;
    }
    let r = radius.max(1) as i64;
    let (tx, ty) = target;
    let (sx, sy) = source;
    let x0 = tx - r;
    let y0 = ty - r;
    let x1 = tx + r + 1;
    let y1 = ty + r + 1;
    let mut cx0 = x0.max(0);
    let mut cy0 = y0.max(0);
    let mut cx1 = x1.min(w as i64);
    let mut cy1 = y1.min(h as i64);
    if cx0 >= cx1 || cy0 >= cy1 {
        return 0;
    }
    let mx0 = cx0 - x0;
    let my0 = cy0 - y0;
    let tw = cx1 - cx0;
    let th = cy1 - cy0;
    let mut sx0 = (sx - r) + mx0;
    let mut sy0 = (sy - r) + my0;
    let sx1 = sx0 + tw;
    let sy1 = sy0 + th;
    if sx0 < 0 {
        cx0 += -sx0;
        sx0 = 0;
    }
    if sy0 < 0 {
        cy0 += -sy0;
        sy0 = 0;
    }
    if sx1 > w as i64 {
        cx1 -= sx1 - w as i64;
    }
    if sy1 > h as i64 {
        cy1 -= sy1 - h as i64;
    }
    if cx0 >= cx1 || cy0 >= cy1 {
        return 0;
    }
    let (mask, side) = circle_mask(radius, feather);
    let mx0 = (cx0 - x0) as usize;
    let my0 = (cy0 - y0) as usize;
    let tw = (cx1 - cx0) as usize;
    let th = (cy1 - cy0) as usize;

    // Read the source before writing: a dab can overlap its own source region.
    let mut src = vec![0.0f32; tw * th];
    for j in 0..th {
        let row = ((sy0 as usize) + j) * w;
        src[j * tw..(j + 1) * tw].copy_from_slice(&plane[row + sx0 as usize..row + sx0 as usize + tw]);
    }

    let mut touched = 0;
    for j in 0..th {
        for i in 0..tw {
            let a = (mask[(my0 + j) * side + mx0 + i] * opacity as f32).max(0.0);
            if a <= 0.0 {
                continue;
            }
            let o = ((cy0 as usize) + j) * w + (cx0 as usize) + i;
            plane[o] = (1.0 - a) * plane[o] + a * src[j * tw + i];
            touched += 1;
        }
    }
    touched
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mask_is_a_disc_with_a_soft_rim() {
        let (mask, side) = circle_mask(4, 0.0);
        assert_eq!(side, 9);
        assert!((mask[4 * 9 + 4] - 1.0).abs() < 1e-6);
        // The four neighbours of the centre are inside, the corner is outside.
        assert!((mask[4 * 9 + 8] - 1.0).abs() < 1e-6);
        assert!(mask[0] < 1e-6);
        let (soft, _) = circle_mask(4, 1.0);
        let rim = soft[4 * 9 + 7];
        assert!(rim > 0.0 && rim < 1.0, "rim {rim}");
    }

    #[test]
    fn the_dab_copies_the_source_onto_the_target() {
        let (w, h) = (32, 32);
        let mut plane = vec![0.1f32; w * h];
        for y in 0..8 {
            for x in 0..8 {
                plane[(4 + y) * w + 4 + x] = 0.9;
            }
        }
        let touched = blend_clone_dab(&mut plane, w, h, (20, 20), (8, 8), 4, 0.0, 1.0);
        assert!(touched > 0);
        assert!((plane[20 * w + 20] - 0.9).abs() < 1e-6);
    }

    #[test]
    fn a_dab_at_the_border_keeps_the_source_inside() {
        let (w, h) = (16, 16);
        let mut plane = vec![0.0f32; w * h];
        for y in 0..16 {
            for x in 0..16 {
                plane[y * w + x] = 0.5;
            }
        }
        // Target at the corner, source also near the corner: the clipped region must stay
        // inside the frame and not panic.
        let touched = blend_clone_dab(&mut plane, w, h, (1, 1), (14, 14), 4, 0.5, 1.0);
        assert!(touched > 0);
        assert!(plane.iter().all(|v| (*v - 0.5).abs() < 1e-6));
    }

    #[test]
    fn the_opacity_scales_the_blend() {
        let (w, h) = (16, 16);
        let mut plane = vec![0.0f32; w * h];
        plane[0] = 1.0;
        blend_clone_dab(&mut plane, w, h, (8, 8), (0, 0), 3, 0.0, 0.5);
        assert!((plane[8 * w + 8] - 0.5).abs() < 1e-6, "{}", plane[8 * w + 8]);
    }
}
