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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

use std::collections::{HashMap, HashSet};

use egui::epaint::{ClippedPrimitive, Primitive, TextureId};
use egui::{Color32, Pos2, Rect, Stroke, TextureFilter, Vec2};

use crate::app::AstroTApp;

struct Tex {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
    nearest: bool,
}

/// RGBA8 picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Rgba {
    /// Encode as PNG.
    pub fn to_png(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.width as u32, self.height as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().map_err(|e| e.to_string())?;
            w.write_image_data(&self.data).map_err(|e| e.to_string())?;
        }
        Ok(out)
    }

    pub fn pixel(&self, x: usize, y: usize) -> Option<[u8; 4]> {
        let i = (y * self.width + x) * 4;
        self.data.get(i..i + 4).and_then(|s| s.try_into().ok())
    }
}

/// One displayed annotation to include in a cropped image snapshot.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AnnotationMark {
    pub x: f32,
    pub y: f32,
    pub label: String,
    /// Circle radius in snapshot pixels; radii of five pixels or less use the engine's point crosshair.
    pub radius: Option<f32>,
    /// Optional second endpoint of a constellation/catalogue line, in snapshot pixels.
    pub end: Option<(f32, f32)>,
    /// Draw only the label (the engine constellation-name / no-accurate-size catalogues).
    pub label_only: bool,
}

pub(crate) fn annotation_radius_px(annotation: &astrot_engine::Annotation, wcs: Option<&astrot_core::wcs::Wcs>) -> Option<f32> {
    if annotation.kind.as_deref() == Some("star") {
        return Some(6.0);
    }
    let diameter = annotation.diameter_arcmin?;
    if diameter < 0.0 {
        return Some(diameter as f32);
    }
    let wcs = wcs?;
    let [x, y] = wcs.pixel_scale();
    let arcsec_per_pixel = (x + y) * 0.5;
    (arcsec_per_pixel.is_finite() && arcsec_per_pixel > 0.0).then_some((diameter * 30.0 / arcsec_per_pixel) as f32)
}

pub(crate) fn annotation_label_only(annotation: &astrot_engine::Annotation, radius: Option<f32>) -> bool {
    annotation.kind.as_deref() == Some("constellation-name") || radius.is_some_and(|r| r < 0.0)
}

/// A window-less egui host driving a [`AstroTApp`].
pub struct Headless {
    pub ctx: egui::Context,
    textures: HashMap<TextureId, Tex>,
    pub size: Vec2,
    pub pixels_per_point: f32,
    pub time: f64,
    events: Vec<egui::Event>,
    last_primitives: Vec<ClippedPrimitive>,
    last_ppp: f32,
    /// Every text the last frame painted (labels, buttons, menus, tooltips), in paint order.
    last_texts: Vec<String>,
    /// The smallest font of each of those texts, in points.
    last_sizes: Vec<f32>,
    /// Where each of those texts was painted, and the area it was clipped to.
    last_places: Vec<(Rect, Rect)>,
}

/// The places of the texts [`shape_texts`] collects, in the same order.
fn shape_places(shape: &egui::Shape, clip: Rect, out: &mut Vec<(Rect, Rect)>) {
    match shape {
        egui::Shape::Text(t) => out.push((t.visual_bounding_rect(), clip)),
        egui::Shape::Vec(v) => v.iter().for_each(|s| shape_places(s, clip, out)),
        _ => {}
    }
}

/// The texts of `shape` and of the shapes it groups.
fn shape_texts(shape: &egui::Shape, out: &mut Vec<String>, sizes: &mut Vec<f32>) {
    match shape {
        egui::Shape::Text(t) => {
            out.push(t.galley.text().to_string());
            sizes.push(t.galley.job.sections.iter().map(|s| s.format.font_id.size).fold(f32::MAX, f32::min));
        }
        egui::Shape::Vec(v) => {
            for s in v {
                shape_texts(s, out, sizes);
            }
        }
        _ => {}
    }
}

impl std::fmt::Debug for Headless {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Headless").field("size", &self.size).field("textures", &self.textures.len()).finish()
    }
}

fn to_f(c: Color32) -> [f32; 4] {
    [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, c.a() as f32 / 255.0]
}

impl Headless {
    /// A host of `width` x `height` logical points.
    pub fn new(width: f32, height: f32, pixels_per_point: f32) -> Self {
        Self {
            ctx: egui::Context::default(),
            textures: HashMap::new(),
            size: Vec2::new(width, height),
            pixels_per_point,
            time: 0.0,
            events: Vec::new(),
            last_primitives: Vec::new(),
            last_ppp: pixels_per_point,
            last_texts: Vec::new(),
            last_sizes: Vec::new(),
            last_places: Vec::new(),
        }
    }

    /// The texts the last frame painted.
    pub fn texts(&self) -> &[String] {
        &self.last_texts
    }

    /// The texts of the window `area`, from the first one of its `title` bar on, with their
    /// place and their clip area.
    pub fn texts_in(&self, area: Rect, title: Rect) -> Vec<(&str, Rect, Rect)> {
        let all = self.last_texts.iter().zip(&self.last_places);
        let from = self.last_places.iter().rposition(|(r, _)| title.contains(r.center())).unwrap_or(0);
        let from = (0..from).rev().take_while(|i| title.contains(self.last_places[*i].0.center())).last().unwrap_or(from);
        all.skip(from)
            .filter(|(t, (r, c))| !t.trim().is_empty() && c.intersect(area).intersects(*r))
            .map(|(t, (r, c))| (t.as_str(), *r, *c))
            .collect()
    }

    /// The texts of the last frame smaller than `points`, with their size.
    pub fn texts_under(&self, points: f32) -> Vec<(String, f32)> {
        let all = self.last_texts.iter().zip(&self.last_sizes);
        all.filter(|(t, s)| **s < points && !t.trim().is_empty()).map(|(t, s)| (t.clone(), *s)).collect()
    }

    /// Queue input events for the next frame.
    pub fn queue(&mut self, events: impl IntoIterator<Item = egui::Event>) {
        self.events.extend(events);
    }

    /// Run one AstroT UI frame (advances the clock by 1/30 s).
    pub fn frame(&mut self, app: &mut AstroTApp) {
        // Headless renders must not be covered by the startup splash (the reference splash is a
        // window-only chrome; snapshots and tests need the chrome immediately).
        if app.splash.is_some() {
            app.splash = None;
        }
        app.splash_enabled = false;
        // Nothing a headless frame does may open the file manager, a browser or an installer.
        app.system_open_enabled = false;
        self.frame_ui(|ui| app.ui(ui));
    }

