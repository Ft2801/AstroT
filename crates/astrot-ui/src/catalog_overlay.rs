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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The catalogue objects and the drawn shapes of the Annotation Tool, painted as TStar
//! `AnnotationOverlay` paints them: [`draw_screen`] is `drawWCSObjects` (the viewer) and
//! [`draw_export`] is `renderToPainter` (the image written with the annotations burnt in).

use egui::{Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};

use astrot_engine::CatalogObject;

/// The orientation of the solution as TStar's `WCSUtils` reads it from its top-down CD matrix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Look {
    /// `ImageViewer::pixelScale`: arcseconds per pixel.
    pub scale: f64,
    /// `WCSUtils::positionAngle`, degrees in (-180, 180].
    pub pa: f64,
    /// `WCSUtils::isParityFlipped`.
    pub flipped: bool,
}

impl Look {
    /// `flip`: the frame shows its FITS row 0 at the bottom (the viewer's `display_top_down` off),
    /// which is TStar's top-down buffer with the Y terms of the CD matrix negated.
    pub(crate) fn of(wcs: &astrot_core::wcs::Wcs, flip: bool) -> Self {
        let [c11, c12, c21, c22] = wcs.cd;
        // TStar's internal matrix: the Y terms negated when the rows run top-down
        let (i12, i22) = if flip { (-c12, -c22) } else { (c12, c22) };
        let mut pa = (-i12).atan2(-i22).to_degrees();
        while pa > 180.0 {
            pa -= 360.0;
        }
        while pa <= -180.0 {
            pa += 360.0;
        }
        let det = c11 * i22 - i12 * c21;
        Self { scale: c11.hypot(c21) * 3600.0, pa, flipped: det < 0.0 }
    }

    /// The rotation of an object's ellipse on the frame, in radians, as `painter.rotate` turns it.
    fn rotation(&self, angle_pa: f64) -> f64 {
        let total = angle_pa - self.pa;
        if self.flipped { total.to_radians() } else { (-total).to_radians() }
    }
}

/// The pixel of a projected position (FITS, one based, rows from the bottom) in the top-down,
/// zero based coordinates of the frame, the centre of the first pixel at 0.5.
pub(crate) fn frame_point(p: (f64, f64), height: usize, flip: bool) -> (f64, f64) {
    let x = p.0 - 0.5;
    let y = if flip { height as f64 - (p.1 - 0.5) } else { p.1 - 0.5 };
    (x, y)
}

/// The colour of a catalogue (`drawWCSObjects`).
fn colour(kind: &str) -> Color32 {
    match kind {
        "Messier" => Color32::from_rgb(255, 200, 50),
        "NGC" => Color32::from_rgb(80, 180, 255),
        "IC" => Color32::from_rgb(200, 120, 255),
        "Sh2" => Color32::from_rgb(255, 80, 80),
        "LdN" => Color32::from_rgb(160, 160, 160),
        "Star" => Color32::from_rgb(255, 255, 220),
        "Constellation" | "ConstellationName" => Color32::from_rgb(120, 160, 255),
        _ => Color32::from_rgb(0, 255, 255),
    }
}

/// `formatStarName`: a leading Bayer abbreviation as its Greek letter.
fn format_star_name(name: &str) -> String {
    const GREEK: [(&str, &str); 24] = [
        ("Alp", "\u{03B1}"),
        ("Bet", "\u{03B2}"),
        ("Gam", "\u{03B3}"),
        ("Del", "\u{03B4}"),
        ("Eps", "\u{03B5}"),
        ("Zet", "\u{03B6}"),
        ("Eta", "\u{03B7}"),
        ("The", "\u{03B8}"),
        ("Iot", "\u{03B9}"),
        ("Kap", "\u{03BA}"),
        ("Lam", "\u{03BB}"),
        ("Mu", "\u{03BC}"),
        ("Nu", "\u{03BD}"),
        ("Xi", "\u{03BE}"),
        ("Omi", "\u{03BF}"),
        ("Pi", "\u{03C0}"),
        ("Rho", "\u{03C1}"),
        ("Sig", "\u{03C3}"),
        ("Tau", "\u{03C4}"),
        ("Ups", "\u{03C5}"),
        ("Phi", "\u{03C6}"),
        ("Chi", "\u{03C7}"),
        ("Psi", "\u{03C8}"),
        ("Ome", "\u{03C9}"),
    ];
    for (lat, grk) in GREEK {
        if let Some(rest) = name.strip_prefix(lat) {
            // TStar replaces three characters, whatever the length of the abbreviation
            let skip = 3usize.saturating_sub(lat.len());
            return format!("{grk}{}", rest.chars().skip(skip).collect::<String>());
        }
    }
    name.to_string()
}

