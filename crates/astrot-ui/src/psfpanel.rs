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
// This file is derived from or incorporates code from Seti Astro Suite
// Pro (https://github.com/setiastro/setiastrosuitepro), Copyright (C)
// 2024-2026 Franklin Marek (Seti Astro), licensed under GPL-3.0.  Modified
// by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The PSF Viewer: the histogram of the sizes or of the fluxes of the stars, the median star
//! (smooth, or at its true pixels) and the table of the statistics.

use egui::{Color32, Pos2, Rect, Stroke, Ui, Vec2};
use serde_json::{Value, json};

use crate::qt;
use crate::tstar_dialogs::{DialogCtx, Form};

const HFR: Color32 = Color32::from_rgb(255, 140, 0);
const FWHM: Color32 = Color32::from_rgb(80, 200, 80);
const MAJOR: Color32 = Color32::from_rgb(220, 60, 60);
const MINOR: Color32 = Color32::from_rgb(80, 120, 220);
const CROSS: Color32 = Color32::from_rgb(0, 160, 180);
const PANE: Color32 = Color32::from_rgb(30, 30, 40);

fn flag_id(id: u64, name: &str) -> egui::Id {
    egui::Id::unique(("psfview", id, name.to_string()))
}

fn flag(ui: &Ui, id: u64, name: &str) -> bool {
    ui.data(|d| d.get_temp::<bool>(flag_id(id, name))).unwrap_or(false)
}

/// `PSF Viewer`.
pub(crate) fn psf_viewer_dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    let h = (ui.available_height() - 4.0 * qt::ROW_H - 8.0 * qt::SPACING - 100.0 - ctx.reserve).max(170.0);
    ui.horizontal_top(|ui| {
        let w = ui.available_width();
        let star = (w * 0.34).min(h).max(150.0);
        let (hist, _) = ui.allocate_exact_size(Vec2::new(w - star - qt::SPACING, h), egui::Sense::hover());
        f.notes.push(("psf_histogram", hist));
        let (area, _) = ui.allocate_exact_size(Vec2::new(star, h), egui::Sense::hover());
        f.notes.push(("psf_star", area));
    });
    let (table, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0 * 20.0), egui::Sense::hover());
    f.notes.push(("psf_table", table));
    qt::row(ui, |ui| {
        let toggle = |ui: &mut Ui, name: &str, text: &str, w: f32| {
            let on = flag(ui, id, name);
            let b = egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(Color32::WHITE)).selected(on);
            if ui.add_sized([w, qt::ROW_H], b).clicked() {
                ui.data_mut(|d| d.insert_temp(flag_id(id, name), !on));
            }
        };
        toggle(ui, "flux", "Flux histogram", 150.0);
        toggle(ui, "log", "Logarithmic axis", 150.0);
        qt::label(ui, "Click the star for its true pixels.");
    });
    qt::row(ui, |ui| {
        f.check(ui, "Automatic threshold", "auto");
        let auto = f.b("auto");
        ui.add_enabled_ui(!auto, |ui| {
            qt::label(ui, "Detection threshold:");
            ui.scope(|ui| {
                ui.set_width(200.0);
                f.slider(ui, "thresh");
            });
            f.spin(ui, "thresh", 64.0);
        });
        ui.add_enabled_ui(auto, |ui| {
            qt::label(ui, "Stars wanted:");
            f.spin(ui, "stars", 90.0);
        });
    });
    qt::row(ui, |ui| {
        qt::label(ui, "Median star:");
        f.mark("out");
        let mut text = f.s("out");
        let edit = egui::TextEdit::singleline(&mut text).hint_text(crate::l10n::t("psf.fit")).margin(egui::Margin::symmetric(4, 3));
        if ui.add_sized([(ui.available_width() - 150.0 - qt::SPACING).max(60.0), qt::ROW_H], edit).changed() {
            f.set("out", json!(text));
        }
        let b = egui::Button::new(egui::RichText::new(crate::l10n::t("Save as Kernel")).color(Color32::WHITE));
        if ui
            .add_enabled_ui(ctx.target.is_some() && !f.s("out").trim().is_empty(), |ui| ui.add_sized([140.0, qt::ROW_H], b))
            .inner
            .clicked()
        {
            f.action = Some("psf_save");
        }
    });
    // the detection follows the values, once the mouse leaves them alone
    if !ui.input(|i| i.pointer.any_down()) {
        let line = if f.b("auto") {
            format!("psf_viewer -auto=on -stars={} -list", f.f("stars").round() as i64)
        } else {
            format!("psf_viewer -thresh={} -list", f.f("thresh"))
        };
        ui.data_mut(|d| d.insert_temp(crate::regioncanvas::line_id(id), line));
    }
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