    /// Run one custom egui frame, used for small transparent raster overlays as well as the UI.
    pub(crate) fn frame_ui(&mut self, add_contents: impl FnMut(&mut egui::Ui)) {
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            max_texture_side: Some(8192),
            events: std::mem::take(&mut self.events),
            ..Default::default()
        };
        raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(self.pixels_per_point);
        let mut out = self.ctx.run_ui(raw, add_contents);
        self.time += 1.0 / 30.0;
        for (id, deltas) in std::mem::take(&mut out.textures_delta.set) {
            for delta in deltas {
                self.apply_delta(id, &delta);
            }
        }
        self.last_ppp = out.pixels_per_point;
        self.last_texts.clear();
        self.last_sizes.clear();
        self.last_places.clear();
        for clipped in &out.shapes {
            shape_texts(&clipped.shape, &mut self.last_texts, &mut self.last_sizes);
            shape_places(&clipped.shape, clipped.clip_rect, &mut self.last_places);
        }
        self.last_primitives = self.ctx.tessellate(std::mem::take(&mut out.shapes), out.pixels_per_point);
        for id in std::mem::take(&mut out.textures_delta.free) {
            self.textures.remove(&id);
        }
    }

    fn apply_delta(&mut self, id: TextureId, delta: &egui::epaint::ImageDelta) {
        let egui::ImageData::Color(img) = &delta.image;
        let [w, h] = img.size;
        let nearest = delta.options.magnification == TextureFilter::Nearest;
        let px: Vec<[f32; 4]> = crate::parx::map_collect(&img.pixels[..], |c| to_f(*c));
        match delta.pos {
            None => {
                self.textures.insert(id, Tex { w, h, px, nearest });
            }
            Some([x0, y0]) => {
                if let Some(t) = self.textures.get_mut(&id) {
                    for y in 0..h {
                        for x in 0..w {
                            let (dx, dy) = (x0 + x, y0 + y);
                            if dx < t.w && dy < t.h {
                                t.px[dy * t.w + dx] = px[y * w + x];
                            }
                        }
                    }
                }
            }
        }
    }

    /// Rasterise the last frame over AstroT's window colour.
    pub fn render(&self) -> Rgba {
        self.render_with_clear(crate::theme::PALETTE.window)
    }

    /// Rasterise the last frame over the requested clear colour (transparent for overlays).
    pub(crate) fn render_with_clear(&self, clear: Color32) -> Rgba {
        let ppp = self.last_ppp;
        let (w, h) = ((self.size.x * ppp).round() as usize, (self.size.y * ppp).round() as usize);
        let clear = to_f(clear);
        let mut fb = vec![clear; w * h];
        for prim in &self.last_primitives {
            let Primitive::Mesh(mesh) = &prim.primitive else { continue };
            let Some(tex) = self.textures.get(&mesh.texture_id) else { continue };
            let c = prim.clip_rect;
            let cx0 = ((c.min.x * ppp).round().max(0.0) as usize).min(w);
            let cy0 = ((c.min.y * ppp).round().max(0.0) as usize).min(h);
            let cx1 = ((c.max.x * ppp).round().max(0.0) as usize).min(w);
            let cy1 = ((c.max.y * ppp).round().max(0.0) as usize).min(h);
            if cx0 >= cx1 || cy0 >= cy1 {
                continue;
            }
            for tri in mesh.indices.as_chunks::<3>().0 {
                let (Some(a), Some(b), Some(cc)) =
                    (mesh.vertices.get(tri[0] as usize), mesh.vertices.get(tri[1] as usize), mesh.vertices.get(tri[2] as usize))
                else {
                    continue;
                };
                raster_triangle(&mut fb, w, (cx0, cy0, cx1, cy1), [a, b, cc], ppp, tex);
            }
        }
        let mut data = Vec::with_capacity(w * h * 4);
        for p in fb {
            data.extend_from_slice(&[q(p[0]), q(p[1]), q(p[2]), q(p[3])]);
        }
        Rgba { width: w, height: h, data }
    }

    /// Run `n` frames, then rasterise.
    pub fn snapshot(&mut self, app: &mut AstroTApp, frames: usize) -> Rgba {
        for _ in 0..frames.max(1) {
            self.frame(app);
        }
        self.render()
    }
}

/// Composite the catalogue symbols of the engine and their labels over a cropped, opaque snapshot.
/// Geometry is drawn directly into a bounded viewport; labels use egui's font rasterizer in a
/// small reusable tile, so large source images do not need a second full-frame float buffer.
pub(crate) fn draw_annotation_marks(base: &mut Rgba, marks: &[AnnotationMark]) {
    const TILE_W: usize = 512;
    const TILE_H: usize = 64;
    const LABEL_CENTER: Pos2 = Pos2::new(16.0, 32.0);
    let color = Color32::from_rgba_unmultiplied(128, 255, 77, 230);
    let mut label_tile = Headless::new(TILE_W as f32, TILE_H as f32, 1.0);

    for mark in marks {
        if !mark.x.is_finite() || !mark.y.is_finite() {
            continue;
        }
        let mut label_position = (mark.x + 5.0, mark.y - 5.0);
        if let Some((end_x, end_y)) = mark.end {
            draw_overlay_line(base, (mark.x, mark.y), (end_x, end_y), 1.0, color);
        } else if !mark.label_only {
            if let Some(radius) = mark.radius.filter(|r| r.is_finite() && *r > 5.0) {
                draw_overlay_circle(base, (mark.x, mark.y), radius, color);
                let angle = 315.0_f32.to_radians();
                let (cos, sin) = (angle.cos(), angle.sin());
                let line_start = (mark.x + radius * cos, mark.y + radius * sin);
                let line_end = (mark.x + radius * 1.3 * cos, mark.y + radius * 1.3 * sin);
                draw_overlay_line(base, line_start, line_end, 1.0, color);
                label_position = line_end;
            } else {
                for (a, b) in [
                    ((mark.x, mark.y - 15.0), (mark.x, mark.y - 5.0)),
                    ((mark.x, mark.y + 5.0), (mark.x, mark.y + 15.0)),
                    ((mark.x - 15.0, mark.y), (mark.x - 5.0, mark.y)),
                    ((mark.x + 5.0, mark.y), (mark.x + 15.0, mark.y)),
                ] {
                    draw_overlay_line(base, a, b, 1.0, color);
                }
            }
        }
        if mark.label.is_empty() {
            continue;
        }
        let left = label_position.0.round() as isize - LABEL_CENTER.x as isize;
        let top = label_position.1.round() as isize - LABEL_CENTER.y as isize;
        label_tile.frame_ui(|ui| {
            ui.painter().text(LABEL_CENTER, egui::Align2::LEFT_BOTTOM, &mark.label, egui::FontId::proportional(18.0), color);
        });
        let overlay = label_tile.render_with_clear(Color32::TRANSPARENT);
        composite_overlay(base, &overlay, left, top);
    }
}

/// Ellipse/star measurement marker positioned in Snapshot pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct StarMark {
    pub center: (f32, f32),
    pub radius_x: f32,
    pub radius_y: f32,
    pub angle_deg: f32,
    pub saturated: bool,
}

/// Tilt measurement payload used by both the image-window painter and Snapshot rasterizer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TiltMetrics {
    pub quadrants: [f32; 4],
    pub centre_fwhm: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TiltGeometry {
    pub points: [(f32, f32); 4],
    pub centre: (f32, f32),
    pub labels: [f32; 5],
}

/// Vertices for a fitted PSF ellipse; its major measurement axis follows `angle_deg`.
pub(crate) fn star_ellipse_vertices(mark: StarMark) -> Option<Vec<(f32, f32)>> {
    if ![mark.center.0, mark.center.1, mark.radius_x, mark.radius_y, mark.angle_deg].iter().all(|v| v.is_finite())
        || mark.radius_x <= 0.0
        || mark.radius_y <= 0.0
    {
        return None;
    }
    let angle = mark.angle_deg.to_radians();
    let (sin_angle, cos_angle) = angle.sin_cos();
    let segments = 64;
    Some(
        (0..=segments)
            .map(|index| {
                let theta = std::f32::consts::TAU * index as f32 / segments as f32;
                let (sin_theta, cos_theta) = theta.sin_cos();
                (
                    mark.center.0 + mark.radius_x * cos_theta * cos_angle - mark.radius_y * sin_theta * sin_angle,
                    mark.center.1 + mark.radius_x * cos_theta * sin_angle + mark.radius_y * sin_theta * cos_angle,
                )
            })
            .collect(),
    )
}

/// Draw `findstar` fitted ellipses. Saturated stars use the engine's thicker violet outline.
pub(crate) fn draw_star_marks(base: &mut Rgba, marks: &[StarMark]) {
    for mark in marks {
        let Some(points) = star_ellipse_vertices(*mark) else { continue };
        let (width, color) = if mark.saturated {
            (3.0, Color32::from_rgba_unmultiplied(191, 56, 255, 230))
        } else {
            (1.5, Color32::from_rgba_unmultiplied(255, 102, 0, 230))
        };
        for segment in points.windows(2) {
            draw_overlay_line(base, segment[0], segment[1], width, color);
        }
    }
}

