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

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind};

/// Text rotated by 90 degrees and centred in `rect` (`VerticalButton`): clockwise reads
/// top to bottom (right sidebar), counter-clockwise bottom to top (left sidebar, sub-window strip).
pub fn vertical_text(p: &egui::Painter, rect: Rect, text: &str, font: FontId, color: Color32, clockwise: bool) {
    let galley = p.layout_no_wrap(crate::l10n::t(text).to_string(), font, color);
    let gs = galley.size();
    let (pos, angle) = if clockwise {
        (Pos2::new(rect.center().x + gs.y / 2.0, rect.center().y - gs.x / 2.0), std::f32::consts::FRAC_PI_2)
    } else {
        (Pos2::new(rect.center().x - gs.y / 2.0, rect.center().y + gs.x / 2.0), -std::f32::consts::FRAC_PI_2)
    };
    p.add(egui::epaint::TextShape::new(pos, galley, color).with_angle(angle));
}

/// Qt `QFontMetrics::elidedText(text, Qt::ElideRight, width)`: the text cut with an ellipsis so
/// it fits in `width` points.
pub fn elide(p: &egui::Painter, text: &str, font: FontId, width: f32) -> String {
    let fits = |s: &str| p.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x <= width;
    if fits(text) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "\u{2026}";
        if fits(&candidate) { lo = mid } else { hi = mid - 1 }
    }
    chars[..lo].iter().collect::<String>() + "\u{2026}"
}

/// Vector stand-ins drawn when an icon has no PNG (the toolbar shows Open and Save as text
/// buttons and 1:1 from `zoom_100.png`; these stay for any other caller).
pub fn fallback_icon(p: &egui::Painter, name: &str, r: Rect, tint: Color32) {
    let s = Stroke::new(1.6, tint);
    match name {
        "open" => {
            let a = r.shrink(3.0);
            p.rect_stroke(Rect::from_min_max(Pos2::new(a.min.x, a.min.y + 4.0), a.max), CornerRadius::same(1), s, StrokeKind::Middle);
            p.line_segment([Pos2::new(a.min.x, a.min.y + 4.0), Pos2::new(a.min.x + 6.0, a.min.y + 4.0)], s);
            p.line_segment([Pos2::new(a.min.x + 2.0, a.min.y + 1.0), Pos2::new(a.min.x + 7.0, a.min.y + 1.0)], s);
        }
        "save" => {
            let a = r.shrink(3.0);
            p.rect_stroke(a, CornerRadius::same(2), s, StrokeKind::Middle);
            p.rect_stroke(
                Rect::from_min_max(Pos2::new(a.min.x + 4.0, a.min.y), Pos2::new(a.max.x - 4.0, a.min.y + 6.0)),
                CornerRadius::ZERO,
                s,
                StrokeKind::Middle,
            );
            p.rect_stroke(
                Rect::from_min_max(Pos2::new(a.min.x + 3.0, a.center().y + 1.0), Pos2::new(a.max.x - 3.0, a.max.y - 2.0)),
                CornerRadius::ZERO,
                s,
                StrokeKind::Middle,
            );
        }
        _ => {
            p.text(r.center(), Align2::CENTER_CENTER, "1:1", FontId::proportional(crate::theme::TEXT), tint);
        }
    }
}

/// A slider that moves in steps of `step`, with whether the user changed it. egui snaps the value
/// to `min + k * step` while it draws the slider, so a value off that grid would change without a
/// touch of the user: the snapped value counts only when the slider was dragged, clicked or moved
/// with the keys.
pub fn step_slider(
    ui: &mut egui::Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
    show_value: bool,
) -> (egui::Response, bool) {
    let before = *value;
    let r = ui.add(egui::Slider::new(value, range).show_value(show_value).step_by(step));
    let user = r.dragged() || r.clicked() || r.has_focus();
    if r.changed() && !user {
        *value = before;
    }
    let changed = r.changed() && user;
    (r, changed)
}

/// A five-pointed star, full or in outline.
pub fn star(p: &egui::Painter, center: egui::Pos2, radius: f32, color: egui::Color32, full: bool) {
    let at = |k: usize| {
        let r = if k.is_multiple_of(2) { radius } else { radius * 0.42 };
        let a = std::f32::consts::PI * (k as f32 / 5.0 - 0.5);
        center + egui::Vec2::new(a.cos(), a.sin()) * r
    };
    if full {
        // the points around the middle: a star is not convex
        let inner: Vec<egui::Pos2> = (0..5).map(|k| at(2 * k + 1)).collect();
        p.add(egui::Shape::convex_polygon(inner, color, egui::Stroke::NONE));
        for k in 0..5 {
            let tip = vec![at((2 * k + 9) % 10), at(2 * k), at(2 * k + 1)];
            p.add(egui::Shape::convex_polygon(tip, color, egui::Stroke::NONE));
        }
    } else {
        p.add(egui::Shape::closed_line((0..10).map(at).collect(), egui::Stroke::new(1.2, color)));
    }
}
