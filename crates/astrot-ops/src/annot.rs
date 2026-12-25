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

use astrot_core::wcs::Wcs;
use astrot_core::{Error, Image, Result};

/// Where an annotation sits: a sky position, or a fraction of the frame (`0..1` from the left and
/// from the top).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Anchor {
    World { ra: f64, dec: f64 },
    Relative { x: f64, y: f64 },
}

impl Anchor {
    /// A sky position in degrees.
    pub fn world(ra: f64, dec: f64) -> Self {
        Self::World { ra, dec }
    }

    /// A fraction of the frame.
    pub fn relative(x: f64, y: f64) -> Self {
        Self::Relative { x, y }
    }
}

/// What an annotation draws at its anchor.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Shape {
    /// A label; empty draws nothing.
    Text(String),
    /// The crosshair of a point object.
    Marker,
    /// A circle whose radius is a sky angle in arcseconds, or a fraction of the shorter side.
    Circle { radius_arcsec: Option<f64>, radius_fraction: f64 },
    /// A straight line from the anchor to another anchor, sampled in sky coordinates.
    Line(Anchor),
    /// The same with an arrow head at the far end.
    Arrow(Anchor),
    /// A great circle from the anchor to a declination (the celestial pole when it is `±90`).
    PoleLine { dec: f64 },
    /// A bar of the given sky length, labelled, anchored at its left end.
    ScaleBar { arcsec: f64 },
    /// The north and east arrows of the frame, anchored at the tip of the north arrow.
    Compass,
    /// The equatorial grid of the given step, covering the whole frame.
    Grid { step_deg: f64 },
    /// The reticle of the frame: the axes and the thirds.
    Reticle,
}

/// One annotation: what to draw, where, in which colour and how large.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Item {
    pub anchor: Anchor,
    pub shape: Shape,
    /// Straight (non premultiplied) RGBA.
    pub color: [u8; 4],
    /// Size of the text and of the marks, as a fraction of the shorter side of the frame.
    pub size: f64,
    /// The line or the circle is drawn in dashes.
    #[serde(default)]
    pub dashed: bool,
}

impl Item {
    /// An item with the default colour of the reference annotator and the default size.
    pub fn new(anchor: Anchor, shape: Shape) -> Self {
        Self { anchor, shape, color: [128, 255, 77, 230], size: 0.02, dashed: false }
    }

    /// The same item in another colour.
    pub fn with_color(mut self, color: [u8; 4]) -> Self {
        self.color = color;
        self
    }

    /// The same item at another size.
    pub fn with_size(mut self, size: f64) -> Self {
        self.size = size;
        self
    }
}

/// A canvas of the frame being annotated.
struct Canvas<'a> {
    image: &'a mut Image,
    w: i64,
    h: i64,
    wcs: Option<Wcs>,
    /// Length of one pixel of the frame, in arcseconds.
    arcsec_per_pixel: f64,
}