/// Geometry of the engine's `draw_sensor_tilt` diamond and its five FWHM labels.
pub(crate) fn tilt_overlay_geometry(width: usize, height: usize, metrics: TiltMetrics) -> Option<TiltGeometry> {
    if width == 0 || height == 0 || !metrics.centre_fwhm.is_finite() || metrics.centre_fwhm <= 0.0 {
        return None;
    }
    if !metrics.quadrants.iter().all(|value| value.is_finite() && *value > 0.0) {
        return None;
    }
    let average = metrics.quadrants.iter().sum::<f32>() * 0.25;
    if !average.is_finite() || average <= 0.0 {
        return None;
    }
    let width = width as f32;
    let height = height as f32;
    let centre = (width * 0.5, height * 0.5);
    let diagonal = (width * width + height * height).sqrt() * 0.25;
    let angles = [315.0_f32, 45.0, 225.0, 135.0];
    let points = std::array::from_fn(|index| {
        let radius = diagonal * metrics.quadrants[index] / average;
        let angle = angles[index].to_radians();
        (centre.0 + radius * angle.sin(), centre.1 - radius * angle.cos())
    });
    Some(TiltGeometry {
        points,
        centre,
        labels: [metrics.quadrants[0], metrics.quadrants[1], metrics.quadrants[2], metrics.quadrants[3], metrics.centre_fwhm],
    })
}

/// Draw the sensor-tilt diagnostics in cropped Snapshot coordinates.
pub(crate) fn draw_tilt_overlay(
    base: &mut Rgba,
    image_width: usize,
    image_height: usize,
    crop: (f32, f32, f32, f32),
    metrics: TiltMetrics,
) {
    let (x0, y0, x1, y1) = crop;
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let Some(geometry) = tilt_overlay_geometry(image_width, image_height, metrics) else { return };
    let scale_x = base.width as f32 / (x1 - x0);
    let scale_y = base.height as f32 / (y1 - y0);
    let point = |(x, y): (f32, f32)| ((x - x0) * scale_x, (y - y0) * scale_y);
    let points = geometry.points.map(point);
    let centre = point(geometry.centre);
    let color = Color32::from_rgb(255, 204, 179);
    for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 1), (3, 0), (0, 2)] {
        draw_overlay_line(base, points[a], points[b], 2.0, color);
    }
    let positions = [
        (points[0].0, points[0].1 - 20.0, egui::Align2::CENTER_BOTTOM),
        (points[1].0, points[1].1 - 20.0, egui::Align2::CENTER_BOTTOM),
        (points[2].0, points[2].1 + 20.0, egui::Align2::CENTER_TOP),
        (points[3].0, points[3].1 + 20.0, egui::Align2::CENTER_TOP),
        (centre.0, centre.1 + 20.0, egui::Align2::CENTER_TOP),
    ];
    let mut tile = Headless::new(160.0, 48.0, 1.0);
    const LABEL_CENTER: Pos2 = Pos2::new(80.0, 24.0);
    for (value, (x, y, alignment)) in geometry.labels.into_iter().zip(positions) {
        tile.frame_ui(|ui| {
            ui.painter().text(LABEL_CENTER, alignment, format!("{value:.2}"), egui::FontId::proportional(20.0), color);
        });
        let overlay = tile.render_with_clear(Color32::TRANSPARENT);
        composite_overlay(base, &overlay, (x - 80.0).round() as isize, (y - 24.0).round() as isize);
    }
}

/// Lay a premultiplied overlay over an opaque frame, its top-left corner at (`left`, `top`).
pub(crate) fn composite_overlay(base: &mut Rgba, overlay: &Rgba, left: isize, top: isize) {
    for sy in 0..overlay.height {
        let dy = top + sy as isize;
        if !(0..base.height as isize).contains(&dy) {
            continue;
        }
        for sx in 0..overlay.width {
            let dx = left + sx as isize;
            if !(0..base.width as isize).contains(&dx) {
                continue;
            }
            let src_i = (sy * overlay.width + sx) * 4;
            let alpha = f32::from(overlay.data[src_i + 3]) / 255.0;
            if alpha == 0.0 {
                continue;
            }
            let dst_i = (dy as usize * base.width + dx as usize) * 4;
            for c in 0..3 {
                base.data[dst_i + c] =
                    (f32::from(overlay.data[src_i + c]) + f32::from(base.data[dst_i + c]) * (1.0 - alpha)).round().clamp(0.0, 255.0) as u8;
            }
            base.data[dst_i + 3] = 255;
        }
    }
}

fn blend_annotation_pixel(base: &mut Rgba, x: usize, y: usize, color: Color32, coverage: f32) {
    let alpha = f32::from(color.a()) / 255.0 * coverage.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let i = (y * base.width + x) * 4;
    for (channel, source) in [color.r(), color.g(), color.b()].into_iter().enumerate() {
        base.data[i + channel] =
            (f32::from(source) * alpha + f32::from(base.data[i + channel]) * (1.0 - alpha)).round().clamp(0.0, 255.0) as u8;
    }
    base.data[i + 3] = 255;
}

/// Clip a line to the raster before walking its major axis. Liang-Barsky keeps even very long
/// catalogue lines bounded to the visible raster.
fn clip_overlay_line(base: &Rgba, a: (f32, f32), b: (f32, f32)) -> Option<((f32, f32), (f32, f32))> {
    if base.width == 0 || base.height == 0 || ![a.0, a.1, b.0, b.1].iter().all(|v| v.is_finite()) {
        return None;
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (xmin, ymin, xmax, ymax) = (-1.0_f32, -1.0_f32, base.width as f32, base.height as f32);
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    for (p, q) in [(-dx, a.0 - xmin), (dx, xmax - a.0), (-dy, a.1 - ymin), (dy, ymax - a.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                lo = lo.max(t);
            } else {
                hi = hi.min(t);
            }
            if lo > hi {
                return None;
            }
        }
    }
    Some(((a.0 + lo * dx, a.1 + lo * dy), (a.0 + hi * dx, a.1 + hi * dy)))
}

fn draw_overlay_line(base: &mut Rgba, a: (f32, f32), b: (f32, f32), width: f32, color: Color32) {
    let Some((a, b)) = clip_overlay_line(base, a, b) else { return };
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    if dx.abs() >= dy.abs() {
        if dx.abs() < f32::EPSILON {
            return;
        }
        let first = (a.0.min(b.0).floor() as isize).max(0);
        let last = (a.0.max(b.0).ceil() as isize).min(base.width as isize - 1);
        for x in first..=last {
            let px = x as f32 + 0.5;
            let t = (px - a.0) / dx;
            if !(0.0..=1.0).contains(&t) {
                continue;
            }
            let py = a.1 + t * dy;
            let half = width * 0.5 + 0.5;
            let y0 = (py - half).floor() as isize;
            let y1 = (py + half).ceil() as isize;
            for y in y0..=y1 {
                if !(0..base.height as isize).contains(&y) {
                    continue;
                }
                let distance = (y as f32 + 0.5 - py).abs();
                blend_annotation_pixel(base, x as usize, y as usize, color, half - distance);
            }
        }
    } else {
        if dy.abs() < f32::EPSILON {
            return;
        }
        let first = (a.1.min(b.1).floor() as isize).max(0);
        let last = (a.1.max(b.1).ceil() as isize).min(base.height as isize - 1);
        for y in first..=last {
            let py = y as f32 + 0.5;
            let t = (py - a.1) / dy;
            if !(0.0..=1.0).contains(&t) {
                continue;
            }
            let px = a.0 + t * dx;
            let half = width * 0.5 + 0.5;
            let x0 = (px - half).floor() as isize;
            let x1 = (px + half).ceil() as isize;
            for x in x0..=x1 {
                if !(0..base.width as isize).contains(&x) {
                    continue;
                }
                let distance = (x as f32 + 0.5 - px).abs();
                blend_annotation_pixel(base, x as usize, y as usize, color, half - distance);
            }
        }
    }
}

fn draw_overlay_circle(base: &mut Rgba, center: (f32, f32), radius: f32, color: Color32) {
    if !radius.is_finite() || radius <= 0.0 {
        return;
    }
    let segments = ((std::f32::consts::TAU * radius / 6.0).ceil() as usize).clamp(24, 2048);
    let mut previous = (center.0 + radius, center.1);
    for i in 1..=segments {
        let angle = std::f32::consts::TAU * i as f32 / segments as f32;
        let next = (center.0 + radius * angle.cos(), center.1 + radius * angle.sin());
        draw_overlay_line(base, previous, next, 1.0, color);
        previous = next;
    }
}

