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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The Dither Analysis window: the offsets of the frames of a registered sequence, their path,
//! the lengths and the directions of the steps, and what they say of the pattern noise.

use crate::qt::QuietScroll;
use egui::{Color32, Painter, Pos2, Rect, Stroke, Ui, Vec2};
use serde_json::Value;

use crate::opticsview::{pair, para};
use crate::qt;
use crate::tstar_dialogs::{DialogCtx, Form};

const PANE: Color32 = Color32::from_rgb(28, 28, 32);
const BAR: Color32 = Color32::from_rgb(0x4a, 0x90, 0xd9);
const MARK: Color32 = Color32::from_rgb(0xff, 0xd7, 0x00);
const FLIP: Color32 = Color32::from_rgb(0xff, 0x8c, 0x3a);
const BAD: Color32 = Color32::from_rgb(0xe8, 0x5c, 0x4a);
const WARN: Color32 = Color32::from_rgb(0xe0, 0x9a, 0x30);
const FINE: Color32 = Color32::from_rgb(0x5a, 0xb8, 0x70);

/// `Dither Analysis`.
pub(crate) fn dither_dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    let h = (ui.available_height() - qt::ROW_H - 2.0 * qt::SPACING - ctx.reserve).max(300.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(360.0);
            let top = ui.cursor().min.y;
            qt::group(ui, crate::l10n::t("Registered Sequence"), |ui| f.file_field(ui, "file"));
            let w = ui.available_width();
            let file = f.s("file");
            let b = egui::Button::new(egui::RichText::new(crate::l10n::t("Analyse")).color(Color32::WHITE));
            if ui.add_enabled_ui(!file.trim().is_empty(), |ui| ui.add_sized([w, qt::ROW_H], b)).inner.clicked() {
                let line = format!("dither_analysis \"{}\"", file.trim());
                ui.data_mut(|d| d.insert_temp(crate::regioncanvas::line_id(id), line));
            }
            let rest = (h - (ui.cursor().min.y - top)).max(80.0);
            let (area, _) = ui.allocate_exact_size(Vec2::new(w, rest), egui::Sense::hover());
            f.notes.push(("dither_report", area));
        });
        ui.vertical(|ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), egui::Sense::hover());
            f.notes.push(("dither_plots", area));
        });
    });
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

fn list(v: &Value) -> Vec<f64> {
    v.as_array().into_iter().flatten().map(num).collect()
}

/// From the first frame to the last.
fn in_time(k: usize, n: usize) -> Color32 {
    let t = k as f32 / n.max(2).saturating_sub(1) as f32;
    let [r, g, b] = astrot_ops::focal_plane::Palette::Magma.colour(0.25 + 0.7 * t, 1.0);
    Color32::from_rgb(r, g, b)
}

/// The pane of a plot under its title.
fn pane(p: &Painter, rect: Rect, title: &str) -> Rect {
    p.rect_filled(rect, 2.0, PANE);
    p.text(
        Pos2::new(rect.center().x, rect.min.y + 5.0),
        egui::Align2::CENTER_TOP,
        crate::l10n::t(title),
        egui::FontId::proportional(13.0),
        Color32::WHITE,
    );
    Rect::from_min_max(rect.min + Vec2::new(12.0, 28.0), rect.max - Vec2::new(12.0, 24.0))
}

/// The offsets on equal axes about the origin: their place on the screen and the half span.
fn cloud(axes: Rect, x: &[f64], y: &[f64]) -> (impl Fn(f64, f64) -> Pos2 + use<>, f64) {
    let half = x.iter().chain(y).fold(1.0f64, |m, v| m.max(v.abs())) * 1.12;
    let s = (axes.width().min(axes.height()) / 2.0) as f64 / half;
    let c = axes.center();
    (move |px: f64, py: f64| Pos2::new(c.x + (px * s) as f32, c.y - (py * s) as f32), half)
}