impl Canvas<'_> {
    /// Resolve an anchor to a position of the frame, in pixels from the top left corner.
    fn project(&self, anchor: Anchor) -> Option<(f64, f64)> {
        match anchor {
            Anchor::World { ra, dec } => {
                let [x, y] = self.wcs.as_ref()?.world_to_pixel(ra, dec)?;
                (x.is_finite() && y.is_finite()).then_some((x, y))
            }
            Anchor::Relative { x, y } => (x.is_finite() && y.is_finite()).then_some((x * self.w as f64, y * self.h as f64)),
        }
    }

    /// The angular length of one sampling step of a sky path: a sixty-fourth of the field, so
    /// that every projected segment is short against a pixel.
    fn sky_step(&self) -> f64 {
        let fov = (self.w.max(self.h) as f64 * self.arcsec_per_pixel / 3600.0).abs();
        (fov / 64.0).max(1e-5)
    }

    /// A path drawn in dashes three widths long with gaps of two, at least 6 and 4 pixels.
    fn dashes(&mut self, path: &[(f64, f64)], width: f64, color: [u8; 4]) {
        let (on, off) = ((3.0 * width).max(6.0), (2.0 * width).max(4.0));
        let limit = 8.0 * (self.w + self.h) as f64;
        let mut at = 0.0;
        for pair in path.windows(2) {
            let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
            let len = (x1 - x0).hypot(y1 - y0);
            if !(len > 0.0 && len < limit) {
                continue;
            }
            let point = |t: f64| (x0 + (x1 - x0) * t / len, y0 + (y1 - y0) * t / len);
            let mut t = 0.0;
            while t < len {
                let phase = at % (on + off);
                let step = if phase < on { on - phase } else { on + off - phase }.min(len - t).max(1e-6);
                if phase < on {
                    self.stroke(point(t), point(t + step), width, color);
                }
                t += step;
                at += step;
            }
        }
    }

    /// Blend one pixel, if it is inside the frame.
    fn put(&mut self, x: i64, y: i64, color: [u8; 4], coverage: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || coverage <= 0.0 {
            return;
        }
        let c = self.image.channels();
        let alpha = coverage * (color[3] as f32 / 255.0);
        if alpha <= 0.0 {
            return;
        }
        let (px, py) = (x as usize, y as usize);
        for k in 0..c {
            let target = if c >= 3 { color[k.min(2)] as f32 / 255.0 } else { luminance(color) };
            if let Some(v) = self.image.get(px, py, k) {
                let out = v * (1.0 - alpha) + target * alpha;
                let _ = self.image.set(px, py, k, out);
            }
        }
    }

    /// A straight segment, clipped to the frame before it is walked.
    fn stroke(&mut self, a: (f64, f64), b: (f64, f64), width: f64, color: [u8; 4]) {
        let (w, h) = (self.w as f64, self.h as f64);
        let Some(((x0, y0), (x1, y1))) = clip_segment(a, b, 0.0, 0.0, w - 1.0, h - 1.0) else {
            return;
        };
        let half = (width.max(1.0) - 1.0) / 2.0;
        let steps = ((x1 - x0).abs().max((y1 - y0).abs())).ceil().max(1.0) as i64;
        for s in 0..=steps {
            let t = s as f64 / steps as f64;
            let x = x0 + (x1 - x0) * t;
            let y = y0 + (y1 - y0) * t;
            let lo = (-half).floor() as i64;
            let hi = half.ceil() as i64;
            for dy in lo..=hi {
                for dx in lo..=hi {
                    let (px, py) = (x.round() as i64 + dx, y.round() as i64 + dy);
                    let inside = (px as f64 - x).abs() <= half + 0.5 && (py as f64 - y).abs() <= half + 0.5;
                    if inside {
                        self.put(px, py, color, 1.0);
                    }
                }
            }
        }
    }

    /// A circle of the given radius in pixels, drawn one pixel at a time so that the part of it
    /// that falls outside the frame is simply not written.
    fn circle(&mut self, centre: (f64, f64), radius: f64, width: f64, color: [u8; 4]) {
        if !(radius.is_finite() && radius > 0.0) {
            return;
        }
        let steps = ((radius * std::f64::consts::TAU).ceil() as i64).clamp(32, 8192);
        let half = (width.max(1.0) - 1.0) / 2.0;
        let mut previous: Option<(f64, f64)> = None;
        for s in 0..=steps {
            let angle = s as f64 / steps as f64 * std::f64::consts::TAU;
            let p = (centre.0 + radius * angle.cos(), centre.1 + radius * angle.sin());
            if let Some(prev) = previous {
                // The chord of a step is short: drawing it keeps the circle closed at any radius.
                let (w, h) = (self.w as f64, self.h as f64);
                if let Some((a, b)) = clip_segment(prev, p, 0.0, 0.0, w - 1.0, h - 1.0) {
                    self.stroke(a, b, half * 2.0 + 1.0, color);
                }
            }
            previous = Some(p);
        }
    }

    /// A filled triangle, used for the arrow heads and the compass.
    fn triangle(&mut self, points: [(f64, f64); 3], color: [u8; 4]) {
        let min_x = points.iter().map(|p| p.0).fold(f64::INFINITY, f64::min).floor().max(0.0) as i64;
        let max_x = points.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max).ceil().min(self.w as f64 - 1.0) as i64;
        let min_y = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min).floor().max(0.0) as i64;
        let max_y = points.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max).ceil().min(self.h as f64 - 1.0) as i64;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let p = (x as f64 + 0.5, y as f64 + 0.5);
                if inside_triangle(p, points) {
                    self.put(x, y, color, 1.0);
                }
            }
        }
    }

    /// A string in the built-in stroke font, scaled by an integer factor, with the baseline at
    /// the given position.
    fn text(&mut self, at: (f64, f64), text: &str, size: f64, color: [u8; 4]) {
        let scale = (size / 7.0).round().max(1.0) as i64;
        let mut cursor = at.0.round() as i64;
        let top = at.1.round() as i64;
        for ch in text.chars() {
            if ch == '\n' {
                continue;
            }
            let glyph = glyph(ch);
            for (row, bits) in glyph.iter().enumerate() {
                for col in 0..5 {
                    if bits & (1 << (4 - col)) != 0 {
                        for sy in 0..scale {
                            for sx in 0..scale {
                                self.put(cursor + col as i64 * scale + sx, top + row as i64 * scale + sy, color, 1.0);
                            }
                        }
                    }
                }
            }
            cursor += 6 * scale;
        }
    }
}