/// One coordinate label placed where a WCS grid line meets the image border.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WcsGridLabel {
    pub text: String,
    pub position: (f32, f32),
    /// Screen-space angle, in radians.
    pub angle: f32,
}

/// The north/east compass vectors and labels, in image-display pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WcsCompass {
    pub north_line: [(f32, f32); 2],
    pub north_arrow: [(f32, f32); 3],
    pub north_label: (f32, f32),
    pub east_line: [(f32, f32); 2],
    pub east_label: (f32, f32),
    pub font_size: f32,
}

/// WCS-grid line segments, edge labels and compass, all in full-image display coordinates.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WcsGridGeometry {
    pub dec_lines: Vec<((f32, f32), (f32, f32))>,
    pub ra_lines: Vec<((f32, f32), (f32, f32))>,
    pub labels: Vec<WcsGridLabel>,
    pub compass: Option<WcsCompass>,
}

fn world_to_display(wcs: &astrot_core::wcs::Wcs, ra: f64, dec: f64) -> Option<(f32, f32)> {
    let pixel = wcs.world_to_pixel(ra, dec)?;
    let point = ((pixel[0] - 1.0) as f32, (pixel[1] - 1.0) as f32);
    [point.0, point.1].iter().all(|value| value.is_finite()).then_some(point)
}

fn point_inside_image(point: (f32, f32), width: f32, height: f32) -> bool {
    point.0 >= 0.0 && point.0 <= width && point.1 >= 0.0 && point.1 <= height
}

/// Liang-Barsky clipping to the image rectangle; the third result is the first border point met
/// when a segment enters or leaves the image, along with the nearest edge (bottom, right, top,
/// left), matching the engine's label ordering.
/// A clipped segment: its two ends, plus the label anchor (position and index) when it carries one.
type ClippedSegment = Option<((f32, f32), (f32, f32), Option<((f32, f32), usize)>)>;

fn clip_grid_segment(a: (f32, f32), b: (f32, f32), width: f32, height: f32) -> ClippedSegment {
    if ![a.0, a.1, b.0, b.1, width, height].iter().all(|value| value.is_finite()) || width <= 0.0 || height <= 0.0 {
        return None;
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    for (p, q) in [(-dx, a.0), (dx, width - a.0), (-dy, a.1), (dy, height - a.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                lo = lo.max(t);
            } else {
                hi = hi.min(t);
            }
            if lo > hi {
                return None;
            }
        }
    }
    let start = (a.0 + lo * dx, a.1 + lo * dy);
    let end = (a.0 + hi * dx, a.1 + hi * dy);
    let start_inside = point_inside_image(a, width, height);
    let end_inside = point_inside_image(b, width, height);
    let boundary = if start_inside && end_inside {
        None
    } else if !start_inside {
        Some(start)
    } else {
        Some(end)
    }
    .map(|point| {
        let distances = [(height - point.1).abs(), (width - point.0).abs(), point.1.abs(), point.0.abs()];
        let border = distances.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).map(|(index, _)| index).unwrap_or(0);
        (point, border)
    });
    Some((start, end, boundary))
}

pub(crate) fn format_grid_ra(ra: f64, step_ra: f64) -> String {
    let total_seconds = (ra.rem_euclid(360.0) / 15.0 * 3600.0).round() as u32 % (24 * 3600);
    let (hours, remainder) = (total_seconds / 3600, total_seconds % 3600);
    let (minutes, seconds) = (remainder / 60, remainder % 60);
    if step_ra < 0.25 { format!("{hours:02}h{minutes:02}m{seconds:02}s") } else { format!("{hours:02}h{minutes:02}m") }
}

pub(crate) fn format_grid_dec(dec: f64) -> String {
    let sign = if dec < 0.0 { '-' } else { '+' };
    let total_minutes = (dec.abs() * 60.0).round() as u32;
    format!("{sign}{:02}°{:02}'", total_minutes / 60, total_minutes % 60)
}

/// One grid line: the two ends of a segment in view coordinates.
type GridSegment = ((f32, f32), (f32, f32));

// The arguments are the pass state the two loops already carry; grouping them would hide that
// the two passes differ only in the axis they draw.
#[allow(clippy::too_many_arguments)]
fn append_grid_segment(
    lines: &mut Vec<GridSegment>,
    labels: &mut Vec<WcsGridLabel>,
    seen_labels: &mut HashSet<String>,
    a: Option<(f32, f32)>,
    b: Option<(f32, f32)>,
    width: usize,
    height: usize,
    is_ra: bool,
    label_value: f64,
    step_ra: f64,
) {
    let (Some(a), Some(b)) = (a, b) else { return };
    let Some((start, end, boundary)) = clip_grid_segment(a, b, width as f32, height as f32) else { return };
    lines.push((start, end));
    let Some((mut position, border)) = boundary else { return };
    let text = if is_ra { format_grid_ra(label_value, step_ra) } else { format_grid_dec(label_value) };
    if !seen_labels.insert(text.clone()) {
        return;
    }
    // Keep the tag inside the raster; the source places it at the edge and rotates it along the
    // line, while the small inward shift prevents clipping in both MDI and Snapshot.
    match border {
        0 => position.1 -= 7.0,
        1 => position.0 -= 18.0,
        2 => position.1 += 7.0,
        _ => position.0 += 18.0,
    }
    let mut angle = (b.1 - a.1).atan2(b.0 - a.0);
    if angle > std::f32::consts::FRAC_PI_2 {
        angle -= std::f32::consts::PI;
    }
    if angle < -std::f32::consts::FRAC_PI_2 {
        angle += std::f32::consts::PI;
    }
    labels.push(WcsGridLabel { text, position, angle });
}

fn wcs_compass_geometry(wcs: &astrot_core::wcs::Wcs, width: usize, height: usize, position: u8) -> Option<WcsCompass> {
    if position == 0 || position > 5 || width == 0 || height == 0 {
        return None;
    }
    let center_world = wcs.pixel_to_world([width as f64 * 0.5, height as f64 * 0.5])?;
    let (ra, dec) = (center_world[0], center_world[1]);
    if 90.0 - dec.abs() < 2.78e-3 {
        return None;
    }
    let center = (width as f32 * 0.5 - 1.0, height as f32 * 0.5 - 1.0);
    let north = world_to_display(wcs, ra, dec + 0.1)?;
    let east = world_to_display(wcs, (ra + 0.1).rem_euclid(360.0), dec)?;
    let angle_north = (north.1 - center.1).atan2(north.0 - center.0);
    let angle_east = (east.1 - center.1).atan2(east.0 - center.0);
    if !angle_north.is_finite() || !angle_east.is_finite() {
        return None;
    }
    let (sin_north, cos_north) = angle_north.sin_cos();
    let (sin_east, cos_east) = angle_east.sin_cos();
    let origin = match position {
        1 => center,
        2 => (width as f32 * 0.1, height as f32 * 0.1),
        3 => (width as f32 * 0.9, height as f32 * 0.1),
        4 => (width as f32 * 0.1, height as f32 * 0.9),
        _ => (width as f32 * 0.9, height as f32 * 0.9),
    };
    let length = height as f32 / 20.0;
    if !length.is_finite() || length <= 0.0 {
        return None;
    }
    let north_tip = (origin.0 + length * cos_north, origin.1 + length * sin_north);
    let perpendicular_north = (-sin_north, cos_north);
    let north_arrow = [
        north_tip,
        (
            origin.0 + length * 0.75 * cos_north - length * 0.15 * perpendicular_north.0,
            origin.1 + length * 0.75 * sin_north - length * 0.15 * perpendicular_north.1,
        ),
        (
            origin.0 + length * 0.75 * cos_north + length * 0.15 * perpendicular_north.0,
            origin.1 + length * 0.75 * sin_north + length * 0.15 * perpendicular_north.1,
        ),
    ];
    let east_end = (origin.0 + length * 0.5 * cos_east, origin.1 + length * 0.5 * sin_east);
    Some(WcsCompass {
        north_line: [origin, north_tip],
        north_arrow,
        north_label: (
            origin.0 + length * 1.3 * cos_north - length * 0.1 * sin_north,
            origin.1 + length * 1.3 * sin_north + length * 0.1 * cos_north,
        ),
        east_line: [origin, east_end],
        east_label: (origin.0 + length * cos_east + length * 0.1 * sin_east, origin.1 + length * sin_east - length * 0.1 * cos_east),
        font_size: length / 3.0,
    })
}

