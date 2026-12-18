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
// This file is original AstroT code (Copyright (C) 2026 Fabio Tempera); it
// reproduces no third-party source, only the behaviour the applications it
// replaces expose.
// -----------------------------------------------------------------------------

//! Isophote Viewer window: the radial profiles of the ellipses the `isophote` command
//! fitted, drawn against the semi-major axis - intensity, ellipticity and position angle,
//! each on its own panel, from the rows the command reports in `data["rows"]`.

use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::app::{AstroTApp, Pending};
use crate::qt;
use crate::state::WindowKind;

/// One fitted ellipse, as the `isophote` command reports it in `data["rows"]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IsophoteRow {
    pub sma: f64,
    pub intens: f64,
    pub eps: f64,
    pub pa_deg: f64,
}

/// Persistent window state for the Isophote Viewer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IsophoteViewerState {
    pub rows: Vec<IsophoteRow>,
    pub show_intensity: bool,
    pub show_ellipticity: bool,
    pub show_pa: bool,
}

impl Default for IsophoteViewerState {
    fn default() -> Self {
        Self { rows: Vec::new(), show_intensity: true, show_ellipticity: true, show_pa: true }
    }
}

impl IsophoteViewerState {
    /// Read the rows of an `isophote` outcome, keeping the ellipses whose sma and intensity
    /// are finite; ellipticity and position angle fall back to zero when the fit left them out.
    pub(crate) fn from_rows(rows: &[Value]) -> Self {
        let mut parsed: Vec<IsophoteRow> = rows
            .iter()
            .filter_map(|r| {
                let num = |k: &str| r.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
                Some(IsophoteRow {
                    sma: num("sma")?,
                    intens: num("intens")?,
                    eps: num("eps").unwrap_or(0.0),
                    pa_deg: num("pa_deg").unwrap_or(0.0),
                })
            })
            .collect();
        // An ellipse at 179.9 deg is the one at -0.1 deg: each angle moves by a multiple of
        // 180 deg to the one nearest the previous, so the profile does not jump across the wrap.
        let mut prev: Option<f64> = None;
        for r in &mut parsed {
            if let Some(p) = prev {
                r.pa_deg -= 180.0 * ((r.pa_deg - p) / 180.0).round();
            }
            prev = Some(r.pa_deg);
        }
        Self { rows: parsed, ..Self::default() }
    }
}

