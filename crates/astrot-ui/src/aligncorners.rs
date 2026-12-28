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

//! The preview of Align Channels: the four corners of the colour image before and after the
//! alignment, where the shift between the channels shows most. The alignment is measured once in
//! the background; the sliders that move a channel by hand redraw the corners at once, and Align
//! writes the image they show.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use astrot_engine::{ChannelFit, ChannelMoves};
use egui::{Color32, Rect, Vec2};
use serde_json::{Value, json};

use crate::app::AstroTApp;
use crate::l10n::{t, t_dyn};
use crate::qt;

/// The side of the square shown of each corner, in pixels of the image.
const TILE: usize = 128;
/// The room between the two versions of a corner, and between two corners.
const LINE: usize = 2;
const GAP: usize = 14;
/// The farthest a slider moves a channel, in pixels.
const REACH: f64 = 5.0;
const CHANNELS: [&str; 3] = ["Red", "Green", "Blue"];

/// What the window draws: the picture of the corners and the words of the alignment.
#[derive(Clone, Default)]
struct Shown {
    picture: Option<egui::TextureHandle>,
    tile: [usize; 2],
    note: String,
    busy: bool,
}

/// A square of a corner, and the black and the white of each channel in it.
#[derive(Debug, Clone, Copy)]
struct Corner {
    area: [usize; 4],
    levels: [(f32, f32); 3],
}

/// The alignment measured for a window.
#[derive(Debug, Default)]
pub(crate) struct CornerRun {
    window: u64,
    key: String,
    job: Option<Receiver<Result<ChannelFit, String>>>,
    fit: Option<ChannelFit>,
    corners: Vec<Corner>,
    error: String,
    /// The moves of the picture drawn last.
    drawn: Option<ChannelMoves>,
}

/// Whether the window shows the corners.
pub(crate) fn shows(command: &str, values: &Value) -> bool {
    command == "align_views"
        && values.get("align_mode").and_then(Value::as_str) == Some("channels")
        && values.get("corners").and_then(Value::as_bool) == Some(true)
}

pub(crate) fn reference_of(values: &Value) -> usize {
    values.get("ref_channel").and_then(Value::as_str).and_then(|v| v.parse().ok()).filter(|c| *c < 3).unwrap_or(1)
}

pub(crate) fn method_of(values: &Value) -> &str {
    values.get("rgb_method").and_then(Value::as_str).unwrap_or("global")
}

/// The moves chosen in the window; the reference channel has none.
pub(crate) fn moves_of(values: &Value) -> ChannelMoves {
    let mut moves: ChannelMoves = values.get("adjust").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    moves[reference_of(values)] = [0.0; 3];
    moves
}

/// The sliders that move the two channels which are not the reference.
pub(crate) fn sliders(ui: &mut egui::Ui, values: &Value) -> Option<Value> {
    let (reference, mut moves) = (reference_of(values), moves_of(values));
    let before = moves;
    qt::group(ui, t("Adjust by Hand"), |ui| {
        for c in (0..3).filter(|c| *c != reference) {
            let rows = [
                ("%1, corners:", "Moves the channel outwards at the corners, and not at all in the centre"),
                ("%1, horizontal:", "Moves the whole channel to the right, or to the left with a negative value"),
                ("%1, vertical:", "Moves the whole channel up, or down with a negative value"),
            ];
            for (v, (label, tip)) in moves[c].iter_mut().zip(rows) {
                qt::row(ui, |ui| {
                    ui.label(egui::RichText::new(t(label).replace("%1", t(CHANNELS[c]))).color(Color32::WHITE)).on_hover_text(t(tip));
                    qt::value_slider(ui, v, (-REACH, REACH, 2, 0.05), " px");
                });
            }
        }
        qt::row(ui, |ui| {
            ui.add_enabled_ui(moves != ChannelMoves::default(), |ui| {
                if qt::button(ui, "Back to Zero", false).clicked() {
                    moves = ChannelMoves::default();
                }
            });
        });
    });
    (moves != before).then(|| json!(moves))
}

fn shown_id(id: u64) -> egui::Id {
    egui::Id::unique(("align.corners", id))
}