/// The label of an object: a star shows its common name, or its Bayer or Flamsteed designation.
fn label_of(obj: &CatalogObject) -> String {
    if obj.kind != "Star" {
        return obj.name.clone();
    }
    if !obj.alias.is_empty() {
        return obj.alias.split('/').next().unwrap_or("").to_string();
    }
    let pretty = format_star_name(&obj.name);
    let first = pretty.chars().next();
    let bayer = first.is_some_and(|c| ('\u{0370}'..='\u{03FF}').contains(&c));
    let flamsteed = first.is_some_and(|c| c.is_ascii_digit()) && pretty.contains(' ');
    if bayer || flamsteed { pretty } else { String::new() }
}

/// A point of the ellipse (radii `rx`, `ry`, turned by `rot`) at the screen angle `angle`.
fn ellipse_point(center: Pos2, rx: f64, ry: f64, angle: f64, rot: f64) -> Pos2 {
    let local = angle - rot;
    let (x, y) = (rx * local.cos(), ry * local.sin());
    center + Vec2::new((x * rot.cos() - y * rot.sin()) as f32, (x * rot.sin() + y * rot.cos()) as f32)
}

/// The outline of an ellipse, `QPainter::drawEllipse(QPointF(0,0), minor, major)` after
/// `translate(center)` and `rotate(rot)`: the minor radius along x, the major along y.
fn ellipse(center: Pos2, minor: f64, major: f64, rot: f64, stroke: Stroke) -> Shape {
    let n = ((minor.max(major) * 0.5).clamp(24.0, 360.0)) as usize;
    let points: Vec<Pos2> = (0..n)
        .map(|i| {
            let t = std::f64::consts::TAU * i as f64 / n as f64;
            let (x, y) = (minor * t.cos(), major * t.sin());
            center + Vec2::new((x * rot.cos() - y * rot.sin()) as f32, (x * rot.sin() + y * rot.cos()) as f32)
        })
        .collect();
    Shape::closed_line(points, stroke)
}

/// The four arms of a cross around `c`, from `gap` to `gap + len`.
fn crosshair(p: &Painter, c: Pos2, gap: f32, len: f32, stroke: Stroke) {
    for (a, b) in [
        (Vec2::new(0.0, -(gap + len)), Vec2::new(0.0, -gap)),
        (Vec2::new(0.0, gap), Vec2::new(0.0, gap + len)),
        (Vec2::new(-(gap + len), 0.0), Vec2::new(-gap, 0.0)),
        (Vec2::new(gap, 0.0), Vec2::new(gap + len, 0.0)),
    ] {
        p.line_segment([c + a, c + b], stroke);
    }
}

/// Text with its baseline at `origin`, as `QPainter::drawText(QPointF, text)` places it.
fn text_at_baseline(p: &Painter, origin: Pos2, text: &str, font: &FontId, color: Color32) -> Rect {
    let galley = p.layout_no_wrap(text.to_string(), font.clone(), color);
    let ascent = font.size * 0.8;
    let top_left = origin - Vec2::new(0.0, ascent);
    let rect = Rect::from_min_size(top_left, galley.size());
    p.galley(top_left, galley, color);
    rect
}