fn crosshair(p: &Painter, axes: Rect, half: f64) {
    let line = Stroke::new(1.0, Color32::from_rgb(70, 70, 78));
    let c = axes.center();
    p.line_segment([Pos2::new(axes.min.x, c.y), Pos2::new(axes.max.x, c.y)], line);
    p.line_segment([Pos2::new(c.x, axes.min.y), Pos2::new(c.x, axes.max.y)], line);
    let r = axes.width().min(axes.height()) / 2.0;
    let font = egui::FontId::proportional(crate::theme::TEXT);
    p.text(Pos2::new(c.x + r, axes.max.y + 4.0), egui::Align2::RIGHT_TOP, format!("{half:.1} px"), font.clone(), Color32::LIGHT_GRAY);
    p.text(Pos2::new(c.x - r, axes.max.y + 4.0), egui::Align2::LEFT_TOP, format!("{:.1} px", -half), font, Color32::LIGHT_GRAY);
}

impl crate::app::AstroTApp {
    fn dither_outcome(&mut self, ui: &Ui, id: u64) -> Option<Option<Result<std::sync::Arc<Value>, String>>> {
        let line = ui.data(|d| d.get_temp::<String>(crate::regioncanvas::line_id(id)))?;
        Some(self.analysis_of(ui, id, None, line))
    }

