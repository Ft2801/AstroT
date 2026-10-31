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

use astrot_engine::CalibrationPoint;
use egui::{Color32, Pos2, Rect, Sense, Stroke, Vec2};

use crate::theme::PALETTE;

/// The margin of the reference: forty pixels on every side, in a four hundred pixel panel.
pub const MARGIN: f32 = 40.0;

/// One panel of the dialog: a title, the points, the fit and the colour of the dots.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Panel {
    pub title: String,
    pub points: Vec<(f64, f64)>,
    pub slope: f64,
    pub intercept: f64,
    pub colour: Color32,
}

/// The two panels of the dialog.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Distribution {
    pub rg: Panel,
    pub bg: Panel,
    /// The line the command reports when it draws the file: the two sets and their fits.
    pub file: String,
}

impl Panel {
    /// The panel of a set of points, with the fit of the first of them, as the command takes it.
    fn from_points(title: &str, colour: Color32, points: &[CalibrationPoint]) -> Self {
        let (slope, intercept) = points.first().map(|p| (p.slope, p.intercept)).unwrap_or((0.0, 0.0));
        Self { title: title.to_string(), points: points.iter().map(|p| (p.cat, p.img)).collect(), slope, intercept, colour }
    }

    /// The bounds of the panel: the points and, when it falls inside the picture, the fit, with
    /// ten percent of padding on both axes, the same rule the SVG follows.
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        let mut min_x = f64::MAX;
        let mut max_x = f64::MIN;
        let mut min_y = f64::MAX;
        let mut max_y = f64::MIN;
        for (x, y) in &self.points {
            min_x = min_x.min(*x);
            max_x = max_x.max(*x);
            min_y = min_y.min(*y);
            max_y = max_y.max(*y);
        }
        if self.points.is_empty() {
            return (0.0, 1.0, 0.0, 1.0);
        }
        let pad_x = if max_x > min_x { (max_x - min_x) * 0.1 } else { 0.1 };
        let pad_y = if max_y > min_y { (max_y - min_y) * 0.1 } else { 0.1 };
        (min_x - pad_x, max_x + pad_x, min_y - pad_y, max_y + pad_y)
    }
}

/// The two panels of a distribution read from `pcc -dist=`.
pub fn from_points(points: &[CalibrationPoint], file: &str) -> Distribution {
    let rg: Vec<CalibrationPoint> = points.iter().filter(|p| p.panel == "RG").cloned().collect();
    let bg: Vec<CalibrationPoint> = points.iter().filter(|p| p.panel == "BG").cloned().collect();
    Distribution {
        rg: Panel::from_points("R/G Distribution", Color32::from_rgb(255, 128, 128), &rg),
        bg: Panel::from_points("B/G Distribution", Color32::from_rgb(128, 128, 255), &bg),
        file: file.to_string(),
    }
}

/// What one panel is drawn from: the frame, the grid, the dots and the fit.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paint {
    pub frame: Option<Rect>,
    pub grid: Vec<(Pos2, Pos2)>,
    pub dots: Vec<Pos2>,
    pub fit: Option<(Pos2, Pos2)>,
}

/// The geometry of one panel inside `rect`, in the proportions of the reference.
pub fn layout(rect: Rect, panel: &Panel) -> Paint {
    let mut paint = Paint::default();
    let side = rect.width().min(rect.height());
    if side <= 2.0 * MARGIN || panel.points.is_empty() {
        return paint;
    }
    // The reference draws in a square of four hundred pixels with a forty pixel margin, so the
    // plot is the square minus two margins whatever the size of the window.
    let scale = side / 400.0;
    let margin = MARGIN * scale;
    let plot = Rect::from_min_size(Pos2::new(rect.left() + margin, rect.top() + margin), Vec2::splat(side - 2.0 * margin));
    paint.frame = Some(plot);
    for i in 1..5 {
        let f = i as f32 / 5.0;
        let x = plot.left() + plot.width() * f;
        let y = plot.top() + plot.height() * f;
        paint.grid.push((Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())));
        paint.grid.push((Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)));
    }
    let (min_x, max_x, min_y, max_y) = panel.bounds();
    let span_x = (max_x - min_x).max(f64::EPSILON);
    let span_y = (max_y - min_y).max(f64::EPSILON);
    let map = |x: f64, y: f64| {
        Pos2::new(plot.left() + ((x - min_x) / span_x) as f32 * plot.width(), plot.bottom() - ((y - min_y) / span_y) as f32 * plot.height())
    };
    paint.dots = panel.points.iter().map(|(x, y)| map(*x, *y)).collect();
    if !panel.points.is_empty() {
        let y_at = |x: f64| panel.slope * x + panel.intercept;
        paint.fit = Some((map(min_x, y_at(min_x)), map(max_x, y_at(max_x))));
    }
    paint
}