/// `AnnotationOverlay::drawWCSObjects`: the objects on the viewer. `to_screen` maps the top-down
/// frame coordinates of [`frame_point`] to the screen, `zoom` is the viewer's, `widget` the area
/// the labels must stay in.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_screen(
    p: &Painter,
    objects: &[CatalogObject],
    look: Look,
    width: usize,
    height: usize,
    flip: bool,
    zoom: f64,
    widget: Rect,
    to_screen: &dyn Fn(f64, f64) -> Pos2,
) {
    let font = FontId::proportional(13.0);
    let image_rect = Rect::from_two_pos(to_screen(0.0, 0.0), to_screen(width as f64, height as f64));
    let mut occupied: Vec<Rect> = Vec::new();
    for obj in objects {
        let (px, py) = frame_point(obj.position, height, flip);
        if !obj.is_line && (px < 0.0 || px >= width as f64 || py < 0.0 || py >= height as f64) {
            continue;
        }
        let pos = to_screen(px, py);
        if obj.is_line {
            let (ex, ey) = frame_point(obj.position_end, height, flip);
            let clipped = p.with_clip_rect(image_rect.intersect(p.clip_rect()));
            clipped.line_segment([pos, to_screen(ex, ey)], Stroke::new(2.0, Color32::from_rgba_unmultiplied(100, 150, 255, 180)));
            continue;
        }
        let color = colour(&obj.kind);
        let stroke = Stroke::new(1.0, color);
        let mut radius = 3.0f64;
        if obj.diameter > 0.0 && look.scale > 0.0 {
            radius = obj.diameter * 30.0 / look.scale * zoom;
            let marker = Rect::from_center_size(pos, Vec2::splat((radius * 2.0) as f32));
            if image_rect.contains(marker.center()) && !image_rect.contains_rect(marker) {
                radius *= 0.9;
            }
        }
        let is_name = obj.kind == "ConstellationName";
        if obj.kind == "Star" {
            radius = 3.0;
        }
        let label = label_of(obj);
        let use_shape = radius > 1.0 && obj.kind != "Star";
        let mut minor = radius;
        if use_shape && obj.minor_diameter > 0.0 && look.scale > 0.0 {
            minor = obj.minor_diameter * 30.0 / look.scale * zoom;
            let marker = Rect::from_center_size(pos, Vec2::splat((radius * 2.0) as f32));
            if image_rect.contains(marker.center()) && !image_rect.contains_rect(marker) {
                minor *= 0.9;
            }
        }
        let rot = look.rotation(obj.angle_pa);
        if !is_name && use_shape {
            if obj.minor_diameter > 0.0 {
                p.add(ellipse(pos, minor, radius, rot, stroke));
            } else {
                p.circle_stroke(pos, radius as f32, stroke);
            }
        } else if !is_name {
            let (gap, len) = if obj.kind == "Star" { (3.0, 7.0) } else { (5.0, 10.0) };
            crosshair(p, pos, gap, len, stroke);
        }
        if label.is_empty() {
            continue;
        }
        let galley = p.layout_no_wrap(label.clone(), font.clone(), color);
        let (lw, lh) = (galley.size().x, galley.size().y);
        if use_shape {
            let mut angle = -std::f64::consts::FRAC_PI_4;
            let rx = if obj.minor_diameter > 0.0 { minor } else { radius };
            let ry = radius;
            let mut edge = ellipse_point(pos, rx, ry, angle, rot);
            let mut text = ellipse_point(pos, rx * 1.15, ry * 1.15, angle, rot);
            let (wl, wt, wr, wb) = (widget.left(), widget.top(), widget.right(), widget.bottom());
            if text.x < wl + 20.0 || text.x > wr - lw - 20.0 || text.y < wt + 20.0 || text.y > wb - 20.0 {
                angle += std::f64::consts::PI;
                edge = ellipse_point(pos, rx, ry, angle, rot);
                text = ellipse_point(pos, rx * 1.15, ry * 1.15, angle, rot);
            }
            p.line_segment([edge, text], stroke);
            let mut origin = text + Vec2::new(2.0, -2.0);
            origin.x = origin.x.max(wl + 5.0).min(wr - lw - 5.0);
            origin.y = origin.y.max(wt + 15.0).min(wb - 5.0);
            let r = text_at_baseline(p, origin, &label, &font, color);
            occupied.push(Rect::from_min_size(Pos2::new(origin.x, origin.y - 15.0), Vec2::new(lw, lh)));
            let _ = r;
        } else {
            let offset = 10.0;
            let candidates = [
                pos + Vec2::new(offset, lh / 2.0 - 2.0),
                pos + Vec2::new(-lw / 2.0, -offset),
                pos + Vec2::new(-offset - lw, lh / 2.0 - 2.0),
                pos + Vec2::new(-lw / 2.0, offset + lh),
            ];
            let rect_of = |o: Pos2| Rect::from_min_size(Pos2::new(o.x, o.y - lh + 2.0), Vec2::new(lw, lh));
            let inside = |r: Rect| {
                r.left() >= widget.left() + 5.0
                    && r.right() <= widget.right() - 5.0
                    && r.top() >= widget.top() + 5.0
                    && r.bottom() <= widget.bottom() - 5.0
            };
            let chosen = candidates.iter().copied().find(|o| {
                let r = rect_of(*o);
                inside(r) && !occupied.iter().any(|q| q.intersects(r))
            });
            let (origin, rect) = match chosen {
                Some(o) => (o, rect_of(o)),
                None => {
                    // nudge the first candidate inside the area
                    let mut o = candidates[0];
                    let r = rect_of(o);
                    if r.left() < widget.left() + 5.0 {
                        o.x += widget.left() + 5.0 - r.left();
                    }
                    if r.right() > widget.right() - 5.0 {
                        o.x -= r.right() - (widget.right() - 5.0);
                    }
                    if r.top() < widget.top() + 5.0 {
                        o.y += widget.top() + 5.0 - r.top();
                    }
                    if r.bottom() > widget.bottom() - 5.0 {
                        o.y -= r.bottom() - (widget.bottom() - 5.0);
                    }
                    (o, rect_of(o))
                }
            };
            text_at_baseline(p, origin, &label, &font, color);
            occupied.push(rect);
        }
    }
}

