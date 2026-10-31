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

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind};

/// Text rotated by 90 degrees and centred in `rect` (TStar `VerticalButton`): clockwise reads
/// top to bottom (right sidebar), counter-clockwise bottom to top (left sidebar, sub-window strip).
pub fn vertical_text(p: &egui::Painter, rect: Rect, text: &str, font: FontId, color: Color32, clockwise: bool) {
    let galley = p.layout_no_wrap(text.to_string(), font, color);
    let gs = galley.size();
    let (pos, angle) = if clockwise {
        (Pos2::new(rect.center().x + gs.y / 2.0, rect.center().y - gs.x / 2.0), std::f32::consts::FRAC_PI_2)
    } else {
        (Pos2::new(rect.center().x - gs.y / 2.0, rect.center().y + gs.x / 2.0), -std::f32::consts::FRAC_PI_2)
    };
    p.add(egui::epaint::TextShape::new(pos, galley, color).with_angle(angle));
}

/// Vector stand-ins for the two TStar toolbar PNGs not present in the source upload
/// (`images/open.png`, `images/save.png`) and for "1:1".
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
            p.text(r.center(), Align2::CENTER_CENTER, "1:1", FontId::proportional(11.0), tint);
        }
    }
}
