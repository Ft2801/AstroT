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

//! Interactive SPCC Spectral Viewer window: plots the selected white-reference SED,
//! sensor quantum-efficiency curve(s), and filter transmission curves from the SPCC
//! database against wavelength (nm).

use astrot_engine::{SpccCurveRole, SpccLists, SpccPlotCurve, SpccViewerQuery, spcc_selection_curves};
use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::app::{AstroTApp, Pending};
use crate::qt;
use crate::state::WindowKind;

/// Persistent window state for the SPCC Spectral Viewer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SpectralViewerState {
    pub white_ref: String,
    pub mono_sensor: String,
    pub osc_sensor: String,
    pub r_filter: String,
    pub g_filter: String,
    pub b_filter: String,
    pub osc_filter: String,
    pub osc_lpf: String,
    pub narrowband: bool,
    pub db_dir: String,
    pub sed_count: usize,
    pub filter_count: usize,
    pub sensor_count: usize,
    #[serde(default)]
    pub hidden: Vec<String>,
}

impl SpectralViewerState {
    pub(crate) fn from_spcc_values(values: &Value, lists: Option<&SpccLists>) -> Self {
        let s = |key: &str| values.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string();
        let (db_dir, sed_count, filter_count, sensor_count) = match lists {
            // The folder as a plain absolute path: the database is found through `..` from the
            // executable, and Windows prefixes a canonical path with `\\?\`.
            Some(l) => (
                std::fs::canonicalize(&l.dir)
                    .map_or_else(|_| l.dir.display().to_string(), |p| p.display().to_string().trim_start_matches(r"\\?\").to_string()),
                l.white_references.len(),
                l.mono_filters.iter().map(Vec::len).sum::<usize>() + l.osc_filters.len() + l.osc_lpf.len(),
                l.mono_sensors.len() + l.osc_sensors.len(),
            ),
            None => ("(not installed)".to_string(), 0, 0, 0),
        };
        Self {
            white_ref: s("white_ref"),
            mono_sensor: s("mono_sensor"),
            osc_sensor: s("osc_sensor"),
            r_filter: s("r_filter"),
            g_filter: s("g_filter"),
            b_filter: s("b_filter"),
            osc_filter: s("osc_filter"),
            osc_lpf: s("osc_lpf"),
            narrowband: values.get("narrowband").and_then(Value::as_bool).unwrap_or(false),
            db_dir,
            sed_count,
            filter_count,
            sensor_count,
            hidden: Vec::new(),
        }
    }

    pub(crate) fn query(&self) -> SpccViewerQuery {
        SpccViewerQuery {
            white_ref: self.white_ref.clone(),
            mono_sensor: self.mono_sensor.clone(),
            osc_sensor: self.osc_sensor.clone(),
            r_filter: self.r_filter.clone(),
            g_filter: self.g_filter.clone(),
            b_filter: self.b_filter.clone(),
            osc_filter: self.osc_filter.clone(),
            osc_lpf: self.osc_lpf.clone(),
            narrowband: self.narrowband,
        }
    }

    fn cache_key(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.white_ref,
            self.mono_sensor,
            self.osc_sensor,
            self.r_filter,
            self.g_filter,
            self.b_filter,
            self.osc_filter,
            self.osc_lpf,
            self.narrowband
        )
    }
}

/// Cached curves resolved from the SPCC database for one Spectral Viewer window.
#[derive(Debug, Clone)]
pub struct CachedSpectralCurves {
    pub key: String,
    pub result: Result<Vec<SpccPlotCurve>, String>,
}

fn role_color(role: SpccCurveRole) -> Color32 {
    match role {
        SpccCurveRole::WhiteRef => Color32::from_rgb(0xff, 0xd1, 0x66),
        SpccCurveRole::Red => Color32::from_rgb(0xff, 0x5c, 0x5c),
        SpccCurveRole::Green => Color32::from_rgb(0x5c, 0xd6, 0x7d),
        SpccCurveRole::Blue => Color32::from_rgb(0x5c, 0xa8, 0xff),
        SpccCurveRole::SensorMono => Color32::from_rgb(0xd8, 0xdc, 0xe8),
        SpccCurveRole::FilterLp => Color32::from_rgb(0xc0, 0x84, 0xfc),
        SpccCurveRole::FilterCut => Color32::from_rgb(0x2d, 0xd4, 0xbf),
    }
}

fn sample_y(curve: &SpccPlotCurve, wl: f64) -> Option<f64> {
    if curve.x.is_empty() || wl < curve.x[0] || wl > curve.x[curve.x.len() - 1] {
        return None;
    }
    let idx = curve.x.partition_point(|&v| v < wl);
    if idx == 0 {
        return Some(curve.y[0]);
    }
    if idx >= curve.x.len() {
        return Some(curve.y[curve.x.len() - 1]);
    }
    let (x0, x1) = (curve.x[idx - 1], curve.x[idx]);
    let (y0, y1) = (curve.y[idx - 1], curve.y[idx]);
    if (x1 - x0).abs() < 1e-12 { Some(y0) } else { Some(y0 + (y1 - y0) * (wl - x0) / (x1 - x0)) }
}

impl AstroTApp {
    /// Open (or update and bring to front) the SPCC Spectral Viewer window with the current form selections.
    pub(crate) fn open_spectral_viewer(&mut self, values: &Value, lists: Option<&SpccLists>) {
        let next = SpectralViewerState::from_spcc_values(values, lists);
        if let Some(existing) = self.state.windows.iter().find(|w| matches!(w.kind, WindowKind::SpectralViewer(_))).map(|w| w.id) {
            if let Some(w) = self.state.window_mut(existing)
                && let WindowKind::SpectralViewer(prev) = &mut w.kind
            {
                let hidden = prev.hidden.clone();
                **prev = next;
                prev.hidden = hidden;
            }
            self.spectral_views.remove(&existing);
            self.state.activate(existing);
            return;
        }
        self.state.add_window("Spectral Viewer", WindowKind::SpectralViewer(Box::new(next)), [760.0, 500.0]);
    }