    pub(crate) fn dither_report(&mut self, ui: &mut Ui, rect: Rect, id: u64) {
        let Some(Some(Ok(d))) = self.dither_outcome(ui, id) else { return };
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            egui::ScrollArea::vertical().id_salt(("dither.report", id)).max_height(rect.height()).auto_shrink([false, false]).aside(ui, |ui| {
                ui.set_width(rect.width() - 10.0);
                ui.add_space(4.0);
                let scale = d["scale"].as_f64();
                let px = |v: &Value| {
                    let v = num(v);
                    scale.map_or(format!("{v:.2} px"), |k| format!("{v:.2} px ({:.2}\")", v * k))
                };
                let pct = |v: &Value| format!("{:.0}%", 100.0 * num(v));
                if d["is_walking"].as_bool().unwrap_or(false) {
                    qt::group(ui, "", |ui| {
                        para(ui, crate::l10n::t("Walking noise pattern detected"), BAD, true);
                        para(
                            ui,
                            crate::l10n::t("The offsets form a near-linear track, so the fixed pattern noise will not be fully suppressed. Likely an unguided session with a polar alignment error or a drift: guide, dither in random directions, or spread the frames over several sessions."),
                            Color32::from_rgb(0xbb, 0xbb, 0xbb),
                            false,
                        );
                    });
                    ui.add_space(4.0);
                }
                if d["is_clustered"].as_bool().unwrap_or(false) {
                    qt::group(ui, "", |ui| {
                        para(ui, crate::l10n::t("Dither clustering detected"), WARN, true);
                        para(
                            ui,
                            crate::l10n::t("Too many frames share their position with their neighbours and with them their fixed pattern noise: dither every frame, or more often."),
                            Color32::from_rgb(0xbb, 0xbb, 0xbb),
                            false,
                        );
                    });
                    ui.add_space(4.0);
                }
                if !d["is_walking"].as_bool().unwrap_or(false) && !d["is_clustered"].as_bool().unwrap_or(false) {
                    qt::group(ui, "", |ui| para(ui, crate::l10n::t("Dither quality looks good"), FINE, true));
                    ui.add_space(4.0);
                }
                qt::group(ui, crate::l10n::t("Offsets"), |ui| {
                    pair(ui, "Frames", format!("{} / {}", num(&d["frames"]), num(&d["total"])));
                    pair(ui, "Meridian flips", format!("{}", num(&d["n_flip_transitions"])));
                    pair(ui, "RMS offset", px(&d["rms_offset"]));
                    pair(ui, "Mean offset", px(&d["mean_radius"]));
                    pair(ui, "Largest offset", px(&d["max_radius"]));
                    pair(ui, "Span in x", px(&d["span_x"]));
                    pair(ui, "Span in y", px(&d["span_y"]));
                    pair(ui, "Coverage", format!("{:.1} px\u{b2}", num(&d["coverage_px"])));
                });
                ui.add_space(4.0);
                qt::group(ui, crate::l10n::t("Steps"), |ui| {
                    pair(ui, "Mean step", px(&d["mean_step"]));
                    pair(ui, "Largest step", px(&d["max_step"]));
                    pair(ui, "Preferred direction", format!("{:.1}\u{b0}", num(&d["pref_dir"])));
                    pair(ui, "Distinct positions", format!("{}", num(&d["n_clusters"])));
                    pair(ui, "Frames per position", format!("{:.1}", num(&d["mean_cluster_size"])));
                    pair(ui, "Clustered fraction", pct(&d["clustered_frac"]));
                });
                ui.add_space(4.0);
                qt::group(ui, crate::l10n::t("Walking noise"), |ui| {
                    pair(ui, "Scatter linearity", format!("{:.2}", num(&d["linearity_ratio"])));
                    pair(ui, "Temporal drift", format!("{:+.3}", num(&d["temporal_drift_corr"])));
                    pair(ui, "Directional consistency", pct(&d["dir_consistency"]));
                });
            });
        });
    }

    pub(crate) fn dither_plots(&mut self, ui: &mut Ui, rect: Rect, id: u64) {
        let p = ui.painter().with_clip_rect(rect);
        let out = self.dither_outcome(ui, id);
        let d = match out {
            Some(Some(Ok(d))) => d,
            other => {
                p.rect_filled(rect, 2.0, PANE);
                let (text, colour) = match other {
                    None => ("Choose a registered sequence, then press Analyse.".to_string(), Color32::LIGHT_GRAY),
                    Some(Some(Err(e))) => (e.rsplit("`: ").next().unwrap_or(&e).to_string(), Color32::from_rgb(255, 160, 160)),
                    _ => ("Analysing\u{2026}".to_string(), Color32::LIGHT_GRAY),
                };
                let g = p.layout(crate::l10n::t_dyn(&text).to_string(), egui::FontId::proportional(14.0), colour, rect.width() - 40.0);
                p.galley(rect.center() - g.size() / 2.0, g, colour);
                return;
            }
        };
        let (x, y) = (list(&d["dx"]), list(&d["dy"]));
        let n = x.len();
        let gap = 8.0;
        let size = Vec2::new((rect.width() - gap) / 2.0, (rect.height() - gap) / 2.0);
        let cell =
            |c: usize, r: usize| Rect::from_min_size(rect.min + Vec2::new(c as f32 * (size.x + gap), r as f32 * (size.y + gap)), size);
        let font = egui::FontId::proportional(crate::theme::TEXT);
        // the offsets, from the first frame (dark) to the last
        let axes = pane(&p, cell(0, 0), "Offsets of the centre");
        let (at, half) = cloud(axes, &x, &y);
        crosshair(&p, axes, half);
        // a number is written where it covers no other number
        let mut written: Vec<Rect> = Vec::new();
        for k in 0..n {
            p.circle_filled(at(x[k], y[k]), 3.5, in_time(k, n));
            let number = (d["index"][k].as_u64().unwrap_or(0) + 1).to_string();
            let colour = Color32::from_rgb(150, 150, 160);
            let galley = p.layout_no_wrap(number, font.clone(), colour);
            let place = egui::Align2::CENTER_BOTTOM.anchor_size(at(x[k], y[k]) - Vec2::new(0.0, 4.0), galley.size());
            if !written.iter().any(|r| r.intersects(place)) {
                p.galley(place.min, galley, colour);
                written.push(place);
            }
        }
        // the path
        let axes = pane(&p, cell(1, 0), "Path");
        let (at, half) = cloud(axes, &x, &y);
        crosshair(&p, axes, half);
        for k in 1..n {
            let flip = d["flips"][k - 1].as_bool().unwrap_or(false);
            let c = if flip { FLIP } else { Color32::from_rgb(0x46, 0x5a, 0x78) };
            p.line_segment([at(x[k - 1], y[k - 1]), at(x[k], y[k])], Stroke::new(1.0, c));
        }
        for k in 0..n {
            p.circle_filled(at(x[k], y[k]), 2.5, in_time(k, n));
        }
        if n > 0 {
            p.circle_stroke(at(x[0], y[0]), 6.0, Stroke::new(2.0, FINE));
        }
        // the lengths of the steps
        let axes = pane(&p, cell(0, 1), "Lengths of the steps");
        let steps = list(&d["steps"]);
        let bins = (steps.len() / 2 + 1).clamp(8, 30);
        let (lo, hi) = (steps.iter().copied().fold(f64::INFINITY, f64::min), steps.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        if hi >= lo {
            let span = (hi - lo).max(1e-9);
            let mut counts = vec![0u32; bins];
            for s in &steps {
                counts[(((s - lo) / span * bins as f64) as usize).min(bins - 1)] += 1;
            }
            let top = counts.iter().copied().max().unwrap_or(1).max(1) as f32;
            let bw = axes.width() / bins as f32;
            for (k, c) in counts.iter().enumerate().filter(|(_, c)| **c > 0) {
                let xb = axes.min.x + k as f32 * bw;
                let bar =
                    Rect::from_min_max(Pos2::new(xb, axes.max.y - *c as f32 / top * axes.height()), Pos2::new(xb + bw - 1.0, axes.max.y));
                p.rect_filled(bar, 0.0, BAR);
            }
            let mean = num(&d["mean_step"]);
            let xm = axes.min.x + ((mean - lo) / span).clamp(0.0, 1.0) as f32 * axes.width();
            p.add(egui::Shape::dashed_line(&[Pos2::new(xm, axes.min.y), Pos2::new(xm, axes.max.y)], Stroke::new(1.5, MARK), 5.0, 4.0));
            let y0 = axes.max.y + 4.0;
            p.text(Pos2::new(axes.min.x, y0), egui::Align2::LEFT_TOP, format!("{lo:.1}"), font.clone(), Color32::LIGHT_GRAY);
            p.text(Pos2::new(axes.max.x, y0), egui::Align2::RIGHT_TOP, format!("{hi:.1} px"), font.clone(), Color32::LIGHT_GRAY);
            p.text(
                Pos2::new(axes.center().x, y0),
                egui::Align2::CENTER_TOP,
                format!("{} {mean:.1} px", crate::l10n::t("Mean")),
                font,
                MARK,
            );
        }
        // the directions of the steps
        let axes = pane(&p, cell(1, 1), "Directions of the steps");
        let c = axes.center();
        let radius = axes.width().min(axes.height()) / 2.0 - 4.0;
        for r in [0.5, 1.0] {
            p.circle_stroke(c, radius * r, Stroke::new(1.0, Color32::from_rgb(60, 60, 68)));
        }
        let mut counts = [0u32; 16];
        for a in list(&d["angles"]) {
            counts[((a / 22.5) as usize).min(15)] += 1;
        }
        let top = counts.iter().copied().max().unwrap_or(1).max(1) as f32;
        for (k, n) in counts.iter().enumerate().filter(|(_, n)| **n > 0) {
            let r = radius * *n as f32 / top;
            let mut pts = vec![c];
            for q in 0..=6 {
                let t = ((k as f32 + q as f32 / 6.0) * 22.5).to_radians();
                pts.push(c + Vec2::new(r * t.cos(), -r * t.sin()));
            }
            p.add(egui::Shape::convex_polygon(pts, BAR.gamma_multiply(0.85), Stroke::new(1.0, PANE)));
        }
        let t = num(&d["pref_dir"]).to_radians();
        let tip = c + Vec2::new((t.cos() * f64::from(radius)) as f32, (-t.sin() * f64::from(radius)) as f32);
        p.arrow(c, tip - c, Stroke::new(1.5, MARK));
    }
}