/// The steps of the coordinate grid of a frame: the declination step from the half diagonal of
/// the field, the right ascension step widened by `1 / cos(dec)` (45 degrees when a pole is in
/// the frame, where every meridian meets), and which pole is inside (1 north, -1 south, 0 none).
pub(crate) struct GridSteps {
    pub ra0: f64,
    pub dec0: f64,
    pub step: f64,
    pub step_ra: f64,
    pub pole_sign: i32,
}

pub(crate) fn grid_steps(wcs: &astrot_core::wcs::Wcs, width: usize, height: usize) -> Option<GridSteps> {
    let [ra0, dec0] = wcs.pixel_to_world([width as f64 * 0.5, height as f64 * 0.5])?;
    let scale = wcs.pixel_scale();
    let resolution = (scale[0].abs() + scale[1].abs()) / 7200.0;
    if !resolution.is_finite() || resolution <= 0.0 {
        return None;
    }
    let range = resolution * ((width as f64 * 0.5).powi(2) + (height as f64 * 0.5).powi(2)).sqrt();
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
    const RA_STEPS: [f64; 21] = [
        45.0,
        30.0,
        15.0,
        10.0,
        7.5,
        5.0,
        3.75,
        2.5,
        1.5,
        1.25,
        1.0,
        0.75,
        0.5,
        0.25,
        1.0 / 6.0,
        1.0 / 8.0,
        1.0 / 12.0,
        1.0 / 16.0,
        1.0 / 24.0,
        1.0 / 40.0,
        1.0 / 48.0,
    ];
    let step2 = 45.0_f64.min(step / (dec0.to_radians().cos() + 0.000001));
    let north_pole_inside = world_to_display(wcs, 0.0, 90.0).is_some_and(|point| point_inside_image(point, width as f32, height as f32));
    let south_pole_inside = world_to_display(wcs, 0.0, -90.0).is_some_and(|point| point_inside_image(point, width as f32, height as f32));
    let pole_sign = if north_pole_inside {
        1
    } else if south_pole_inside {
        -1
    } else {
        0
    };
    let step_ra = if pole_sign != 0 { 45.0 } else { RA_STEPS.iter().copied().find(|candidate| *candidate < step2).unwrap_or(1.0 / 48.0) };
    Some(GridSteps { ra0, dec0, step, step_ra, pole_sign })
}

/// The engine's WCS grid: rounded, scale-dependent RA/Dec increments, image-clipped grid curves,
/// border coordinate labels and a north/east compass. The default compass position is the centre.
pub(crate) fn wcs_grid_geometry(wcs: &astrot_core::wcs::Wcs, width: usize, height: usize, compass_position: u8) -> Option<WcsGridGeometry> {
    if width == 0 || height == 0 {
        return None;
    }
    let GridSteps { ra0, dec0, step, step_ra, pole_sign } = grid_steps(wcs, width, height)?;
    let centre_ra = step_ra * (ra0 / step_ra).round();
    let centre_dec = step * (dec0 / step).round();
    let ra_min = if pole_sign != 0 { 0.0 } else { centre_ra - 6.0 * step_ra };
    let ra_max = if pole_sign != 0 { 360.0 } else { centre_ra + 6.0 * step_ra };
    let dec_min = (centre_dec - 6.0 * step).max(-90.0);
    let dec_max = (centre_dec + 6.0 * step).min(90.0);
    let (mut dec_lines, mut ra_lines, mut labels) = (Vec::new(), Vec::new(), Vec::new());
    let mut seen_labels = HashSet::new();

    let mut ra = ra_min;
    while ra <= ra_max + 1e-9 {
        let mut dec = dec_min;
        while dec <= dec_max + 1e-9 {
            let dec_next = (dec + step).min(90.0);
            if dec_next > dec {
                append_grid_segment(
                    &mut dec_lines,
                    &mut labels,
                    &mut seen_labels,
                    world_to_display(wcs, ra, dec),
                    world_to_display(wcs, ra, dec_next),
                    width,
                    height,
                    true,
                    ra,
                    step_ra,
                );
            }
            dec += step;
        }
        ra += step_ra;
    }

    let mut dec = dec_min;
    while dec <= dec_max + 1e-9 {
        let mut ra = ra_min;
        while ra <= ra_max + 1e-9 {
            append_grid_segment(
                &mut ra_lines,
                &mut labels,
                &mut seen_labels,
                world_to_display(wcs, ra, dec),
                world_to_display(wcs, ra + step, dec),
                width,
                height,
                false,
                dec,
                step_ra,
            );
            ra += step;
        }
        dec += step;
    }

    Some(WcsGridGeometry { dec_lines, ra_lines, labels, compass: wcs_compass_geometry(wcs, width, height, compass_position) })
}

fn map_grid_point(point: (f32, f32), crop: (f32, f32, f32, f32), sx: f32, sy: f32) -> (f32, f32) {
    ((point.0 - crop.0) * sx, (point.1 - crop.1) * sy)
}

fn draw_rotated_grid_label(base: &mut Rgba, text: &str, center: (f32, f32), angle: f32, font_size: f32, color: Color32) {
    let mut tile = Headless::new(256.0, 64.0, 1.0);
    let anchor = Pos2::new(128.0, 32.0);
    tile.frame_ui(|ui| {
        let painter = ui.painter();
        let galley = painter.layout_no_wrap(text.to_owned(), egui::FontId::proportional(font_size), color);
        painter.add(egui::epaint::TextShape::new(anchor, galley, color).with_angle_and_anchor(angle, egui::Align2::CENTER_CENTER));
    });
    let overlay = tile.render_with_clear(Color32::TRANSPARENT);
    composite_overlay(base, &overlay, (center.0 - anchor.x).round() as isize, (center.1 - anchor.y).round() as isize);
}

fn draw_filled_triangle(base: &mut Rgba, points: [(f32, f32); 3], color: Color32) {
    if !points.iter().all(|point| point.0.is_finite() && point.1.is_finite()) {
        return;
    }
    let min_x = points.iter().map(|point| point.0).fold(f32::INFINITY, f32::min).floor() as isize;
    let max_x = points.iter().map(|point| point.0).fold(f32::NEG_INFINITY, f32::max).ceil() as isize;
    let min_y = points.iter().map(|point| point.1).fold(f32::INFINITY, f32::min).floor() as isize;
    let max_y = points.iter().map(|point| point.1).fold(f32::NEG_INFINITY, f32::max).ceil() as isize;
    let cross = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    for y in min_y.max(0)..=max_y.min(base.height as isize - 1) {
        for x in min_x.max(0)..=max_x.min(base.width as isize - 1) {
            let point = (x as f32 + 0.5, y as f32 + 0.5);
            let sign = [cross(points[0], points[1], point), cross(points[1], points[2], point), cross(points[2], points[0], point)];
            if sign.iter().all(|value| *value >= 0.0) || sign.iter().all(|value| *value <= 0.0) {
                blend_annotation_pixel(base, x as usize, y as usize, color, 1.0);
            }
        }
    }
}