/// An ellipse about `c`, its axes turned by `t`.
fn ellipse(p: &egui::Painter, c: Pos2, a: f32, b: f32, t: f64, colour: Color32) {
    let (s, k) = (t.sin() as f32, t.cos() as f32);
    let pts: Vec<Pos2> = (0..64)
        .map(|i| {
            let u = i as f32 * std::f32::consts::TAU / 64.0;
            let (x, y) = (a * u.cos(), b * u.sin());
            c + Vec2::new(x * k - y * s, x * s + y * k)
        })
        .collect();
    p.add(egui::Shape::closed_line(pts, Stroke::new(1.8, colour)));
}

impl crate::app::AstroTApp {
    fn psf_outcome(&mut self, ui: &Ui, id: u64, target: Option<u64>) -> Option<Option<Result<std::sync::Arc<Value>, String>>> {
        let line = ui.data(|d| d.get_temp::<String>(crate::regioncanvas::line_id(id)))?;
        Some(self.analysis(ui, id, target?, line))
    }

    /// The histogram of the sizes or of the fluxes.
    pub(crate) fn psf_histogram(&mut self, ui: &mut Ui, rect: Rect, id: u64, target: Option<u64>) {
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, 2.0, Color32::from_rgb(28, 28, 32));
        let out = self.psf_outcome(ui, id, target);
        let d = match out {
            Some(Some(Ok(d))) => d,
            other => {
                let text = match other {
                    None => "No image selected.".to_string(),
                    Some(Some(Err(e))) => e.rsplit("`: ").next().unwrap_or(&e).to_string(),
                    _ => "Analysing\u{2026}".to_string(),
                };
                p.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    crate::l10n::t_dyn(&text),
                    egui::FontId::proportional(14.0),
                    Color32::LIGHT_GRAY,
                );
                return;
            }
        };
        let (flux, log) = (flag(ui, id, "flux"), flag(ui, id, "log"));
        let data: Vec<f64> = d[if flux { "flux_list" } else { "hfr_list" }].as_array().into_iter().flatten().map(num).collect();
        let max = data.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let min = data.iter().copied().fold(f64::INFINITY, f64::min);
        let (mut low, high) = if flux { (min, max) } else { (0.0, max.max(1e-6)) };
        let log = log && high > low.max(1e-9);
        if log {
            low = low.max(1e-4);
        }
        let bins = 50usize;
        // the position of a value along the axis
        let along = |v: f64| if log { (v.max(low).log10() - low.log10()) / (high.log10() - low.log10()) } else { (v - low) / (high - low) };
        let mut counts = vec![0u32; bins];
        for v in data.iter().filter(|v| **v >= low && **v <= high) {
            counts[((along(*v) * bins as f64) as usize).min(bins - 1)] += 1;
        }
        let top = counts.iter().copied().max().unwrap_or(0).max(1) as f32;
        let axes = Rect::from_min_max(rect.min + Vec2::new(12.0, 28.0), rect.max - Vec2::new(12.0, 24.0));
        let font = egui::FontId::proportional(12.0);
        let title = format!(
            "{}: {}",
            crate::l10n::t(if flux { "Flux" } else { "Half flux radius (px)" }),
            crate::l10n::t_dyn(&format!("{} stars at {} sigma, {} detected", num(&d["stars"]), num(&d["sigma"]), num(&d["detected"])))
        );
        p.text(Pos2::new(rect.center().x, rect.min.y + 6.0), egui::Align2::CENTER_TOP, title, font.clone(), Color32::WHITE);
        let bw = axes.width() / bins as f32;
        for (k, c) in counts.iter().enumerate().filter(|(_, c)| **c > 0) {
            let x = axes.min.x + k as f32 * bw;
            let y = axes.max.y - *c as f32 / top * axes.height();
            let bar = Rect::from_min_max(Pos2::new(x, y), Pos2::new(x + bw - 1.0, axes.max.y));
            p.rect_filled(bar, 0.0, Color32::from_rgb(0x4a, 0x90, 0xd9));
        }
        p.line_segment([axes.left_bottom(), axes.right_bottom()], Stroke::new(1.5, Color32::LIGHT_GRAY));
        for k in 0..=5 {
            let t = f64::from(k) / 5.0;
            let v = if log { 10f64.powf(low.log10() + t * (high.log10() - low.log10())) } else { low + t * (high - low) };
            let x = axes.min.x + t as f32 * axes.width();
            let anchor = match k {
                0 => egui::Align2::LEFT_TOP,
                5 => egui::Align2::RIGHT_TOP,
                _ => egui::Align2::CENTER_TOP,
            };
            p.line_segment([Pos2::new(x, axes.max.y), Pos2::new(x, axes.max.y + 4.0)], Stroke::new(1.0, Color32::LIGHT_GRAY));
            let text = if log { format!("{v:.3}") } else { format!("{v:.2}") };
            p.text(Pos2::new(x, axes.max.y + 6.0), anchor, text, font.clone(), Color32::LIGHT_GRAY);
        }
    }

    /// The median star.
    pub(crate) fn psf_star(&mut self, ui: &mut Ui, rect: Rect, id: u64, target: Option<u64>) {
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, 2.0, PANE);
        let Some(Some(Ok(d))) = self.psf_outcome(ui, id, target) else { return };
        let stamp: Vec<f64> = d["stamp"].as_array().into_iter().flatten().map(num).collect();
        let side = num(&d["stamp_side"]) as usize;
        let has_stamp = side > 0 && stamp.len() == side * side;
        if ui.interact(rect, flag_id(id, "star"), egui::Sense::click()).clicked() {
            let on = flag(ui, id, "pixels");
            ui.data_mut(|m| m.insert_temp(flag_id(id, "pixels"), !on));
        }
        let pixels = has_stamp && flag(ui, id, "pixels");
        let (a, b, t) = (num(&d["a"]).max(0.1), num(&d["b"]).max(0.1), num(&d["theta"]));
        let (fwhm, hfr) = (num(&d["fwhm"]).max(0.5), num(&d["hfr"]).max(0.5));
        let n = rect.width().min(rect.height());
        let c = rect.center();
        // screen points per pixel of the frame
        let scale = if pixels { ((n - 20.0) / side as f32).floor().max(1.0) } else { ((n * 0.16) / a.max(b) as f32).max(2.0) };
        let shown = if pixels { side } else { 200 };
        let key = if pixels { "pixels" } else { "smooth" };
        let Some(entry) = self.analyses.get_mut(&id) else { return };
        let cached = entry.textures.get(key).filter(|(k, _)| *k == entry.key).map(|(_, t)| t.clone());
        let tex = cached.unwrap_or_else(|| {
            let gray: Vec<u8> = if pixels {
                let (lo, hi) = stamp.iter().copied().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
                let inv = (hi - lo).max(1e-12);
                stamp.iter().map(|v| (((v - lo) / inv).clamp(0.0, 1.0) * 255.0) as u8).collect()
            } else {
                // a gaussian whose axes are 0.16 of the picture, as it is drawn
                let k = 0.16 * shown as f64 / a.max(b);
                let (ct, st) = (t.cos(), t.sin());
                let half = shown as f64 / 2.0;
                let mut g = Vec::with_capacity(shown * shown);
                for yi in 0..shown {
                    let y = yi as f64 - half;
                    for xi in 0..shown {
                        let x = xi as f64 - half;
                        let (xr, yr) = (x * ct + y * st, -x * st + y * ct);
                        let v = (-0.5 * ((xr / (a * k)).powi(2) + (yr / (b * k)).powi(2))).exp();
                        g.push((v.clamp(0.0, 1.0) * 255.0) as u8);
                    }
                }
                g
            };
            let options = if pixels { egui::TextureOptions::NEAREST } else { egui::TextureOptions::LINEAR };
            let t = ui.ctx().load_texture(format!("psfview.{id}.{key}"), egui::ColorImage::from_gray([shown, shown], &gray), options);
            entry.textures.insert(key.to_string(), (entry.key.clone(), t.clone()));
            t
        });
        let extent = if pixels { scale * side as f32 } else { n };
        let img = Rect::from_center_size(c, Vec2::splat(extent));
        p.image(tex.id(), img, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        if pixels && scale >= 4.0 {
            for k in 0..=side {
                let o = k as f32 * scale;
                let line = Stroke::new(1.0, Color32::from_rgb(70, 70, 85));
                p.line_segment([img.min + Vec2::new(o, 0.0), img.min + Vec2::new(o, extent)], line);
                p.line_segment([img.min + Vec2::new(0.0, o), img.min + Vec2::new(extent, o)], line);
            }
        }
        p.line_segment([Pos2::new(img.min.x, c.y), Pos2::new(img.max.x, c.y)], Stroke::new(1.0, CROSS));
        p.line_segment([Pos2::new(c.x, img.min.y), Pos2::new(c.x, img.max.y)], Stroke::new(1.0, CROSS));
        let q = (b / a) as f32;
        for (size, colour) in [(hfr, HFR), (fwhm, FWHM)] {
            let r = size as f32 / 2.0 * scale;
            ellipse(&p, c, r, r * q, t, colour);
        }
        let arm = if pixels { 2.0 } else { 2.4 };
        let dir = Vec2::new(t.cos() as f32, t.sin() as f32);
        let major = dir * a as f32 * scale * arm;
        let minor = Vec2::new(-dir.y, dir.x) * b as f32 * scale * arm;
        p.line_segment([c - major, c + major], Stroke::new(2.0, MAJOR));
        p.line_segment([c - minor, c + minor], Stroke::new(2.0, MINOR));
        let font = egui::FontId::proportional(12.0);
        for (k, (name, colour)) in [("Major axis", MAJOR), ("Minor axis", MINOR), ("FWHM", FWHM), ("HFR", HFR)].iter().enumerate() {
            p.text(rect.min + Vec2::new(8.0, 8.0 + 15.0 * k as f32), egui::Align2::LEFT_TOP, crate::l10n::t(name), font.clone(), *colour);
        }
        let foot = if pixels {
            format!("{side} x {side} px, FWHM {fwhm:.2} px")
        } else {
            format!("{} {:.3}", crate::l10n::t("Eccentricity"), num(&d["eccentricity"]))
        };
        p.text(rect.left_bottom() + Vec2::new(8.0, -6.0), egui::Align2::LEFT_BOTTOM, foot, font, Color32::LIGHT_GRAY);
    }

    /// Median, smallest, largest and standard deviation of each quantity.
    pub(crate) fn psf_table(&mut self, ui: &mut Ui, rect: Rect, id: u64, target: Option<u64>) {
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, 2.0, Color32::from_rgb(28, 28, 32));
        let Some(Some(Ok(d))) = self.psf_outcome(ui, id, target) else { return };
        let stats: Vec<&Value> = d["stats"].as_array().into_iter().flatten().collect();
        let head = 150.0f32;
        let cw = (rect.width() - head) / stats.len().max(1) as f32;
        let font = egui::FontId::proportional(13.0);
        let row_h = rect.height() / 5.0;
        for (r, name) in ["Median", "Minimum", "Maximum", "Standard deviation"].iter().enumerate() {
            let y = rect.min.y + (r as f32 + 1.5) * row_h;
            p.text(
                Pos2::new(rect.min.x + 8.0, y),
                egui::Align2::LEFT_CENTER,
                crate::l10n::t(name),
                font.clone(),
                Color32::from_rgb(0xbb, 0xbb, 0xbb),
            );
            for (c, s) in stats.iter().enumerate() {
                let x = rect.min.x + head + (c as f32 + 0.5) * cw;
                p.text(Pos2::new(x, y), egui::Align2::CENTER_CENTER, format!("{:.3}", num(&s["values"][r])), font.clone(), Color32::WHITE);
            }
        }
        for (c, s) in stats.iter().enumerate() {
            let x = rect.min.x + head + (c as f32 + 0.5) * cw;
            let name = match s["name"].as_str().unwrap_or("") {
                "eccentricity" => "Eccentricity",
                "theta" => "Angle",
                "flux" => "Flux",
                "a" => "Major axis",
                "b" => "Minor axis",
                other => other,
            };
            p.text(Pos2::new(x, rect.min.y + 0.5 * row_h), egui::Align2::CENTER_CENTER, crate::l10n::t(name), font.clone(), Color32::WHITE);
        }
        for r in 1..5 {
            let y = rect.min.y + r as f32 * row_h;
            p.line_segment([Pos2::new(rect.min.x, y), Pos2::new(rect.max.x, y)], Stroke::new(1.0, Color32::from_rgb(50, 50, 56)));
        }
    }
}
