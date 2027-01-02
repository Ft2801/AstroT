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
// This file is an original work of AstroT.
// -----------------------------------------------------------------------------

//! The image of a window on which regions are drawn with the mouse (a box, an ellipse, a freehand
//! outline, the box of the background), and the windows built on it: SNR Tool and Magnitude Tool.

use crate::qt::QuietScroll;
use egui::{Color32, Pos2, Rect, Stroke, Ui, Vec2};
use serde_json::{Value, json};

use crate::opticsview::{pair, para};
use crate::qt;
use crate::tstar_dialogs::{DialogCtx, Form};

const TARGET: Color32 = Color32::from_rgb(0x30, 0xe0, 0x60);
const BACKGROUND: Color32 = Color32::from_rgb(0xff, 0xd7, 0x00);

/// A region as the parameters hold it, in pixels of the frame as it is held.
#[derive(Debug, Clone, PartialEq)]
enum Shape {
    Box([f64; 4]),
    Ellipse([f64; 4]),
    Path(Vec<[f64; 2]>),
}

impl Shape {
    fn parse(text: &str) -> Option<Shape> {
        let numbers = |s: &str| -> Option<Vec<f64>> { s.split(',').map(|v| v.trim().parse().ok()).collect() };
        if let Some(rest) = text.trim().strip_prefix("path:") {
            let p: Option<Vec<[f64; 2]>> = rest.split(';').map(|q| <[f64; 2]>::try_from(numbers(q)?).ok()).collect();
            return p.filter(|p| p.len() >= 3).map(Shape::Path);
        }
        let (ellipse, rest) = text.trim().strip_prefix("ellipse:").map_or((false, text), |r| (true, r));
        let v = <[f64; 4]>::try_from(numbers(rest)?).ok()?;
        (v[2] > 0.0 && v[3] > 0.0).then_some(if ellipse { Shape::Ellipse(v) } else { Shape::Box(v) })
    }

    fn text(&self) -> String {
        match self {
            Shape::Box(v) => format!("{:.0},{:.0},{:.0},{:.0}", v[0], v[1], v[2], v[3]),
            Shape::Ellipse(v) => format!("ellipse:{:.0},{:.0},{:.0},{:.0}", v[0], v[1], v[2], v[3]),
            Shape::Path(p) => format!("path:{}", p.iter().map(|q| format!("{:.1},{:.1}", q[0], q[1])).collect::<Vec<_>>().join(";")),
        }
    }

    /// The outline.
    fn outline(&self) -> Vec<[f64; 2]> {
        match self {
            Shape::Box([x, y, w, h]) => vec![[*x, *y], [x + w, *y], [x + w, y + h], [*x, y + h]],
            Shape::Ellipse([x, y, w, h]) => (0..72)
                .map(|k| {
                    let t = f64::from(k) * std::f64::consts::TAU / 72.0;
                    [x + w / 2.0 * (1.0 + t.cos()), y + h / 2.0 * (1.0 + t.sin())]
                })
                .collect(),
            Shape::Path(p) => p.clone(),
        }
    }
}

/// The tool the mouse draws with, `box`, `ellipse`, `free` or `bg`.
fn tool_id(id: u64) -> egui::Id {
    egui::Id::unique(("region.tool", id))
}

/// A region just drawn: the parameter and its text.
fn drawn_id(id: u64) -> egui::Id {
    egui::Id::unique(("region.drawn", id))
}

/// The points of the drag in progress.
fn drag_id(id: u64) -> egui::Id {
    egui::Id::unique(("region.drag", id))
}

/// Whether the last calculation is asked again.
pub(crate) fn line_id(id: u64) -> egui::Id {
    egui::Id::unique(("region.line", id))
}