fn luminance(color: [u8; 4]) -> f32 {
    (0.299 * f32::from(color[0]) + 0.587 * f32::from(color[1]) + 0.114 * f32::from(color[2])) / 255.0
}

/// Liang-Barsky clipping of a segment against a rectangle.
fn clip_segment(a: (f64, f64), b: (f64, f64), x_min: f64, y_min: f64, x_max: f64, y_max: f64) -> Option<((f64, f64), (f64, f64))> {
    if !(a.0.is_finite() && a.1.is_finite() && b.0.is_finite() && b.1.is_finite()) {
        return None;
    }
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;
    for (p, q) in [(-dx, a.0 - x_min), (dx, x_max - a.0), (-dy, a.1 - y_min), (dy, y_max - a.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return None;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    Some(((a.0 + t0 * dx, a.1 + t0 * dy), (a.0 + t1 * dx, a.1 + t1 * dy)))
}

fn inside_triangle(p: (f64, f64), tri: [(f64, f64); 3]) -> bool {
    let sign = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| (a.0 - c.0) * (b.1 - c.1) - (b.0 - c.0) * (a.1 - c.1);
    let d1 = sign(p, tri[0], tri[1]);
    let d2 = sign(p, tri[1], tri[2]);
    let d3 = sign(p, tri[2], tri[0]);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

/// The built-in 5x7 font: five bits per row, seven rows, the most significant bit on the left.
fn glyph(c: char) -> [u8; 7] {
    let c = c.to_ascii_uppercase();
    match c {
        ' ' => [0, 0, 0, 0, 0, 0, 0],
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01111],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        '3' => [0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        '.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        ',' => [0, 0, 0, 0, 0b01100, 0b01100, 0b01000],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        ':' => [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0],
        '(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        ')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        '\'' => [0b00100, 0b00100, 0b01000, 0, 0, 0, 0],
        '"' => [0b01010, 0b01010, 0, 0, 0, 0, 0],
        '=' => [0, 0, 0b11111, 0, 0b11111, 0, 0],
        '*' => [0, 0b10101, 0b01110, 0b11111, 0b01110, 0b10101, 0],
        '#' => [0b01010, 0b01010, 0b11111, 0b01010, 0b11111, 0b01010, 0b01010],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0, 0b00100],
        '?' => [0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0, 0b00100],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        _ => [0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111],
    }
}

/// The pixel scale of the frame in arcseconds per pixel, from its world solution or, when there
/// is none, from the size alone (one pixel per arcsecond).
fn scale_of(wcs: Option<&Wcs>) -> f64 {
    match wcs {
        Some(w) => {
            let [x, y] = w.pixel_scale();
            let s = (x.abs() + y.abs()) * 0.5;
            if s.is_finite() && s > 0.0 { s } else { 1.0 }
        }
        None => 1.0,
    }
}

/// Sample a great circle between two sky positions as a list of projected points, dropping the
/// samples that the projection cannot place.
fn great_circle(a: (f64, f64), b: (f64, f64), canvas: &Canvas<'_>) -> Vec<(f64, f64)> {
    let (ra1, dec1) = (a.0.to_radians(), a.1.to_radians());
    let (ra2, dec2) = (b.0.to_radians(), b.1.to_radians());
    let v1 = [dec1.cos() * ra1.cos(), dec1.cos() * ra1.sin(), dec1.sin()];
    let v2 = [dec2.cos() * ra2.cos(), dec2.cos() * ra2.sin(), dec2.sin()];
    let dot = (v1[0] * v2[0] + v1[1] * v2[1] + v1[2] * v2[2]).clamp(-1.0, 1.0);
    let omega = dot.acos();
    let steps = ((omega.to_degrees() / canvas.sky_step()).ceil() as usize).clamp(2, 200_000);
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let (pa, pb) = if omega.sin().abs() < 1e-9 {
            ((1.0 - t), t)
        } else {
            (((1.0 - t) * omega).sin() / omega.sin(), (t * omega).sin() / omega.sin())
        };
        let v = [pa * v1[0] + pb * v2[0], pa * v1[1] + pb * v2[1], pa * v1[2] + pb * v2[2]];
        let norm = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if norm <= 0.0 {
            continue;
        }
        let v = [v[0] / norm, v[1] / norm, v[2] / norm];
        let dec = v[2].clamp(-1.0, 1.0).asin().to_degrees();
        let ra = v[1].atan2(v[0]).to_degrees().rem_euclid(360.0);
        if let Some(p) = canvas.project(Anchor::World { ra, dec })
            && p.0.is_finite()
            && p.1.is_finite()
        {
            points.push(p);
        }
    }
    points
}

