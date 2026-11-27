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

//! The windows of the optics analysis: Sensor Tilt Analysis and Focal Plane Analysis. The
//! optics and the detection on the left with the report under them, the picture on the right.

use egui::{Color32, Ui};
use serde_json::{Value, json};

use crate::qt;
use crate::tstar_dialogs::{DialogCtx, Form};

const MAJOR: Color32 = Color32::from_rgb(0xe8, 0x5c, 0x4a);
const MINOR: Color32 = Color32::from_rgb(0xe0, 0x9a, 0x30);
const FINE: Color32 = Color32::from_rgb(0x5a, 0xb8, 0x70);
const DETAIL: Color32 = Color32::from_rgb(0xbb, 0xbb, 0xbb);
const NOTE: Color32 = Color32::from_rgb(0x90, 0x90, 0x90);

/// The analysis the window asked for.
fn line_id(id: u64) -> egui::Id {
    egui::Id::unique(("optics.line", id))
}

/// The picture the window shows.
fn map_id(id: u64) -> egui::Id {
    egui::Id::unique(("optics.map", id))
}

/// `Focal Plane Analysis`.
pub(crate) fn focal_plane_dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    dialog(f, ui, ctx, "focal_plane");
}

/// `Sensor Tilt Analysis`.
pub(crate) fn tilt_dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    dialog(f, ui, ctx, "tilt_analysis");
}

fn dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx, command: &'static str) {
    let id = f.id;
    f.mark("prefix");
    f.decimals.extend([("pixel", 2), ("focal", 1), ("aperture", 1), ("thresh", 1)]);
    f.ranges.extend([("pixel", 0.01, 50.0, 0.1), ("focal", 10.0, 20000.0, 10.0), ("aperture", 1.0, 5000.0, 1.0)]);
    // the optics of the header, or the values the analysis starts from
    let hints = ctx.hints.unwrap_or_default();
    for (key, hint, default) in [("pixel", hints.pixel_um, 4.8), ("focal", hints.focal_mm, 800.0), ("aperture", hints.aperture_mm, 100.0)] {
        if f.f(key) <= 0.0 {
            f.set(key, json!(hint.filter(|v| *v > 0.0).unwrap_or(default)));
        }
    }
    let h = (ui.available_height() - qt::ROW_H - 2.0 * qt::SPACING - ctx.reserve).max(260.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(360.0);
            ui.set_min_height(h);
            let top = ui.cursor().min.y;
            let lw = Form::form_width(
                ui,
                &["Pixel size (um):", "Focal length (mm):", "Aperture (mm):", "Detection threshold:", "Stars wanted:"],
            );
            qt::group(ui, crate::l10n::t("Optics"), |ui| {
                f.form_spin(ui, lw, "Pixel size (um):", "pixel");
                f.form_spin(ui, lw, "Focal length (mm):", "focal");
                f.form_spin(ui, lw, "Aperture (mm):", "aperture");
            });
            qt::group(ui, crate::l10n::t("Detection"), |ui| {
                f.form_spin(ui, lw, "Detection threshold:", "thresh");
                f.form_spin(ui, lw, "Stars wanted:", "stars");
            });
            let w = ui.available_width();
            let button = egui::Button::new(egui::RichText::new(crate::l10n::t("Analyse")).color(Color32::WHITE));
            if ui.add_enabled_ui(ctx.target.is_some(), |ui| ui.add_sized([w, qt::ROW_H], button)).inner.clicked() {
                let line = format!(
                    "{command} -pixel={} -focal={} -aperture={} -thresh={} -stars={} -maps=1400",
                    f.f("pixel"),
                    f.f("focal"),
                    f.f("aperture"),
                    f.f("thresh"),
                    f.f("stars").round() as i64
                );
                ui.data_mut(|d| d.insert_temp(line_id(id), line));
            }
            let left = (h - (ui.cursor().min.y - top)).max(60.0);
            let (area, _) = ui.allocate_exact_size(egui::vec2(w, left), egui::Sense::hover());
            f.notes.push(("optics_report", area));
        });
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            let mut left = h;
            if command == "focal_plane" {
                qt::row(ui, |ui| {
                    qt::label(ui, "Map:");
                    let mut cur = ui.data(|d| d.get_temp::<String>(map_id(id))).unwrap_or_else(|| "fwhm".into());
                    let list: Vec<(String, String)> = [
                        ("fwhm", "FWHM"),
                        ("ellipticity", "Ellipticity (1 - b/a)"),
                        ("orientation", "Orientation"),
                        ("ticks", "Axis ticks"),
                    ]
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .to_vec();
                    if qt::combo(ui, ("optics.map.combo", id), &mut cur, &list, 220.0) {
                        ui.data_mut(|d| d.insert_temp(map_id(id), cur));
                    }
                });
                left -= qt::ROW_H + qt::SPACING;
            }
            let (area, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), left.max(120.0)), egui::Sense::hover());
            f.notes.push(("optics_map", area));
        });
    });
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

