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
//
// The placement follows the affine transform of Qt, a cross-platform application
// and UI toolkit, Copyright (C) 2016 The Qt Company Ltd., licensed under
// LGPL-3.0, as the reference composes it (`QTransform::translate`, `rotate`,
// `scale` and `mapRect`).
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    TopLeft,
    TopCenter,
    TopRight,
    MiddleLeft,
    Center,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl Anchor {
    /// The names of the presets of the dialog.
    pub const NAMES: [&'static str; 9] =
        ["top_left", "top_center", "top_right", "middle_left", "center", "middle_right", "bottom_left", "bottom_center", "bottom_right"];

    /// The anchor a preset name names, ignoring case, spaces and hyphens.
    pub fn parse(name: &str) -> Option<Self> {
        let key: String = name.trim().to_ascii_lowercase().chars().map(|c| if c == '-' || c == ' ' { '_' } else { c }).collect();
        Self::NAMES.iter().position(|n| *n == key).map(|i| {
            [
                Self::TopLeft,
                Self::TopCenter,
                Self::TopRight,
                Self::MiddleLeft,
                Self::Center,
                Self::MiddleRight,
                Self::BottomLeft,
                Self::BottomCenter,
                Self::BottomRight,
            ][i]
        })
    }

    /// The name of the anchor, as the preset files of the reference spell it.
    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    /// `_anchor_point`: the top left corner the visual box of the insert takes.
    pub fn point(self, base_w: f64, base_h: f64, ins_w: f64, ins_h: f64, margin_x: f64, margin_y: f64) -> (f64, f64) {
        let x = match self {
            Self::TopLeft | Self::MiddleLeft | Self::BottomLeft => margin_x,
            Self::TopCenter | Self::Center | Self::BottomCenter => (base_w - ins_w) / 2.0,
            Self::TopRight | Self::MiddleRight | Self::BottomRight => base_w - ins_w - margin_x,
        };
        let y = match self {
            Self::TopLeft | Self::TopCenter | Self::TopRight => margin_y,
            Self::MiddleLeft | Self::Center | Self::MiddleRight => (base_h - ins_h) / 2.0,
            Self::BottomLeft | Self::BottomCenter | Self::BottomRight => base_h - ins_h - margin_y,
        };
        (x, y)
    }
}

/// The affine map of a placement, `(u, v) -> (a u + b v + e, c u + d v + f)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Affine {
    /// The identity.
    pub const IDENTITY: Affine = Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };

    /// Where the map sends a point.
    pub fn apply(&self, u: f64, v: f64) -> (f64, f64) {
        (self.a * u + self.b * v + self.e, self.c * u + self.d * v + self.f)
    }

    /// The inverse map, when the map is not degenerate.
    pub fn invert(&self) -> Option<Affine> {
        let det = self.a * self.d - self.b * self.c;
        if !det.is_finite() || det.abs() < 1e-12 {
            return None;
        }
        Some(Affine {
            a: self.d / det,
            b: -self.b / det,
            c: -self.c / det,
            d: self.a / det,
            e: (self.b * self.f - self.d * self.e) / det,
            f: (self.c * self.e - self.a * self.f) / det,
        })
    }

    /// The bounding box of the four mapped corners of a rectangle, `QTransform::mapRect`.
    pub fn map_rect(&self, width: f64, height: f64) -> Bounds {
        let corners = [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)];
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for (u, v) in corners {
            let (x, y) = self.apply(u, v);
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        Bounds { left: min_x, top: min_y, width: max_x - min_x, height: max_y - min_y }
    }
}

/// An axis aligned box in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// The preset of the dialog: anchor, margin, scale, rotation and opacity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SignaturePlacement {
    /// Which of the nine anchor points the visual box of the insert takes.
    pub anchor: Anchor,
    /// Distance of the box from the border, in pixels.
    pub margin: (f64, f64),
    /// Size of the insert, in per cent of its own pixels.
    pub scale: f64,
    /// Clockwise rotation of the insert, in degrees.
    pub rotation: f64,
    /// How much of the insert is mixed in, in per cent.
    pub opacity: f64,
}