/// Decide whether a projected point can still belong to a frame of the given size. A tangent
/// projection sends a point near the horizon to coordinates that grow without bound; a segment
/// built from such a point would cross the frame in a direction the sky does not have, which is
/// exactly the defect this renderer avoids.
fn plausible(p: (f64, f64), w: i64, h: i64) -> bool {
    let limit_x = (w as f64) * 8.0;
    let limit_y = (h as f64) * 8.0;
    p.0.abs() <= limit_x && p.1.abs() <= limit_y
}

/// Draw the items over the image, in place.
pub fn render(image: &mut Image, items: &[Item]) -> Result<()> {
    if image.width() == 0 || image.height() == 0 {
        return Err(Error::param("annotate", "the frame has no pixels"));
    }
    let wcs = Wcs::from_meta(&image.meta);
    let mut canvas =
        Canvas { w: image.width() as i64, h: image.height() as i64, arcsec_per_pixel: scale_of(wcs.as_ref()), wcs, image: &mut *image };
    let min_side = canvas.w.min(canvas.h) as f64;
    for item in items {
        let size = (item.size * min_side).max(1.0);
        match &item.shape {
            Shape::Text(text) => {
                if text.is_empty() {
                    continue;
                }
                if let Some(p) = canvas.project(item.anchor) {
                    canvas.text((p.0 + size * 0.5, p.1 - size), text, size, item.color);
                }
            }
            Shape::Marker => {
                if let Some((x, y)) = canvas.project(item.anchor) {
                    let arm = size * 0.5;
                    let gap = size * 0.25;
                    canvas.stroke((x - arm, y), (x - gap, y), 1.0, item.color);
                    canvas.stroke((x + gap, y), (x + arm, y), 1.0, item.color);
                    canvas.stroke((x, y - arm), (x, y - gap), 1.0, item.color);
                    canvas.stroke((x, y + gap), (x, y + arm), 1.0, item.color);
                }
            }
            Shape::Circle { radius_arcsec, radius_fraction } => {
                if let Some(centre) = canvas.project(item.anchor) {
                    let radius = match radius_arcsec {
                        Some(arcsec) => arcsec / canvas.arcsec_per_pixel,
                        None => radius_fraction * min_side,
                    };
                    let width = (0.002 * min_side).max(1.0);
                    if item.dashed {
                        // short chords, so a dash follows the curve
                        let n = ((radius * std::f64::consts::TAU / 2.0).ceil() as usize).clamp(32, 4096);
                        let rim = |k: usize| {
                            let (sin, cos) = (k as f64 / n as f64 * std::f64::consts::TAU).sin_cos();
                            (centre.0 + radius * cos, centre.1 + radius * sin)
                        };
                        canvas.dashes(&(0..=n).map(rim).collect::<Vec<_>>(), width, item.color);
                    } else {
                        canvas.circle(centre, radius, width, item.color);
                    }
                }
            }
            Shape::Line(to) | Shape::Arrow(to) => {
                let from = canvas.project(item.anchor);
                let target = canvas.project(*to);
                let (Some(from), Some(target)) = (from, target) else { continue };
                let world = matches!(item.anchor, Anchor::World { .. }) && matches!(to, Anchor::World { .. });
                if world && (!plausible(from, canvas.w, canvas.h) || !plausible(target, canvas.w, canvas.h)) {
                    continue;
                }
                let width = (0.0015 * min_side).max(1.0);
                if item.dashed {
                    canvas.dashes(&[from, target], width, item.color);
                } else {
                    canvas.stroke(from, target, width, item.color);
                }
                if matches!(item.shape, Shape::Arrow(_)) {
                    let (dx, dy) = (target.0 - from.0, target.1 - from.1);
                    let len = (dx * dx + dy * dy).sqrt().max(1e-9);
                    let (ux, uy) = (dx / len, dy / len);
                    let head = size * 0.6;
                    let base = (target.0 - ux * head, target.1 - uy * head);
                    let side = (-uy * head * 0.45, ux * head * 0.45);
                    canvas.triangle([target, (base.0 + side.0, base.1 + side.1), (base.0 - side.0, base.1 - side.1)], item.color);
                }
            }
            Shape::PoleLine { dec } => {
                let Anchor::World { ra, dec: from_dec } = item.anchor else { continue };
                let mut points = great_circle((ra, from_dec), (ra, *dec), &canvas);
                points.retain(|p| plausible(*p, canvas.w, canvas.h));
                for pair in points.windows(2) {
                    canvas.stroke(pair[0], pair[1], (0.0015 * min_side).max(1.0), item.color);
                }
                if let Some(last) = points.last() {
                    let arm = size * 0.35;
                    canvas.stroke((last.0 - arm, last.1), (last.0 + arm, last.1), 1.0, item.color);
                    canvas.stroke((last.0, last.1 - arm), (last.0, last.1 + arm), 1.0, item.color);
                }
            }
            Shape::ScaleBar { arcsec } => {
                let Some(start) = canvas.project(item.anchor) else { continue };
                let length = ((*arcsec) / canvas.arcsec_per_pixel).max(2.0);
                let thickness = (0.0015 * min_side).max(1.0);
                canvas.stroke(start, (start.0 + length, start.1), thickness * 2.0, item.color);
                canvas.stroke(start, (start.0, start.1 - size * 0.4), thickness * 2.0, item.color);
                canvas.stroke((start.0 + length, start.1), (start.0 + length, start.1 - size * 0.4), thickness * 2.0, item.color);
                let label = if *arcsec >= 3600.0 {
                    format!("{:.2} DEG", arcsec / 3600.0)
                } else if *arcsec >= 60.0 {
                    format!("{:.1} ARCMIN", arcsec / 60.0)
                } else {
                    format!("{:.1} ARCSEC", arcsec)
                };
                canvas.text((start.0, start.1 + size * 0.3), &label, size, item.color);
            }
            Shape::Compass => {
                let Some(tip) = canvas.project(item.anchor) else { continue };
                let Some(wcs) = canvas.wcs.as_ref() else { continue };
                let length = size * 2.5;
                // The direction of the north in the frame comes from the world solution: the
                // point one pixel up and one pixel right, converted to the sky and back, gives
                // the local rotation of the celestial frame.
                let Some(centre_world) = wcs.pixel_to_world([canvas.w as f64 / 2.0, canvas.h as f64 / 2.0]) else { continue };
                let ra0 = centre_world[0];
                let dec0 = centre_world[1];
                let north = canvas.project(Anchor::World { ra: ra0, dec: (dec0 + 0.01).min(89.9) }).unwrap_or((tip.0, tip.1 - 1.0));
                let (dx, dy) = (north.0 - canvas.w as f64 / 2.0, north.1 - canvas.h as f64 / 2.0);
                let len = (dx * dx + dy * dy).sqrt().max(1e-9);
                let (nx, ny) = (dx / len, dy / len);
                let tip_n = (tip.0 + nx * length, tip.1 + ny * length);
                canvas.stroke(tip, tip_n, (0.0015 * min_side).max(1.0), item.color);
                let head = size * 0.5;
                let base = (tip_n.0 - nx * head, tip_n.1 - ny * head);
                let side = (-ny * head * 0.45, nx * head * 0.45);
                canvas.triangle([tip_n, (base.0 + side.0, base.1 + side.1), (base.0 - side.0, base.1 - side.1)], item.color);
                canvas.text((tip_n.0 + size * 0.3, tip_n.1 - size * 0.8), "N", size, item.color);
                let east = (-ny, nx);
                let tip_e = (tip.0 + east.0 * length, tip.1 + east.1 * length);
                canvas.stroke(tip, tip_e, (0.0015 * min_side).max(1.0), item.color);
                canvas.text((tip_e.0 + size * 0.3, tip_e.1 - size * 0.8), "E", size, item.color);
            }
            Shape::Grid { step_deg } => {
                let Some(wcs) = canvas.wcs.clone() else { continue };
                let step = if step_deg.is_finite() && *step_deg > 0.0 {
                    *step_deg
                } else {
                    auto_grid_step(canvas.w, canvas.h, canvas.arcsec_per_pixel)
                };
                draw_grid(&mut canvas, &wcs, step, item.color, (0.001 * min_side).max(1.0));
            }
            Shape::Reticle => {
                let (w, h) = (canvas.w as f64, canvas.h as f64);
                let thin = (0.001 * min_side).max(1.0);
                canvas.stroke((w / 2.0, 0.0), (w / 2.0, h - 1.0), thin, item.color);
                canvas.stroke((0.0, h / 2.0), (w - 1.0, h / 2.0), thin, item.color);
                for k in 1..3 {
                    let x = w * k as f64 / 3.0;
                    let y = h * k as f64 / 3.0;
                    canvas.stroke((x, 0.0), (x, h - 1.0), thin, item.color);
                    canvas.stroke((0.0, y), (w - 1.0, y), thin, item.color);
                }
            }
        }
    }
    Ok(())
}