/// The toolbar of the canvas and its area; takes in what was drawn since the last frame.
fn canvas(f: &mut Form, ui: &mut Ui, keys: [&'static str; 2], h: f32) {
    let id = f.id;
    if let Some((key, text)) = ui.data_mut(|d| d.remove_temp::<(usize, String)>(drawn_id(id))) {
        f.set(keys[key], json!(text));
        ui.data_mut(|d| d.remove::<String>(egui::Id::unique(("tstar.text", id, keys[key].to_string()))));
    }
    qt::row(ui, |ui| {
        let mut cur = ui.data(|d| d.get_temp::<String>(tool_id(id))).unwrap_or_else(|| "box".into());
        let list: Vec<(String, String)> =
            [("box", "Target: box"), ("ellipse", "Target: ellipse"), ("free", "Target: freehand"), ("bg", "Background box")]
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .to_vec();
        if qt::combo(ui, ("region.tool.combo", id), &mut cur, &list, 190.0) {
            ui.data_mut(|d| d.insert_temp(tool_id(id), cur));
        }
        if qt::button(ui, "Find background", false).clicked() {
            // nothing given: the command looks for it
            f.set(keys[1], json!(""));
        }
        if qt::button(ui, "Clear", false).clicked() {
            f.set(keys[0], json!(""));
            f.set(keys[1], json!(""));
        }
    });
    let (area, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), (h - 2.0 * (qt::ROW_H + qt::SPACING)).max(120.0)), egui::Sense::hover());
    f.notes.push(("region_canvas", area));
    let [out, inn, fit, one] = crate::viewzoom::canvas_bar(ui, id);
    f.notes.extend([("zoom_out", out), ("zoom_in", inn), ("zoom_fit", fit), ("zoom_1", one)]);
}

/// The button of the calculation, as wide as its column.
fn wide_button(ui: &mut Ui, text: &str, on: bool) -> bool {
    let w = ui.available_width();
    let b = egui::Button::new(egui::RichText::new(crate::l10n::t(text)).color(Color32::WHITE));
    ui.add_enabled_ui(on, |ui| ui.add_sized([w, qt::ROW_H], b)).inner.clicked()
}

/// A region as an editable text.
fn region_row(f: &mut Form, ui: &mut Ui, lw: f32, label: &str, key: &'static str, hint: &str) {
    f.mark(key);
    f.form_row(ui, lw, label, |f, ui| {
        let mut text = f.s(key);
        let edit = egui::TextEdit::singleline(&mut text).hint_text(crate::l10n::t(hint)).margin(egui::Margin::symmetric(4, 3));
        if ui.add_sized([ui.available_width().max(40.0), qt::ROW_H], edit).changed() {
            f.set(key, json!(text));
        }
    });
}

/// `SNR Tool`.
pub(crate) fn snr_dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    let h = (ui.available_height() - qt::ROW_H - 2.0 * qt::SPACING - ctx.reserve).max(300.0);
    ui.horizontal_top(|ui| {
        let left = (ui.available_width() - 400.0 - qt::column_extra(ui) - qt::SPACING).max(260.0);
        ui.vertical(|ui| {
            ui.set_width(left);
            canvas(f, ui, ["roi", "bg"], h);
        });
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            let top = ui.cursor().min.y;
            let lw = Form::form_width(ui, &["Target:", "Background:", "Background box:"]);
            qt::group(ui, crate::l10n::t("Regions"), |ui| {
                region_row(f, ui, lw, "Target:", "roi", "Draw it on the image");
                region_row(f, ui, lw, "Background:", "bg", "Found automatically");
                f.form_spin(ui, lw, "Background box:", "bgbox");
            });
            let ready = ctx.target.is_some() && Shape::parse(&f.s("roi")).is_some();
            if wide_button(ui, "Calculate", ready) {
                let line = format!("snr_tool \"-roi={}\" \"-bg={}\" -bgbox={}", f.s("roi"), f.s("bg"), f.f("bgbox").round() as i64);
                ui.data_mut(|d| d.insert_temp(line_id(id), line));
            }
            let rest = (h - (ui.cursor().min.y - top)).max(80.0);
            let (area, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), rest), egui::Sense::hover());
            f.notes.push(("snr_report", area));
        });
    });
}

fn kept_id() -> egui::Id {
    egui::Id::unique("region.kept.names")
}

/// The names of the kept regions, read again every two seconds.
fn kept_names(ui: &Ui) -> Vec<String> {
    let now = ui.input(|i| i.time);
    if let Some((t, names)) = ui.data(|d| d.get_temp::<(f64, Vec<String>)>(kept_id()))
        && now - t < 2.0
    {
        return names;
    }
    let names = astrot_engine::kept_region_names();
    ui.data_mut(|d| d.insert_temp(kept_id(), (now, names.clone())));
    names
}