impl Default for SignaturePlacement {
    fn default() -> Self {
        Self { anchor: Anchor::BottomRight, margin: (20.0, 20.0), scale: 100.0, rotation: 0.0, opacity: 100.0 }
    }
}

/// The transform ofa placement and the box its visual result occupies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub transform: Affine,
    pub bounds: Bounds,
}

/// The transform of the dialog: the insert is scaled, rotated about its own centre and then
/// shifted so that its visual bounding box lands on the anchor, at the margin from the border.
pub fn place(base_w: usize, base_h: usize, iw: usize, ih: usize, p: &SignaturePlacement) -> Option<Placement> {
    if base_w == 0 || base_h == 0 || iw == 0 || ih == 0 {
        return None;
    }
    if !(p.scale > 0.0 && p.scale.is_finite()) || !p.rotation.is_finite() {
        return None;
    }
    if !(0.0..=100.0).contains(&p.opacity) {
        return None;
    }
    let scale = p.scale / 100.0;
    let aw = ((iw as f64) * scale).round().max(1.0);
    let ah = ((ih as f64) * scale).round().max(1.0);
    let (sin, cos) = p.rotation.to_radians().sin_cos();
    // M = T(aw / 2, ah / 2) * R * S(scale) * T(-iw / 2, -ih / 2), with a clockwise rotation in
    // the screen coordinates of the frame (y grows downwards).
    let a = scale * cos;
    let b = -scale * sin;
    let c = scale * sin;
    let d = scale * cos;
    let half_iw = iw as f64 / 2.0;
    let half_ih = ih as f64 / 2.0;
    let e = aw / 2.0 - (a * half_iw + b * half_ih);
    let f = ah / 2.0 - (c * half_iw + d * half_ih);
    let centered = Affine { a, b, c, d, e, f };
    let rect = centered.map_rect(iw as f64, ih as f64);
    let (ax, ay) = p.anchor.point(base_w as f64, base_h as f64, rect.width.round(), rect.height.round(), p.margin.0, p.margin.1);
    let shift = (ax - rect.left, ay - rect.top);
    let transform = Affine { a, b, c, d, e: e + shift.0, f: f + shift.1 };
    Some(Placement {
        transform,
        bounds: Bounds { left: rect.left + shift.0, top: rect.top + shift.1, width: rect.width, height: rect.height },
    })
}

/// What one signature blend covered.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompositeReport {
    /// Left and top of the bounding box of the insert, after clipping to the frame.
    pub left: usize,
    pub top: usize,
    /// Size of the clipped box.
    pub width: usize,
    pub height: usize,
    /// How many frame pixels the insert covered with a non zero alpha.
    pub covered: usize,
}