/// One shape the user drew (`AnnotationType`), in the top-down pixels of the frame.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Drawn {
    Circle { center: (f64, f64), radius: f64 },
    Rect { a: (f64, f64), b: (f64, f64) },
    Arrow { from: (f64, f64), to: (f64, f64) },
    Text { at: (f64, f64), text: String },
}

/// `renderToPainter`: the objects and the drawn shapes painted on the frame itself, every size
/// scaled by `scale_m` (the inverse of the zoom that fits the frame in the viewer), with `origin`
/// the pixel of the frame at the top-left of the painter.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_export(
    p: &Painter,
    origin: (f64, f64),
    objects: &[CatalogObject],
    drawn: &[(Drawn, Color32)],
    look: Look,
    width: usize,
    height: usize,
    flip: bool,
    scale_m: f64,
) {
    let at = |x: f64, y: f64| Pos2::new((x - origin.0) as f32, (y - origin.1) as f32);
    let sm = scale_m as f32;
    let font = FontId::proportional(13.0 * sm);
    let frame = Rect::from_min_size(at(0.0, 0.0), Vec2::new(width as f32, height as f32));
    let scale = if look.scale > 0.0 { look.scale } else { 1.0 };
    for obj in objects {
        let (tx, ty) = frame_point(obj.position, height, flip);
        if tx < -200.0 || tx > width as f64 + 200.0 || ty < -200.0 || ty > height as f64 + 200.0 {
            continue;
        }
        let pos = at(tx, ty);
        if obj.is_line {
            let (ex, ey) = frame_point(obj.position_end, height, flip);
            p.with_clip_rect(frame.intersect(p.clip_rect()))
                .line_segment([pos, at(ex, ey)], Stroke::new(2.0 * sm, Color32::from_rgba_unmultiplied(100, 150, 255, 180)));
            continue;
        }
        let color = colour(&obj.kind);
        let stroke = Stroke::new(sm, color);
        let mut radius = 3.0 * scale_m;
        if obj.diameter > 0.0 && obj.kind != "Star" {
            radius = obj.diameter * 30.0 / scale;
            let marker = Rect::from_center_size(pos, Vec2::splat((radius * 2.0) as f32));
            if frame.contains(marker.center()) && !frame.contains_rect(marker) {
                radius *= 0.9;
            }
        }
        let mut minor = radius;
        if obj.minor_diameter > 0.0 {
            minor = obj.minor_diameter * 30.0 / scale;
            let marker = Rect::from_center_size(pos, Vec2::splat((minor * 2.0) as f32));
            if frame.contains(marker.center()) && !frame.contains_rect(marker) {
                minor *= 0.9;
            }
        }
        let shaped = radius > 5.0 * scale_m;
        let rot = look.rotation(obj.angle_pa);
        if obj.kind != "ConstellationName" {
            if shaped {
                if obj.minor_diameter > 0.0 {
                    p.add(ellipse(pos, minor, radius, rot, stroke));
                } else {
                    p.circle_stroke(pos, radius as f32, stroke);
                }
            } else {
                let (gap, len) = if obj.kind == "Star" { (3.0 * sm, 6.0 * sm) } else { (5.0 * sm, 8.0 * sm) };
                crosshair(p, pos, gap, len, stroke);
            }
        }
        let label = label_of(obj);
        if label.is_empty() {
            continue;
        }
        if shaped {
            let mut angle = -std::f64::consts::FRAC_PI_4;
            let rx = if obj.minor_diameter > 0.0 { minor } else { radius };
            let mut edge = ellipse_point(pos, rx, radius, angle, rot);
            let mut tp = ellipse_point(pos, rx * 1.15, radius * 1.15, angle, rot);
            let (fx, fy) = (tp.x - frame.left(), tp.y - frame.top());
            if fx < 10.0 || fx > width as f32 - 50.0 || fy < 10.0 || fy > height as f32 - 10.0 {
                angle += std::f64::consts::PI;
                edge = ellipse_point(pos, rx, radius, angle, rot);
                tp = ellipse_point(pos, rx * 1.15, radius * 1.15, angle, rot);
            }
            if obj.kind != "ConstellationName" {
                p.line_segment([edge, tp], stroke);
            }
            text_at_baseline(p, tp + Vec2::new(2.0 * sm, -2.0 * sm), &label, &font, color);
        } else {
            let lh = p.layout_no_wrap(label.clone(), font.clone(), color).size().y;
            text_at_baseline(p, pos + Vec2::new(10.0 * sm, lh / 2.0 - 2.0 * sm), &label, &font, color);
        }
    }
    // the shapes the user drew, already in the pixels of the frame
    for (shape, color) in drawn {
        let stroke = Stroke::new((2.0 * sm).max(1.0), *color);
        match shape {
            Drawn::Circle { center, radius } => {
                p.circle_stroke(at(center.0, center.1), *radius as f32, stroke);
            }
            Drawn::Rect { a, b } => {
                p.rect_stroke(Rect::from_two_pos(at(a.0, a.1), at(b.0, b.1)), 0.0, stroke, egui::StrokeKind::Middle);
            }
            Drawn::Arrow { from, to } => {
                let (s, e) = (at(from.0, from.1), at(to.0, to.1));
                p.line_segment([s, e], stroke);
                let angle = (e.y - s.y).atan2(e.x - s.x);
                let size = 12.0 * sm;
                for d in [-std::f32::consts::FRAC_PI_6, std::f32::consts::FRAC_PI_6] {
                    p.line_segment([e, e - Vec2::new(size * (angle + d).cos(), size * (angle + d).sin())], stroke);
                }
            }
            Drawn::Text { at: t, text } => {
                // `setPointSizeF(12 * scaleM)`: 12 points at 96 dpi
                text_at_baseline(p, at(t.0, t.1), text, &FontId::proportional(16.0 * sm), *color);
            }
        }
    }
}