/// `Magnitude Tool`.
pub(crate) fn magnitude_dialog(f: &mut Form, ui: &mut Ui, ctx: &DialogCtx) {
    let id = f.id;
    f.mark("out");
    f.mark("pixscale");
    f.decimals.extend([("sigma", 1), ("clip", 1), ("sys", 2)]);
    let h = (ui.available_height() - qt::ROW_H - 2.0 * qt::SPACING - ctx.reserve).max(340.0);
    ui.horizontal_top(|ui| {
        let left = (ui.available_width() - 400.0 - qt::column_extra(ui) - qt::SPACING).max(260.0);
        ui.vertical(|ui| {
            ui.set_width(left);
            canvas(f, ui, ["region", "bg"], h);
        });
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            let top = ui.cursor().min.y;
            let lw = Form::form_width(
                ui,
                &["Object region:", "Background:", "Background box:", "Detection sigma:", "Zero point clip:", "Systematic floor (mag):"],
            );
            // the form scrolls; Measure and the report stay in view (a line of hint before a measure)
            let measured = ui.data(|d| d.get_temp::<String>(line_id(id))).is_some();
            let mut asked = String::new();
            egui::ScrollArea::vertical()
                .id_salt(("mag.form", id))
                .max_height((h - if measured { 190.0 } else { 90.0 }).max(220.0))
                .auto_shrink([false, true])
                .aside(ui, |ui| {
                    ui.set_width(ui.available_width() - 10.0);
                    qt::group(ui, crate::l10n::t("Zero point"), |ui| {
                        f.form_combo(ui, lw, "Band:", "band");
                        region_row(f, ui, lw, "Catalog:", "cat", "auto, gaia, simbad, apass or a CSV file");
                        f.form_spin(ui, lw, "Detection sigma:", "sigma");
                        f.form_spin(ui, lw, "Zero point clip:", "clip");
                        f.form_spin(ui, lw, "Systematic floor (mag):", "sys");
                    });
                    qt::group(ui, crate::l10n::t("Regions"), |ui| {
                        region_row(f, ui, lw, "Object region:", "region", "Draw it on the image");
                        region_row(f, ui, lw, "Background:", "bg", "Found automatically");
                        f.form_spin(ui, lw, "Background box:", "bgbox");
                        f.check(ui, "Check the four quadrants", "quadrants");
                    });
                    // the regions kept on the sky, measured again on any solved image
                    let names = kept_names(ui);
                    let pick_id = egui::Id::unique(("region.kept", id));
                    qt::group(ui, crate::l10n::t("Regions on the sky"), |ui| {
                        let mut name = ui.data(|d| d.get_temp::<String>(pick_id)).unwrap_or_default();
                        qt::row(ui, |ui| {
                            let edit = egui::TextEdit::singleline(&mut name)
                                .hint_text(crate::l10n::t("Name of the region"))
                                .margin(egui::Margin::symmetric(4, 3));
                            ui.add_sized([(ui.available_width() - 80.0 - qt::SPACING).max(60.0), qt::ROW_H], edit);
                            let ready = ctx.target.is_some() && !name.trim().is_empty() && Shape::parse(&f.s("region")).is_some();
                            if ui.add_enabled_ui(ready, |ui| qt::button(ui, "Keep", false)).inner.clicked() {
                                asked = format!(" \"-save={}\"", name.trim());
                            }
                        });
                        qt::row(ui, |ui| {
                            let list: Vec<(String, String)> = names.iter().map(|n| (n.clone(), n.clone())).collect();
                            let w = (ui.available_width() - 2.0 * (80.0 + qt::SPACING)).max(60.0);
                            qt::combo_with_response(ui, ("region.kept.combo", id), &mut name, &list, w)
                                .1
                                .on_hover_text(crate::l10n::t("The areas kept with a name, to measure them on this image"));
                            let known = names.contains(&name);
                            if ui.add_enabled_ui(known && ctx.target.is_some(), |ui| qt::button(ui, "Measure", false)).inner.clicked() {
                                asked = format!(" \"-named={name}\"");
                            }
                            if ui.add_enabled_ui(known && ctx.target.is_some(), |ui| qt::button(ui, "Delete", false)).inner.clicked() {
                                f.action = Some("region_forget");
                                f.arg = Some(name.clone());
                                ui.data_mut(|d| d.remove::<(f64, Vec<String>)>(kept_id()));
                            }
                        });
                        ui.data_mut(|d| d.insert_temp(pick_id, name));
                    });
                    // `AAVSO Submission`: the last measurement as rows of the batch of the target
                    qt::group(ui, crate::l10n::t("AAVSO Submission"), |ui| {
                        let lw2 = Form::form_width(ui, &["STARID:", "Check star:", "Check mag:", "Filter:", "Airmass:", "JD:"]);
                        for (label, key, hint) in [
                            ("STARID:", "av_starid", "Name of the target"),
                            ("Check star:", "av_kname", "Suggested from the catalog"),
                            ("Check mag:", "av_kmag", "From the catalog"),
                            ("Filter:", "av_filter", "From the FILTER card (mono frames)"),
                            ("Airmass:", "av_airmass", "From the header"),
                            ("JD:", "av_jd", "From DATE-OBS, mid-exposure"),
                        ] {
                            f.mark(key);
                            f.form_row(ui, lw2, label, |f, ui| {
                                let mut text = f.values.get(key).and_then(Value::as_str).unwrap_or("").to_string();
                                let edit = egui::TextEdit::singleline(&mut text)
                                    .hint_text(crate::l10n::t(hint))
                                    .margin(egui::Margin::symmetric(4, 3));
                                let r = ui.add_sized([ui.available_width() - 8.0, qt::ROW_H], edit);
                                if key == "av_starid" && r.lost_focus() {
                                    text = astrot_core::names::object(&text);
                                    f.set(key, Value::String(text));
                                } else if r.changed() {
                                    f.set(key, Value::String(text));
                                }
                            });
                        }
                        let n = f.values.get("av_rows").and_then(Value::as_array).map_or(0, Vec::len);
                        qt::row(ui, |ui| {
                            if qt::button(ui, "Add Measurement \u{2192} AAVSO Batch", false).clicked() {
                                f.action = Some("aavso_add");
                            }
                            let label = format!("{} ({n})", crate::l10n::t("AAVSO Batch..."));
                            if ui.add_enabled_ui(n > 0, |ui| qt::button(ui, &label, false)).inner.clicked() {
                                let open = f.b("av_open");
                                f.set("av_open", Value::Bool(!open));
                            }
                        });
                        f.mark("av_open");
                        f.mark("av_rows");
                        f.mark("av_sel");
                        f.mark("av_obscode");
                        f.mark("av_out");
                        if f.b("av_open") && n > 0 {
                            aavso_batch(f, ui);
                        }
                    });
                });
            if wide_button(ui, "Measure", ctx.target.is_some()) || !asked.is_empty() {
                let line = format!(
                    "magnitude_measure -band={} -sigma={} -clip={} -sys={} \"-cat={}\" \"-region={}\" \"-bg={}\" -bgbox={}{}{asked}",
                    f.s("band"),
                    f.f("sigma"),
                    f.f("clip"),
                    f.f("sys"),
                    f.s("cat"),
                    f.s("region"),
                    f.s("bg"),
                    f.f("bgbox").round() as i64,
                    if f.b("quadrants") { " -quadrants" } else { "" }
                );
                ui.data_mut(|d| {
                    d.insert_temp(line_id(id), line);
                    d.remove::<(f64, Vec<String>)>(kept_id());
                });
            }
            let rest = (h - (ui.cursor().min.y - top)).max(80.0);
            let (area, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), rest), egui::Sense::hover());
            f.notes.push(("magnitude_report", area));
        });
    });
}