/// The right side of the window: the corners, their zoom bar and what the measure found.
pub(crate) fn canvas(ui: &mut egui::Ui, id: u64) {
    let s: Shown = ui.data(|d| d.get_temp(shown_id(id))).unwrap_or_default();
    ui.vertical(|ui| {
        let under = 4.0 * qt::ROW_H + 2.0 * qt::SPACING;
        let size = egui::vec2(ui.available_width(), (ui.available_height() - under).max(260.0));
        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(26, 26, 26));
        let painter = ui.painter().with_clip_rect(rect);
        if let Some(tex) = &s.picture {
            let full = tex.size_vec2();
            let fit = (rect.width() / full.x).min((rect.height() - 40.0) / full.y);
            let (zoom, shift) = crate::viewzoom::canvas_view(ui, id, &resp, full, fit, (0.5, 32.0), resp.drag_delta(), false);
            let at = Rect::from_center_size(rect.center() + shift, full * zoom);
            let uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            painter.image(tex.id(), at, uv, Color32::WHITE);
            // the name of each version, over the top corners and under the bottom ones
            let font = egui::FontId::proportional(crate::theme::TEXT);
            let [w, h] = s.tile.map(|v| v as f32);
            for (n, name) in ["Before", "After", "Before", "After"].into_iter().enumerate() {
                let x = (n as f32 + 0.5) * w + (n.div_ceil(2) * LINE + (n / 2) * (GAP - LINE)) as f32;
                for (y, align) in [(0.0, egui::Align2::CENTER_BOTTOM), (2.0 * h + GAP as f32, egui::Align2::CENTER_TOP)] {
                    painter.text(at.min + Vec2::new(x, y) * zoom, align, t(name), font.clone(), Color32::WHITE);
                }
            }
        }
        if s.busy {
            let time = ui.input(|i| i.time);
            crate::mdi::working_sign(&painter, rect, rect.center(), time, "Measuring the channels...", false);
            ui.ctx().request_repaint();
        }
        crate::viewzoom::canvas_bar(ui, id);
        ui.add(egui::Label::new(egui::RichText::new(&s.note).color(Color32::WHITE)).wrap());
    });
}

/// The value under which the part `q` of the samples falls.
fn part(sorted: &[f32], q: f64) -> f32 {
    sorted.get(((sorted.len() as f64 - 1.0) * q).round() as usize).copied().unwrap_or(0.0)
}

fn sorted(mut v: Vec<f32>) -> Vec<f32> {
    v.sort_unstable_by(f32::total_cmp);
    v
}

/// The square of each corner with the clearest stars: top left, top right, bottom left and
/// bottom right of the picture. The rows of the planes go from the bottom up.
fn find_corners(fit: &ChannelFit, reference: usize) -> Vec<Corner> {
    let (tw, th) = (TILE.min(fit.width / 2), TILE.min(fit.height / 2));
    if tw == 0 || th == 0 {
        return Vec::new();
    }
    let (rw, rh) = ((fit.width / 4).max(tw), (fit.height / 4).max(th));
    let places = |room: usize, tile: usize| (0..=(room - tile) / tile.div_ceil(2)).map(move |i| i * tile.div_ceil(2));
    [(false, true), (true, true), (false, false), (true, false)]
        .into_iter()
        .filter_map(|(right, top)| {
            // counted from the corner towards the centre
            let tiles: Vec<[usize; 4]> = places(rh, th)
                .flat_map(|dy| places(rw, tw).map(move |dx| (dx, dy)))
                .map(|(dx, dy)| {
                    let x = if right { fit.width - tw - dx } else { dx };
                    let y = if top { fit.height - th - dy } else { dy };
                    [x, y, tw, th]
                })
                .collect();
            let best = tiles.into_iter().enumerate().map(|(i, area)| {
                let v = sorted(fit.area_before(reference, area));
                // the first ones are nearer to the corner
                ((part(&v, 0.998) - part(&v, 0.5)) * if i == 0 { 1.2 } else { 1.0 }, area)
            });
            let (_, area) = best.max_by(|a, b| a.0.total_cmp(&b.0))?;
            let levels = [0, 1, 2].map(|c| {
                let v = sorted(fit.area_before(c, area));
                let (low, middle, high) = (part(&v, 0.05), part(&v, 0.5), part(&v, 0.998));
                (middle - 0.5 * (middle - low), high.max(middle + 1e-5))
            });
            Some(Corner { area, levels })
        })
        .collect()
}

/// The corners in two rows, each before and after: every channel takes the whole range, so that a
/// star is white where the three are together.
fn draw(fit: &ChannelFit, corners: &[Corner], moves: &ChannelMoves) -> egui::ColorImage {
    let [_, _, tw, th] = corners.first().map_or([0, 0, 1, 1], |c| c.area);
    let size = [4 * tw + 2 * LINE + GAP, 2 * th + GAP];
    let mut out = egui::ColorImage::filled(size, Color32::from_rgb(26, 26, 26));
    for (n, corner) in corners.iter().enumerate() {
        let (x0, y0) = ((n % 2) * (2 * tw + LINE + GAP), (n / 2) * (th + GAP));
        let versions: [[Vec<f32>; 3]; 2] =
            [[0, 1, 2].map(|c| fit.area_before(c, corner.area)), [0, 1, 2].map(|c| fit.area(c, corner.area, moves))];
        for (v, planes) in versions.iter().enumerate() {
            for y in 0..th {
                for x in 0..tw {
                    let i = (th - 1 - y) * tw + x;
                    let [r, g, b] = [0, 1, 2].map(|c| {
                        let (low, high) = corner.levels[c];
                        (((planes[c][i] - low) / (high - low)).clamp(0.0, 1.0).sqrt() * 255.0) as u8
                    });
                    out.pixels[(y0 + y) * size[0] + x0 + v * (tw + LINE) + x] = Color32::from_rgb(r, g, b);
                }
            }
        }
    }
    out
}