/// `AnnotationOverlay::drawWCSGridToImage`: the RA / Dec lines of the export, dashed in
/// (100, 150, 255, 170) at `max(1, 1.2 scaleM)`, a step chosen from the half diagonal of the
/// field, 73 points per line between the extremes of the corners, the label of a line at its
/// first point inside the frame (20 px in, 100 px from the right) in 8 points times `scaleM`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_grid_export(
    p: &Painter,
    origin: (f64, f64),
    wcs: &astrot_core::wcs::Wcs,
    width: usize,
    height: usize,
    flip: bool,
    scale_m: f64,
) {
    let (wf, hf) = (width as f64, height as f64);
    // the frame of the reference is top-down: its rows are the ones the viewer shows
    let to_mem = |x: f64, y: f64| if flip { [x, hf - y] } else { [x, y] };
    let from_mem = |q: [f64; 2]| if flip { (q[0], hf - q[1]) } else { (q[0], q[1]) };
    let world = |x: f64, y: f64| wcs.pixel_to_world(to_mem(x, y));
    // WCSUtils::getFieldOfView with pixelScale = mean of the two column norms of CD
    let cd = wcs.cd;
    let scale = ((cd[0] * cd[0] + cd[2] * cd[2]).sqrt() + (cd[1] * cd[1] + cd[3] * cd[3]).sqrt()) / 2.0 * 3600.0;
    let (fov_x, fov_y) = (wf * scale / 3600.0, hf * scale / 3600.0);
    let range = (fov_x * fov_x + fov_y * fov_y).sqrt() * 0.5;
    let step = if range > 16.0 {
        8.0
    } else if range > 8.0 {
        4.0
    } else if range > 4.0 {
        2.0
    } else if range > 2.0 {
        1.0
    } else if range > 1.0 {
        0.5
    } else if range > 0.5 {
        0.25
    } else if range > 0.3 {
        1.0 / 6.0
    } else {
        1.0 / 12.0
    };
    let corners = [world(0.0, 0.0), world(wf, 0.0), world(wf, hf), world(0.0, hf)];
    let Some(first) = corners[0] else { return };
    let (mut min_ra, mut max_ra, mut min_dec, mut max_dec) = (first[0], first[0], first[1], first[1]);
    for c in corners.iter().skip(1).flatten() {
        min_ra = min_ra.min(c[0]);
        max_ra = max_ra.max(c[0]);
        min_dec = min_dec.min(c[1]);
        max_dec = max_dec.max(c[1]);
    }
    if max_ra - min_ra > 180.0 {
        (min_ra, max_ra) = (0.0, 360.0);
    }
    let at = |x: f64, y: f64| Pos2::new((x - origin.0) as f32, (y - origin.1) as f32);
    let frame = Rect::from_min_size(at(0.0, 0.0), Vec2::new(wf as f32, hf as f32));
    let p = p.with_clip_rect(frame.intersect(p.clip_rect()));
    let width_px = (1.2 * scale_m).max(1.0) as f32;
    let pen = Stroke::new(width_px, Color32::from_rgba_unmultiplied(100, 150, 255, 170));
    let label_colour = Color32::from_rgba_unmultiplied(150, 200, 255, 215);
    // 8 points at 96 dpi
    let font = FontId::proportional((8.0 * scale_m * 4.0 / 3.0) as f32);
    let draw_path = |is_ra: bool, constant: f64, start: f64, end: f64| {
        let mut points: Vec<Pos2> = Vec::new();
        let mut label: Option<(f64, f64)> = None;
        for i in 0..=72 {
            let v = start + (end - start) * (f64::from(i) / 72.0);
            let (ra, dec) = if is_ra { (constant, v) } else { (v, constant) };
            let Some(q) = wcs.world_to_pixel(ra, dec) else { continue };
            let (x, y) = from_mem(q);
            points.push(at(x, y));
            // imageRect.adjusted(20, 20, -100, -20).contains(p)
            if label.is_none() && (20.0..=wf - 100.0).contains(&x) && (20.0..=hf - 20.0).contains(&y) {
                label = Some((x, y));
            }
        }
        if points.len() > 1 {
            // Qt::DashLine: dashes of 4 pen widths, gaps of 2
            p.extend(egui::Shape::dashed_line(&points, pen, 4.0 * width_px, 2.0 * width_px));
        }
        if let Some((x, y)) = label {
            let text = if is_ra { format!("{:.1}h", constant / 15.0) } else { format!("{constant:.1}\u{00B0}") };
            text_at_baseline(&p, at(x + 5.0 * scale_m, y + 5.0 * scale_m), &text, &font, label_colour);
        }
    };
    let mut ra = (min_ra / step).floor() * step;
    while ra <= max_ra {
        draw_path(true, (ra + 360.0) % 360.0, min_dec, max_dec);
        ra += step;
    }
    let mut dec = (min_dec / step).floor() * step;
    while dec <= max_dec {
        draw_path(false, dec, min_ra, max_ra);
        dec += step;
    }
}