/// `_AavsoBatchDialog`: the rows of the batch, the selected ones deleted, the file of the target
/// written with the observer code.
fn aavso_batch(f: &mut Form, ui: &mut Ui) {
    let rows: Vec<Value> = f.values.get("av_rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut sel: Vec<bool> = f
        .values
        .get("av_sel")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|v| v.as_bool().unwrap_or(false)).collect())
        .unwrap_or_default();
    sel.resize(rows.len(), false);
    let cols = ["NAME", "DATE (JD)", "MAG", "MERR", "FILT", "KNAME", "KMAG", "AMASS"];
    let rows_area = egui::ScrollArea::both().id_salt(("aavso.rows", f.id)).auto_shrink([false, true]);
    rows_area.min_scrolled_height(110.0).max_height(150.0).show(ui, |ui| {
        let width = ui.available_width();
        let name_key = egui::Id::unique(("aavso.name_w", f.id));
        let name_w = qt::fill_column(ui, name_key);
        let grid = egui::Grid::new(("aavso.grid", f.id)).striped(true).show(ui, |ui| {
            ui.label("");
            for (i, c) in cols.into_iter().enumerate() {
                ui.horizontal(|ui| {
                    if i == 0 {
                        ui.set_min_width(name_w);
                    }
                    ui.label(egui::RichText::new(c).strong());
                });
            }
            ui.end_row();
            let n = |v: &Value, d: usize| v.as_f64().map_or("na".to_string(), |x| format!("{x:.d$}"));
            for (i, r) in rows.iter().enumerate() {
                ui.checkbox(&mut sel[i], "");
                for v in [
                    r["name"].as_str().unwrap_or("").to_string(),
                    n(&r["date_jd"], 5),
                    n(&r["mag"], 3),
                    n(&r["merr"], 3),
                    r["filt"].as_str().unwrap_or("").to_string(),
                    r["kname"].as_str().unwrap_or("").to_string(),
                    n(&r["kmag"], 3),
                    n(&r["amass"], 3),
                ] {
                    ui.label(v);
                }
                ui.end_row();
            }
        });
        qt::fill_column_end(ui, name_key, name_w, width - grid.response.rect.width());
    });
    f.set("av_sel", Value::Array(sel.iter().map(|b| Value::Bool(*b)).collect()));
    for (label, key, hint) in [("Observer code:", "av_obscode", "AAVSO observer code"), ("File:", "av_out", "target_aavso.txt")] {
        let lw = Form::form_width(ui, &["Observer code:", "File:"]);
        f.form_row(ui, lw, label, |f, ui| {
            let mut text = f.values.get(key).and_then(Value::as_str).unwrap_or("").to_string();
            let edit = egui::TextEdit::singleline(&mut text).hint_text(crate::l10n::t(hint)).margin(egui::Margin::symmetric(4, 3));
            if ui.add_sized([ui.available_width() - 8.0, qt::ROW_H], edit).changed() {
                f.set(key, Value::String(text));
            }
        });
    }
    qt::row(ui, |ui| {
        if qt::button(ui, "Delete Selected", false).clicked() {
            f.action = Some("aavso_delete");
        }
        if qt::button(ui, "Clear Batch", false).clicked() {
            f.action = Some("aavso_clear");
        }
    });
    // the export on a row of its own: the three buttons do not fit side by side
    qt::row(ui, |ui| {
        qt::right(ui, |ui| {
            if qt::button(ui, "Export AAVSO File...", false).clicked() {
                f.action = Some("aavso_batch_export");
            }
        });
    });
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