/// Composite the coordinate grid, its edge tags and the north/east compass into a Snapshot.
pub(crate) fn draw_wcs_grid_overlay(
    base: &mut Rgba,
    wcs: &astrot_core::wcs::Wcs,
    image_width: usize,
    image_height: usize,
    crop: (f32, f32, f32, f32),
    compass_position: u8,
) {
    let (x0, y0, x1, y1) = crop;
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let Some(geometry) = wcs_grid_geometry(wcs, image_width, image_height, compass_position) else { return };
    let (sx, sy) = (base.width as f32 / (x1 - x0), base.height as f32 / (y1 - y0));
    let red = Color32::from_rgb(204, 0, 0);
    let blue = Color32::from_rgb(0, 128, 255);
    for &(a, b) in &geometry.dec_lines {
        draw_overlay_line(base, map_grid_point(a, crop, sx, sy), map_grid_point(b, crop, sx, sy), 1.0, red);
    }
    for &(a, b) in &geometry.ra_lines {
        draw_overlay_line(base, map_grid_point(a, crop, sx, sy), map_grid_point(b, crop, sx, sy), 1.0, blue);
    }
    let label_color = Color32::from_rgb(204, 204, 204);
    for label in &geometry.labels {
        let scale_angle = (label.angle.sin() * sy).atan2(label.angle.cos() * sx);
        draw_rotated_grid_label(base, &label.text, map_grid_point(label.position, crop, sx, sy), scale_angle, 12.0, label_color);
    }
    if let Some(compass) = geometry.compass {
        let map = |point| map_grid_point(point, crop, sx, sy);
        let north_line = compass.north_line.map(map);
        let north_arrow = compass.north_arrow.map(map);
        let east_line = compass.east_line.map(map);
        draw_filled_triangle(base, north_arrow, red);
        draw_overlay_line(base, north_line[0], north_line[1], 3.0, red);
        draw_overlay_line(base, east_line[0], east_line[1], 3.0, label_color);
        let font_size = compass.font_size * sy;
        draw_rotated_grid_label(base, "N", map(compass.north_label), 0.0, font_size, red);
        draw_rotated_grid_label(base, "E", map(compass.east_label), 0.0, font_size, label_color);
    }
}

/// Paint the same WCS grid and compass directly into an MDI image window.
pub(crate) fn paint_wcs_grid(painter: &egui::Painter, image_rect: Rect, zoom: f32, geometry: &WcsGridGeometry, flip: bool) {
    let painter = painter.with_clip_rect(image_rect);
    let screen = |point: (f32, f32)| {
        let y = if flip { image_rect.max.y - point.1 * zoom } else { image_rect.min.y + point.1 * zoom };
        Pos2::new(image_rect.min.x + point.0 * zoom, y)
    };
    let red = Color32::from_rgb(204, 0, 0);
    let blue = Color32::from_rgb(0, 128, 255);
    for &(a, b) in &geometry.dec_lines {
        painter.line_segment([screen(a), screen(b)], Stroke::new(1.0, red));
    }
    for &(a, b) in &geometry.ra_lines {
        painter.line_segment([screen(a), screen(b)], Stroke::new(1.0, blue));
    }
    let label_color = Color32::from_rgb(204, 204, 204);
    for label in &geometry.labels {
        let galley = painter.layout_no_wrap(label.text.clone(), egui::FontId::proportional(crate::theme::TEXT), label_color);
        painter.add(
            egui::epaint::TextShape::new(screen(label.position), galley, label_color)
                .with_angle_and_anchor(label.angle, egui::Align2::CENTER_CENTER),
        );
    }
    if let Some(compass) = geometry.compass {
        let north_line = compass.north_line.map(screen);
        let north_arrow = compass.north_arrow.map(screen);
        let east_line = compass.east_line.map(screen);
        painter.add(egui::Shape::convex_polygon(north_arrow.to_vec(), red, Stroke::NONE));
        painter.line_segment(north_line, Stroke::new(3.0, red));
        painter.line_segment(east_line, Stroke::new(3.0, label_color));
        painter.text(
            screen(compass.north_label),
            egui::Align2::CENTER_CENTER,
            "N",
            egui::FontId::proportional(compass.font_size * zoom),
            red,
        );
        painter.text(
            screen(compass.east_label),
            egui::Align2::CENTER_CENTER,
            "E",
            egui::FontId::proportional(compass.font_size * zoom),
            label_color,
        );
    }
}

/// The engine `draw_wcs_disto`: 20 by 20 sample points, each joined to the forward-distorted
/// coordinate amplified fivefold. Coordinates are image display pixels (top-left origin).
pub(crate) fn wcs_distortion_vectors(wcs: &astrot_core::wcs::Wcs, width: usize, height: usize) -> Vec<((f32, f32), (f32, f32))> {
    if !wcs.has_distortion() || width == 0 || height == 0 {
        return Vec::new();
    }
    const GRID: usize = 20;
    let mut vectors = Vec::with_capacity(GRID * GRID);
    for ix in 0..GRID {
        let x = 0.5 + width as f64 * ix as f64 / (GRID - 1) as f64;
        for iy in 0..GRID {
            let y = 0.5 + height as f64 * iy as f64 / (GRID - 1) as f64;
            let delta = wcs.distortion_at([x, y]);
            if !delta.iter().all(|v| v.is_finite()) {
                continue;
            }
            let start = ((x - 0.5) as f32, (y - 0.5) as f32);
            let end = ((x + delta[0] * 5.0 - 0.5) as f32, (y + delta[1] * 5.0 - 0.5) as f32);
            if [start.0, start.1, end.0, end.1].iter().all(|v| v.is_finite()) {
                vectors.push((start, end));
            }
        }
    }
    vectors
}

/// Draw the engine's amplified WCS distortion diagnostic into a cropped/resampled snapshot.
pub(crate) fn draw_wcs_distortion_overlay(
    base: &mut Rgba,
    wcs: &astrot_core::wcs::Wcs,
    image_width: usize,
    image_height: usize,
    crop: (f32, f32, f32, f32),
) {
    let (x0, y0, x1, y1) = crop;
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let scale_x = base.width as f32 / (x1 - x0);
    let scale_y = base.height as f32 / (y1 - y0);
    let scale = (scale_x + scale_y) * 0.5;
    let marker_radius = if scale < 1.0 { 3.0 * scale } else { 3.0 };
    let red = Color32::from_rgb(204, 0, 0);
    for (start, end) in wcs_distortion_vectors(wcs, image_width, image_height) {
        let start = ((start.0 - x0) * scale_x, (start.1 - y0) * scale_y);
        let end = ((end.0 - x0) * scale_x, (end.1 - y0) * scale_y);
        draw_filled_annotation_circle(base, start, marker_radius, red);
        draw_overlay_line(base, start, end, 3.0, red);
    }
}

fn draw_filled_annotation_circle(base: &mut Rgba, center: (f32, f32), radius: f32, color: Color32) {
    if !radius.is_finite() || radius <= 0.0 || !center.0.is_finite() || !center.1.is_finite() {
        return;
    }
    let left = (center.0 - radius - 1.0).floor() as isize;
    let right = (center.0 + radius + 1.0).ceil() as isize;
    let top = (center.1 - radius - 1.0).floor() as isize;
    let bottom = (center.1 + radius + 1.0).ceil() as isize;
    for y in top.max(0)..=bottom.min(base.height as isize - 1) {
        for x in left.max(0)..=right.min(base.width as isize - 1) {
            let distance = ((x as f32 + 0.5 - center.0).powi(2) + (y as f32 + 0.5 - center.1).powi(2)).sqrt();
            blend_annotation_pixel(base, x as usize, y as usize, color, radius + 0.5 - distance);
        }
    }
}