/// A profile panel: its label, its colour and the value it reads from a row.
type Profile = (&'static str, Color32, fn(&IsophoteRow) -> f64);

/// The three profiles the viewer draws: a label, its colour and the value read from a row.
const PROFILES: [Profile; 3] = [
    ("Intensity", Color32::from_rgb(0xff, 0xd1, 0x66), |r| r.intens),
    ("Ellipticity", Color32::from_rgb(0x5c, 0xd6, 0x7d), |r| r.eps),
    ("Position angle", Color32::from_rgb(0x5c, 0xa8, 0xff), |r| r.pa_deg),
];

impl AstroTApp {
    /// Open (or refresh and bring to front) the Isophote Viewer with the rows of a fit.
    pub(crate) fn open_isophote_viewer(&mut self, rows: &[Value]) {
        let next = IsophoteViewerState::from_rows(rows);
        if let Some(existing) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::IsophoteViewer(_))).map(|w| w.id) {
            if let Some(w) = self.state.window_mut(existing)
                && let WindowKind::IsophoteViewer(prev) = &mut w.kind
            {
                // A new fit keeps the panels the user left on show.
                let (si, se, sp) = (prev.show_intensity, prev.show_ellipticity, prev.show_pa);
                **prev = next;
                prev.show_intensity = si;
                prev.show_ellipticity = se;
                prev.show_pa = sp;
            }
            self.state.activate(existing);
            return;
        }
        self.state.add_window("Isophote Viewer", WindowKind::IsophoteViewer(Box::new(next)), [720.0, 560.0]);
    }

    pub(crate) fn isophote_viewer_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(WindowKind::IsophoteViewer(mut st)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        qt::style(ui);
        let n = st.rows.len();
        let (sma_min, sma_max) = st.rows.iter().fold((f64::MAX, f64::MIN), |(lo, hi), r| (lo.min(r.sma), hi.max(r.sma)));
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(crate::l10n::t("Isophote profiles")).strong());
            if n > 0 {
                let range = format!("({n}, sma {sma_min:.1}..{sma_max:.1} px)");
                ui.label(egui::RichText::new(range).small().color(Color32::from_rgb(0xb8, 0xb8, 0xc2)));
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (i, (label, color, _)) in PROFILES.iter().enumerate() {
                let mut on = [st.show_intensity, st.show_ellipticity, st.show_pa][i];
                let text = egui::RichText::new(crate::l10n::t(label)).color(*color).small();
                if ui.checkbox(&mut on, text).changed() {
                    match i {
                        0 => st.show_intensity = on,
                        1 => st.show_ellipticity = on,
                        _ => st.show_pa = on,
                    }
                }
            }
        });
        ui.add_space(4.0);
        if n == 0 {
            ui.label(egui::RichText::new(crate::l10n::t("No isophote rows to plot.")).color(Color32::from_rgb(0xa0, 0xa5, 0xb2)));
        } else {
            let shown = [st.show_intensity, st.show_ellipticity, st.show_pa];
            let active: Vec<usize> = (0..3).filter(|&i| shown[i]).collect();
            let reserve = qt::ROW_H + 12.0 + 6.0 + 4.0 * active.len() as f32;
            let plot_h = if active.is_empty() { 0.0 } else { ((ui.available_height() - reserve) / active.len() as f32).max(80.0) };
            for &i in &active {
                let (label, color, y_of) = PROFILES[i];
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), plot_h), egui::Sense::hover());
                draw_profile(ui, rect, resp, &st.rows, y_of, color, crate::l10n::t(label), sma_min, sma_max);
                ui.add_space(4.0);
            }
        }
        ui.add_space(6.0);
        let mut close = false;
        qt::row(ui, |ui| qt::right(ui, |ui| close = qt::button(ui, "Close", false).clicked()));
        if close {
            self.pending.push(Pending::CloseWindow(id));
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::IsophoteViewer(st);
        }
    }
}