/// A line of text that wraps.
pub(crate) fn para(ui: &mut Ui, text: &str, colour: Color32, strong: bool) {
    let t = egui::RichText::new(text).color(colour);
    let t = if strong { t.strong() } else { t };
    ui.add(egui::Label::new(t).wrap());
}

/// Two columns of a small table.
pub(crate) fn pair(ui: &mut Ui, name: &str, value: String) {
    qt::row(ui, |ui| {
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(egui::vec2(w * 0.52, qt::ROW_H), egui::Sense::hover());
        // a long name shrinks to its column
        let galley = [13.0, 12.0, 11.0, 10.0]
            .iter()
            .map(|s| ui.painter().layout_no_wrap(crate::l10n::t(name).to_string(), egui::FontId::proportional(*s), DETAIL))
            .find(|g| g.size().x <= r.width() - 4.0)
            .unwrap_or_else(|| {
                ui.painter().layout(crate::l10n::t(name).to_string(), egui::FontId::proportional(10.0), DETAIL, r.width() - 4.0)
            });
        ui.painter().galley(r.left_center() - egui::vec2(0.0, galley.size().y / 2.0), galley, DETAIL);
        ui.add(egui::Label::new(egui::RichText::new(value).color(Color32::WHITE)));
    });
}

fn with_error(v: f64, se: f64, sig: f64) -> String {
    format!("{v:.1} \u{b1} {se:.1} \u{b5}m ({sig:.1}\u{3c3})")
}

fn tilt_report(ui: &mut Ui, d: &Value) {
    let f = &d["defocus"];
    let names = ["Top Left", "Top Right", "Bottom Left", "Bottom Right"];
    qt::group(ui, crate::l10n::t("Corners against the centre"), |ui| {
        for (name, c) in names.iter().zip(f["corners"].as_array().into_iter().flatten()) {
            let se = c[1].as_f64().map_or(String::new(), |s| format!(" \u{b1} {s:.1}"));
            pair(ui, name, format!("{:.1}{se} \u{b5}m", (num(&c[0]) * 10.0).round() / 10.0 + 0.0));
        }
    });
    qt::group(ui, crate::l10n::t("Measured"), |ui| {
        pair(ui, "Tilt, corner to corner", with_error(num(&f["tilt_um"]), num(&f["tilt_se"]), num(&f["tilt_sig"])));
        pair(ui, "Curvature, centre to corner", with_error(num(&f["curvature_um"]), num(&f["curvature_se"]), num(&f["curvature_sig"])));
        pair(ui, "Baseline FWHM", format!("{:.2} \u{b5}m", num(&f["fwhm0_um"])));
        pair(ui, "Stars used", format!("{}", num(&f["n_used"])));
        pair(ui, "RMS residual", format!("{:.2} \u{b5}m", num(&f["rms_um"])));
        pair(ui, "Focal ratio", format!("f/{:.1}", num(&f["f_number"])));
    });
    let (penalty, sig) = (num(&f["penalty"]), num(&f["tilt_sig"]));
    if penalty < 0.05 {
        let text = format!(
            "Even taken at face value this tilt costs about {:.1} per cent on FWHM at the worst edge: not worth chasing.",
            100.0 * penalty
        );
        para(ui, &crate::l10n::t_dyn(&text), FINE, false);
    } else if sig < 3.0 {
        let text = format!(
            "This tilt is only {sig:.1} sigma from zero, consistent with no tilt at all. More stars, better seeing or a longer exposure would tighten it."
        );
        para(ui, &crate::l10n::t_dyn(&text), MINOR, false);
    }
    para(
        ui,
        crate::l10n::t("Which corner sits high and which low is not recoverable from a single image, only the size of the tilt is."),
        NOTE,
        false,
    );
}