    pub(crate) fn spectral_viewer_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(WindowKind::SpectralViewer(mut st)) = self.state.window(id).map(|w| w.kind.clone()) else { return };
        qt::style(ui);
        let key = st.cache_key();
        let needs_load = self.spectral_views.get(&id).is_none_or(|c| c.key != key);
        if needs_load {
            let result = spcc_selection_curves(&st.query()).map_err(|e| e.to_string());
            self.spectral_views.insert(id, CachedSpectralCurves { key, result });
        }

        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(format!(
                    "{}: {} | SEDs: {}  Filters: {}  Sensors: {}",
                    crate::l10n::t("Spectral database path"),
                    st.db_dir,
                    st.sed_count,
                    st.filter_count,
                    st.sensor_count
                ))
                .small()
                .color(Color32::from_rgb(0xb8, 0xb8, 0xc2)),
            );
        });
        ui.add_space(4.0);

        let curves = self.spectral_views.get(&id).map(|c| c.result.clone());
        match curves {
            Some(Ok(curves)) => {
                if !curves.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for curve in &curves {
                            let mut visible = !st.hidden.iter().any(|h| h == &curve.label);
                            let col = role_color(curve.role);
                            let text = egui::RichText::new(&curve.label).color(col).small();
                            if ui.checkbox(&mut visible, text).changed() {
                                if visible {
                                    st.hidden.retain(|h| h != &curve.label);
                                } else if !st.hidden.contains(&curve.label) {
                                    st.hidden.push(curve.label.clone());
                                }
                            }
                        }
                    });
                    ui.add_space(4.0);
                }

                let plot_h = (ui.available_height() - qt::ROW_H - 14.0).max(200.0);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), plot_h), egui::Sense::hover());
                let p = ui.painter_at(rect);
                p.rect_filled(rect, 4.0, Color32::from_rgb(0x15, 0x17, 0x1c));
                p.rect_stroke(rect, 4.0, Stroke::new(1.0, Color32::from_rgb(0x3a, 0x3d, 0x46)), egui::StrokeKind::Inside);

                let pad_l = 48.0;
                let pad_r = 16.0;
                let pad_t = 14.0;
                let pad_b = 34.0;
                let axes = Rect::from_min_max(rect.min + Vec2::new(pad_l, pad_t), rect.max - Vec2::new(pad_r, pad_b));
                if axes.width() > 20.0 && axes.height() > 20.0 {
                    let visible_curves: Vec<&SpccPlotCurve> = curves.iter().filter(|c| !st.hidden.iter().any(|h| h == &c.label)).collect();
                    let (mut x_min, mut x_max) = (340.0_f64, 1020.0_f64);
                    let mut y_max = 1.05_f64;
                    if let (Some(lo), Some(hi)) = (
                        visible_curves.iter().flat_map(|c| c.x.iter().copied()).reduce(f64::min),
                        visible_curves.iter().flat_map(|c| c.x.iter().copied()).reduce(f64::max),
                    ) && hi > lo
                    {
                        x_min = lo.clamp(300.0, 380.0);
                        x_max = hi.clamp(750.0, 1150.0);
                    }
                    for c in &visible_curves {
                        for &y in &c.y {
                            if y.is_finite() {
                                y_max = y_max.max(y * 1.05);
                            }
                        }
                    }

                    let to_screen = |wx: f64, wy: f64| -> Pos2 {
                        let tx = ((wx - x_min) / (x_max - x_min).max(1.0)) as f32;
                        let ty = (wy / y_max.max(1e-6)) as f32;
                        Pos2::new(axes.min.x + tx * axes.width(), axes.max.y - ty * axes.height())
                    };

                    // Grid lines
                    let grid_stroke = Stroke::new(1.0, Color32::from_rgb(0x28, 0x2b, 0x33));
                    let axis_stroke = Stroke::new(1.0, Color32::from_rgb(0x55, 0x59, 0x66));
                    let mut wl = (x_min / 100.0).ceil() * 100.0;
                    while wl <= x_max + 1e-6 {
                        let x = to_screen(wl, 0.0).x;
                        p.line_segment([Pos2::new(x, axes.min.y), Pos2::new(x, axes.max.y)], grid_stroke);
                        p.text(
                            Pos2::new(x, axes.max.y + 4.0),
                            egui::Align2::CENTER_TOP,
                            format!("{wl:.0} nm"),
                            egui::FontId::proportional(crate::theme::TEXT),
                            Color32::from_rgb(0xa0, 0xa5, 0xb2),
                        );
                        wl += 100.0;
                    }
                    for step in 0..=5 {
                        let wy = y_max * (step as f64 / 5.0);
                        let y = to_screen(x_min, wy).y;
                        p.line_segment([Pos2::new(axes.min.x, y), Pos2::new(axes.max.x, y)], grid_stroke);
                        p.text(
                            Pos2::new(axes.min.x - 6.0, y),
                            egui::Align2::RIGHT_CENTER,
                            format!("{wy:.2}"),
                            egui::FontId::proportional(crate::theme::TEXT),
                            Color32::from_rgb(0xa0, 0xa5, 0xb2),
                        );
                    }
                    p.rect_stroke(axes, 0.0, axis_stroke, egui::StrokeKind::Inside);

                    if visible_curves.is_empty() {
                        p.text(
                            axes.center(),
                            egui::Align2::CENTER_CENTER,
                            crate::l10n::t("Select at least one SPCC curve to plot."),
                            egui::FontId::proportional(13.0),
                            Color32::from_rgb(0xa0, 0xa5, 0xb2),
                        );
                    } else {
                        let clipped = ui.painter_at(axes);
                        for curve in &visible_curves {
                            let pts: Vec<Pos2> = curve
                                .x
                                .iter()
                                .zip(&curve.y)
                                .filter(|(x, y)| x.is_finite() && y.is_finite())
                                .map(|(&x, &y)| to_screen(x, y))
                                .collect();
                            let width = match curve.role {
                                SpccCurveRole::FilterLp | SpccCurveRole::FilterCut => 2.2,
                                SpccCurveRole::WhiteRef => 1.8,
                                _ => 1.6,
                            };
                            if pts.len() >= 2 {
                                clipped.add(egui::Shape::line(pts, Stroke::new(width, role_color(curve.role))));
                            }
                        }

                        if let Some(pos) = resp.hover_pos().filter(|pos| axes.contains(*pos)) {
                            let wl_hover = x_min + f64::from((pos.x - axes.min.x) / axes.width()) * (x_max - x_min);
                            clipped.line_segment(
                                [Pos2::new(pos.x, axes.min.y), Pos2::new(pos.x, axes.max.y)],
                                Stroke::new(1.0, Color32::from_rgba_unmultiplied(220, 220, 230, 120)),
                            );
                            let mut lines = vec![format!("{wl_hover:.1} nm")];
                            for curve in &visible_curves {
                                if let Some(val) = sample_y(curve, wl_hover) {
                                    lines.push(format!("{}: {:.3}", curve.label, val));
                                }
                            }
                            resp.on_hover_text(lines.join("\n"));
                        }
                    }
                }
            }
            Some(Err(err)) => {
                ui.label(egui::RichText::new(err).color(Color32::from_rgb(0xff, 0x8a, 0x80)));
            }
            None => {}
        }

        ui.add_space(6.0);
        let mut close = false;
        qt::row(ui, |ui| qt::right(ui, |ui| close = qt::button(ui, "Close", false).clicked()));
        if close {
            self.pending.push(Pending::CloseWindow(id));
        }
        if let Some(w) = self.state.window_mut(id) {
            w.kind = WindowKind::SpectralViewer(st);
        }
    }
}