/// Draw one profile panel: the line of `y_of` against the semi-major axis, its grid and axes,
/// and a hover readout of the nearest ellipse.
#[allow(clippy::too_many_arguments)] // the panel, its rows, the value, the colour, the title and the shared x range
fn draw_profile(
    ui: &mut egui::Ui,
    rect: Rect,
    resp: egui::Response,
    rows: &[IsophoteRow],
    y_of: fn(&IsophoteRow) -> f64,
    color: Color32,
    title: &str,
    x_min: f64,
    x_max: f64,
) {
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, Color32::from_rgb(0x15, 0x17, 0x1c));
    p.rect_stroke(rect, 4.0, Stroke::new(1.0, Color32::from_rgb(0x3a, 0x3d, 0x46)), egui::StrokeKind::Inside);
    p.text(rect.min + Vec2::new(56.0, 4.0), egui::Align2::LEFT_TOP, title, egui::FontId::proportional(crate::theme::TEXT), color);
    let axes = Rect::from_min_max(rect.min + Vec2::new(56.0, 23.0), rect.max - Vec2::new(14.0, 38.0));
    if axes.width() <= 20.0 || axes.height() <= 20.0 {
        return;
    }
    let (mut y_lo, mut y_hi) =
        rows.iter().map(y_of).filter(|v| v.is_finite()).fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if !y_lo.is_finite() || !y_hi.is_finite() {
        return;
    }
    if (y_hi - y_lo).abs() < 1e-9 {
        y_lo -= 0.5;
        y_hi += 0.5;
    }
    let pad = (y_hi - y_lo) * 0.08;
    y_lo -= pad;
    y_hi += pad;
    let x_span = (x_max - x_min).max(1e-6);
    let to_screen = |wx: f64, wy: f64| -> Pos2 {
        let tx = ((wx - x_min) / x_span) as f32;
        let ty = ((wy - y_lo) / (y_hi - y_lo)) as f32;
        Pos2::new(axes.min.x + tx * axes.width(), axes.max.y - ty * axes.height())
    };
    let grid = Stroke::new(1.0, Color32::from_rgb(0x28, 0x2b, 0x33));
    let axis = Stroke::new(1.0, Color32::from_rgb(0x55, 0x59, 0x66));
    let tick = Color32::from_rgb(0xa0, 0xa5, 0xb2);
    for step in 0..=5 {
        let wx = x_min + x_span * (f64::from(step) / 5.0);
        let x = to_screen(wx, y_lo).x;
        p.line_segment([Pos2::new(x, axes.min.y), Pos2::new(x, axes.max.y)], grid);
        p.text(
            Pos2::new(x, axes.max.y + 3.0),
            egui::Align2::CENTER_TOP,
            format!("{wx:.0}"),
            egui::FontId::proportional(crate::theme::TEXT),
            tick,
        );
    }
    for step in 0..=4 {
        let wy = y_lo + (y_hi - y_lo) * (f64::from(step) / 4.0);
        let y = to_screen(x_min, wy).y;
        p.line_segment([Pos2::new(axes.min.x, y), Pos2::new(axes.max.x, y)], grid);
        p.text(
            Pos2::new(axes.min.x - 5.0, y),
            egui::Align2::RIGHT_CENTER,
            format!("{wy:.2}"),
            egui::FontId::proportional(crate::theme::TEXT),
            tick,
        );
    }
    p.rect_stroke(axes, 0.0, axis, egui::StrokeKind::Inside);
    let x_label = crate::l10n::t("Semi-major axis (px)");
    p.text(
        Pos2::new(axes.center().x, rect.max.y - 2.0),
        egui::Align2::CENTER_BOTTOM,
        x_label,
        egui::FontId::proportional(crate::theme::TEXT),
        tick,
    );
    let clipped = ui.painter_at(axes);
    let pts: Vec<Pos2> = rows.iter().filter(|r| r.sma.is_finite() && y_of(r).is_finite()).map(|r| to_screen(r.sma, y_of(r))).collect();
    if pts.len() >= 2 {
        clipped.add(egui::Shape::line(pts.clone(), Stroke::new(1.8, color)));
    }
    for pt in &pts {
        clipped.circle_filled(*pt, 1.6, color);
    }
    if let Some(pos) = resp.hover_pos().filter(|pos| axes.contains(*pos)) {
        let wx = x_min + f64::from((pos.x - axes.min.x) / axes.width()) * x_span;
        let nearest = rows.iter().min_by(|a, b| (a.sma - wx).abs().total_cmp(&(b.sma - wx).abs()));
        if let Some(r) = nearest {
            let cross = Stroke::new(1.0, Color32::from_rgba_unmultiplied(220, 220, 230, 120));
            clipped.line_segment([Pos2::new(pos.x, axes.min.y), Pos2::new(pos.x, axes.max.y)], cross);
            resp.on_hover_text(format!("sma {:.2} px\n{title}: {:.4}", r.sma, y_of(r)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::IsophoteViewerState;
    use serde_json::json;

    #[test]
    fn position_angle_does_not_jump_across_the_wrap() {
        let rows: Vec<_> =
            [0.2, 179.9, 0.1, 179.8, 45.0].iter().enumerate().map(|(i, pa)| json!({"sma": i, "intens": 1.0, "pa_deg": pa})).collect();
        let pa: Vec<f64> = IsophoteViewerState::from_rows(&rows).rows.iter().map(|r| r.pa_deg).collect();
        for (got, want) in pa.iter().zip([0.2, -0.1, 0.1, -0.2, 45.0]) {
            assert!((got - want).abs() < 1e-9, "{pa:?}");
        }
    }
}