impl AstroTApp {
    /// Show Preview and Hide Preview: the window makes room for the corners, or gives it back.
    pub(crate) fn toggle_corners(&mut self, id: u64, values: &mut Value) {
        let on = values.get("corners").and_then(Value::as_bool) != Some(true);
        values["corners"] = json!(on);
        let [mdi_w, mdi_h] = self.state.mdi_size;
        let Some(w) = self.state.window_mut(id).filter(|w| !w.maximized) else { return };
        let before = w.rect;
        let size = if on { [1180.0_f32, 640.0] } else { [436.0, 480.0] };
        w.rect[2] = size[0].min((mdi_w - 20.0).max(before[2].min(size[0])));
        w.rect[3] = size[1].min((mdi_h - 20.0).max(before[3].min(size[1])));
        self.state.keep_centred(id, before);
    }

    /// Every frame of a window that shows the corners: measures the alignment when the image or the
    /// method has changed and draws them again when a channel is moved.
    pub(crate) fn refresh_corners(&mut self, ctx: &egui::Context, id: u64, values: &Value) {
        let doc = values.get("rgb_view").and_then(Value::as_u64).and_then(|d| self.session.doc(d));
        let (method, reference, moves) = (method_of(values), reference_of(values), moves_of(values));
        let key = doc.map(|d| format!("{} {} {method} {reference}", d.id, d.revision)).unwrap_or_default();
        if self.corners.window != id || self.corners.key != key {
            self.corners = CornerRun { window: id, key, ..Default::default() };
            match doc.map(|d| d.image.clone()) {
                None => self.corners.error = "Select a colour image.".into(),
                Some(img) => {
                    let (method, finder) = (method.to_string(), self.session.engine.starfinder);
                    let (tx, rx) = channel();
                    let repaint = ctx.clone();
                    let work = move || {
                        let done = astrot_core::catch_panic("rgbalign", || astrot_engine::channel_fit(&img, &method, reference, &finder));
                        let _ = tx.send(done.map_err(|e| e.to_string()));
                        repaint.request_repaint();
                    };
                    if !self.background_jobs {
                        work();
                        self.corners.job = Some(rx);
                    } else {
                        match std::thread::Builder::new().name("astrot-corners".into()).spawn(work) {
                            Ok(_) => self.corners.job = Some(rx),
                            Err(e) => self.corners.error = e.to_string(),
                        }
                    }
                }
            }
        }
        let run = &mut self.corners;
        if let Some(rx) = &run.job {
            match rx.try_recv() {
                Ok(Ok(fit)) => {
                    run.corners = find_corners(&fit, reference);
                    (run.fit, run.job) = (Some(fit), None);
                }
                Ok(Err(e)) => (run.error, run.job) = (e, None),
                Err(TryRecvError::Disconnected) => (run.error, run.job) = ("The tool stopped without a result.".into(), None),
                Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(50)),
            }
        }
        let mut shown = Shown { busy: run.job.is_some(), note: t_dyn(&run.error).into_owned(), ..Default::default() };
        if let Some(fit) = run.fit.as_ref().filter(|_| !run.corners.is_empty()) {
            let old: Option<Shown> = ctx.data(|d| d.get_temp(shown_id(id)));
            shown.picture = match old.and_then(|o| o.picture).filter(|_| run.drawn == Some(moves)) {
                Some(p) => Some(p),
                None => {
                    let look = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, ..egui::TextureOptions::LINEAR };
                    let picture = Arc::new(draw(fit, &run.corners, &moves));
                    run.drawn = Some(moves);
                    ctx.request_repaint();
                    Some(ctx.load_texture(format!("corners-{id}"), picture, look))
                }
            };
            shown.tile = [run.corners[0].area[2], run.corners[0].area[3]];
            shown.note = fit.messages.iter().map(|m| t_dyn(m).into_owned()).collect::<Vec<_>>().join("\n");
        }
        ctx.data_mut(|d| d.insert_temp(shown_id(id), shown));
    }

    /// Lets go of the channels held for a window that no longer shows them.
    pub(crate) fn drop_corners(&mut self, ctx: &egui::Context) {
        let id = self.corners.window;
        let kept = self
            .state
            .window(id)
            .is_some_and(|w| matches!(&w.kind, crate::state::WindowKind::Tool { command, values, .. } if shows(command, values)));
        if id != 0 && !kept {
            self.corners = CornerRun::default();
            ctx.data_mut(|d| d.remove::<Shown>(shown_id(id)));
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::state::WindowKind;

    #[test]
    fn align_writes_the_corners_the_preview_shows() {
        let (w, h) = (600usize, 400usize);
        let mut data = vec![0.1f32; w * h * 3];
        for (i, v) in data.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f32, (i / w % h) as f32);
            for (cx, cy) in [(60.0, 60.0), (540.0, 60.0), (60.0, 340.0), (540.0, 340.0)] {
                let red = if i < w * h { 2.0 } else { 0.0 };
                *v += 0.7 * (-((x - cx - red).powi(2) + (y - cy).powi(2)) / 6.0).exp();
            }
        }
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("rgb.fit", astrot_core::Image::from_planar(w, h, 3, data).unwrap(), None);
        app.show_doc(doc);
        let id = app.open_tool("align_views").unwrap();
        let mut values = json!({ "align_mode": "channels", "rgb_view": doc, "rgb_method": "radial", "ref_channel": "1" });
        app.toggle_corners(id, &mut values);
        assert!(shows("align_views", &values));
        let ctx = egui::Context::default();
        app.refresh_corners(&ctx, id, &values);
        assert_eq!(app.corners.corners.len(), 4);
        let coloured = |app: &AstroTApp, values: &Value| {
            let p = draw(app.corners.fit.as_ref().unwrap(), &app.corners.corners, &moves_of(values));
            let count = |x0: usize| {
                (0..p.size[1])
                    .flat_map(|y| (x0..x0 + TILE).map(move |x| (x, y)))
                    .filter(|(x, y)| {
                        let c = p.pixels[y * p.size[0] + x];
                        c.r().abs_diff(c.g()) > 60
                    })
                    .count()
            };
            (count(0), count(TILE + LINE))
        };
        let (before, after) = coloured(&app, &values);
        assert!(before > 20 && after == before, "four stars are too few to measure: {before} {after}");
        values["adjust"] = json!([[0.0, -2.0, 0.0], [3.0, 3.0, 3.0], [0.0, 0.0, 0.0]]);
        assert_eq!(moves_of(&values)[1], [0.0; 3], "the reference stays");
        app.refresh_corners(&ctx, id, &values);
        assert!(coloured(&app, &values).1 < 4, "{:?}", coloured(&app, &values));
        if let Some(WindowKind::Tool { values: v, .. }) = app.state.window_mut(id).map(|w| &mut w.kind) {
            *v = values.clone();
        }
        app.drop_corners(&ctx);
        assert_eq!(app.corners.window, id, "still shown");
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.align_run(ui, id, &values));
        out.textures_delta.clear();
        let img = &app.session.doc(doc).unwrap().image;
        let (r, g) = (img.plane(0).unwrap(), img.plane(1).unwrap());
        let worst = r.iter().zip(g).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(worst < 0.02, "{worst}");
        // the step opens again from the history with its moves, and new ones take their place
        let first = img.data().to_vec();
        app.pump_history();
        app.edit_step(doc, 1).unwrap();
        let window = app.history_edit.unwrap().window;
        let Some(WindowKind::Tool { command, values: v, .. }) = app.state.window(window).map(|w| w.kind.clone()) else { panic!("no tool") };
        assert_eq!((command.as_str(), method_of(&v), reference_of(&v)), ("align_views", "radial", 1));
        assert_eq!(moves_of(&v), moves_of(&values));
        let run = |app: &mut AstroTApp, values: &Value| {
            ctx.run_ui(egui::RawInput::default(), |ui| app.align_run(ui, window, values)).textures_delta.clear();
        };
        let mut other = v.clone();
        other["align_mode"] = json!("views");
        run(&mut app, &other);
        assert!(app.history_edit.is_some(), "the other mode does not touch the step");
        let mut half = v.clone();
        half["adjust"] = json!([[0.0, -1.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]]);
        run(&mut app, &half);
        assert!(app.history_edit.is_none() && app.state.window(window).is_none());
        let d = app.session.doc(doc).unwrap();
        assert!(d.undo.len() == 1 && d.image.data() != first);
        app.restore_steps(doc).unwrap();
        assert!(app.session.doc(doc).unwrap().image.data() == first);
        app.close_window(id);
        app.drop_corners(&ctx);
        assert!(app.corners.fit.is_none());
    }
}
