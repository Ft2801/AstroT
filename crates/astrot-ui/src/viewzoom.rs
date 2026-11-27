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
// This file is an original work of AstroT: no code of another suite is
// incorporated in it.
// -----------------------------------------------------------------------------

//! The zoom of the image windows for the canvases inside the tools: fitted to the area until the
//! user zooms, a wheel notch zooms by 1.25 about the cursor (a trackpad by 0.8 % a pixel), the
//! view is dragged around.

use egui::{Pos2, Rect, Vec2};

/// Zoom and pan of one canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewZoom {
    /// Screen pixels per image pixel when not fitted.
    pub zoom: f32,
    /// Offset of the centre of the image from the centre of the area, in image pixels.
    pub pan: Vec2,
    /// The image follows the size of the area.
    pub fit: bool,
}

impl Default for ViewZoom {
    fn default() -> Self {
        Self { zoom: 1.0, pan: Vec2::ZERO, fit: true }
    }
}

/// The zoom factor of the wheel events of this frame, as the image windows read them.
pub fn wheel_factor(ui: &egui::Ui) -> f32 {
    ui.input(|i| {
        i.raw.events.iter().fold(1.0f32, |f, e| match e {
            egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, .. } if delta.y != 0.0 => {
                f * if delta.y > 0.0 { 1.0 + delta.y * 0.008 } else { 1.0 / (1.0 - delta.y * 0.008) }
            }
            egui::Event::MouseWheel { delta, .. } if delta.y != 0.0 => f * if delta.y > 0.0 { 1.25 } else { 1.0 / 1.25 },
            _ => f,
        })
    })
}

impl ViewZoom {
    /// The scale (screen pixels per image pixel) for an image of `size` in `area`.
    pub fn scale(&self, area: Rect, size: Vec2) -> f32 {
        if self.fit { (area.width() / size.x).min(area.height() / size.y).max(1e-4) } else { self.zoom }
    }

    /// The rectangle the image takes on the screen.
    pub fn image_rect(&self, area: Rect, size: Vec2) -> Rect {
        let s = self.scale(area, size);
        let centre = if self.fit { area.center() } else { area.center() - self.pan * s };
        Rect::from_center_size(centre, size * s)
    }

    /// Zoom by `factor` about the screen point `at`.
    pub fn zoom_about(&mut self, area: Rect, size: Vec2, at: Pos2, factor: f32) {
        let s = self.scale(area, size);
        let rect = self.image_rect(area, size);
        let img_pt = (at - rect.center()) / s;
        let nz = (s * factor).clamp(0.01, 120.0);
        let new_centre = at - img_pt * nz;
        self.fit = false;
        self.zoom = nz;
        self.pan = (area.center() - new_centre) / nz;
    }

    /// The buttons of the windows: a step in or out about the centre, fit, actual pixels.
    pub fn step(&mut self, area: Rect, size: Vec2, factor: f32) {
        self.zoom_about(area, size, area.center(), factor);
    }

    pub fn one_to_one(&mut self) {
        *self = Self { zoom: 1.0, pan: Vec2::ZERO, fit: false };
    }

    /// The wheel over the area zooms, a drag of `pan_drag` moves the view.
    pub fn interact(&mut self, ui: &egui::Ui, resp: &egui::Response, area: Rect, size: Vec2, pan_drag: bool) {
        if pan_drag {
            let d = resp.drag_delta();
            if d != Vec2::ZERO {
                let s = self.scale(area, size);
                if self.fit {
                    self.zoom = s;
                    self.fit = false;
                }
                self.pan -= d / s;
            }
        }
        if let Some(pos) = resp.hover_pos() {
            let f = wheel_factor(ui);
            if (f - 1.0).abs() > 1e-9 {
                self.zoom_about(area, size, pos, f);
            }
        }
    }
}

/// The triangles of a simple polygon (ear clipping), any winding, concave or not.
pub fn triangulate(pts: &[Pos2]) -> Vec<[usize; 3]> {
    let n = pts.len();
    let mut out = Vec::new();
    if n < 3 {
        return out;
    }
    let area: f32 = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    let ccw = area > 0.0;
    let cross = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let inside = |p: Pos2, a: Pos2, b: Pos2, c: Pos2| {
        let (d1, d2, d3) = (cross(a, b, p), cross(b, c, p), cross(c, a, p));
        !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
    };
    let mut idx: Vec<usize> = (0..n).collect();
    let mut guard = 0;
    while idx.len() > 3 && guard < 4 * n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for k in 0..m {
            let (ia, ib, ic) = (idx[(k + m - 1) % m], idx[k], idx[(k + 1) % m]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            let turn = cross(a, b, c);
            if (ccw && turn <= 0.0) || (!ccw && turn >= 0.0) {
                continue;
            }
            if idx.iter().any(|&j| j != ia && j != ib && j != ic && inside(pts[j], a, b, c)) {
                continue;
            }
            out.push([ia, ib, ic]);
            idx.remove(k);
            clipped = true;
            break;
        }
        if !clipped {
            // a degenerate rest (collinear or self touching): nothing more to fill
            break;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

/// The fill of a polygon of any shape, as `QPainterPath` fills a freehand outline.
pub fn fill_polygon(painter: &egui::Painter, pts: &[Pos2], color: egui::Color32) {
    let mut mesh = egui::Mesh::default();
    for p in pts {
        mesh.colored_vertex(*p, color);
    }
    for [a, b, c] in triangulate(pts) {
        mesh.add_triangle(a as u32, b as u32, c as u32);
    }
    if !mesh.indices.is_empty() {
        painter.add(egui::Shape::mesh(mesh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_concave_outline_is_cut_into_its_own_triangles() {
        // an L: area 3, six corners, four triangles
        let l = [(0.0, 0.0), (2.0, 0.0), (2.0, 1.0), (1.0, 1.0), (1.0, 2.0), (0.0, 2.0)].map(|(x, y)| Pos2::new(x, y));
        let t = triangulate(&l);
        assert_eq!(t.len(), 4);
        let area: f32 = t
            .iter()
            .map(|[a, b, c]| ((l[*b].x - l[*a].x) * (l[*c].y - l[*a].y) - (l[*b].y - l[*a].y) * (l[*c].x - l[*a].x)).abs() / 2.0)
            .sum();
        assert!((area - 3.0).abs() < 1e-5, "{area}");
        // collinear points fill nothing
        let line = [(0.0, 0.0), (1.0, 1.0), (2.0, 2.0)].map(|(x, y)| Pos2::new(x, y));
        assert!(triangulate(&line).iter().all(|[a, b, c]| {
            let (p, q, r) = (line[*a], line[*b], line[*c]);
            ((q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x)).abs() < 1e-6
        }));
    }

    #[test]
    fn the_view_fits_then_zooms_about_the_cursor() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 200.0));
        let size = Vec2::new(1000.0, 1000.0);
        let mut v = ViewZoom::default();
        assert_eq!(v.scale(area, size), 0.2, "fitted to the height");
        let at = Pos2::new(250.0, 100.0);
        let before = v.image_rect(area, size);
        let img_pt = (at - before.min) / v.scale(area, size);
        v.zoom_about(area, size, at, 1.25);
        let after = v.image_rect(area, size);
        let back = (at - after.min) / v.scale(area, size);
        assert!((img_pt - back).length() < 1e-3, "the point under the cursor stays put");
        assert!((v.scale(area, size) - 0.25).abs() < 1e-6);
    }
}