fn q(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn sample(t: &Tex, u: f32, v: f32) -> [f32; 4] {
    if t.w == 0 || t.h == 0 {
        return [1.0; 4];
    }
    let fx = u * t.w as f32 - 0.5;
    let fy = v * t.h as f32 - 0.5;
    let clampi = |v: i64, hi: usize| v.clamp(0, hi as i64 - 1) as usize;
    if t.nearest {
        let x = clampi((u * t.w as f32).floor() as i64, t.w);
        let y = clampi((v * t.h as f32).floor() as i64, t.h);
        return t.px[y * t.w + x];
    }
    let (x0, y0) = (fx.floor(), fy.floor());
    let (ax, ay) = (fx - x0, fy - y0);
    let (x0, y0) = (x0 as i64, y0 as i64);
    let (xa, xb) = (clampi(x0, t.w), clampi(x0 + 1, t.w));
    let (ya, yb) = (clampi(y0, t.h), clampi(y0 + 1, t.h));
    let p00 = t.px[ya * t.w + xa];
    let p10 = t.px[ya * t.w + xb];
    let p01 = t.px[yb * t.w + xa];
    let p11 = t.px[yb * t.w + xb];
    let mut out = [0.0f32; 4];
    for k in 0..4 {
        let top = p00[k] + (p10[k] - p00[k]) * ax;
        let bot = p01[k] + (p11[k] - p01[k]) * ax;
        out[k] = top + (bot - top) * ay;
    }
    out
}

fn edge(a: (f32, f32), b: (f32, f32), p: (f32, f32)) -> f32 {
    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
}

/// Top-left rule: an edge owns the pixels exactly on it when it is a top or left edge.
fn is_top_left(a: (f32, f32), b: (f32, f32)) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    (dy == 0.0 && dx > 0.0) || dy < 0.0
}