/// Draws the two panels of the dialog side by side and returns the height it used.
pub fn plot(ui: &mut egui::Ui, distribution: &Distribution) -> f32 {
    let width = ui.available_width();
    let side = (width / 2.0 - 8.0).clamp(80.0, 360.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, side), Sense::hover());
    let painter = ui.painter();
    for (index, panel) in [&distribution.rg, &distribution.bg].iter().enumerate() {
        let cell = Rect::from_min_size(Pos2::new(rect.left() + index as f32 * (side + 16.0), rect.top()), Vec2::splat(side));
        painter.rect_filled(cell, egui::CornerRadius::ZERO, Color32::from_gray(24));
        let paint = layout(cell, panel);
        if let Some(frame) = paint.frame {
            painter.rect_stroke(frame, egui::CornerRadius::ZERO, Stroke::new(1.0, Color32::from_gray(160)), egui::StrokeKind::Inside);
        }
        for (a, b) in &paint.grid {
            painter.line_segment([*a, *b], Stroke::new(1.0, Color32::from_gray(60)));
        }
        if let Some((a, b)) = paint.fit {
            // The fit is the dashed black line of the reference: a dotted stroke stands for it.
            let steps = 24;
            for step in (0..steps).step_by(2) {
                let t0 = step as f32 / steps as f32;
                let t1 = (step + 1) as f32 / steps as f32;
                let lerp = |t: f32| Pos2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
                painter.line_segment([lerp(t0), lerp(t1)], Stroke::new(2.0, Color32::BLACK));
            }
        }
        for dot in &paint.dots {
            painter.circle_filled(*dot, 3.0, panel.colour);
        }
        painter.text(
            Pos2::new(cell.center().x, cell.top() + 6.0),
            egui::Align2::CENTER_TOP,
            &panel.title,
            egui::FontId::proportional(12.0),
            PALETTE.text,
        );
        painter.text(
            Pos2::new(cell.center().x, cell.bottom() - 4.0),
            egui::Align2::CENTER_BOTTOM,
            "Expected (Catalog)",
            egui::FontId::proportional(11.0),
            PALETTE.status_text,
        );
    }
    side
}

/// The statistics line of the dialog: how many points every panel holds and the fit of each.
pub fn summary(distribution: &Distribution) -> String {
    format!(
        "R/G: {} points, slope {:.4}, intercept {:.4}   B/G: {} points, slope {:.4}, intercept {:.4}",
        distribution.rg.points.len(),
        distribution.rg.slope,
        distribution.rg.intercept,
        distribution.bg.points.len(),
        distribution.bg.slope,
        distribution.bg.intercept
    )
}

/// A distribution read from a file, kept until the file changes.
#[derive(Debug, Clone, Default)]
pub struct PlotCache {
    path: String,
    stamp: Option<(u64, Option<std::time::SystemTime>)>,
    distribution: Option<Distribution>,
}