impl crate::app::AstroTApp {
    /// The outcome of the last calculation of a window with a region canvas.
    fn region_outcome(&mut self, ui: &Ui, id: u64, target: Option<u64>) -> Option<Option<Result<std::sync::Arc<Value>, String>>> {
        let line = ui.data(|d| d.get_temp::<String>(line_id(id)))?;
        Some(self.analysis(ui, id, target?, line))
    }

    /// The image of the window and the regions on it.
    pub(crate) fn region_canvas(&mut self, ui: &mut Ui, rect: Rect, id: u64, target: Option<u64>, values: &Value, keys: [&str; 2]) {
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, 0.0, Color32::from_rgb(20, 20, 20));
        let Some(doc) = target else { return };
        let Some((w, h, revision, flip)) =
            self.session.doc(doc).map(|d| (d.image.width(), d.image.height(), d.revision, !d.image.meta.display_top_down))
        else {
            return;
        };
        if w == 0 || h == 0 {
            return;
        }
        let (pw, ph) = Self::sample_canvas_proxy(w, h);
        let tex = self.defect_canvas_bg(ui, id, doc, revision, pw, ph);
        let (fw, fh) = (w as f32, h as f32);
        let fit = (rect.width() / fw).min(rect.height() / fh);
        let resp = ui.interact(rect, egui::Id::unique(("region.canvas", id)), egui::Sense::click_and_drag());
        // the wheel zooms about the pointer, the right and the middle button move the view
        let moved = resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle);
        let moved = if moved { resp.drag_delta() } else { Vec2::ZERO };
        let (s, pan) = crate::viewzoom::canvas_view(ui, id, &resp, Vec2::new(fw, fh), fit, (0.05, 40.0), moved, true);
        let origin = rect.center() + pan - Vec2::new(fw, fh) * s / 2.0;
        if let Some(tex) = tex {
            p.image(tex, Rect::from_min_size(origin, Vec2::new(fw, fh) * s), crate::theme::image_uv(!flip), Color32::WHITE);
        }
        let to_screen = |q: [f64; 2]| {
            let y = if flip { f64::from(fh) - q[1] } else { q[1] };
            origin + Vec2::new(q[0] as f32 * s, y as f32 * s)
        };
        let to_image = |q: Pos2| {
            let v = (q - origin) / s;
            let (x, y) = (f64::from(v.x.clamp(0.0, fw)), f64::from(v.y.clamp(0.0, fh)));
            [x, if flip { f64::from(fh) - y } else { y }]
        };
        let draw = |shape: &Shape, c: Color32| {
            // thin and dashed, as every selection drawn on an image, filled at 30 alpha in its colour
            let mut pts: Vec<Pos2> = shape.outline().into_iter().map(to_screen).collect();
            if pts.len() > 2 {
                crate::viewzoom::fill_polygon(&p, &pts, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 30));
            }
            if let Some(first) = pts.first().copied() {
                pts.push(first);
            }
            p.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0, c), 4.0, 2.0));
        };
        // the drag of the left button draws with the tool
        let tool = ui.data(|d| d.get_temp::<String>(tool_id(id))).unwrap_or_else(|| "box".into());
        let mut points: Vec<[f64; 2]> = ui.data(|d| d.get_temp(drag_id(id))).unwrap_or_default();
        let shape_of = |points: &[[f64; 2]]| -> Option<Shape> {
            let (a, b) = (points.first()?, points.last()?);
            if tool == "free" {
                return (points.len() >= 3).then(|| Shape::Path(points.to_vec()));
            }
            let (x0, x1) = (a[0].min(b[0]).floor(), a[0].max(b[0]).ceil());
            let (y0, y1) = (a[1].min(b[1]).floor(), a[1].max(b[1]).ceil());
            let v = [x0, y0, x1 - x0, y1 - y0];
            (v[2] >= 2.0 && v[3] >= 2.0).then_some(if tool == "ellipse" { Shape::Ellipse(v) } else { Shape::Box(v) })
        };
        let primary = egui::PointerButton::Primary;
        if resp.drag_started_by(primary) {
            points.clear();
            // the press, not where the drag was recognised
            if let Some(q) = ui.input(|i| i.pointer.press_origin()) {
                points.push(to_image(q));
            }
        }
        if resp.dragged_by(primary)
            && let Some(q) = resp.interact_pointer_pos()
        {
            let q = to_image(q);
            if points.last().is_none_or(|l| (l[0] - q[0]).abs() + (l[1] - q[1]).abs() > f64::from(1.0 / s)) {
                points.push(q);
            }
        }
        let drawing = !points.is_empty();
        if resp.drag_stopped_by(primary) {
            if let Some(shape) = shape_of(&points) {
                let key = usize::from(tool == "bg");
                ui.data_mut(|d| d.insert_temp(drawn_id(id), (key, shape.text())));
                ui.ctx().request_repaint();
            }
            points.clear();
        }
        ui.data_mut(|d| d.insert_temp(drag_id(id), points.clone()));
        let text = |k: &str| values.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        if let Some(shape) = Shape::parse(&text(keys[0])).filter(|_| !drawing || tool == "bg") {
            draw(&shape, TARGET);
        }
        // the background given, or the one the last calculation found
        let mut bg = text(keys[1]);
        if bg.trim().is_empty()
            && let Some(Some(Ok(d))) = self.region_outcome(ui, id, target)
        {
            bg = match (d["bg"].as_str(), d["object"]["background"].as_array()) {
                (Some(t), _) => t.to_string(),
                (_, Some(a)) => a.iter().map(|v| num(v).to_string()).collect::<Vec<_>>().join(","),
                _ => String::new(),
            };
        }
        if let Some(shape) = Shape::parse(&bg).filter(|_| !drawing || tool != "bg") {
            draw(&shape, BACKGROUND);
        }
        if let Some(shape) = shape_of(&points) {
            draw(&shape, if tool == "bg" { BACKGROUND } else { TARGET });
        }
    }

    /// What to show instead of the results, if they are not there.
    fn region_message(&self, ui: &Ui, rect: Rect, outcome: &Option<Option<Result<std::sync::Arc<Value>, String>>>, hint: &str) -> bool {
        let (text, colour) = match outcome {
            None => (hint.to_string(), Color32::LIGHT_GRAY),
            Some(None) => ("Analyzing\u{2026}".to_string(), Color32::LIGHT_GRAY),
            Some(Some(Err(e))) => (e.rsplit("`: ").next().unwrap_or(e).to_string(), Color32::from_rgb(255, 160, 160)),
            Some(Some(Ok(_))) => return false,
        };
        let p = ui.painter().with_clip_rect(rect);
        let galley = p.layout(crate::l10n::t_dyn(&text).to_string(), egui::FontId::proportional(13.0), colour, rect.width() - 12.0);
        p.galley(rect.min + egui::vec2(6.0, 12.0), galley, colour);
        true
    }

    /// The results of the SNR Tool: the values of each channel, the bars and the distributions.
    pub(crate) fn snr_report(&mut self, ui: &mut Ui, rect: Rect, id: u64, target: Option<u64>) {
        let out = self.region_outcome(ui, id, target);
        if self.region_message(ui, rect, &out, "Draw the target on the image, then press Calculate.") {
            return;
        }
        let Some(Some(Ok(d))) = out else { return };
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            egui::ScrollArea::vertical().id_salt(("snr.report", id)).max_height(rect.height()).auto_shrink([false, false]).aside(
                ui,
                |ui| {
                    ui.set_width(rect.width() - 12.0);
                    ui.add_space(4.0);
                    let channels: Vec<&Value> = d["values"].as_array().into_iter().flatten().collect();
                    for c in &channels {
                        let title = format!("{} {}", crate::l10n::t("Channel"), c["name"].as_str().unwrap_or(""));
                        qt::group(ui, &title, |ui| {
                            pair(ui, "SNR", format!("{:.3}  ({:.2} dB)", num(&c["snr"]), num(&c["db"])));
                            pair(ui, "Target median", format!("{:.6}", num(&c["signal"])));
                            pair(ui, "Background median", format!("{:.6}", num(&c["background"])));
                            pair(ui, "Background noise", format!("{:.6}", num(&c["noise"])));
                            pair(ui, "Object signal", format!("{:.6}", num(&c["so"])));
                        });
                        ui.add_space(4.0);
                    }
                    for c in &channels {
                        distribution(ui, c);
                        ui.add_space(6.0);
                    }
                },
            );
        });
    }

    /// The results of the Magnitude Tool.
    pub(crate) fn magnitude_report(&mut self, ui: &mut Ui, rect: Rect, id: u64, target: Option<u64>) {
        let out = self.region_outcome(ui, id, target);
        if self.region_message(ui, rect, &out, "Press Measure for the zero point; draw an object to measure it too.") {
            return;
        }
        let Some(Some(Ok(d))) = out else { return };
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            egui::ScrollArea::vertical().id_salt(("mag.report", id)).max_height(rect.height()).auto_shrink([false, false]).aside(
                ui,
                |ui| {
                    ui.set_width(rect.width() - 12.0);
                    ui.add_space(4.0);
                    let some = |v: &Value, n: usize| v.as_f64().map_or("N/A".to_string(), |x| format!("{x:.n$}"));
                    let names: &[&str] = if d["zero_points"].as_array().is_some_and(|a| a.len() == 3) { &["R", "G", "B"] } else { &[""] };
                    qt::group(ui, crate::l10n::t("Zero point"), |ui| {
                        pair(ui, "Stars", format!("{} / {}", num(&d["stars"]), num(&d["detected"])));
                        for (z, name) in d["zero_points"].as_array().into_iter().flatten().zip(names) {
                            pair(ui, &format!("{} {name}", crate::l10n::t("Zero point")), some(z, 4));
                        }
                        pair(ui, "Scatter", some(&d["zp_std"], 4));
                        pair(ui, "FWHM", format!("{} px", some(&d["fwhm"], 2)));
                        let crowding = &d["crowding"];
                        if num(&crowding[0]) >= 0.25 && num(&crowding[2]) >= 10.0 {
                            let text = format!(
                                "Dense field: {} of {} stars have a neighbor inside their background annulus.",
                                num(&crowding[1]),
                                num(&crowding[2])
                            );
                            para(ui, &crate::l10n::t_dyn(&text), Color32::from_rgb(0xe0, 0x9a, 0x30), false);
                        }
                    });
                    let o = &d["object"];
                    if o.is_null() {
                        return;
                    }
                    qt::group(ui, crate::l10n::t("Object"), |ui| {
                        let each = |v: &Value, k: usize| v[k].clone();
                        for (k, name) in names.iter().enumerate() {
                            let label = format!("{} {name}", crate::l10n::t("Magnitude"));
                            pair(
                                ui,
                                &label,
                                format!("{} \u{b1} {} (3\u{3c3})", some(&each(&o["mags"], k), 3), some(&each(&o["mag_err_3sigma"], k), 3)),
                            );
                        }
                        for (k, name) in names.iter().enumerate() {
                            let label = format!("{} {name}", crate::l10n::t("Surface brightness"));
                            pair(ui, &label, format!("{} mag/\"\u{b2}", some(&each(&o["surface_brightnesses"], k), 3)));
                        }
                        for (k, name) in names.iter().enumerate() {
                            let label = format!("{} {name}", crate::l10n::t("Sky brightness"));
                            pair(ui, &label, format!("{} mag/\"\u{b2}", some(&each(&o["sky_surface_brightnesses"], k), 3)));
                        }
                        pair(ui, "Area", format!("{} px", num(&o["area_px"])));
                        if let Some(a) = o["area_arcsec2"].as_f64() {
                            pair(ui, "Area on the sky", format!("{a:.1} \"\u{b2}"));
                        }
                        if let Some(b) = o["bortle_label"].as_str() {
                            pair(ui, "Estimated Bortle", crate::l10n::t(b).to_string());
                        }
                    });
                    let check = &o["robustness"];
                    if !check.is_null() {
                        qt::group(ui, crate::l10n::t("Surface brightness by background"), |ui| {
                            for row in check["rows"].as_array().into_iter().flatten() {
                                let name = match row["name"].as_str().unwrap_or("") {
                                    "primary" => "Primary",
                                    "top left" => "Top Left",
                                    "top right" => "Top Right",
                                    "bottom left" => "Bottom Left",
                                    _ => "Bottom Right",
                                };
                                pair(ui, name, format!("{} mag/\"\u{b2}", some(&row["surface_brightness"], 3)));
                            }
                            pair(ui, "Spread", format!("{} mag", some(&check["spread"], 3)));
                        });
                    }
                },
            );
        });
    }
}