fn raster_triangle(fb: &mut [[f32; 4]], w: usize, clip: (usize, usize, usize, usize), v: [&egui::epaint::Vertex; 3], ppp: f32, tex: &Tex) {
    let p: Vec<(f32, f32)> = crate::parx::map_collect(&v[..], |x| (x.pos.x * ppp, x.pos.y * ppp));
    let (mut p0, mut p1, mut p2) = (p[0], p[1], p[2]);
    let (mut v0, mut v1, mut v2) = (v[0], v[1], v[2]);
    let mut area = edge(p0, p1, p2);
    if area == 0.0 || !area.is_finite() {
        return;
    }
    if area < 0.0 {
        std::mem::swap(&mut p1, &mut p2);
        std::mem::swap(&mut v1, &mut v2);
        area = -area;
    }
    let _ = &mut p0;
    let _ = &mut v0;
    let minx = p0.0.min(p1.0).min(p2.0).floor().max(clip.0 as f32) as usize;
    let maxx = (p0.0.max(p1.0).max(p2.0).ceil() as usize).min(clip.2);
    let miny = p0.1.min(p1.1).min(p2.1).floor().max(clip.1 as f32) as usize;
    let maxy = (p0.1.max(p1.1).max(p2.1).ceil() as usize).min(clip.3);
    if minx >= maxx || miny >= maxy {
        return;
    }
    let (tl0, tl1, tl2) = (is_top_left(p1, p2), is_top_left(p2, p0), is_top_left(p0, p1));
    let c0 = to_f(v0.color);
    let c1 = to_f(v1.color);
    let c2 = to_f(v2.color);
    let inv = 1.0 / area;
    for y in miny..maxy {
        let py = y as f32 + 0.5;
        for x in minx..maxx {
            let pt = (x as f32 + 0.5, py);
            let w0 = edge(p1, p2, pt);
            let w1 = edge(p2, p0, pt);
            let w2 = edge(p0, p1, pt);
            let inside = (w0 > 0.0 || (w0 == 0.0 && tl0)) && (w1 > 0.0 || (w1 == 0.0 && tl1)) && (w2 > 0.0 || (w2 == 0.0 && tl2));
            if !inside {
                continue;
            }
            let (b0, b1, b2) = (w0 * inv, w1 * inv, w2 * inv);
            let u = b0 * v0.uv.x + b1 * v1.uv.x + b2 * v2.uv.x;
            let vv = b0 * v0.uv.y + b1 * v1.uv.y + b2 * v2.uv.y;
            let t = sample(tex, u, vv);
            let mut src = [0.0f32; 4];
            for k in 0..4 {
                src[k] = (b0 * c0[k] + b1 * c1[k] + b2 * c2[k]) * t[k];
            }
            let d = &mut fb[y * w + x];
            let ia = 1.0 - src[3];
            for k in 0..4 {
                d[k] = src[k] + d[k] * ia;
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn empty_app_renders_the_window_chrome() {
        let mut app = AstroTApp::new();
        let mut h = Headless::new(1000.0, 700.0, 1.0);
        let img = h.snapshot(&mut app, 3);
        assert_eq!((img.width, img.height), (1000, 700));
        // Toolbar background (18,18,18) at the top-left corner area (inside the toolbar).
        let top = img.pixel(500, 2).unwrap();
        assert_eq!(&top[..3], &[18, 18, 18], "toolbar colour {top:?}");
        // MDI background (15,15,15) near the bottom-left of the MDI area.
        let mdi = img.pixel(60, 600).unwrap();
        assert_eq!(&mdi[..3], &[15, 15, 15], "mdi colour {mdi:?}");
        // Status bar (13,13,13) at the very bottom.
        let st = img.pixel(500, 695).unwrap();
        assert_eq!(&st[..3], &[13, 13, 13], "status colour {st:?}");
        assert!(img.to_png().unwrap().len() > 1000);
    }

    #[test]
    fn annotation_overlay_draws_a_marker_and_label_on_an_opaque_snapshot() {
        let mut data = vec![0_u8; 48 * 48 * 4];
        for pixel in data.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        let mut base = Rgba { width: 48, height: 48, data };
        draw_annotation_marks(
            &mut base,
            &[AnnotationMark { x: 24.0, y: 24.0, label: "M31".into(), radius: None, end: None, label_only: false }],
        );
        let marker = base.pixel(24, 10).expect("marker pixel");
        assert!(marker[1] > 100 && marker[1] > marker[0], "the green Pipeline-style crosshair is blended over the image");
        let changed = base.data.as_chunks::<4>().0.iter().filter(|pixel| pixel[0] > 0 || pixel[1] > 0 || pixel[2] > 0).count();
        assert!(changed > 20, "the marker and its name are both rasterised");
    }

    #[test]
    fn catalogue_overlay_draws_a_scaled_circle_and_constellation_segment() {
        let mut data = vec![0_u8; 96 * 96 * 4];
        for pixel in data.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        let mut base = Rgba { width: 96, height: 96, data };
        draw_annotation_marks(
            &mut base,
            &[
                AnnotationMark { x: 30.0, y: 30.0, label: "M31".into(), radius: Some(18.0), end: None, label_only: false },
                AnnotationMark { x: -10.0, y: 60.0, label: String::new(), radius: None, end: Some((100.0, 60.0)), label_only: false },
            ],
        );
        let ring = base.pixel(48, 30).expect("circle edge");
        assert!(ring[1] > 40 && ring[1] > ring[0], "the catalogue radius is drawn as a circle: {ring:?}");
        let line = base.pixel(48, 60).expect("line crossing the crop");
        assert!(line[1] > 100 && line[1] > line[0], "constellation lines crossing the crop are clipped and retained: {line:?}");
        assert_eq!(base.pixel(30, 30).expect("circle centre")[1], 0, "the large-object symbol is not a point crosshair");
    }

    #[test]
    fn findstar_overlay_draws_fwhm_ellipses_and_distinguishes_saturated_stars() {
        let mut data = vec![0_u8; 64 * 64 * 4];
        for pixel in data.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        let mut base = Rgba { width: 64, height: 64, data };
        draw_star_marks(
            &mut base,
            &[
                StarMark { center: (20.0, 32.0), radius_x: 12.0, radius_y: 7.0, angle_deg: 0.0, saturated: false },
                StarMark { center: (44.0, 32.0), radius_x: 12.0, radius_y: 7.0, angle_deg: 45.0, saturated: true },
            ],
        );
        let orange = base.data.as_chunks::<4>().0.iter().filter(|pixel| pixel[0] > 180 && pixel[1] < 150 && pixel[2] < 80).count();
        let violet = base.data.as_chunks::<4>().0.iter().filter(|pixel| pixel[0] > 100 && pixel[2] > 180 && pixel[1] < 100).count();
        assert!(orange > 20, "the measured PSF ellipse is orange: {orange}");
        assert!(violet > 30, "saturated stars use Pipeline's thicker violet ellipse: {violet}");
    }

    #[test]
    fn tilt_overlay_renders_quadrant_geometry_and_five_fwhm_labels() {
        let metrics = TiltMetrics { quadrants: [1.0, 2.0, 3.0, 4.0], centre_fwhm: 2.5 };
        let geometry = tilt_overlay_geometry(100, 80, metrics).expect("valid tilt measurements");
        assert!(geometry.points[0].0 < 50.0 && geometry.points[0].1 < 40.0);
        assert!(geometry.points[1].0 > 50.0 && geometry.points[1].1 < 40.0);
        assert!(geometry.points[2].0 < 50.0 && geometry.points[2].1 > 40.0);
        assert!(geometry.points[3].0 > 50.0 && geometry.points[3].1 > 40.0);
        assert_eq!(geometry.labels, [1.0, 2.0, 3.0, 4.0, 2.5]);

        let mut data = vec![0_u8; 100 * 80 * 4];
        for pixel in data.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        let mut base = Rgba { width: 100, height: 80, data };
        draw_tilt_overlay(&mut base, 100, 80, (0.0, 0.0, 100.0, 80.0), metrics);
        let peach = base.data.as_chunks::<4>().0.iter().filter(|pixel| pixel[0] > 200 && pixel[1] > 100 && pixel[2] > 80).count();
        assert!(peach > 100, "the quadrilateral and FWHM labels are rasterised: {peach}");
    }

    #[test]
    fn wcs_grid_snapshot_contains_ra_dec_lines_edge_tags_and_compass() {
        let mut image = astrot_core::Image::new(64, 64, 1).unwrap();
        for (key, value) in [
            ("CRVAL1", 10.0),
            ("CRVAL2", 20.0),
            ("CRPIX1", 32.0),
            ("CRPIX2", 32.0),
            ("CD1_1", -1.0 / 3600.0),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 1.0 / 3600.0),
        ] {
            image.meta.set(key, astrot_core::CardValue::Real(value), "WCS grid test");
        }
        let wcs = astrot_core::wcs::Wcs::from_meta(&image.meta).expect("the plate solution");
        let geometry = wcs_grid_geometry(&wcs, 64, 64, 1).expect("the WCS grid");
        assert!(!geometry.dec_lines.is_empty(), "declination grid lines are present");
        assert!(!geometry.ra_lines.is_empty(), "right-ascension grid lines are present");
        assert!(!geometry.labels.is_empty(), "coordinate labels are placed at the image border");
        assert!(geometry.compass.is_some(), "the default north/east compass is computed");

        let data = (0..64 * 64).flat_map(|_| [50, 50, 50, 255]).collect();
        let mut base = Rgba { width: 64, height: 64, data };
        draw_wcs_grid_overlay(&mut base, &wcs, 64, 64, (0.0, 0.0, 64.0, 64.0), 1);
        let red = base
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| u16::from(pixel[0]) > u16::from(pixel[1]) + 50 && u16::from(pixel[0]) > u16::from(pixel[2]) + 50)
            .count();
        let blue = base
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| u16::from(pixel[2]) > u16::from(pixel[0]) + 50 && u16::from(pixel[2]) > u16::from(pixel[1]) + 50)
            .count();
        assert!(red > 10, "the WCS grid has the red declination lines and north arrow: {red}");
        assert!(blue > 10, "the WCS grid has the blue right-ascension lines: {blue}");
    }

    #[test]
    fn enabled_wcs_distortion_layer_matches_the_twenty_by_twenty_plan_grid() {
        let mut image = astrot_core::Image::new(64, 64, 1).unwrap();
        for (key, value) in [
            ("CRVAL1", 10.0),
            ("CRVAL2", 20.0),
            ("CRPIX1", 32.0),
            ("CRPIX2", 32.0),
            ("CD1_1", -1.0 / 3600.0),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 1.0 / 3600.0),
            ("A_2_0", 1e-3),
            ("B_0_2", 1e-3),
        ] {
            image.meta.set(key, astrot_core::CardValue::Real(value), "snapshot test");
        }
        let wcs = astrot_core::wcs::Wcs::from_meta(&image.meta).expect("the distorted WCS");
        let vectors = wcs_distortion_vectors(&wcs, 64, 64);
        assert_eq!(vectors.len(), 400, "Pipeline samples a 20 by 20 grid");
        assert!(vectors.iter().any(|(a, b)| (a.0 - b.0).abs() > 1.0));

        let mut data = vec![0_u8; 64 * 64 * 4];
        for pixel in data.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        let mut base = Rgba { width: 64, height: 64, data };
        draw_wcs_distortion_overlay(&mut base, &wcs, 64, 64, (0.0, 0.0, 64.0, 64.0));
        let red = base
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[0] > 80 && pixel[0] > pixel[1] + 30 && pixel[0] > pixel[2] + 30)
            .count();
        assert!(red > 100, "the enabled WCS distortion layer paints its vectors and sample points");
    }

    #[test]
    fn constellation_name_is_label_only() {
        let mut data = vec![0_u8; 64 * 64 * 4];
        for pixel in data.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        let mut base = Rgba { width: 64, height: 64, data };
        draw_annotation_marks(
            &mut base,
            &[AnnotationMark { x: 32.0, y: 32.0, label: "Ori".into(), radius: None, end: None, label_only: true }],
        );
        assert_eq!(base.pixel(32, 17).expect("no crosshair")[1], 0);
        assert!(base.data.as_chunks::<4>().0.iter().any(|p| p[1] > 100), "the constellation label is rasterised");
    }

    #[test]
    fn rasteriser_fills_a_quad_exactly_once() {
        let tex = Tex { w: 1, h: 1, px: vec![[1.0; 4]], nearest: true };
        let mut fb = vec![[0.0f32; 4]; 16];
        let mk = |x: f32, y: f32| egui::epaint::Vertex {
            pos: Pos2::new(x, y),
            uv: Pos2::ZERO,
            color: Color32::from_rgba_premultiplied(128, 0, 0, 128),
        };
        let (a, b, c, d) = (mk(0.0, 0.0), mk(4.0, 0.0), mk(4.0, 4.0), mk(0.0, 4.0));
        raster_triangle(&mut fb, 4, (0, 0, 4, 4), [&a, &b, &c], 1.0, &tex);
        raster_triangle(&mut fb, 4, (0, 0, 4, 4), [&a, &c, &d], 1.0, &tex);
        // every pixel covered exactly once: alpha 128/255 (a second blend would raise it)
        for p in &fb {
            assert!((p[3] - 128.0 / 255.0).abs() < 1e-6, "{p:?}");
        }
    }
    #[test]
    fn kept_texture_handle_paints_the_same_frame_it_loads() {
        // Regression: egui's TextureHandle frees the texture on drop; UI code that only caches
        // TextureId (like the mask dialogs did) ends up painting black because the headless
        // rasteriser (like any real backend) no longer has the image.
        let mut host = Headless::new(400.0, 300.0, 1.0);
        let mut keep: Option<egui::TextureHandle> = None;
        host.frame_ui(|ui| {
            let img = egui::ColorImage::from_rgb([4, 4], &[255_u8; 4 * 4 * 3]);
            let tex = ui.ctx().load_texture("handle_probe", img, egui::TextureOptions::NEAREST);
            let id = tex.id();
            keep = Some(tex);
            let rect = egui::Rect::from_min_size(egui::pos2(50.0, 50.0), egui::vec2(100.0, 100.0));
            ui.painter_at(rect).image(id, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        });
        let rgba = host.render();
        let px = rgba.pixel(100, 100).unwrap();
        assert!(px[0] > 200, "a kept handle keeps the texture alive for the rasteriser: {px:?}");
        drop(keep);
        // And once every handle is gone, the texture is freed for the next frame as egui intends.
        host.frame_ui(|ui| {
            let rect = egui::Rect::from_min_size(egui::pos2(50.0, 50.0), egui::vec2(100.0, 100.0));
            ui.painter_at(rect).image(
                egui::TextureId::Managed(1),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        });
        let rgba = host.render();
        let px = rgba.pixel(100, 100).unwrap();
        assert!(px[0] < 100, "a freed texture is skipped by the rasteriser: {px:?}");
    }
}