/// Burn [`draw_export`] into an 8-bit RGBA frame, tile by tile so a large frame never needs a
/// second full-size float buffer.
#[allow(clippy::too_many_arguments)]
pub(crate) fn burn(
    base: &mut crate::snapshot::Rgba,
    objects: &[CatalogObject],
    drawn: &[(Drawn, Color32)],
    look: Look,
    flip: bool,
    scale_m: f64,
    compass: Option<(&astrot_core::wcs::Wcs, &str)>,
    grid: Option<&astrot_core::wcs::Wcs>,
) {
    const TILE: usize = 1024;
    let (w, h) = (base.width, base.height);
    for ty in (0..h).step_by(TILE) {
        for tx in (0..w).step_by(TILE) {
            let (tw, th) = (TILE.min(w - tx), TILE.min(h - ty));
            let mut host = crate::snapshot::Headless::new(tw as f32, th as f32, 1.0);
            host.frame_ui(|ui| {
                // renderToPainter: the grid first, then the objects, the compass, the shapes
                if let Some(wcs) = grid {
                    draw_grid_export(ui.painter(), (tx as f64, ty as f64), wcs, w, h, flip, scale_m);
                }
                draw_export(ui.painter(), (tx as f64, ty as f64), objects, drawn, look, w, h, flip, scale_m);
                // `drawCompassToImage`: the compass of the viewer on the frame at zoom 1, its pens
                // 3 scaleM wide
                if let Some((wcs, position)) = compass {
                    let frame = Rect::from_min_size(Pos2::new(-(tx as f32), -(ty as f32)), Vec2::new(w as f32, h as f32));
                    crate::mdi::paint_compass(ui.painter(), frame, 1.0, wcs, w, h, position, flip, (3.0 * scale_m) as f32);
                }
            });
            let overlay = host.render_with_clear(Color32::TRANSPARENT);
            crate::snapshot::composite_overlay(base, &overlay, tx as isize, ty as isize);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_orientation_follows_tstar_wcsutils() {
        // north up, east left (FITS CD1_1 < 0, CD2_2 > 0) shown with row 0 at the bottom
        let wcs = astrot_core::wcs::Wcs {
            crval: [0.0, 0.0],
            crpix: [1.0, 1.0],
            cd: [-0.0003, 0.0, 0.0, 0.0003],
            sip_a: Vec::new(),
            sip_b: Vec::new(),
            sip_ap: Vec::new(),
            sip_bp: Vec::new(),
        };
        let look = Look::of(&wcs, true);
        assert!((look.scale - 1.08).abs() < 1e-9);
        assert!((look.pa - 0.0).abs() < 1e-9 || (look.pa - 180.0).abs() < 1e-9, "{}", look.pa);
        assert!(!look.flipped);
    }

    #[test]
    fn stars_are_labelled_by_their_common_name_or_designation() {
        let star =
            |name: &str, alias: &str| CatalogObject { name: name.into(), alias: alias.into(), kind: "Star".into(), ..Default::default() };
        assert_eq!(label_of(&star("Alp Lyr", "Vega/HR 7001")), "Vega");
        assert_eq!(label_of(&star("Alp Lyr", "")), "\u{03B1} Lyr");
        assert_eq!(label_of(&star("3 Lyr", "")), "3 Lyr");
        assert_eq!(label_of(&star("HD 1234", "")), "");
        let galaxy = CatalogObject { name: "M31".into(), kind: "Messier".into(), ..Default::default() };
        assert_eq!(label_of(&galaxy), "M31");
    }

    #[test]
    fn the_frame_point_is_the_centre_of_the_fits_pixel() {
        assert_eq!(frame_point((1.0, 1.0), 100, true), (0.5, 99.5));
        assert_eq!(frame_point((1.0, 1.0), 100, false), (0.5, 0.5));
    }
}