impl PlotCache {
    /// The distribution of `path`, read again only when the file changed or the path is new.
    pub fn load(&mut self, path: &std::path::Path) -> Option<&Distribution> {
        let shown = path.to_string_lossy().to_string();
        let stamp = std::fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok()));
        if self.distribution.is_some() && self.path == shown && self.stamp == stamp {
            return self.distribution.as_ref();
        }
        self.path = shown.clone();
        self.stamp = stamp;
        self.distribution = astrot_engine::read_distribution(path).ok().map(|points| from_points(&points, &shown));
        self.distribution.as_ref()
    }

    /// What was read last, without touching the file.
    pub fn shown(&self) -> Option<&Distribution> {
        self.distribution.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(panel: &str, cat: f64, img: f64) -> CalibrationPoint {
        CalibrationPoint { panel: panel.to_string(), cat, img, slope: 1.1, intercept: 0.02 }
    }

    fn sample() -> Vec<CalibrationPoint> {
        vec![point("RG", 0.5, 0.55), point("RG", 1.0, 1.12), point("RG", 1.5, 1.6), point("BG", 0.4, 0.5), point("BG", 0.9, 0.95)]
    }

    #[test]
    fn the_points_are_split_between_the_two_panels() {
        let d = from_points(&sample(), "pcc.csv");
        assert_eq!(d.rg.points.len(), 3);
        assert_eq!(d.bg.points.len(), 2);
        assert!((d.rg.slope - 1.1).abs() < 1e-9, "the fit is the one the file carries");
        assert!((d.bg.intercept - 0.02).abs() < 1e-9);
        assert!(summary(&d).contains("R/G: 3 points"));
        assert!(summary(&d).contains("B/G: 2 points"));
    }

    #[test]
    fn an_empty_panel_keeps_a_unit_frame() {
        let d = from_points(&[], "pcc.csv");
        let (min_x, max_x, min_y, max_y) = d.rg.bounds();
        assert!((min_x, max_x, min_y, max_y) == (0.0, 1.0, 0.0, 1.0));
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(200.0, 200.0));
        let paint = layout(rect, &d.rg);
        assert!(paint.frame.is_none(), "nothing is drawn without points");
    }

    #[test]
    fn the_margin_is_a_tenth_of_the_side() {
        let d = from_points(&sample(), "pcc.csv");
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(400.0, 400.0));
        let paint = layout(rect, &d.rg);
        let frame = paint.frame.expect("the frame of the plot");
        assert!((frame.left() - 40.0).abs() < 1e-3, "the reference margin");
        assert!((frame.width() - 320.0).abs() < 1e-3);
        assert_eq!(paint.grid.len(), 8, "five divisions along both axes, ends excluded");
        assert_eq!(paint.dots.len(), 3);
        assert!(paint.fit.is_some());
    }

    #[test]
    fn the_padding_leaves_the_extremes_inside_the_frame() {
        let d = from_points(&sample(), "pcc.csv");
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(400.0, 400.0));
        let paint = layout(rect, &d.rg);
        let frame = paint.frame.expect("the frame");
        for dot in &paint.dots {
            assert!(frame.contains(*dot), "{dot:?} is outside {frame:?}");
        }
        // the point of smallest x sits a tenth of the span inside the left edge
        let leftmost = paint.dots.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
        assert!(leftmost > frame.left() && leftmost < frame.left() + frame.width() * 0.15, "{leftmost}");
    }

    #[test]
    fn the_fit_is_the_line_of_the_panel() {
        let mut panel =
            Panel { title: "R/G".into(), points: vec![(0.0, 0.0), (1.0, 1.0)], slope: 2.0, intercept: 0.0, colour: Color32::WHITE };
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(400.0, 400.0));
        let paint = layout(rect, &panel);
        let (a, b) = paint.fit.expect("the fit");
        assert!(a.y > b.y, "a slope of two rises from the left edge to the right one");
        panel.slope = -2.0;
        let paint = layout(rect, &panel);
        let (a, b) = paint.fit.expect("the fit");
        assert!(a.y < b.y, "a negative slope falls");
    }

    #[test]
    fn the_cache_reads_the_file_once() {
        let dir = std::env::temp_dir().join(format!("astrot_pcc_dist_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the scratch directory");
        let file = dir.join("pcc.csv");
        std::fs::write(&file, "panel,cat,img,slope,intercept\nRG,0.5,0.6,1.1,0.02\nBG,0.8,0.9,1.05,0.01\n").expect("the file");
        let mut cache = PlotCache::default();
        let d = cache.load(&file).expect("the distribution");
        assert_eq!(d.rg.points, vec![(0.5, 0.6)]);
        assert_eq!(d.bg.points, vec![(0.8, 0.9)]);
        assert!(cache.shown().is_some());
        // a new path is read, a rewritten file is read again
        std::fs::write(&file, "panel,cat,img,slope,intercept\nRG,0.5,0.6,1.2,0.03\nRG,1.0,1.1,1.2,0.03\nBG,0.8,0.9,1.0,0.0\n")
            .expect("the file");
        let d = cache.load(&file).expect("the distribution again");
        assert_eq!(d.rg.points.len(), 2);
        assert!((d.rg.slope - 1.2).abs() < 1e-9);
        assert!(cache.load(&dir.join("missing.csv")).is_none(), "a missing file is not a distribution");
        std::fs::remove_dir_all(dir).expect("the scratch directory is removed");
    }
}