/// Blend the rgba insert `src` (`iw * ih * 4` samples, straight alpha) over the planar frame
/// `dst` (`channels * w * h` samples) through the transform of the placement.
///
/// The destination sample of a pixel is the source sample its centre maps back to, nearest
/// neighbour as the reference scene draws it; a frame of one channel takes the luminance of the
/// insert. Returns the box that was walked and how many pixels were covered.
#[allow(clippy::too_many_arguments)]
pub fn composite(
    dst: &mut [f32],
    w: usize,
    h: usize,
    channels: usize,
    src: &[f32],
    iw: usize,
    ih: usize,
    transform: &Affine,
    opacity: f64,
) -> CompositeReport {
    let empty = CompositeReport { left: 0, top: 0, width: 0, height: 0, covered: 0 };
    if w == 0 || h == 0 || channels == 0 || iw == 0 || ih == 0 || src.len() < iw * ih * 4 || dst.len() < w * h * channels {
        return empty;
    }
    let Some(inv) = transform.invert() else {
        return empty;
    };
    let boxed = transform.map_rect(iw as f64, ih as f64);
    let x0 = boxed.left.floor().max(0.0) as usize;
    let y0 = boxed.top.floor().max(0.0) as usize;
    let x1 = (boxed.left + boxed.width).ceil().clamp(0.0, w as f64) as usize;
    let y1 = (boxed.top + boxed.height).ceil().clamp(0.0, h as f64) as usize;
    if x1 <= x0 || y1 <= y0 {
        return empty;
    }
    let opacity = opacity as f32;
    let plane_len = w * h;
    let active_ch = channels.min(3);
    let mut covered = 0usize;
    if (y1 - y0) * (x1 - x0) < crate::parx::MIN_LEN {
        for y in y0..y1 {
            for x in x0..x1 {
                let (u, v) = inv.apply(x as f64 + 0.5, y as f64 + 0.5);
                if !(0.0..iw as f64).contains(&u) || !(0.0..ih as f64).contains(&v) {
                    continue;
                }
                let sx = u.floor() as usize;
                let sy = v.floor() as usize;
                let si = (sy * iw + sx) * 4;
                let alpha = src[si + 3] * opacity;
                if alpha <= 0.0 {
                    continue;
                }
                let rgb = [src[si], src[si + 1], src[si + 2]];
                let color = if channels == 1 { [0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]; 3] } else { rgb };
                let i = y * w + x;
                for (c, &col) in color.iter().enumerate().take(active_ch) {
                    let slot = c * plane_len + i;
                    dst[slot] = dst[slot] * (1.0 - alpha) + col * alpha;
                }
                covered += 1;
            }
        }
    } else {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let cov = AtomicUsize::new(0);
        let row_start = y0 * w;
        let row_end = y1 * w;
        if active_ch == 1 {
            crate::parx::chunks_mut_enum(&mut dst[row_start..row_end], w, |ry, row| {
                let y = y0 + ry;
                let mut local = 0usize;
                for x in x0..x1 {
                    let (u, v) = inv.apply(x as f64 + 0.5, y as f64 + 0.5);
                    if !(0.0..iw as f64).contains(&u) || !(0.0..ih as f64).contains(&v) {
                        continue;
                    }
                    let sx = u.floor() as usize;
                    let sy = v.floor() as usize;
                    let si = (sy * iw + sx) * 4;
                    let alpha = src[si + 3] * opacity;
                    if alpha <= 0.0 {
                        continue;
                    }
                    let lum = 0.2126 * src[si] + 0.7152 * src[si + 1] + 0.0722 * src[si + 2];
                    row[x] = row[x] * (1.0 - alpha) + lum * alpha;
                    local += 1;
                }
                cov.fetch_add(local, Ordering::Relaxed);
            });
        } else {
            let (p0, rest) = dst.split_at_mut(plane_len);
            let (p1, rest) = rest.split_at_mut(plane_len);
            let p0s = &mut p0[row_start..row_end];
            let p1s = &mut p1[row_start..row_end];
            if active_ch == 2 {
                use rayon::prelude::*;
                p0s.par_chunks_exact_mut(w).zip(p1s.par_chunks_exact_mut(w)).enumerate().for_each(|(ry, (r0, r1))| {
                    let y = y0 + ry;
                    let mut local = 0usize;
                    for x in x0..x1 {
                        let (u, v) = inv.apply(x as f64 + 0.5, y as f64 + 0.5);
                        if !(0.0..iw as f64).contains(&u) || !(0.0..ih as f64).contains(&v) {
                            continue;
                        }
                        let sx = u.floor() as usize;
                        let sy = v.floor() as usize;
                        let si = (sy * iw + sx) * 4;
                        let alpha = src[si + 3] * opacity;
                        if alpha <= 0.0 {
                            continue;
                        }
                        r0[x] = r0[x] * (1.0 - alpha) + src[si] * alpha;
                        r1[x] = r1[x] * (1.0 - alpha) + src[si + 1] * alpha;
                        local += 1;
                    }
                    cov.fetch_add(local, Ordering::Relaxed);
                });
            } else {
                use rayon::prelude::*;
                let p2s = &mut rest[row_start..row_end];
                p0s.par_chunks_exact_mut(w).zip(p1s.par_chunks_exact_mut(w)).zip(p2s.par_chunks_exact_mut(w)).enumerate().for_each(
                    |(ry, ((r0, r1), r2))| {
                        let y = y0 + ry;
                        let mut local = 0usize;
                        for x in x0..x1 {
                            let (u, v) = inv.apply(x as f64 + 0.5, y as f64 + 0.5);
                            if !(0.0..iw as f64).contains(&u) || !(0.0..ih as f64).contains(&v) {
                                continue;
                            }
                            let sx = u.floor() as usize;
                            let sy = v.floor() as usize;
                            let si = (sy * iw + sx) * 4;
                            let alpha = src[si + 3] * opacity;
                            if alpha <= 0.0 {
                                continue;
                            }
                            r0[x] = r0[x] * (1.0 - alpha) + src[si] * alpha;
                            r1[x] = r1[x] * (1.0 - alpha) + src[si + 1] * alpha;
                            r2[x] = r2[x] * (1.0 - alpha) + src[si + 2] * alpha;
                            local += 1;
                        }
                        cov.fetch_add(local, Ordering::Relaxed);
                    },
                );
            }
        }
        covered = cov.into_inner();
    }
    CompositeReport { left: x0, top: y0, width: x1 - x0, height: y1 - y0, covered }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn insert(w: usize, h: usize, rgba: [f32; 4]) -> Vec<f32> {
        rgba.iter().copied().cycle().take(w * h * 4).collect()
    }

    #[test]
    fn the_nine_anchors_sit_where_the_dialog_puts_them() {
        let p = SignaturePlacement { margin: (5.0, 5.0), ..Default::default() };
        let expect = [
            (Anchor::TopLeft, 5.0, 5.0),
            (Anchor::TopCenter, 40.0, 5.0),
            (Anchor::TopRight, 75.0, 5.0),
            (Anchor::MiddleLeft, 5.0, 35.0),
            (Anchor::Center, 40.0, 35.0),
            (Anchor::MiddleRight, 75.0, 35.0),
            (Anchor::BottomLeft, 5.0, 65.0),
            (Anchor::BottomCenter, 40.0, 65.0),
            (Anchor::BottomRight, 75.0, 65.0),
        ];
        for (anchor, x, y) in expect {
            let placed = place(100, 80, 20, 10, &SignaturePlacement { anchor, ..p }).expect("a placement");
            assert!((placed.bounds.left - x).abs() < 1e-9, "{} left {}", anchor.name(), placed.bounds.left);
            assert!((placed.bounds.top - y).abs() < 1e-9, "{} top {}", anchor.name(), placed.bounds.top);
        }
        assert_eq!(Anchor::parse(" Center "), Some(Anchor::Center));
        assert_eq!(Anchor::parse("middle-left"), Some(Anchor::MiddleLeft));
        assert_eq!(Anchor::parse("top"), None);
    }

    #[test]
    fn a_quarter_turn_moves_the_bottom_right_anchor() {
        let p = SignaturePlacement { anchor: Anchor::BottomRight, margin: (5.0, 5.0), rotation: 90.0, ..Default::default() };
        let placed = place(100, 80, 20, 10, &p).expect("a placement");
        assert!((placed.bounds.width - 10.0).abs() < 1e-9);
        assert!((placed.bounds.height - 20.0).abs() < 1e-9);
        assert!((placed.bounds.left - 85.0).abs() < 1e-9, "{}", placed.bounds.left);
        assert!((placed.bounds.top - 55.0).abs() < 1e-9, "{}", placed.bounds.top);
    }

    #[test]
    fn the_transform_maps_the_insert_onto_its_box() {
        let p = SignaturePlacement { anchor: Anchor::BottomRight, margin: (5.0, 5.0), ..Default::default() };
        let placed = place(100, 80, 20, 10, &p).expect("a placement");
        let (x0, y0) = placed.transform.apply(0.0, 0.0);
        let (x1, y1) = placed.transform.apply(20.0, 10.0);
        assert!((x0 - 75.0).abs() < 1e-9 && (y0 - 65.0).abs() < 1e-9);
        assert!((x1 - 95.0).abs() < 1e-9 && (y1 - 75.0).abs() < 1e-9);
        let inv = placed.transform.invert().expect("an invertible map");
        let (u, v) = inv.apply(76.5, 66.5);
        assert!((u - 1.5).abs() < 1e-9 && (v - 1.5).abs() < 1e-9);
    }

    #[test]
    fn an_opaque_insert_replaces_the_pixels_it_covers() {
        let (w, h) = (40usize, 30usize);
        let mut dst = vec![0.2f32; w * h * 3];
        let src = insert(4, 2, [0.8, 0.1, 0.4, 1.0]);
        let placed = place(w, h, 4, 2, &SignaturePlacement::default()).expect("a placement");
        let report = composite(&mut dst, w, h, 3, &src, 4, 2, &placed.transform, 1.0);
        assert_eq!((report.left, report.top), (16, 8));
        assert_eq!(report.width * report.height, 8);
        assert_eq!(report.covered, 8);
        let i = 8 * w + 16;
        assert!((dst[i] - 0.8).abs() < 1e-6 && (dst[w * h + i] - 0.1).abs() < 1e-6 && (dst[2 * w * h + i] - 0.4).abs() < 1e-6);
        assert!((dst[0] - 0.2).abs() < 1e-9);
    }

    #[test]
    fn half_opacity_blends_with_the_image() {
        let (w, h) = (10usize, 10usize);
        let mut dst = vec![0.2f32; w * h];
        let src = insert(2, 2, [0.9, 0.9, 0.9, 1.0]);
        let placed = place(w, h, 2, 2, &SignaturePlacement { margin: (0.0, 0.0), ..Default::default() }).expect("a placement");
        let report = composite(&mut dst, w, h, 1, &src, 2, 2, &placed.transform, 0.5);
        assert_eq!(report.covered, 4);
        let v = dst[9 * w + 9];
        assert!((v - 0.55).abs() < 1e-5, "value {v}");
    }

    #[test]
    fn a_transparent_insert_changes_nothing() {
        let (w, h) = (16usize, 16usize);
        let mut dst = vec![0.3f32; w * h];
        let src = insert(4, 4, [1.0, 1.0, 1.0, 0.0]);
        let placed = place(w, h, 4, 4, &SignaturePlacement::default()).expect("a placement");
        let report = composite(&mut dst, w, h, 1, &src, 4, 4, &placed.transform, 1.0);
        assert_eq!(report.covered, 0);
        assert!(dst.iter().all(|v| (*v - 0.3).abs() < 1e-9));
    }

    #[test]
    fn a_double_scale_covers_four_times_the_pixels() {
        let (w, h) = (40usize, 30usize);
        let mut dst = vec![0.0f32; w * h];
        let src = insert(5, 5, [1.0, 1.0, 1.0, 1.0]);
        let p = SignaturePlacement { margin: (0.0, 0.0), scale: 200.0, ..Default::default() };
        let placed = place(w, h, 5, 5, &p).expect("a placement");
        let report = composite(&mut dst, w, h, 1, &src, 5, 5, &placed.transform, 1.0);
        assert_eq!(report.covered, 100);
        assert_eq!((report.left, report.top), (30, 20));
    }

    #[test]
    fn an_insert_larger_than_the_image_is_clipped() {
        let (w, h) = (8usize, 6usize);
        let mut dst = vec![0.0f32; w * h];
        let src = insert(20, 20, [1.0, 1.0, 1.0, 1.0]);
        let p = SignaturePlacement { margin: (0.0, 0.0), ..Default::default() };
        let placed = place(w, h, 20, 20, &p).expect("a placement");
        let report = composite(&mut dst, w, h, 1, &src, 20, 20, &placed.transform, 1.0);
        assert_eq!(report.covered, w * h);
        assert_eq!((report.left, report.top, report.width, report.height), (0, 0, 8, 6));
    }

    #[test]
    fn a_degenerate_placement_is_refused() {
        assert!(place(0, 10, 4, 4, &SignaturePlacement::default()).is_none());
        assert!(place(10, 10, 0, 4, &SignaturePlacement::default()).is_none());
        assert!(place(10, 10, 4, 4, &SignaturePlacement { scale: 0.0, ..Default::default() }).is_none());
        assert!(place(10, 10, 4, 4, &SignaturePlacement { opacity: 120.0, ..Default::default() }).is_none());
    }
}