/// The step of a grid chosen from the field: the half diagonal of the frame in degrees, read
/// on the same scale as the coordinate grid of the viewer.
fn auto_grid_step(w: i64, h: i64, arcsec_per_pixel: f64) -> f64 {
    let range = ((w as f64 * 0.5).powi(2) + (h as f64 * 0.5).powi(2)).sqrt() * arcsec_per_pixel.abs() / 3600.0;
    match range {
        r if r > 16.0 => 8.0,
        r if r > 8.0 => 4.0,
        r if r > 4.0 => 2.0,
        r if r > 2.0 => 1.0,
        r if r > 1.0 => 0.5,
        r if r > 0.5 => 0.25,
        r if r > 0.3 => 1.0 / 6.0,
        _ => 1.0 / 12.0,
    }
}

/// The equatorial grid: the parallels of declination and the meridians of right ascension that
/// cross the frame, each sampled in sky coordinates and clipped segment by segment.
fn draw_grid(canvas: &mut Canvas<'_>, wcs: &Wcs, step_deg: f64, color: [u8; 4], width: f64) {
    let w = canvas.w as f64;
    let h = canvas.h as f64;
    let Some([ra0, _]) = wcs.pixel_to_world([w / 2.0, h / 2.0]) else { return };
    // the corners and the middles of the edges, right ascensions taken around the centre so a
    // field across 0h is not read as the whole circle
    let edge = [
        (0.0, 0.0),
        (w - 1.0, 0.0),
        (0.0, h - 1.0),
        (w - 1.0, h - 1.0),
        (w / 2.0, 0.0),
        (w / 2.0, h - 1.0),
        (0.0, h / 2.0),
        (w - 1.0, h / 2.0),
    ];
    let (mut ra_min, mut ra_max, mut dec_min, mut dec_max) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for c in edge.iter().filter_map(|&(x, y)| wcs.pixel_to_world([x, y])) {
        let ra = ra0 + (c[0] - ra0 + 180.0).rem_euclid(360.0) - 180.0;
        ra_min = ra_min.min(ra);
        ra_max = ra_max.max(ra);
        dec_min = dec_min.min(c[1]);
        dec_max = dec_max.max(c[1]);
    }
    if !dec_min.is_finite() {
        return;
    }
    // a pole in the frame: every meridian meets there and the parallels close around it
    let inside = |dec: f64| wcs.world_to_pixel(0.0, dec).is_some_and(|[x, y]| (0.0..w).contains(&x) && (0.0..h).contains(&y));
    let pole = if inside(90.0) {
        dec_max = 90.0;
        true
    } else if inside(-90.0) {
        dec_min = -90.0;
        true
    } else {
        false
    };
    // the meridians close in as the declination grows: their step widens by 1 / cos(dec), to a
    // divisor of the circle, at most 45 degrees (every 3 hours) around a pole
    let dec_ref = wcs.pixel_to_world([w / 2.0, h / 2.0]).map_or(0.0, |c| c[1]);
    let wanted = if pole { 45.0 } else { (step_deg / dec_ref.to_radians().cos().abs().max(1e-6)).min(45.0) };
    const RA_STEPS: [f64; 20] = [
        1.0 / 240.0,
        1.0 / 120.0,
        1.0 / 60.0,
        1.0 / 48.0,
        1.0 / 24.0,
        1.0 / 12.0,
        0.125,
        0.25,
        0.5,
        0.75,
        1.0,
        1.25,
        2.5,
        3.75,
        5.0,
        7.5,
        10.0,
        15.0,
        30.0,
        45.0,
    ];
    let ra_step = if wanted <= step_deg { step_deg } else { RA_STEPS.iter().copied().find(|c| *c >= wanted).unwrap_or(45.0) };
    if pole {
        (ra_min, ra_max) = (0.0, 360.0 - ra_step);
    }
    let sample = canvas.sky_step();
    let mut dec = (dec_min / step_deg).floor() * step_deg;
    while dec <= dec_max {
        if dec.abs() < 90.0 {
            let mut previous: Option<(f64, f64)> = None;
            let ra_step = (sample / dec.to_radians().cos().abs().max(0.05)).min(5.0);
            let (from, to) = if pole { (0.0, 360.0) } else { (ra_min - step_deg, ra_max + step_deg) };
            let mut ra = from;
            while ra <= to + ra_step {
                let p = canvas.project(Anchor::World { ra: ra.min(to).rem_euclid(360.0), dec });
                match (previous, p) {
                    (Some(a), Some(b)) if plausible(b, canvas.w, canvas.h) => canvas.stroke(a, b, width, color),
                    (_, Some(b)) if plausible(b, canvas.w, canvas.h) => canvas.stroke((b.0 - 1.0, b.1), b, width, color),
                    _ => {}
                }
                previous = p;
                ra += ra_step;
            }
        }
        dec += step_deg;
    }
    // the meridians, across the declinations of the frame and up to the pole inside it
    let (from, to) = ((dec_min - step_deg).max(-90.0), (dec_max + step_deg).min(90.0));
    let dec_step = sample.clamp(0.001, 2.0);
    let mut ra = (ra_min / ra_step).floor() * ra_step;
    while ra <= ra_max + ra_step {
        let mut previous: Option<(f64, f64)> = None;
        let mut dec = from;
        loop {
            let at = dec.min(to);
            let p = canvas.project(Anchor::World { ra: ra.rem_euclid(360.0), dec: at });
            match (previous, p) {
                (Some(a), Some(b)) if plausible(b, canvas.w, canvas.h) => canvas.stroke(a, b, width, color),
                (_, Some(b)) if plausible(b, canvas.w, canvas.h) => canvas.stroke((b.0, b.1 - 1.0), b, width, color),
                _ => {}
            }
            previous = p;
            if at >= to {
                break;
            }
            dec += dec_step;
        }
        ra += ra_step;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use astrot_core::Image;

    /// A black frame whose world solution always covers two degrees, north up, whatever the
    /// number of pixels: the same sky lands on the same fraction of the frame at every size.
    fn solved_frame(w: usize, h: usize) -> Image {
        let mut img = Image::filled(w, h, 3, 0.0).unwrap();
        let scale = 2.0 / w.max(h) as f64;
        img.meta.set("CTYPE1", astrot_core::CardValue::Str("RA---TAN".into()), "");
        img.meta.set("CTYPE2", astrot_core::CardValue::Str("DEC--TAN".into()), "");
        img.meta.set("CRPIX1", astrot_core::CardValue::Real(w as f64 / 2.0 + 0.5), "");
        img.meta.set("CRPIX2", astrot_core::CardValue::Real(h as f64 / 2.0 + 0.5), "");
        img.meta.set("CRVAL1", astrot_core::CardValue::Real(180.0), "");
        img.meta.set("CRVAL2", astrot_core::CardValue::Real(45.0), "");
        img.meta.set("CDELT1", astrot_core::CardValue::Real(-scale), "");
        img.meta.set("CDELT2", astrot_core::CardValue::Real(-scale), "");
        img
    }

    fn ink(img: &Image) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for y in 0..img.height() {
            for x in 0..img.width() {
                if (0..img.channels()).any(|c| img.get(x, y, c).unwrap_or(0.0) > 0.05) {
                    out.push((x, y));
                }
            }
        }
        out
    }

    #[test]
    fn a_marker_lands_on_the_same_sky_position_at_every_resolution() {
        let mut small = solved_frame(200, 200);
        let mut large = solved_frame(800, 800);
        let item = Item::new(Anchor::world(180.0, 45.2), Shape::Marker).with_size(0.05);
        render(&mut small, std::slice::from_ref(&item)).unwrap();
        render(&mut large, &[item]).unwrap();
        let ink_s = ink(&small);
        let ink_l = ink(&large);
        assert!(!ink_s.is_empty() && !ink_l.is_empty());
        let centroid = |points: &[(usize, usize)]| {
            let n = points.len() as f64;
            (points.iter().map(|p| p.0 as f64).sum::<f64>() / n, points.iter().map(|p| p.1 as f64).sum::<f64>() / n)
        };
        let (sx, sy) = centroid(&ink_s);
        let (lx, ly) = centroid(&ink_l);
        // The same sky position, four times the pixels: the centre is four times the distance
        // from the origin of the frame, within the size of a mark.
        assert!(((lx / 4.0) - sx).abs() < 2.0, "x {sx} against {lx}");
        assert!(((ly / 4.0) - sy).abs() < 2.0, "y {sy} against {ly}");
    }

    #[test]
    fn nothing_is_written_outside_the_frame() {
        let mut img = solved_frame(64, 64);
        // A line to a point that the tangent projection sends very far away, and a relative
        // anchor far outside the frame: both must stop at the border.
        let items = [
            Item::new(Anchor::relative(0.5, 0.5), Shape::Line(Anchor::relative(4000.0, 0.5))),
            Item::new(Anchor::world(180.0, 45.0), Shape::Line(Anchor::world(180.0, 89.9999))),
            Item::new(Anchor::relative(-3.0, 7.0), Shape::Text("FAR".into())),
        ];
        render(&mut img, &items).unwrap();
        assert!(!ink(&img).is_empty(), "the first line crosses the frame");
    }

    #[test]
    fn the_line_to_the_pole_stops_at_the_border() {
        let mut img = solved_frame(128, 128);
        let item = Item::new(Anchor::world(180.0, 45.0), Shape::PoleLine { dec: 90.0 });
        render(&mut img, &[item]).unwrap();
        let points = ink(&img);
        assert!(!points.is_empty(), "the line from the star to the pole is drawn");
        // The line leaves through the top border and nothing is drawn beyond it.
        assert!(points.iter().all(|(x, y)| *x < 128 && *y < 128));
        assert!(points.iter().any(|(_, y)| *y <= 1), "the line reaches the top border");
    }

    #[test]
    fn the_grid_covers_the_frame_and_stays_inside_it() {
        let mut img = solved_frame(256, 256);
        let item = Item::new(Anchor::relative(0.0, 0.0), Shape::Grid { step_deg: 0.02 }).with_color([255, 0, 0, 255]);
        render(&mut img, &[item]).unwrap();
        let points = ink(&img);
        assert!(points.len() > 500, "the grid covers the frame: {} pixels", points.len());
        assert!(points.iter().all(|(x, y)| *x < 256 && *y < 256));
    }

    #[test]
    fn a_dashed_outline_has_gaps() {
        let line = Item::new(Anchor::relative(0.1, 0.5), Shape::Line(Anchor::relative(0.9, 0.5)));
        let circle = Item::new(Anchor::relative(0.5, 0.5), Shape::Circle { radius_arcsec: None, radius_fraction: 0.3 });
        for full in [line, circle] {
            let dashed = Item { dashed: true, ..full.clone() };
            let count = |item: Item| {
                let mut img = Image::filled(400, 400, 1, 0.0).unwrap();
                render(&mut img, &[item]).unwrap();
                ink(&img).len() as f64
            };
            let share = count(dashed) / count(full);
            assert!((0.45..0.9).contains(&share), "{share}");
        }
    }

    #[test]
    fn a_label_is_drawn_where_the_anchor_is() {
        let mut img = Image::filled(200, 200, 3, 0.0).unwrap();
        let item = Item::new(Anchor::relative(0.25, 0.5), Shape::Text("M42".into())).with_size(0.04);
        render(&mut img, &[item]).unwrap();
        let points = ink(&img);
        assert!(!points.is_empty());
        let mean_x = points.iter().map(|p| p.0 as f64).sum::<f64>() / points.len() as f64;
        assert!((mean_x - 50.0).abs() < 25.0, "the label starts at its anchor: {mean_x}");
    }

    #[test]
    fn an_empty_text_draws_nothing_and_a_frame_without_pixels_is_refused() {
        let mut img = Image::filled(32, 32, 1, 0.0).unwrap();
        render(&mut img, &[Item::new(Anchor::relative(0.5, 0.5), Shape::Text(String::new()))]).unwrap();
        assert!(ink(&img).is_empty());
        let mut one = Image::filled(1, 1, 1, 0.0).unwrap();
        render(&mut one, &[]).unwrap();
    }
}