fn focal_report(ui: &mut Ui, d: &Value) {
    for f in d["findings"].as_array().into_iter().flatten() {
        let colour = match f["severity"].as_str() {
            Some("major") => MAJOR,
            Some("minor") => MINOR,
            _ => FINE,
        };
        qt::group(ui, "", |ui| {
            para(ui, &crate::l10n::t_dyn(f["headline"].as_str().unwrap_or("")), colour, true);
            let detail: Vec<String> =
                f["detail"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|s| crate::l10n::t_dyn(s).to_string()).collect();
            para(ui, &detail.join(" "), DETAIL, false);
        });
        ui.add_space(4.0);
    }
    qt::group(ui, crate::l10n::t("Measured"), |ui| {
        if let Some(f) = d.get("defocus").filter(|v| !v.is_null()) {
            pair(ui, "Baseline FWHM", format!("{:.2} \u{b5}m", num(&f["fwhm0_um"])));
            pair(ui, "Tilt, corner to corner", with_error(num(&f["tilt_um"]), num(&f["tilt_se"]), num(&f["tilt_sig"])));
            pair(ui, "Curvature, centre to corner", with_error(num(&f["curvature_um"]), num(&f["curvature_se"]), num(&f["curvature_sig"])));
            pair(ui, "RMS residual", format!("{:.2} \u{b5}m", num(&f["rms_um"])));
            pair(ui, "Focal ratio", format!("f/{:.1}", num(&f["f_number"])));
        }
        pair(ui, "Stars used", format!("{}", num(&d["stars"])));
        pair(ui, "Too small to measure", format!("{}", num(&d["attrition"]["undersampled"])));
        pair(ui, "Frame covered by the stars", format!("{:.0}%", 100.0 * num(&d["coverage"])));
    });
    para(
        ui,
        crate::l10n::t(
            "Signs are not recoverable from a single frame: which side sits high, or whether the spacer is long or short, needs a second frame at a different spacing or one trial adjustment.",
        ),
        NOTE,
        false,
    );
}

impl crate::app::AstroTApp {
    /// The outcome of the analysis the window asked for, `None` before the first one.
    fn optics_outcome(&mut self, ui: &Ui, id: u64, target: Option<u64>) -> Option<Option<Result<std::sync::Arc<Value>, String>>> {
        let line = ui.data(|d| d.get_temp::<String>(line_id(id)))?;
        Some(self.analysis(ui, id, target?, line))
    }