/// The two distributions of a channel, the background under the object.
fn distribution(ui: &mut Ui, c: &Value) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 150.0), egui::Sense::hover());
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(rect, 2.0, Color32::from_rgb(28, 28, 32));
    let font = egui::FontId::proportional(crate::theme::TEXT);
    let title = format!("{} ({})", crate::l10n::t("Distributions"), c["name"].as_str().unwrap_or(""));
    p.text(egui::pos2(rect.center().x, rect.min.y + 4.0), egui::Align2::CENTER_TOP, title, font.clone(), Color32::WHITE);
    let axes = Rect::from_min_max(rect.min + egui::vec2(8.0, 24.0), rect.max - egui::vec2(8.0, 21.0));
    let of = |k: &str| -> Vec<f64> { c[k].as_array().into_iter().flatten().map(num).collect() };
    let (bg, obj) = (of("background_density"), of("object_density"));
    let top = bg.iter().chain(&obj).copied().fold(0.0, f64::max).max(1e-12);
    for (v, colour) in
        [(&bg, Color32::from_rgba_unmultiplied(0xff, 0xd7, 0x00, 110)), (&obj, Color32::from_rgba_unmultiplied(0x30, 0xe0, 0x60, 110))]
    {
        let bw = axes.width() / v.len().max(1) as f32;
        for (k, d) in v.iter().enumerate() {
            let x = axes.min.x + k as f32 * bw;
            let y = axes.max.y - (d / top) as f32 * axes.height();
            p.rect_filled(Rect::from_min_max(egui::pos2(x, y), egui::pos2(x + bw, axes.max.y)), 0.0, colour);
        }
    }
    let y = rect.max.y - 3.0;
    p.text(egui::pos2(axes.min.x, y), egui::Align2::LEFT_BOTTOM, format!("{:.4}", num(&c["lo"])), font.clone(), Color32::LIGHT_GRAY);
    p.text(egui::pos2(axes.max.x, y), egui::Align2::RIGHT_BOTTOM, format!("{:.4}", num(&c["hi"])), font, Color32::LIGHT_GRAY);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_reads_back_from_its_text() {
        for t in ["1,2,30,40", "ellipse:5,6,70,80", "path:1.0,2.0;3.0,4.0;5.0,6.0"] {
            assert_eq!(Shape::parse(t).expect("a shape").text(), t);
        }
        for t in ["", "0,0,0,0", "1,2,3", "path:1,2;3,4"] {
            assert!(Shape::parse(t).is_none(), "{t}");
        }
        assert_eq!(Shape::parse("0,0,10,10").expect("a box").outline().len(), 4);
    }
}