    /// The report under the controls.
    pub(crate) fn optics_report(&mut self, ui: &mut Ui, rect: egui::Rect, id: u64, target: Option<u64>) {
        let Some(Some(Ok(d))) = self.optics_outcome(ui, id, target) else { return };
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            egui::ScrollArea::vertical().id_salt(("optics.report", id)).max_height(rect.height()).auto_shrink([false, false]).show(
                ui,
                |ui| {
                    ui.set_width(rect.width() - 10.0);
                    ui.add_space(4.0);
                    if d.get("findings").is_some() {
                        focal_report(ui, &d);
                    } else {
                        tilt_report(ui, &d);
                    }
                },
            );
        });
    }

    /// The picture: a map with its scale, or the axis ticks over the frame.
    pub(crate) fn optics_map(&mut self, ui: &mut Ui, rect: egui::Rect, id: u64, target: Option<u64>) {
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, 0.0, Color32::from_rgb(30, 30, 30));
        let say = |text: &str, colour: Color32| {
            let galley = p.layout(crate::l10n::t_dyn(text).to_string(), egui::FontId::proportional(14.0), colour, rect.width() - 60.0);
            p.galley(rect.center() - galley.size() / 2.0, galley, colour);
        };
        let d = match self.optics_outcome(ui, id, target) {
            None => {
                say("Press Analyse to measure the stars of the image.", Color32::LIGHT_GRAY);
                return;
            }
            Some(None) => {
                say("Analysing\u{2026}", Color32::LIGHT_GRAY);
                return;
            }
            Some(Some(Err(e))) => {
                let msg = e.rsplit("`: ").next().unwrap_or(&e).to_string();
                say(&msg, Color32::from_rgb(255, 160, 160));
                return;
            }
            Some(Some(Ok(d))) => d,
        };
        let tilt = d.get("findings").is_none();
        let shown = if tilt { "plane".into() } else { ui.data(|m| m.get_temp::<String>(map_id(id))).unwrap_or_else(|| "fwhm".into()) };
        let oriented = d.get("orientation").is_some();
        if matches!(shown.as_str(), "orientation" | "ticks") && !oriented {
            let n = &d["no_orientation"];
            let text = format!(
                "No orientation map: only {} of {} stars are elongated enough for their axis to mean anything.",
                num(&n["stars"]),
                num(&d["stars"])
            );
            say(&text, Color32::LIGHT_GRAY);
            return;
        }
        let key = if shown == "ticks" { "frame" } else { shown.as_str() };
        let Some(tex) = self.optics_texture(ui, id, key, &d) else { return };
        // the picture fitted to the pane, with room for its scale
        let (w, h) = (num(&d["width"]), num(&d["height"]));
        let bar_w = if shown == "ticks" { 0.0 } else { 86.0 };
        let foot = 24.0;
        let pane = egui::Rect::from_min_max(rect.min + egui::vec2(8.0, 8.0), rect.max - egui::vec2(8.0 + bar_w, 8.0 + foot));
        let s = (f64::from(pane.width()) / w).min(f64::from(pane.height()) / h);
        let img = egui::Rect::from_center_size(pane.center(), egui::vec2((w * s) as f32, (h * s) as f32));
        p.image(tex.id(), img, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        let font = egui::FontId::proportional(12.0);
        let foot_at = egui::pos2(rect.min.x + 8.0, rect.max.y - 8.0);
        let footnote = |text: String| {
            p.text(foot_at, egui::Align2::LEFT_BOTTOM, text, font.clone(), NOTE);
        };
        if shown == "ticks" {
            self.optics_ticks(&p, img, s, &d);
            footnote(
                crate::l10n::t(
                    "Cyan: the stars of each cell. Yellow: the nine regions of the frame, orange where the elongation is not significant.",
                )
                .to_string(),
            );
            return;
        }
        // the scale
        use astrot_ops::focal_plane::Palette;
        let corners: Vec<f64> = d["defocus"]["corners"].as_array().into_iter().flatten().map(|c| num(&c[0])).collect();
        let span = |v: &Value| (num(&v[0]), num(&v[1]));
        let (palette, (lo, hi), unit, decimals) = match shown.as_str() {
            "fwhm" => (Palette::Viridis, span(&d["fwhm_range"]), "\u{b5}m", 2),
            "ellipticity" => (Palette::Magma, span(&d["ell_range"]), "", 3),
            "orientation" => (Palette::Hue, (-90.0, 90.0), "\u{b0}", 0),
            _ => (
                Palette::Gray,
                (corners.iter().copied().fold(f64::INFINITY, f64::min), corners.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
                "\u{b5}m",
                1,
            ),
        };
        let bar = egui::Rect::from_min_max(egui::pos2(rect.max.x - bar_w, img.min.y), egui::pos2(rect.max.x - bar_w + 18.0, img.max.y));
        let steps = 256;
        let mut mesh = egui::Mesh::default();
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let [r, g, b] = palette.colour(t, 1.0);
            let y = bar.max.y - t * bar.height();
            for x in [bar.min.x, bar.max.x] {
                mesh.colored_vertex(egui::pos2(x, y), Color32::from_rgb(r, g, b));
            }
            if k > 0 {
                let i = 2 * k;
                mesh.add_triangle(i - 2, i - 1, i);
                mesh.add_triangle(i - 1, i + 1, i);
            }
        }
        p.add(egui::Shape::mesh(mesh));
        p.rect_stroke(bar, 0.0, egui::Stroke::new(1.0, Color32::from_rgb(0x70, 0x70, 0x70)), egui::StrokeKind::Outside);
        for k in 0..=4 {
            let t = f64::from(k) / 4.0;
            let y = bar.max.y - t as f32 * bar.height();
            let text = format!("{:.*} {unit}", decimals, lo + t * (hi - lo));
            p.text(egui::pos2(bar.max.x + 5.0, y), egui::Align2::LEFT_CENTER, text, font.clone(), Color32::LIGHT_GRAY);
        }
        footnote(match shown.as_str() {
            "fwhm" | "ellipticity" => {
                crate::l10n::t("Dimmed where the measurement is weak: near the limit of the sampling or outside the stars.").to_string()
            }
            "orientation" => {
                let o = &d["orientation"];
                crate::l10n::t_dyn(&format!(
                    "{} stars, typical error {:.0} degrees; cyan is horizontal, dark where the stars are round.",
                    num(&o["stars"]),
                    num(&o["sigma_deg"])
                ))
                .to_string()
            }
            _ => crate::l10n::t("The tilt plane of the sensor, against the centre of the frame.").to_string(),
        });
    }

    /// The axis ticks: the stars of each cell of the lattice, and the nine regions of the frame.
    fn optics_ticks(&self, p: &egui::Painter, img: egui::Rect, s: f64, d: &Value) {
        const MIN: f64 = 14.0;
        const GAIN: f64 = 420.0;
        let (w, h) = (num(&d["width"]), num(&d["height"]));
        let tick = |x: f64, y: f64, t: f64, length: f64, width: f64, c: Color32| {
            let at = img.min + egui::vec2((x * s) as f32, (y * s) as f32);
            let half = egui::vec2((0.5 * length * s * t.cos()) as f32, (0.5 * length * s * t.sin()) as f32);
            p.line_segment([at - half, at + half], egui::Stroke::new(((width * s) as f32).max(1.5), c));
        };
        let faded = |r: u8, g: u8, b: u8, a: f64| Color32::from_rgba_unmultiplied(r, g, b, a.clamp(0.0, 255.0) as u8);
        for c in d["orientation"]["cells"].as_array().into_iter().flatten() {
            let measured = c["measured"].as_bool().unwrap_or(false);
            let a = 70.0 + 185.0 * num(&c["confidence"]).clamp(0.0, 1.0);
            let colour = if measured { faded(0x19, 0xd9, 0xff, a) } else { faded(0x6f, 0x8f, 0xa0, a * 0.45) };
            tick(num(&c["x"]), num(&c["y"]), num(&c["theta"]), MIN + GAIN * num(&c["e"]), 2.2, colour);
        }
        for (k, z) in d["orientation"]["zones"].as_array().into_iter().flatten().enumerate() {
            let Some(e) = z["e"].as_f64().filter(|_| num(&z["n"]) > 0.0) else { continue };
            let (x, y) = (((k % 3) as f64 + 0.5) * w / 3.0, ((k / 3) as f64 + 0.5) * h / 3.0);
            let strong = num(&z["sig"]) >= 3.0;
            let (r, g, b) = if strong { (0xff, 0xd4, 0x00) } else { (0xff, 0x8c, 0x3a) };
            tick(x, y, num(&z["angle"]).to_radians(), MIN * 2.0 + GAIN * 1.7 * e, 4.2, faded(r, g, b, if strong { 255.0 } else { 130.0 }));
            let at = img.min + egui::vec2((x * s) as f32, ((y + w.min(h) / 22.0) * s) as f32);
            p.text(
                at,
                egui::Align2::CENTER_CENTER,
                format!("|e| = {e:.3}"),
                egui::FontId::proportional(12.0),
                faded(r, g, b, if strong { 255.0 } else { 150.0 }),
            );
        }
    }

    /// The texture of a picture of the analysis, made once per outcome.
    fn optics_texture(&mut self, ui: &Ui, id: u64, map: &str, d: &Value) -> Option<egui::TextureHandle> {
        use base64::Engine as _;
        let entry = self.analyses.get_mut(&id)?;
        if let Some((key, tex)) = entry.textures.get(map)
            && *key == entry.key
        {
            return Some(tex.clone());
        }
        let m = &d["maps"];
        let size = [m["w"].as_u64()? as usize, m["h"].as_u64()? as usize];
        let bytes = base64::engine::general_purpose::STANDARD.decode(m[map].as_str()?).ok()?;
        if bytes.len() != size[0] * size[1] * 3 {
            return None;
        }
        let picture = egui::ColorImage::from_rgb(size, &bytes);
        let tex = ui.ctx().load_texture(format!("optics.{id}.{map}"), picture, egui::TextureOptions::LINEAR);
        entry.textures.insert(map.to_string(), (entry.key.clone(), tex.clone()));
        Some(tex)
    }
}
