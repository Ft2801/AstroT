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

use astrot_stretch::display::DisplayOptions;
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::app::{AstroTApp, Pending};
use crate::state::{SubWindow, WindowKind};
use crate::theme::PALETTE;

/// The `QPen(Qt::yellow, 2, Qt::DashLine)` of the selections and lassos drawn on an image: a pen
/// of 2 pixels of the frame, at least one pixel of the screen, dashes 4 and gaps 2 pen widths long.
fn selection_outline(p: &egui::Painter, pts: &[Pos2], zoom: f32) {
    let pen = (2.0 * zoom).max(1.0);
    p.extend(egui::Shape::dashed_line(pts, Stroke::new(pen, Color32::YELLOW), 4.0 * pen, 2.0 * pen));
}

/// Where the magnifier goes: below and to the right of the pointer, on the other side of it where
/// the window of the program ends, so it is always whole and never over the pointer.
fn lens_rect(cursor: Pos2, screen: Rect) -> Rect {
    const LENS: f32 = 120.0;
    const GAP: f32 = 18.0;
    let side = |at: f32, end: f32| if at + GAP + LENS > end { at - GAP - LENS } else { at + GAP };
    Rect::from_min_size(Pos2::new(side(cursor.x, screen.max.x), side(cursor.y, screen.max.y)), Vec2::splat(LENS))
}

/// `AnnotationOverlay::drawAnnotation`: a circle (centre and a point of the rim), a rectangle, an
/// arrow with 12 px heads at 30 degrees, or a 12 pt label, in the colour of the shape, 2 px wide.
/// The outlines are dashed, the arrows are not.
fn paint_shape(p: &egui::Painter, s: &crate::app::AnnotShape, a: Pos2, b: Pos2, zoom: f32) {
    let color = Color32::from_rgb(s.color[0], s.color[1], s.color[2]);
    let stroke = Stroke::new(2.0, color);
    let line = |pts: &[Pos2]| {
        if s.kind == 3 {
            p.add(egui::Shape::line(pts.to_vec(), stroke));
        } else {
            p.extend(egui::Shape::dashed_line(pts, stroke, 6.0, 4.0));
        }
    };
    match s.kind {
        1 => {
            let r = ((s.b[0] - s.a[0]).hypot(s.b[1] - s.a[1])) * zoom;
            let pts: Vec<Pos2> = (0..=64).map(|k| a + Vec2::angled(k as f32 / 64.0 * std::f32::consts::TAU) * r).collect();
            line(&pts);
        }
        2 => {
            let r = Rect::from_two_pos(a, b);
            line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()]);
        }
        3 => {
            line(&[a, b]);
            let angle = (b.y - a.y).atan2(b.x - a.x);
            let size = 12.0;
            for d in [-std::f32::consts::FRAC_PI_6, std::f32::consts::FRAC_PI_6] {
                line(&[b, b - Vec2::angled(angle + d) * size]);
            }
        }
        4 => {
            p.text(a, Align2::LEFT_BOTTOM, &s.text, FontId::proportional(16.0), color);
        }
        _ => {}
    }
}

/// `AnnotationOverlay::drawCompass`: at the chosen anchor (`compassAnchorInImage`, a margin of
/// h / 13), a red north arrow with a filled head and its "N", and a white east arm half as long
/// with its "E", the arm h / 20 image pixels long.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_compass(
    p: &egui::Painter,
    img_rect: Rect,
    zoom: f32,
    wcs: &astrot_core::wcs::Wcs,
    w: usize,
    h: usize,
    position: &str,
    flip: bool,
    pen: f32,
) {
    let (wf, hf) = (w as f64, h as f64);
    let margin = hf / 13.0;
    let anchor = match position {
        "Top Left" => [margin, margin],
        "Top Right" => [wf - margin, margin],
        "Bottom Left" => [margin, hf - margin],
        "Bottom Right" => [wf - margin, hf - margin],
        _ => [wf / 2.0, hf / 2.0],
    };
    // The corners are those of the screen.
    let anchor = if flip { [anchor[0], hf - anchor[1]] } else { anchor };
    let Some(world) = wcs.pixel_to_world(anchor) else { return };
    if 90.0 - world[1].abs() < 2.78e-3 {
        return;
    }
    let (Some(north), Some(east)) = (wcs.world_to_pixel(world[0], world[1] + 0.1), wcs.world_to_pixel(world[0] + 0.1, world[1])) else {
        return;
    };
    let to_screen = |q: [f64; 2]| {
        let y = if flip { hf - q[1] } else { q[1] };
        img_rect.min + Vec2::new(q[0] as f32, y as f32) * zoom
    };
    let c = to_screen(anchor);
    let dir_n = (to_screen(north) - c).normalized();
    let dir_e = (to_screen(east) - c).normalized();
    let len = (h as f32 / 20.0) * zoom;
    let font = FontId::proportional((len / 3.0) * 4.0 / 3.0);
    let perp = |d: Vec2| Vec2::new(-d.y, d.x);
    let red = Color32::RED;
    p.line_segment([c, c + dir_n * len], Stroke::new(pen, red));
    let tip = c + dir_n * len;
    let head = vec![tip, c + dir_n * (0.75 * len) - perp(dir_n) * (0.15 * len), c + dir_n * (0.75 * len) + perp(dir_n) * (0.15 * len)];
    p.add(egui::Shape::convex_polygon(head, red, Stroke::new(pen, red)));
    p.text(c + dir_n * (1.3 * len) + perp(dir_n) * (0.1 * len), Align2::CENTER_CENTER, "N", font.clone(), red);
    p.line_segment([c, c + dir_e * (len / 2.0)], Stroke::new(pen, Color32::WHITE));
    p.text(c + dir_e * len - perp(dir_e) * (0.1 * len), Align2::CENTER_CENTER, "E", font, Color32::WHITE);
}

/// `ImageBuffer::getAreaMean` averaged over the active channels: the mean of the pixels of
/// the rectangle `a`..`b` (image pixels).
fn area_mean(img: &astrot_core::Image, a: Pos2, b: Pos2, active: [bool; 3]) -> f64 {
    let (w, h) = (img.width(), img.height());
    let (x0, y0) = ((a.x.max(0.0) as usize).min(w), (a.y.max(0.0) as usize).min(h));
    let (x1, y1) = ((b.x.max(0.0) as usize).clamp(x0, w), (b.y.max(0.0) as usize).clamp(y0, h));
    let mono = img.channels() == 1;
    let (mut sum, mut count) = (0.0f64, 0usize);
    for (c, plane) in img.planes().enumerate() {
        if !mono && !active.get(c).copied().unwrap_or(false) {
            continue;
        }
        let (mut s, mut n) = (0.0f64, 0usize);
        for y in y0..y1 {
            for v in &plane[y * w + x0..y * w + x1] {
                s += f64::from(*v);
                n += 1;
            }
        }
        if n > 0 {
            sum += s / n as f64;
            count += 1;
        }
    }
    if count > 0 { (sum / count as f64).clamp(0.0, 1.0) } else { 0.0 }
}

/// What a drag of the left strip of an image window does when it is dropped (the reference's
/// `application/x-tstar-duplicate`, `-link` and `-adapt` drags).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StripKind {
    Duplicate,
    Link,
    Adapt,
}

/// `MainWindow::generateUniqueTitle`: "name" becomes "name (2)", "name (2)" becomes
/// "name (3)".
pub fn unique_title(base: &str) -> String {
    let base = crate::filedlg::without_extension(base);
    if let Some(open) = base.rfind(" (") {
        let tail = &base[open + 2..];
        if let Some(num) = tail.strip_suffix(')').and_then(|n| n.parse::<u64>().ok()) {
            return format!("{} ({})", &base[..open], num + 1);
        }
    }
    format!("{base} (2)")
}

/// `MainWindowCallbacks::buildChildTitle`: the parent title without its modified marker
/// and image extension, plus `suffix`.
pub fn child_title(parent: &str, suffix: &str) -> String {
    format!("{}{suffix}", crate::filedlg::without_extension(parent))
}

/// The mouse wheel of a frame, kept away from the windows under the top one at the pointer.
struct HeldWheel {
    smooth: Vec2,
    events: Vec<egui::Event>,
    raw_events: Vec<egui::Event>,
}

impl HeldWheel {
    fn is_wheel(e: &egui::Event) -> bool {
        matches!(e, egui::Event::MouseWheel { .. })
    }

    /// Takes the scroll of the frame (the smoothed delta the scroll areas read and the wheel
    /// events the image zoom reads) out of the input.
    fn take(ctx: &egui::Context) -> Self {
        ctx.input_mut(|i| {
            let smooth = std::mem::take(&mut i.smooth_scroll_delta);
            let (events, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut i.events).into_iter().partition(Self::is_wheel);
            i.events = rest;
            let (raw_events, raw_rest): (Vec<_>, Vec<_>) = std::mem::take(&mut i.raw.events).into_iter().partition(Self::is_wheel);
            i.raw.events = raw_rest;
            Self { smooth, events, raw_events }
        })
    }

    /// Puts it back for the windows drawn after.
    fn give_back(self, ctx: &egui::Context) {
        ctx.input_mut(|i| {
            i.smooth_scroll_delta += self.smooth;
            i.events.extend(self.events);
            i.raw.events.extend(self.raw_events);
        });
    }
}

/// The frames a dialog may grow in when it opens with less room than its content asks: two
/// columns sharing the width take half of each step, so the growth needs a few more frames.
const GROW_PASSES: u8 = 12;

/// The dialogs of a few rows and their buttons, which open as tall as their content.
fn is_compact(kind: &WindowKind) -> bool {
    matches!(kind, WindowKind::SaveOptions { .. } | WindowKind::Combine(_) | WindowKind::About)
}

/// A dialog whose size is always the size of its rows: it has no resize handles, it follows its
/// rows when they change, and past 95 % of the workspace it stops there and scrolls. The dialogs
/// with a preview or a table inside keep their handles, so the user can make them larger.
pub(crate) fn sized_by_content(kind: &WindowKind) -> bool {
    match kind {
        WindowKind::Tool { command, .. } => {
            !(crate::tstar_dialogs::previews_inside(command)
                || crate::tstar_dialogs::keeps_size(command)
                || matches!(command.as_str(), "create_mask" | "apply_mask" | "clahe"))
        }
        k => is_compact(k),
    }
}

/// Minimum MDI subwindow size (`CustomMdiSubWindow` FixedUI::minWindowWidth/Height).
pub const MIN_WINDOW_WIDTH: f32 = 250.0;
pub const MIN_WINDOW_HEIGHT: f32 = 350.0;

/// Minimum subwindow dimensions (width, height) tailored to the window's layout so split panels,
/// tables and preview canvases remain legible when resized.
fn min_window_size(kind: &WindowKind) -> [f32; 2] {
    match kind {
        WindowKind::Tool { command, .. } => crate::tstar_dialogs::min_size_for(command),
        WindowKind::Stacking(_) => [800.0, 460.0],
        WindowKind::PlanetStacking(_) => [740.0, 460.0],
        WindowKind::Preprocessing(_) => [860.0, 440.0],
        WindowKind::Registration(_) => [800.0, 460.0],
        WindowKind::ScriptRunner(_) => [580.0, 440.0],
        WindowKind::Bundles(_) => [600.0, 420.0],
        WindowKind::Compare(_) => [760.0, 480.0],
        WindowKind::AnimExport(_) => [800.0, 600.0],
        WindowKind::WebExport(_) => [900.0, 620.0],
        WindowKind::SurfaceMosaic(_) => [900.0, 560.0],
        WindowKind::Batch(_) => [820.0, 480.0],
        WindowKind::Nights(_) => [820.0, 480.0],
        WindowKind::SortFrames(_) => [860.0, 520.0],
        WindowKind::LightCurve(_) => [960.0, 620.0],
        WindowKind::Solar(_) => [560.0, 460.0],
        WindowKind::Moving(_) => [1000.0, 660.0],
        WindowKind::Period(_) => [960.0, 600.0],
        WindowKind::LiveStack(_) => [680.0, 440.0],
        WindowKind::SpectralViewer(_) => [580.0, 400.0],
        WindowKind::IsophoteViewer(_) => [620.0, 420.0],
        WindowKind::ScriptBrowser(_) => [480.0, 380.0],
        WindowKind::Palette { .. } | WindowKind::Settings { .. } => [440.0, 380.0],
        _ => [MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT],
    }
}

/// Size available to the image inside a window (rect minus border, title bar and left strip).
pub fn image_area_size(w: &SubWindow) -> Vec2 {
    let [cw, ch] = view_chrome();
    Vec2::new((w.rect[2] - cw).max(1.0), (w.rect[3] - ch).max(1.0))
}

/// Width and height of the frame around the image of an image window: the borders, the title
/// bar, the left strip and the 2 px gaps the viewer keeps from them (`image_content`).
pub fn view_chrome() -> [f32; 2] {
    let t = PALETTE;
    let bw = t.sub_border_width + 2.0;
    [2.0 * bw + t.sub_strip_width + 2.0, 2.0 * bw + t.title_bar_height + 2.0]
}

/// Nearest-neighbour proxy of at most `max_side` pixels on the long side (tool previews).
/// The stars of one revision of an image, set once the AstroSpike detection thread is done.
pub(crate) type SpikeDetection = std::sync::Arc<std::sync::OnceLock<Vec<astrot_ops::spikes::SpikeStar>>>;

/// The preview proxy of the VeraLux scripts (`prepare_preview_proxy`): every `int(1 / scale)`-th
/// row and column (`img[:, ::step, ::step]`) for a long side of [`PREVIEW_SIDE`] px, the frame itself when it
/// is smaller.
/// `ColorImage::from_rgba_unmultiplied` on every core: the same pixels, for the large frames of
/// the views and the previews.
pub(crate) fn color_image(size: [usize; 2], rgba: &[u8]) -> egui::ColorImage {
    let n = (size[0] * size[1]).min(rgba.len() / 4);
    let pixels = crate::parx::collect_range(n, |i| {
        let p = &rgba[i * 4..i * 4 + 4];
        egui::Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3])
    });
    egui::ColorImage::new(size, pixels)
}

/// The long side of the copy the previews of the tools are worked out on while the values move.
pub(crate) const PREVIEW_SIDE: usize = 2048;

pub(crate) fn veralux_proxy(img: &astrot_core::Image) -> Option<astrot_core::Image> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    let scale = PREVIEW_SIDE as f64 / w.max(h).max(1) as f64;
    if scale >= 1.0 {
        return Some(img.clone());
    }
    let step = ((1.0 / scale) as usize).max(1);
    let (ow, oh) = (w.div_ceil(step), h.div_ceil(step));
    let from = img.data();
    let data = crate::parx::collect_range(ow * oh * c, |i| {
        let (plane, y, x) = (i / (ow * oh), i / ow % oh, i % ow);
        from[plane * w * h + y * step * w + x * step]
    });
    img.with_data(ow, oh, c, data).ok()
}

pub(crate) fn proxy_image(img: &astrot_core::Image, max_side: usize) -> Option<astrot_core::Image> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if max_side == 0 {
        return None;
    }
    let step = w.max(h).div_ceil(max_side).max(1);
    if step == 1 {
        return Some(img.clone());
    }
    let (ow, oh) = (w / step, h / step);
    if ow == 0 || oh == 0 {
        return None;
    }
    let mut data = vec![0.0f32; ow * oh * c];
    let planes: Vec<&[f32]> = img.planes().collect();
    crate::parx::chunks_exact_mut_enum(&mut data, ow, |row, out| {
        let (plane, y) = (planes[row / oh], row % oh);
        let sy = (y * step) * w;
        for (x, slot) in out.iter_mut().enumerate() {
            *slot = plane[sy + x * step];
        }
    });
    img.with_data(ow, oh, c, data).ok()
}

/// A copy of `img` at most `max_side` px on its long side, each pixel the mean of the `step` x
/// `step` block it stands for (the stars stay in the copy, a sample of one pixel in `step` drops
/// most of them).
pub(crate) fn box_proxy(img: &astrot_core::Image, max_side: usize) -> Option<astrot_core::Image> {
    let (w, h, c) = (img.width(), img.height(), img.channels());
    if max_side == 0 {
        return None;
    }
    let step = w.max(h).div_ceil(max_side).max(1);
    if step == 1 {
        return Some(img.clone());
    }
    let (ow, oh) = (w / step, h / step);
    if ow == 0 || oh == 0 {
        return None;
    }
    let norm = 1.0 / (step * step) as f32;
    let mut data = vec![0.0f32; ow * oh * c];
    let planes: Vec<&[f32]> = img.planes().collect();
    crate::parx::chunks_mut_enum(&mut data[..], ow, |row, out| {
        let (plane, y) = (planes[row / oh], row % oh);
        for (x, v) in out.iter_mut().enumerate() {
            let mut sum = 0.0f32;
            for yy in y * step..(y + 1) * step {
                let line = &plane[yy * w + x * step..yy * w + (x + 1) * step];
                sum += line.iter().sum::<f32>();
            }
            *v = sum * norm;
        }
    });
    img.with_data(ow, oh, c, data).ok()
}

/// Nearest-neighbour proxy of a pixel mask using exactly the sampling grid of [`proxy_image`].
pub(crate) fn proxy_mask(mask: &[f32], width: usize, height: usize, max_side: usize) -> Option<Vec<f32>> {
    let pixels = width.checked_mul(height)?;
    if max_side == 0 || mask.len() != pixels {
        return None;
    }
    let step = width.max(height).div_ceil(max_side).max(1);
    if step == 1 {
        return Some(mask.to_vec());
    }
    let (ow, oh) = (width / step, height / step);
    if ow == 0 || oh == 0 {
        return None;
    }
    let mut proxy = vec![0.0f32; ow * oh];
    crate::parx::chunks_exact_mut_enum(&mut proxy, ow, |y, row| {
        let sy = (y * step) * width;
        for (x, slot) in row.iter_mut().enumerate() {
            *slot = mask[sy + x * step];
        }
    });
    Some(proxy)
}

/// The mask of a frame of `size` on `proxy`, a reduced copy of that frame.
fn mask_at(mask: &[f32], size: [usize; 2], proxy: &astrot_core::Image) -> Option<Vec<f32>> {
    let [w, h] = size;
    let (pw, ph) = (proxy.width(), proxy.height());
    if mask.len() != w * h || pw == 0 || ph == 0 {
        return None;
    }
    if (pw, ph) == (w, h) {
        return Some(mask.to_vec());
    }
    let step = (w.max(h) as f64 / pw.max(ph) as f64).round().max(1.0) as usize;
    let mut out = vec![0.0f32; pw * ph];
    crate::parx::chunks_exact_mut_enum(&mut out, pw, |y, row| {
        let sy = (y * step).min(h - 1) * w;
        for (x, slot) in row.iter_mut().enumerate() {
            *slot = mask[sy + (x * step).min(w - 1)];
        }
    });
    Some(out)
}

/// Commands whose tool window offers a live preview.
pub(crate) fn previewable(command: &str) -> bool {
    command.starts_with("veralux_")
        || matches!(
            command,
            "asinh"
                | "ghs"
                | "astro_stretch"
                | "mtf"
                | "scnr"
                | "clahe"
                | "banding_reduction"
                | "linear_defect"
                | "saturation"
                | "background_neutralization"
                | "recombine_luminance"
                | "astrospike"
                | "soft_proof"
                | "fx"
        )
}

/// Commands that preview directly over the MDI image. CLAHE follows the reference's separate
/// in-dialog preview canvas instead of temporarily replacing the main view.
/// Runs `f` in the pool of the work the window does not wait for (previews, counts and views
/// worked out on threads of their own). The counts the window waits for run in the other pool,
/// so they never queue behind a long job.
/// A preview on its way: the key of the values it belongs to and where it arrives.
pub(crate) type PreviewJob = (String, std::sync::mpsc::Receiver<Option<astrot_core::Image>>);

/// How long a preview is worked on before the view says so: the quick ones just change.
const PREVIEW_SIGN_DELAY: f64 = 0.15;

/// The sign over a picture that is being worked out: a turning arc with `text` under it, on the
/// dimmed picture or, with `dim` off, on a plate of its own that leaves the picture readable.
pub(crate) fn working_sign(p: &egui::Painter, area: Rect, c: Pos2, time: f64, text: &str, dim: bool) {
    let galley = p.layout_no_wrap(crate::l10n::t_dyn(text).into_owned(), FontId::proportional(crate::theme::TEXT), Color32::WHITE);
    if dim {
        p.rect_filled(area, CornerRadius::ZERO, Color32::from_black_alpha(110));
    } else {
        let plate = Vec2::new(galley.size().x.max(40.0) + 28.0, 76.0);
        p.rect_filled(Rect::from_center_size(c - Vec2::new(0.0, 2.0), plate), CornerRadius::same(6), Color32::from_black_alpha(150));
    }
    let turn = (time * 4.0) as f32;
    let pts: Vec<Pos2> = (0..=24)
        .map(|k| {
            let a = turn + k as f32 / 24.0 * std::f32::consts::PI * 1.5;
            c + Vec2::new(a.cos(), a.sin()) * 14.0 - Vec2::new(0.0, 14.0)
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(3.0, PALETTE.sub_border_active)));
    p.galley(c + Vec2::new(-galley.size().x / 2.0, 16.0 - galley.size().y / 2.0), galley, Color32::WHITE);
}

/// The middle of the widest part of `area` that `cover`, the window of the tool, leaves in sight
/// and that holds the sign; the middle of `area` when there is none.
fn uncovered_middle(area: Rect, cover: Option<Rect>) -> Pos2 {
    const SIGN: Vec2 = Vec2::new(200.0, 80.0);
    let Some(cover) = cover.filter(|c| c.intersects(area)) else { return area.center() };
    [
        Rect::from_min_max(area.min, Pos2::new(cover.min.x, area.max.y)),
        Rect::from_min_max(Pos2::new(cover.max.x, area.min.y), area.max),
        Rect::from_min_max(area.min, Pos2::new(area.max.x, cover.min.y)),
        Rect::from_min_max(Pos2::new(area.min.x, cover.max.y), area.max),
    ]
    .into_iter()
    .filter(|r| r.width() >= SIGN.x && r.height() >= SIGN.y)
    .max_by(|a, b| a.area().total_cmp(&b.area()))
    .map_or(area.center(), |r| r.center())
}

pub(crate) fn in_background<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    type Group = Option<std::sync::Arc<rayon::ThreadPool>>;
    static POOL: std::sync::Mutex<(usize, Group)> = std::sync::Mutex::new((0, None));
    // half the cores: the other half is free for the window, which never waits behind it
    let threads = (astrot_core::host::cores() / 2).max(1);
    let pool = {
        let mut kept = POOL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if kept.0 != threads {
            let made = rayon::ThreadPoolBuilder::new().num_threads(threads).thread_name(|i| format!("astrot-bg-{i}")).build();
            *kept = (threads, made.ok().map(std::sync::Arc::new));
        }
        kept.1.clone()
    };
    match pool {
        Some(pool) => pool.install(f),
        None => f(),
    }
}

/// The curve of a stretch tool shown on the view while its values move (see
/// [`AstroTApp::live_curves`]).
pub(crate) struct LiveCurve {
    pub tool: u64,
    pub key: String,
    /// One row of the 65536 levels per channel, through the tool.
    pub curve: std::sync::Arc<astrot_core::Image>,
    /// A small copy of the frame through the curve: the stretch of the view is read on it.
    pub sample: std::sync::Arc<astrot_core::Image>,
}

/// The tools whose preview is one curve per channel, each level on its own: on a large frame the
/// view draws the whole frame through the curve while the frame itself is worked out. A mask,
/// the luminance and chroma modes mix the pixels and wait for the frame.
fn curve_preview(command: &str, values: &serde_json::Value, channels: usize, masked: bool) -> bool {
    let text = |k: &str, default: &'static str| values.get(k).and_then(|v| v.as_str()).unwrap_or(default).to_string();
    match command {
        "mtf" => !masked,
        "curves" => !masked && (channels != 3 || !text("channels", "rgb").contains(['l', 'c'])),
        "ghs" => !masked && (channels != 3 || text("colour", "Independent") == "Independent"),
        _ => false,
    }
}

/// The tables of the view of `curve` drawn over a frame: the level of every channel through the
/// curve, then through the stretch of the view read on `sample`.
pub(crate) fn live_tables(curve: &astrot_core::Image, sample: &astrot_core::Image, opt: &DisplayOptions) -> Vec<Vec<u8>> {
    let view = astrot_stretch::display::tables(sample, opt);
    curve
        .planes()
        .enumerate()
        .map(|(c, levels)| {
            let table = &view[c.min(view.len().saturating_sub(1))];
            levels.iter().map(|&v| table.get(usize::from(astrot_stats::robust::word_of(v))).copied().unwrap_or(0)).collect()
        })
        .collect()
}

fn mdi_previewable(command: &str) -> bool {
    // AstroSpike draws on its own canvas only: the image changes on Apply, as in the reference.
    // Soft proof previews the print over the frame and writes it only on Apply.
    matches!(command, "asinh" | "ghs" | "astro_stretch" | "mtf" | "scnr" | "soft_proof" | "fx")
        || command.starts_with("veralux_")
        || (crate::tstar_dialogs::layout_for(command).is_some_and(|l| l.preview) && !crate::tstar_dialogs::previews_inside(command))
}

/// The frames a new dialog has to keep the same geometry before it is shown.
const SETTLE_STILL: u32 = 3;
/// A dialog is shown after this many frames even if its size has not held (a safety net).
const SETTLE_MAX: u32 = 60;

/// The geometry of a dialog over its first frames, while it fits its size to its rows.
#[derive(Clone, Copy, Default)]
struct WindowSettle {
    rect: [f32; 4],
    frames: u32,
    still: u32,
    done: bool,
}

/// Whether the dialog `id` is on show, and after how many hidden frames.
#[cfg(test)]
pub(crate) fn window_shown(ctx: &egui::Context, id: u64) -> Option<u32> {
    ctx.data(|d| d.get_temp::<WindowSettle>(egui::Id::unique(("window.settle", id)))).filter(|s| s.done).map(|s| s.frames)
}

/// The lines of the section `heading` of the guide (a `##` or `###` heading), up to the next
/// heading; `None` when the guide has no such section.
fn manual_section(heading: &str) -> Option<Vec<&'static str>> {
    let mut lines = crate::help_manual::MANUAL.lines();
    lines.find(|l| l.strip_prefix("### ").or_else(|| l.strip_prefix("## ")) == Some(heading))?;
    let body: Vec<&str> = lines.take_while(|l| !l.starts_with(['#', '@'])).filter(|l| !l.trim().is_empty()).collect();
    (!body.is_empty()).then_some(body)
}

/// The help of the windows the guide has no section for: a paragraph, then `- ` bullets.
const WINDOW_HELP_SAVE: [&str; 3] = [
    "Chooses how the image is written to the file picked in Save As.",
    "- **Bit Depth:** the depths the format can store; keep 32-bit float for the master of the work and 8 or 16 bits for publication.",
    "- **Format options:** the quality and the lossless choice of WebP, and the annotations burned into the picture when the Image Annotator is open.",
];
const WINDOW_HELP_SPECTRAL: [&str; 2] = [
    "Plots against the wavelength (nm) the curves used by SPCC: the spectrum of the white reference, the quantum efficiency of the sensor and the transmission of the filters.",
    "Choose the curves in the lists to compare them before running the calibration.",
];
const WINDOW_HELP_ISOPHOTE: [&str; 1] = [
    "Shows the profiles of the ellipses fitted by the Isophote Modeler against the semi-major axis: intensity, ellipticity and position angle, each on its own panel.",
];
const WINDOW_HELP_BROWSER: [&str; 2] = [
    "Browses the folders of the computer to open or save a file.",
    "Double-click a folder to enter it, pick a file or type its name, then confirm.",
];
const WINDOW_HELP_SETTINGS: [&str; 2] = [
    "The preferences of the application: general options, paths of the programs, models, stacking defaults and engine.",
    "The changes take effect only when you press OK; Cancel discards them.",
];
const WINDOW_HELP_MASK_PREVIEW: [&str; 2] = [
    "Shows in grayscale the mask that Create Mask is building, and updates it as soon as a control of that window changes.",
    "- **+ / - / Fit:** zoom the mask; the mouse wheel zooms too and a drag moves it.",
];

/// The name of a control without its note in brackets, in small letters.
fn plain_name(label: &str) -> String {
    label.split('(').next().unwrap_or(label).trim().trim_end_matches(':').trim().to_lowercase()
}

/// The controls named in bold by the lines of a help text; a line can name several of them, as in
/// "Red, Green, Blue" or "Loop and Format".
fn names_told(help: &str) -> Vec<String> {
    let mut names = Vec::new();
    for bold in help.split("**").skip(1).step_by(2) {
        names.push(plain_name(bold));
        let mut list = bold.to_string();
        for word in [" and ", " e ", " y ", " et ", " und ", " / "] {
            list = list.replace(word, ",");
        }
        names.extend(list.split(',').map(plain_name));
    }
    names
}

/// Whether a line of the guide only tells of controls among `named`, which have a text of their own.
fn told_below(line: &str, named: &[String]) -> bool {
    let bold = line.strip_prefix("- **").and_then(|l| l.split_once("**")).map(|(bold, _)| bold);
    bold.is_some_and(|b| {
        let of = names_told(&format!("**{b}**"));
        // "SP (Symmetry Point)" is also "Symmetry (SP)": a word of a label is enough for a short name
        let either = b.split(['(', ')', '/', ':']).map(plain_name).filter(|n| !n.is_empty());
        let known = |n: &String| named.iter().any(|l| l.split([' ', '(', ')', ':']).any(|w| w == n) || l == n);
        named.contains(&of[0]) || either.into_iter().any(|n| known(&n)) || of[1..].iter().all(|n| named.contains(n))
    })
}

/// The lines of the guide on a card with a list of controls: what introduces them, and the points
/// about a control, which join the list. The other points are advice and stay in the guide.
fn split_lines<'a>(lines: &[&'a str]) -> (Vec<&'a str>, Vec<&'a str>) {
    let (points, intro): (Vec<&str>, Vec<&str>) = lines.iter().partition(|l| l.starts_with("- "));
    (intro, points.into_iter().filter(|l| l.starts_with("- **")).collect())
}

impl AstroTApp {
    pub(crate) fn mdi_windows(&mut self, ui: &mut egui::Ui, mdi: Rect) {
        // `hideMinimizedViewsToggled`: with the preference on, shaded sub-windows are
        // hidden from the MDI area until the preference is switched off again.
        let hide_min = self.settings.hide_minimized_views;
        let ids: Vec<u64> = self.state.windows.iter().filter(|w| !(hide_min && w.shaded)).map(|w| w.id).collect();
        // The windows are drawn bottom first in one layer, and a scroll area takes the mouse wheel
        // as soon as the pointer is over it: a window underneath would scroll in place of the one
        // on screen. Only the top window under the pointer gets the wheel.
        let pointer = ui.ctx().pointer_hover_pos();
        let top_under_pointer = pointer
            .and_then(|p| ids.iter().rev().copied().find(|id| self.state.window(*id).is_some_and(|w| self.outer_rect(mdi, w).contains(p))));
        for id in ids {
            // `CustomMdiSubWindow::startFadeIn` (250 ms OutQuad on show) and `animateClose`
            // (150 ms linear, then the window closes).
            // The progress advances by the frame time, capped at 1/30 s: the first frame of a
            // window builds the texture of its image, and a slow frame must not skip the fade.
            let dt = ui.ctx().input(|i| f64::from(i.unstable_dt)).clamp(0.0, 1.0 / 30.0);
            // A dialog fits its size to its rows over its first frames: it stays hidden until the
            // size holds, then fades in at that size, so no window is seen resizing as it opens.
            let settle_key = egui::Id::unique(("window.settle", id));
            let settling = !matches!(self.state.window(id).map(|w| &w.kind), Some(WindowKind::Image { .. }))
                && !ui.data(|d| d.get_temp::<WindowSettle>(settle_key)).is_some_and(|s| s.done);
            let progress = self.opened_at.entry(id).or_insert(-dt);
            // The window of a large image appears with its picture, not empty.
            let waiting = self.pending_textures.contains_key(&id) && !self.textures.contains_key(&id);
            if !settling && !waiting {
                *progress = (*progress + dt).min(0.25);
            }
            let mut alpha = if settling || waiting { 0.0 } else { crate::anim::out_quad(*progress / 0.25) as f32 };
            if let Some(start) = self.closing.get(&id) {
                let t = ((self.time - start) / 0.15) as f32;
                if t >= 1.0 {
                    self.closing.remove(&id);
                    self.pending.push(Pending::CloseWindow(id));
                    continue;
                }
                alpha *= 1.0 - t;
            }
            if alpha < 1.0 {
                ui.ctx().request_repaint();
            }
            let held = (top_under_pointer.is_some() && top_under_pointer != Some(id)).then(|| HeldWheel::take(ui.ctx()));
            ui.scope(|ui| {
                ui.set_opacity(alpha);
                self.draw_window(ui, mdi, id);
                if top_under_pointer == Some(id)
                    && let Some(w) = self.state.window(id).filter(|w| !matches!(w.kind, WindowKind::Image { .. }))
                {
                    self.control_tip(ui, id, self.outer_rect(mdi, w));
                }
            });
            if settling {
                // While it is still hidden the dialog is centred on the workspace at the size it
                // takes, so it is seen in the middle of the window of the app, whatever its rows.
                // A window placed elsewhere (restored from a project) keeps its place: only one
                // that sat in the middle at its size of the frame before is centred again.
                let [mdi_w, mdi_h] = self.state.mdi_size;
                let before = ui.data(|d| d.get_temp::<WindowSettle>(settle_key)).filter(|s| s.frames > 0).map(|s| s.rect);
                if let Some(w) = self.state.window_mut(id)
                    && !w.maximized
                    && mdi_w > 0.0
                    && mdi_h > 0.0
                    && {
                        let [bw, bh] = before.map_or([w.rect[2], w.rect[3]], |r| [r[2], r[3]]);
                        (w.rect[0] - ((mdi_w - bw) / 2.0).max(0.0)).abs() <= 2.0 && (w.rect[1] - ((mdi_h - bh) / 2.0).max(0.0)).abs() <= 2.0
                    }
                {
                    w.rect[0] = ((mdi_w - w.rect[2]) / 2.0).max(0.0).floor();
                    w.rect[1] = ((mdi_h - w.rect[3]) / 2.0).max(0.0).floor();
                }
                let rect = self.state.window(id).map_or([0.0; 4], |w| w.rect);
                let mut s = ui.data(|d| d.get_temp::<WindowSettle>(settle_key)).unwrap_or_default();
                s.still = if s.frames > 0 && s.rect.iter().zip(rect).all(|(a, b)| (a - b).abs() < 0.5) { s.still + 1 } else { 0 };
                s.rect = rect;
                s.frames += 1;
                s.done = s.still >= SETTLE_STILL || s.frames >= SETTLE_MAX;
                ui.data_mut(|d| d.insert_temp(settle_key, s));
                ui.ctx().request_repaint();
            }
            if let Some(held) = held {
                held.give_back(ui.ctx());
            }
        }
        self.sync_linked_views();
        self.strip_drag_ui(ui, mdi);
    }

    fn outer_rect(&self, mdi: Rect, w: &SubWindow) -> Rect {
        let t = PALETTE;
        if w.maximized {
            return mdi;
        }
        let min = mdi.min + Vec2::new(w.rect[0], w.rect[1]);
        let h = if w.shaded { t.title_bar_height + 2.0 * (t.sub_border_width + 2.0) } else { w.rect[3] };
        Rect::from_min_size(min, Vec2::new(w.rect[2], h))
    }

    /// The text of the help button in the title bar of a window, if it has one.
    pub(crate) fn help_text(&self, w: &SubWindow) -> Option<String> {
        match &w.kind {
            WindowKind::Tool { command, .. } => self.tool_help_text(command, &w.title),
            WindowKind::Image { .. } => Some(self.image_help_text()),
            kind => self.window_help_text(kind, &w.title),
        }
    }

    fn tool_help_text(&self, command: &str, title: &str) -> Option<String> {
        let spec = self.session.engine.find(command)?;
        let mut help = format!("## {}\n", self.tr(title));
        let (mut fields, mut more) = (Vec::new(), Vec::new());
        // what the guide says of the tool; a command without a place in the menus has its summary
        let section = crate::tool_guide::section(command).and_then(manual_section);
        if let Some(text) = crate::tool_guide::describe(command, self.settings.language) {
            help.push_str(&format!("\n{text}\n"));
        } else if let Some(lines) = section {
            let named: Vec<String> = spec
                .params
                .iter()
                .filter(|p| crate::tooltips::for_param(command, p).is_some())
                .map(|p| p.label.trim().trim_end_matches(':').to_lowercase())
                .collect();
            if named.is_empty() {
                self.push_lines(&mut help, &lines);
            } else {
                let (intro, points) = split_lines(&lines);
                self.push_intro(&mut help, &intro);
                more.extend(points.iter().filter(|l| !told_below(l, &named)).map(|l| self.told(l)));
            }
        } else {
            help.push_str(&format!("\n{}\n", self.tr(spec.summary)));
        }
        // the place of the box is drawn on the image: only the command line gives it in numbers
        let drawn = |key: &str| command == "crop_rotate" && matches!(key, "left" | "top" | "rotated");
        for param in spec.params.iter().filter(|p| !drawn(p.key)) {
            if let Some(text) = crate::tooltips::for_param(command, param) {
                let label = param.label.trim().trim_end_matches(':');
                fields.push(format!("- **{}**: {text}", self.tr(label)));
            }
        }
        // the controls the window adds to the parameters of its command
        for (label, text) in crate::control_tips::rows_of(command) {
            if !fields.iter().any(|f| f.starts_with(&format!("- **{label}**"))) {
                fields.push(format!("- **{label}**: {text}"));
            }
        }
        fields.append(&mut more);
        self.push_fields(&mut help, "Parameters", &fields);
        Some(help)
    }

    /// Appends a list of controls under its heading, when there are some.
    fn push_fields(&self, help: &mut String, heading: &str, fields: &[String]) {
        // two controls can share their name in a language: they are listed once
        let mut seen = std::collections::HashSet::new();
        let fields: Vec<&str> = fields.iter().map(String::as_str).filter(|f| seen.insert(*f)).collect();
        if !fields.is_empty() {
            help.push_str(&format!("\n### {}\n\n{}", self.tr(heading), fields.join("\n")));
        }
    }

    /// A point of the guide in the language of the interface.
    fn told(&self, line: &str) -> String {
        format!("- {}", self.tr(line.trim_start_matches("- ")))
    }

    /// Appends what introduces a list of controls, which has its own heading.
    fn push_intro(&self, help: &mut String, intro: &[&str]) {
        self.push_lines(help, intro);
        if help.ends_with(":\n") {
            let end = help.trim_end_matches([':', '\n', ' ', '\u{a0}']).len();
            help.replace_range(end.., ".\n");
        }
    }

    /// Appends lines of the guide, in the language of the interface: a paragraph stands apart, the
    /// bullets follow one another.
    fn push_lines(&self, help: &mut String, lines: &[&str]) {
        for line in lines {
            let (prefix, text) = match line.strip_prefix("- ") {
                Some(t) => ("- ", t),
                None => ("\n", *line),
            };
            help.push_str(prefix);
            help.push_str(self.tr(text));
            help.push('\n');
        }
    }

    /// The help of the windows that are not a command of the registry: the section of the guide
    /// about the window, or a few lines of its own, in the language of the interface. The
    /// windows that are documents themselves (the guide, About, the welcome and the updates)
    /// have none.
    fn window_help_text(&self, kind: &WindowKind, title: &str) -> Option<String> {
        let section = match kind {
            WindowKind::Stacking(_) | WindowKind::Acquisition { .. } => "Image Stacking",
            WindowKind::Preprocessing(_) => "Image Calibration",
            WindowKind::Registration(_) => "Image Registration",
            WindowKind::Combine(_) => "Combine Channels",
            WindowKind::ScriptRunner(_) => "Script Runner",
            WindowKind::ScriptBrowser(_) => "Scripts",
            WindowKind::LiveStack(_) => "Live Stacking",
            WindowKind::Bundles(_) => "Bundles and Workflows",
            WindowKind::Compare(_) => "Compare Images",
            WindowKind::AnimExport(_) => "Export Animation",
            WindowKind::WebExport(_) => "Export for the Web",
            WindowKind::SurfaceMosaic(_) => "Lunar & Solar Mosaic",
            WindowKind::Batch(_) => "Batch Processing",
            WindowKind::Nights(_) => "Multi-Night Stacking",
            WindowKind::SortFrames(_) => "Sort Frames",
            WindowKind::LightCurve(_) => "Light Curve",
            WindowKind::Solar(_) => "Asteroids and Comets",
            WindowKind::Moving(_) => "Asteroid Measurement",
            WindowKind::Period(_) => "Period Analysis",
            WindowKind::PlanetStacking(_) => "Planet Stacking",
            WindowKind::Pdf { .. } => "PDF Viewer",
            WindowKind::Palette { .. } => "Tool Search & Discovery",
            _ => "",
        };
        let lines: Vec<&str> = if section.is_empty() {
            let own: &[&str] = match kind {
                WindowKind::SaveOptions { .. } => &WINDOW_HELP_SAVE,
                WindowKind::SpectralViewer(_) => &WINDOW_HELP_SPECTRAL,
                WindowKind::IsophoteViewer(_) => &WINDOW_HELP_ISOPHOTE,
                WindowKind::Browser { .. } => &WINDOW_HELP_BROWSER,
                WindowKind::Settings { .. } => &WINDOW_HELP_SETTINGS,
                WindowKind::MaskPreview { .. } => &WINDOW_HELP_MASK_PREVIEW,
                _ => return None,
            };
            own.to_vec()
        } else {
            manual_section(section)?
        };
        let mut help = format!("## {}\n", self.tr(title));
        let mut rows = crate::control_tips::rows_of(crate::control_tips::window_key(kind)).peekable();
        if rows.peek().is_none() {
            self.push_lines(&mut help, &lines);
            return Some(help);
        }
        let (intro, points) = split_lines(&lines);
        self.push_intro(&mut help, &intro);
        let mut fields: Vec<String> = points.iter().map(|l| self.told(l)).collect();
        // each control of the window, but the ones its section has already described
        let names = names_told(&fields.join("\n"));
        fields.extend(rows.filter(|(label, _)| !names.contains(&plain_name(label))).map(|(label, text)| format!("- **{label}**: {text}")));
        self.push_fields(&mut help, "Controls", &fields);
        Some(help)
    }

    fn image_help_text(&self) -> String {
        format!(
            "## {}\n\n### {}\n\n- **{}**: {}\n- **{} / {}**: {}\n- **{}**: {}\n- **{}**: {}\n\n### {}\n\n- **{}**: {}\n- **{}**: {}\n- {}",
            self.tr("Image window"),
            self.tr("Left strip"),
            self.tr("NAME"),
            self.tr("Double-click to rename the view; drag it to an empty workspace area to make an independent copy."),
            self.tr("LINK"),
            self.tr("LINKED"),
            self.tr(
                "Drag the link label onto another image window to synchronize pan and zoom; click the linked label to unlink this view."
            ),
            self.tr("ADAPT"),
            self.tr("Drag this label onto another window to give it the same dimensions as this one."),
            self.tr("Bottom resize button"),
            self.tr("Resize this window to match the image at its current zoom; if it exceeds workspace limits, zoom is adjusted to fit."),
            self.tr("Zoom and selection"),
            self.tr("Mouse wheel"),
            self.tr("Use the wheel over the image to zoom in or out around the pointer."),
            self.tr("Shift + drag"),
            self.tr("Hold Shift and drag a rectangle over the image to open the selected crop as a new image."),
            self.tr("The percentage beside the image name shows the current zoom."),
        )
    }

    fn window_button(&mut self, ui: &mut egui::Ui, rect: Rect, icon: &str, hover: Color32, name: String, spoken: &str) -> bool {
        let resp = ui.interact(rect, egui::Id::unique(&name), Sense::click());
        self.note_rect(&name, rect);
        crate::qt::named(&resp, spoken);
        if resp.hovered() {
            ui.painter().rect_filled(rect, CornerRadius::same(2), hover);
        }
        let ir = Rect::from_center_size(rect.center(), Vec2::splat(PALETTE.sub_icon_size));
        if let Some(tex) = self.icons.as_ref().and_then(|i| i.get(icon)) {
            ui.painter().image(tex.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        resp.clicked()
    }

    fn draw_window(&mut self, ui: &mut egui::Ui, mdi: Rect, id: u64) {
        let t = PALETTE;
        let Some(w) = self.state.window(id).cloned() else { return };
        let outer = self.outer_rect(mdi, &w);
        let active = self.state.in_use(id);
        let wid = egui::Id::unique(("subwin", id));
        // Claim the whole window first (input does not leak to windows below).
        let bg = ui.interact(outer, wid, Sense::click_and_drag());
        if bg.clicked() || bg.drag_started() {
            self.state.activate(id);
        }
        self.note_rect(&format!("window.{id}"), outer);
        let p = ui.painter_at(mdi);
        p.rect_filled(outer, CornerRadius::ZERO, t.sub_bg);
        p.rect_stroke(
            outer,
            CornerRadius::ZERO,
            Stroke::new(t.sub_border_width, if active { t.sub_border_active } else { t.sub_border }),
            StrokeKind::Inside,
        );
        let inner = outer.shrink(t.sub_border_width + 2.0);
        // Title bar
        let title = Rect::from_min_size(inner.min, Vec2::new(inner.width(), t.title_bar_height));
        p.rect_filled(title, CornerRadius::ZERO, if active { t.title_active } else { t.title_inactive });
        let help_text = self.help_text(&w);
        let help_rect = help_text.as_ref().map(|_| {
            let side = (t.title_bar_height - 4.0).clamp(16.0, 20.0);
            Rect::from_center_size(Pos2::new(title.min.x + 5.0 + side / 2.0, title.center().y), Vec2::splat(side))
        });
        let title_drag_area = help_rect.map_or(title, |rect| Rect::from_min_max(Pos2::new(rect.max.x, title.min.y), title.max));
        let tr = ui.interact(title_drag_area, wid.with("title"), Sense::click_and_drag());
        self.note_rect(&format!("window.{id}.title"), title);
        if tr.drag_started() || tr.clicked() {
            self.state.activate(id);
        }
        let bs = t.sub_button_size;
        // The reference title bar layout: margins (5, 0, 0, 2), widget spacing 4 px.
        // A shaded window hides its maximize button (`setMaximizeButtonVisible(!shaded)`), and
        // the layout moves the shade button next to the close button.
        let close_r = Rect::from_min_size(Pos2::new(title.max.x - bs, title.min.y), Vec2::splat(bs));
        let max_r = close_r.translate(Vec2::new(-bs - 4.0, 0.0));
        let shade_r = if w.shaded { max_r } else { max_r.translate(Vec2::new(-bs - 4.0, 0.0)) };
        let zoom_text = match &w.kind {
            WindowKind::Image { .. } => Some(format!("{:.0}%", self.current_zoom(id) * 100.0)),
            _ => None,
        };
        // `CustomTitleBar::mouseDoubleClickEvent` shades the window. The help button is a
        // separate titlebar action and is excluded from `tr`, so it cannot move or shade the window.
        if tr.double_clicked() {
            self.state.toggle_shade(id);
        }
        if tr.dragged() && !w.maximized {
            let d = tr.drag_delta();
            if let Some(win) = self.state.window_mut(id) {
                win.rect[0] = (win.rect[0] + d.x).clamp(-win.rect[2] + 60.0, mdi.width() - 60.0);
                win.rect[1] = (win.rect[1] + d.y).clamp(0.0, mdi.height() - 30.0);
            }
        }
        let title_text_x = help_rect.map_or(title.min.x + 5.0, |rect| rect.max.x + 5.0);
        let title_clip = Rect::from_min_max(Pos2::new(title_text_x, title.min.y), Pos2::new(shade_r.min.x - 4.0, title.max.y));
        let tp = ui.painter_at(title_clip);

        // A native question-mark button on tool windows. Hover opens a rich egui tooltip; clicking
        // pins the same content in a popup, and Escape or another click closes it. The pinned popup
        // belongs to its window: it is drawn last with the window, in the same layer, so a window
        // brought above covers it like the rest of the window.
        let mut pinned: Option<(Pos2, String)> = None;
        if let (Some(rect), Some(help)) = (help_rect, help_text.as_ref()) {
            let help_id = wid.with("window-help-open");
            let mut help_open = ui.ctx().data(|data| data.get_temp::<bool>(help_id).unwrap_or(false));
            if help_open && ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                help_open = false;
                ui.ctx().data_mut(|data| data.insert_temp(help_id, help_open));
            }
            let response = ui.interact(rect, wid.with("window-help-button"), Sense::click());
            self.note_rect(&format!("window.{id}.help"), rect);
            crate::qt::named(&response, "Help");
            if response.hovered() || help_open {
                p.rect_filled(rect, CornerRadius::same(2), t.btn_hover_window);
            }
            p.text(rect.center(), Align2::CENTER_CENTER, "?", FontId::proportional(13.0), t.title_text);
            let response = if help_open {
                response
            } else {
                response.on_hover_ui(|ui| {
                    ui.set_max_width(440.0);
                    egui::ScrollArea::vertical().id_salt(("window.help.hover", id)).max_height(420.0).auto_shrink([false, true]).show(
                        ui,
                        |ui| {
                            crate::tooltips::render_markdown(ui, help);
                        },
                    );
                })
            };
            if response.clicked() {
                help_open = !help_open;
                ui.ctx().data_mut(|data| data.insert_temp(help_id, help_open));
            }
            if help_open {
                pinned = Some((rect.left_bottom() + Vec2::new(0.0, 4.0), help.clone()));
            }
        }

        // The reference title label: Segoe UI 11 px bold (#ddd); the zoom label is 10 px (#aaa).
        // Shaded, the title is elided to the narrow width (`CustomTitleBar::setTitle`).
        let full_title = self.tr(&w.title).to_string();
        let left_overhang = title_text_x - (title.min.x + 5.0);
        let shown_title = if w.shaded {
            crate::qt::elide_in(
                &tp,
                &full_title,
                FontId::proportional(crate::theme::TEXT),
                (crate::state::SHADED_WIDTH - (3.0 * bs + 20.0) - 16.0 - left_overhang).max(20.0),
            )
        } else {
            full_title
        };
        let galley = tp.layout_no_wrap(shown_title, FontId::proportional(crate::theme::TEXT), t.title_text);
        let gw = galley.size().x;
        let is_dialog = !matches!(w.kind, WindowKind::Image { .. }) && !w.shaded;
        let title_lack = if is_dialog { (gw - title_clip.width()).max(0.0) } else { 0.0 };
        tp.galley(Pos2::new(title_text_x, title.center().y - galley.size().y / 2.0), galley, t.title_text);
        if let Some(z) = zoom_text {
            tp.text(
                Pos2::new(title_text_x + gw + 4.0, title.center().y),
                Align2::LEFT_CENTER,
                z,
                FontId::proportional(crate::theme::TEXT),
                t.zoom_text,
            );
        }
        if self.window_button(
            ui,
            shade_r,
            if w.shaded { "win_unshade" } else { "win_shade" },
            t.btn_hover_window,
            format!("window.{id}.shade"),
            if w.shaded { "Restore" } else { "Minimize" },
        ) {
            self.state.toggle_shade(id);
        }
        if !w.shaded
            && self.window_button(
                ui,
                max_r,
                if w.maximized { "win_maximize" } else { "win_restore" },
                t.btn_hover_window,
                format!("window.{id}.maximize"),
                if w.maximized { "Restore" } else { "Maximize" },
            )
        {
            self.state.toggle_maximize(id);
        }
        if self.window_button(ui, close_r, "win_close", t.btn_hover_close, format!("window.{id}.close"), "Close") {
            self.request_close_window(id);
        }
        if w.shaded {
            if let Some((at, help)) = pinned {
                self.pinned_help(ui, mdi, id, at, &help);
            }
            return;
        }
        let content = Rect::from_min_max(Pos2::new(inner.min.x, title.max.y), inner.max);
        let mut bar_at_side = false;
        if let WindowKind::Image { doc } = w.kind {
            self.image_content(ui, id, doc, content);
        } else {
            let margin =
                if matches!(w.kind, WindowKind::About | WindowKind::Help | WindowKind::Welcome | WindowKind::Update) { 10.0 } else { 8.0 };
            let area = content.shrink(margin);
            // The hosted QDialog paints the Window colour of the Fusion palette inside the
            // sub-window frame.
            p.rect_filled(content, CornerRadius::ZERO, crate::qt::WINDOW);
            let kind = w.kind.clone();
            let compact = is_compact(&kind);
            let side = crate::qt::BarSide { x: content.max.x - 1.0, used: false };
            ui.data_mut(|d| d.insert_temp(crate::qt::bar_side_id(), side));
            // A content larger than the window (a small screen, a large scaling) scrolls: the
            // buttons at the bottom stay within reach.
            let virt = self.content_need.contains_key(&id);
            let (used, view) = match virt {
                false => {
                    // A compact dialog lays its rows out in its first frame without showing them,
                    // takes the height they ask for, and shows them from the next frame on.
                    let measuring = compact && self.fit_passes.get(&id).is_none_or(|p| *p == 0) && !self.user_sized.contains(&id);
                    // A tool window fits its height to its rows in its first frame: that frame
                    // is laid out without being shown, so the window appears at its size.
                    let first_key = egui::Id::unique(("window.first_frame", id));
                    let tool_first =
                        matches!(kind, WindowKind::Tool { .. }) && !ui.data(|d| d.get_temp::<bool>(first_key).unwrap_or(false));
                    if tool_first {
                        ui.data_mut(|d| d.insert_temp(first_key, true));
                        ui.ctx().request_repaint();
                    }
                    let measuring = measuring || tool_first;
                    let used = ui
                        .scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                            ui.set_clip_rect(content.intersect(ui.clip_rect()));
                            if measuring {
                                ui.set_invisible();
                            }
                            self.window_content(ui, id, kind);
                        })
                        .response
                        .rect;
                    // What the rows took, wherever it ends: under the area when they need more room.
                    if compact && self.fit_compact_height(id, area.max.y - used.max.y, mdi.height()) {
                        ui.ctx().request_repaint();
                    }
                    (used, area)
                }
                true => {
                    // The content is laid out on the size of the window and scrolls what passes
                    // it. Laid out on the size it took in the frame before, a table or a log that
                    // fills the space left would take that larger size and grow the content again
                    // in every frame, without end.
                    let mut inner = area;
                    let mut view = area;
                    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                        ui.set_clip_rect(content.intersect(ui.clip_rect()));
                        egui::ScrollArea::both().id_salt(("window.scroll", id)).auto_shrink([false, false]).show(ui, |ui| {
                            // The visible part of the scroll area: the window less its bars.
                            let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
                            view = rect;
                            let r = ui
                                .scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| self.window_content(ui, id, kind))
                                .response
                                .rect;
                            inner = Rect::from_min_size(area.min, r.size().max(Vec2::ZERO));
                        });
                    });
                    (inner, view)
                }
            };
            let side: Option<crate::qt::BarSide> = ui.data_mut(|d| d.remove_temp(crate::qt::bar_side_id()));
            bar_at_side = side.is_some_and(|s| s.used);
            let lack = title_lack.max(used.width() - view.width());
            if self.learn_min_size(id, view, used) | self.fit_to_content(id, view, used, mdi) | self.fit_width(ui.ctx(), id, lack, mdi) {
                crate::qt::lay_out_again(ui.ctx());
            }
        }
        // Resize zones (the reference CustomMdiSubWindow::getResizeEdge: an 8 px margin on every
        // edge + corners, minimum geometry 250x350, resize against the drag-start geometry).
        // The handles are registered after the content, so they sit on top of the image and
        // the dialog widgets the way the sub-window's event filter sees the margin first.
        // `updateCursor`: neither a shaded nor a maximized window resizes.
        if !w.maximized && !w.shaded && !sized_by_content(&w.kind) {
            const MARGIN: f32 = 8.0;
            // a scroll bar at the right side is taken with the pointer too
            let right = if bar_at_side { 4.0 } else { MARGIN };
            let (l, r, tp, b) = (outer.min.x, outer.max.x, outer.min.y, outer.max.y);
            // Edges first, corners last: the corners win where they overlap the edges.
            let handles: [(u8, Rect, egui::CursorIcon); 8] = [
                (1, Rect::from_min_max(Pos2::new(l, tp), Pos2::new(r, tp + MARGIN)), egui::CursorIcon::ResizeVertical),
                (2, Rect::from_min_max(Pos2::new(l, b - MARGIN), Pos2::new(r, b)), egui::CursorIcon::ResizeVertical),
                (4, Rect::from_min_max(Pos2::new(l, tp), Pos2::new(l + MARGIN, b)), egui::CursorIcon::ResizeHorizontal),
                (8, Rect::from_min_max(Pos2::new(r - right, tp), Pos2::new(r, b)), egui::CursorIcon::ResizeHorizontal),
                (5, Rect::from_min_max(Pos2::new(l, tp), Pos2::new(l + MARGIN, tp + MARGIN)), egui::CursorIcon::ResizeNwSe),
                (10, Rect::from_min_max(Pos2::new(r - MARGIN, b - MARGIN), Pos2::new(r, b)), egui::CursorIcon::ResizeNwSe),
                (9, Rect::from_min_max(Pos2::new(r - MARGIN, tp), Pos2::new(r, tp + MARGIN)), egui::CursorIcon::ResizeNeSw),
                (6, Rect::from_min_max(Pos2::new(l, b - MARGIN), Pos2::new(l + MARGIN, b)), egui::CursorIcon::ResizeNeSw),
            ];
            for (mask, zone, cursor) in handles {
                let h = ui.interact(zone, wid.with(("resize", mask)), Sense::drag());
                if h.hovered() || h.dragged() {
                    ui.ctx().set_cursor_icon(cursor);
                }
                if h.drag_started() {
                    self.state.activate(id);
                    self.user_sized.insert(id);
                    let start = self.state.window(id).map(|w| w.rect).unwrap_or([0.0; 4]);
                    self.resize_drag = Some((id, mask, start));
                    // Each drag learns again how small the content lets the window go.
                    self.min_dims.remove(&id);
                    self.fit_dims.insert(id, [start[2], start[3]]);
                }
                if h.dragged() {
                    // The geometry is recomputed from the drag-start rectangle, so the offset is
                    // the whole movement since the press, not the movement of the last frame.
                    let total = ui.input(|i| match (i.pointer.interact_pos(), i.pointer.press_origin()) {
                        (Some(pos), Some(origin)) => pos - origin,
                        _ => Vec2::ZERO,
                    });
                    self.apply_resize_drag(id, total);
                }
                if h.drag_stopped() {
                    self.resize_drag = None;
                }
            }
            // Painted size grip in the bottom-right corner (the reference draws it via the style).
            for k in 0..3 {
                let o = 3.0 + 3.0 * k as f32;
                p.line_segment(
                    [Pos2::new(outer.max.x - o, outer.max.y - 2.0), Pos2::new(outer.max.x - 2.0, outer.max.y - o)],
                    Stroke::new(1.0, t.sub_border),
                );
            }
        }
        if let Some((at, help)) = pinned {
            self.pinned_help(ui, mdi, id, at, &help);
        }
    }

    /// The pinned help of window `id` below its question mark, in the layer of the windows and
    /// inside the workspace.
    fn pinned_help(&mut self, ui: &mut egui::Ui, mdi: Rect, id: u64, at: Pos2, help: &str) {
        const WIDTH: f32 = 440.0;
        let x = at.x.min(mdi.max.x - WIDTH - 4.0).max(mdi.min.x);
        let area = Rect::from_min_max(Pos2::new(x, at.y), Pos2::new(x + WIDTH, mdi.max.y));
        let wid = egui::Id::unique(("subwin", id));
        // Registered before the content, at the place of the last frame: the widgets of the popup
        // stay on top of it in the hit test, the window below does not see the click.
        let key = wid.with("window-help-popup-rect");
        if let Some(last) = ui.data(|d| d.get_temp::<Rect>(key)) {
            let _ = ui.interact(last, wid.with("window-help-popup-bg"), Sense::click_and_drag());
        }
        let shown = ui
            .scope_builder(egui::UiBuilder::new().max_rect(area).id_salt(("window.help.pinned.ui", id)), |ui| {
                ui.set_clip_rect(mdi);
                egui::Frame::popup(ui.style())
                    .show(ui, |ui| {
                        ui.set_min_width(280.0);
                        ui.set_max_width(WIDTH - 16.0);
                        egui::ScrollArea::vertical()
                            .id_salt(("window.help.pinned", id))
                            .max_height(420.0_f32.min((mdi.max.y - at.y - 24.0).max(80.0)))
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                crate::tooltips::render_markdown(ui, help);
                            });
                    })
                    .response
                    .rect
            })
            .inner;
        ui.data_mut(|d| d.insert_temp(key, shown));
        self.note_rect(&format!("window.{id}.help.pinned"), shown);
    }

    /// In its first frames a dialog grows by the width its title or its rows lack (a longer
    /// language, a larger text), within the workspace. True when it changed.
    fn fit_width(&mut self, ctx: &egui::Context, id: u64, lack: f32, mdi: Rect) -> bool {
        let key = egui::Id::unique(("window.fit_width", id));
        let (frames, last): (u32, f32) = ctx.data(|d| d.get_temp(key)).unwrap_or((0, f32::MAX));
        // Rows that lack as much after a widening sit in a column of their own width: it stops.
        if frames >= u32::from(GROW_PASSES) || self.user_sized.contains(&id) || lack > 1.0 && lack >= last {
            return false;
        }
        ctx.data_mut(|d| d.insert_temp(key, (frames + 1, if lack > 1.0 { lack } else { last })));
        let Some(w) = self.state.window_mut(id).filter(|w| !w.maximized && !w.shaded && lack > 1.0) else { return false };
        let before = w.rect;
        w.rect[2] = (before[2] + lack.ceil()).min((mdi.width() * 0.9).floor().max(before[2]));
        w.rect[0] = w.rect[0].min((mdi.width() - 10.0 - w.rect[2]).max(0.0)).floor();
        let grown = w.rect != before;
        if grown {
            self.state.keep_centred(id, before);
        }
        grown
    }

    /// Qt `QWidget::adjustSize` for the dialog windows: a window whose content needs more room
    /// than it has grows to the size the content asks for (inside the MDI area) when it opens.
    /// `view` is the part of the window the content was laid out on (the window, or the visible
    /// part of its scroll area). True when the window was resized and the next frame is needed.
    fn fit_to_content(&mut self, id: u64, view: Rect, used: Rect, mdi: Rect) -> bool {
        // The tool windows grow to their rows and scroll them on their own (`tool_ui`).
        let Some(kind) = self.state.window(id).map(|w| w.kind.clone()) else { return false };
        if matches!(kind, WindowKind::Tool { .. }) {
            self.content_need.remove(&id);
            return false;
        }
        // A compact dialog is as tall as its rows: it scrolls only once it stops at 95 % of the
        // workspace.
        let capped = self.state.window(id).is_some_and(|w| w.rect[3] >= (mdi.height() * crate::state::MAX_HEIGHT).floor() - 1.0);
        if is_compact(&kind) && !capped {
            self.content_need.remove(&id);
            return false;
        }
        let over = [used.width() - view.width(), used.height() - view.height()];
        let overflow = over[0] > 1.0 || over[1] > 1.0;
        // In its first frames a window that lacks some room grows by it, within the workspace,
        // rather than scroll a few pixels; a window sized by hand keeps its size and scrolls.
        if overflow && !is_compact(&kind) && !self.user_sized.contains(&id) {
            let passes = self.fit_passes.entry(id).or_insert(0);
            if *passes < GROW_PASSES {
                *passes += 1;
                let (mdi_w, mdi_h) = (mdi.width(), mdi.height());
                let before = self.state.window(id).map(|w| w.rect);
                if let Some(w) = self.state.window_mut(id) {
                    let (old_w, old_h) = (w.rect[2], w.rect[3]);
                    w.rect[2] = (w.rect[2] + over[0].max(0.0).ceil()).min((mdi_w * 0.9).floor().max(old_w));
                    w.rect[3] = (w.rect[3] + over[1].max(0.0).ceil()).min((mdi_h * crate::state::MAX_HEIGHT).floor().max(old_h));
                    w.rect[0] = w.rect[0].min((mdi_w - 10.0 - w.rect[2]).max(0.0)).floor();
                    w.rect[1] = w.rect[1].min((mdi_h - 10.0 - w.rect[3]).max(0.0)).floor();
                    if w.rect[2] > old_w || w.rect[3] > old_h {
                        if let Some(before) = before {
                            self.state.keep_centred(id, before);
                        }
                        self.content_need.remove(&id);
                        return true;
                    }
                }
            }
        }
        if overflow {
            self.content_need.insert(id, [used.width(), used.height()]);
        } else {
            self.content_need.remove(&id);
        }
        false
    }

    /// While the user resizes a window, the size at which its content stops fitting becomes the
    /// smallest size of the drag (`apply_resize_drag`), and a frame that already overflowed takes
    /// the window back to the last size that fitted. True when the window changed.
    fn learn_min_size(&mut self, id: u64, view: Rect, used: Rect) -> bool {
        let Some((rid, mask, start)) = self.resize_drag else { return false };
        if rid != id {
            return false;
        }
        let Some(rect) = self.state.window(id).map(|w| w.rect) else { return false };
        let over = [used.width() - view.width() > 1.0, used.height() - view.height() > 1.0];
        let fit = self.fit_dims.entry(id).or_insert([rect[2], rect[3]]);
        let mut min = self.min_dims.get(&id).copied().unwrap_or([0.0, 0.0]);
        let mut back = rect;
        for axis in 0..2 {
            if over[axis] && rect[2 + axis] < fit[axis] {
                min[axis] = min[axis].max(fit[axis]);
                back[2 + axis] = fit[axis];
            } else if !over[axis] {
                fit[axis] = rect[2 + axis];
            }
        }
        self.min_dims.insert(id, min);
        if back == rect {
            return false;
        }
        // The edge that moves is the one dragged: the opposite one stays where it is.
        if mask & 4 != 0 {
            back[0] = start[0] + start[2] - back[2];
        }
        if mask & 1 != 0 {
            back[1] = start[1] + start[3] - back[3];
        }
        if let Some(w) = self.state.window_mut(id) {
            w.rect = back;
        }
        true
    }

    /// The compact dialogs are always as tall as their rows, as the tool windows are (`tool_ui`):
    /// in every frame the space `room` left under the last row is taken off the window, and a row
    /// cut off (a negative room) makes it taller, up to 95 % of the workspace, whatever the
    /// scaling and the language. True when the window changed and the next frame is needed.
    fn fit_compact_height(&mut self, id: u64, room: f32, mdi_h: f32) -> bool {
        let passes = self.fit_passes.entry(id).or_insert(0);
        *passes = passes.saturating_add(1);
        // The few pixels of air of a Qt dialog under its buttons.
        let room = room - 6.0;
        let Some(w) = self.state.window_mut(id) else { return false };
        let before = w.rect;
        if room.abs() > 1.0 {
            w.rect[3] = (w.rect[3] - room).clamp(80.0, (mdi_h * crate::state::MAX_HEIGHT).floor().max(80.0));
        }
        if w.rect[1] + w.rect[3] > mdi_h - 10.0 {
            w.rect[1] = (mdi_h - 10.0 - w.rect[3]).max(0.0).floor();
        }
        let changed = w.rect != before;
        if changed {
            self.state.keep_centred(id, before);
        }
        changed
    }

    /// The content of a window that is not an image: the dialog of its kind.
    fn window_content(&mut self, ui: &mut egui::Ui, id: u64, kind: WindowKind) {
        crate::qt::slider_scope(ui, id);
        self.window_kind_content(ui, id, kind);
        crate::qt::slider_scope_end(ui);
        let lack = crate::qt::slider_deficit(ui.ctx(), id);
        if lack > 2.0 {
            self.slider_lack.insert(id, lack);
        } else {
            self.slider_lack.remove(&id);
        }
    }

    fn window_kind_content(&mut self, ui: &mut egui::Ui, id: u64, kind: WindowKind) {
        match kind {
            WindowKind::Image { .. } => {}
            WindowKind::Tool { .. } => self.tool_ui(ui, id),
            WindowKind::Browser { .. } => self.browser_ui(ui, id),
            WindowKind::SaveOptions { .. } => self.save_options_ui(ui, id),
            WindowKind::Combine(_) => self.combine_ui(ui, id),
            WindowKind::Stacking(_) => self.stacking_ui(ui, id),
            WindowKind::PlanetStacking(_) => self.planet_ui(ui, id),
            WindowKind::Preprocessing(_) => self.preprocessing_ui(ui, id),
            WindowKind::Registration(_) => self.registration_ui(ui, id),
            WindowKind::ScriptRunner(_) => self.script_runner_ui(ui, id),
            WindowKind::ScriptBrowser(_) => self.script_browser_window_ui(ui, id),
            WindowKind::LiveStack(_) => self.live_stacking_window_ui(ui, id),
            WindowKind::Bundles(_) => self.bundles_window_ui(ui, id),
            WindowKind::Compare(_) => self.compare_window_ui(ui, id),
            WindowKind::AnimExport(_) => self.anim_window_ui(ui, id),
            WindowKind::WebExport(_) => self.web_window_ui(ui, id),
            WindowKind::SurfaceMosaic(_) => self.surface_window_ui(ui, id),
            WindowKind::Batch(_) => self.batch_window_ui(ui, id),
            WindowKind::Nights(_) => self.nights_window_ui(ui, id),
            WindowKind::SortFrames(_) => self.sort_frames_ui(ui, id),
            WindowKind::LightCurve(_) => self.light_curve_ui(ui, id),
            WindowKind::Solar(_) => self.solar_ui(ui, id),
            WindowKind::Moving(_) => self.moving_ui(ui, id),
            WindowKind::Period(_) => self.period_ui(ui, id),
            WindowKind::SpectralViewer(_) => self.spectral_viewer_ui(ui, id),
            WindowKind::IsophoteViewer(_) => self.isophote_viewer_ui(ui, id),
            WindowKind::Acquisition { .. } => self.acquisition_ui(ui, id),
            WindowKind::About => self.about_ui(ui, id),
            WindowKind::Help => self.help_ui(ui, id),
            WindowKind::Welcome => self.welcome_ui(ui, id),
            WindowKind::Update => self.update_ui(ui, id),
            WindowKind::Pdf { .. } => self.pdf_ui(ui, id),
            WindowKind::Palette { .. } => self.palette_ui(ui, id),
            WindowKind::Settings { .. } => self.settings_ui(ui, id),
            WindowKind::MaskPreview { source, target } => self.mask_preview_ui(ui, id, source, target),
        }
    }

    /// `CustomMdiSubWindow::mouseMoveEvent`: resize the active window against the
    /// drag-start geometry on the stored edge mask, enforcing the 250x350 minimum from both
    /// sides (title drags over the top 8 px band also resize, as the recursive filter does).
    fn apply_resize_drag(&mut self, id: u64, d: Vec2) {
        let Some((rid, m, start)) = self.resize_drag else { return };
        if rid != id || m == 0 {
            return;
        }
        let mut r = start;
        if m & 1 != 0 {
            r[1] += d.y;
            r[3] -= d.y;
        }
        if m & 2 != 0 {
            r[3] += d.y;
        }
        if m & 4 != 0 {
            r[0] += d.x;
            r[2] -= d.x;
        }
        if m & 8 != 0 {
            r[2] += d.x;
        }
        // A window already smaller than the minimum keeps its size as its minimum: a touch of the
        // edge never makes it jump taller or wider.
        let [floor_w, floor_h] = self.state.window(id).map_or([MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT], |w| min_window_size(&w.kind));
        let (mut min_w, mut min_h) = (floor_w.min(start[2]), floor_h.min(start[3]));
        // Never smaller than its content, as a Qt dialog stops at its minimum size: no row is
        // cut off and nothing has to be scrolled into view.
        if let Some([w, h]) = self.min_dims.get(&id) {
            min_w = min_w.max(*w);
            min_h = min_h.max(*h);
        }
        if r[2] < min_w {
            if m & 4 != 0 {
                r[0] = start[0] + start[2] - min_w;
            }
            r[2] = min_w;
        }
        if r[3] < min_h {
            if m & 1 != 0 {
                r[1] = start[1] + start[3] - min_h;
            }
            r[3] = min_h;
        }
        if let Some(win) = self.state.window_mut(id) {
            win.rect = r;
        }
    }

    /// Left strip of image windows (`NameStrip`, `LinkStrip`, `AdaptStrip`): three 24 px
    /// labels as tall as the longest of NAME / LINK / LINKED / ADAPT plus 10 px, Segoe UI 9 pt
    /// rotated -90 degrees, white on `#3a3a3a` (LINKED: green on `#2a5a2a`), an open-hand
    /// cursor, then the fit button at the bottom.
    ///
    /// - NAME: a drag onto an empty part of the workspace duplicates the view, a double click
    ///   renames it;
    /// - LINK: a drag onto another image links the pan and zoom of the two views (and of every
    ///   view linked already), a click on LINKED unlinks this view;
    /// - ADAPT: a drag onto another window gives it the size of this one.
    fn image_strip(&mut self, ui: &mut egui::Ui, id: u64, strip: Rect) {
        let t = PALETTE;
        let p = ui.painter_at(strip);
        let font = FontId::proportional(crate::theme::TEXT);
        let linked = self.state.window(id).is_some_and(|w| w.linked);
        let labels =
            [self.tr("NAME").to_string(), self.tr("LINK").to_string(), self.tr("LINKED").to_string(), self.tr("ADAPT").to_string()];
        let longest = labels.iter().map(|l| p.layout_no_wrap(l.clone(), font.clone(), Color32::WHITE).size().x).fold(0.0, f32::max);
        let h = (longest + 10.0).ceil();
        let rows = [
            (StripKind::Duplicate, labels[0].clone(), t.strip_label_bg, Color32::WHITE),
            (
                StripKind::Link,
                if linked { labels[2].clone() } else { labels[1].clone() },
                if linked { t.strip_label_linked } else { t.strip_label_bg },
                if linked { Color32::GREEN } else { Color32::WHITE },
            ),
            (StripKind::Adapt, labels[3].clone(), t.strip_label_bg, Color32::WHITE),
        ];
        for (k, (kind, label, bg, fg)) in rows.into_iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(strip.min.x, strip.min.y + k as f32 * h), Vec2::new(strip.width(), h));
            if r.max.y > strip.max.y - strip.width() {
                break;
            }
            p.rect_filled(r, CornerRadius::ZERO, bg);
            crate::widgets::vertical_text(&p, r, &label, font.clone(), fg, false);
            let name = match kind {
                StripKind::Duplicate => "name",
                StripKind::Link => "link",
                StripKind::Adapt => "adapt",
            };
            self.note_rect(&format!("window.{id}.{name}"), r);
            let resp = ui.interact(r, egui::Id::unique(("strip", name, id)), Sense::click_and_drag());
            crate::qt::named(&resp, name);
            if resp.hovered() && self.strip_drag.is_none() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            if resp.drag_started() {
                self.state.activate(id);
                self.strip_drag = Some((kind, id));
            }
            match kind {
                StripKind::Duplicate if resp.double_clicked() => {
                    let title = self.state.window(id).map(|w| w.title.clone()).unwrap_or_default();
                    self.rename = Some((id, title));
                }
                StripKind::Link if resp.clicked() && linked => self.unlink_view(id),
                _ => {}
            }
        }
        // The reference left strip layout: NAME, LINK, ADAPT, then addStretch, then the fit button
        // flush with the bottom of the strip (`leftLayout->addStretch(); addWidget(m_fitWindowBtn)`).
        let fit = Rect::from_min_size(Pos2::new(strip.min.x, strip.max.y - strip.width()), Vec2::splat(strip.width()));
        let fr = ui.interact(fit, egui::Id::unique(("fitbtn", id)), Sense::click());
        crate::qt::named(&fr, "Fit to Screen");
        if fr.hovered() {
            p.rect_filled(fit, CornerRadius::same(4), t.tab_hover);
        }
        if let Some(tex) = self.icons.as_ref().and_then(|i| i.get("resize")) {
            p.image(tex.id(), fit.shrink(2.0), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        if fr.on_hover_text(crate::l10n::t("Resize the window so it matches the image at its current zoom level")).clicked() {
            self.fit_window_to_zoom(id);
        }
    }

    /// `CustomMdiSubWindow::fitWindowToCurrentImageSize`: the window takes the size of the
    /// image at its current zoom, between the minimum window and 90 % of the workspace with the
    /// aspect of the image kept; when the size had to be clamped, the zoom changes so the image
    /// fills the view without bands.
    pub(crate) fn fit_window_to_zoom(&mut self, id: u64) {
        let Some(w) = self.state.window(id) else { return };
        if w.maximized || w.shaded {
            return;
        }
        let WindowKind::Image { doc } = w.kind else { return };
        let Some(d) = self.session.doc(doc) else { return };
        let (iw, ih) = (d.image.width().max(1) as f32, d.image.height().max(1) as f32);
        let scale = self.current_zoom(id);
        let [cw, ch] = view_chrome();
        let (shown_w, shown_h) = ((iw * scale).floor().max(1.0), (ih * scale).floor().max(1.0));
        let aspect = shown_w / shown_h;
        let (min_w, min_h) = (MIN_WINDOW_WIDTH - cw, MIN_WINDOW_HEIGHT - ch);
        let (max_w, max_h) = ((self.state.mdi_size[0] * 0.9).floor() - cw, (self.state.mdi_size[1] * 0.9).floor() - ch);
        let (mut vw, mut vh) = (shown_w, shown_h);
        if vw > max_w {
            vw = max_w;
            vh = (vw / aspect).floor();
        }
        if vh > max_h {
            vh = max_h;
            vw = (vh * aspect).floor();
        }
        if vw < min_w {
            vw = min_w;
            vh = (vw / aspect).floor();
        }
        if vh < min_h {
            vh = min_h;
            vw = (vh * aspect).floor();
        }
        let new_scale = (vw / iw).min(vh / ih);
        self.user_sized.insert(id);
        if let Some(win) = self.state.window_mut(id) {
            win.rect[2] = vw + cw;
            win.rect[3] = vh + ch;
            win.zoom = if (new_scale - scale).abs() > 1e-4 { new_scale } else { scale };
            win.fit = false;
            win.pan = [0.0, 0.0];
        }
    }

    /// The drag of a strip in progress: the 32 px square of its colour follows the pointer
    /// (cyan duplicate, green link, yellow adapt, as the reference's drag pixmaps) and the release drops
    /// it on the window, or the empty workspace, under the pointer.
    fn strip_drag_ui(&mut self, ui: &mut egui::Ui, mdi: Rect) {
        let Some((kind, source)) = self.strip_drag else { return };
        let (pos, down) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down()));
        if let Some(pos) = pos {
            let color = match kind {
                StripKind::Duplicate => Color32::from_rgb(0, 255, 255),
                StripKind::Link => Color32::from_rgb(0, 255, 0),
                StripKind::Adapt => Color32::from_rgb(255, 255, 0),
            };
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("strip_drag")));
            painter.rect_filled(
                Rect::from_min_size(pos + Vec2::new(4.0, 4.0), Vec2::splat(32.0)),
                CornerRadius::ZERO,
                color.gamma_multiply(0.85),
            );
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if down {
            ui.ctx().request_repaint();
            return;
        }
        self.strip_drag = None;
        let Some(pos) = pos.filter(|p| mdi.contains(*p)) else { return };
        // The topmost visible window under the pointer receives the drop.
        let target = self.state.windows.iter().rev().find(|w| {
            self.widget_rects
                .get(&format!("window.{}", w.id))
                .is_some_and(|r| Rect::from_min_size(Pos2::new(r[0], r[1]), Vec2::new(r[2], r[3])).contains(pos))
        });
        let target = target.map(|w| (w.id, matches!(w.kind, WindowKind::Image { .. })));
        match (kind, target) {
            // `MainWindow::eventFilter` on the MDI area: only a drop on the empty workspace.
            (StripKind::Duplicate, None) => self.duplicate_view(source),
            (StripKind::Link, Some((target, true))) if target != source => self.link_views(source, target),
            (StripKind::Adapt, Some((target, _))) if target != source => {
                let Some(src) = self.state.window(source).cloned() else { return };
                if let Some(win) = self.state.window_mut(target) {
                    if src.maximized {
                        win.maximized = true;
                    } else {
                        win.maximized = false;
                        win.shaded = false;
                        win.rect[2] = src.rect[2];
                        win.rect[3] = src.rect[3];
                    }
                }
                self.user_sized.insert(target);
            }
            _ => {}
        }
    }

    /// `MainWindow::eventFilter` duplicate drop: a new view of the same pixels, titled with
    /// `generateUniqueTitle` ("name (2)", "name (3)"...).
    pub(crate) fn duplicate_view(&mut self, source: u64) {
        let Some(WindowKind::Image { doc }) = self.state.window(source).map(|w| w.kind.clone()) else { return };
        let Some(d) = self.session.doc(doc) else { return };
        let (image, mask) = (d.image.clone(), d.mask.clone());
        let base = self.state.window(source).map(|w| w.title.clone()).unwrap_or_else(|| d.title.clone());
        let title = unique_title(&base);
        let new_doc = self.session.add_image(title.clone(), image, None);
        if let Some(nd) = self.session.docs.iter_mut().find(|d| d.id == new_doc) {
            nd.mask = mask;
        }
        self.show_doc(new_doc);
        self.session.log(crate::session::LogLevel::Success, format!("View Duplicated: {title}"));
        self.show_console_temporarily(2.0);
    }

    /// `CustomMdiSubWindow::handleDrop` link: the source, the target and every view that
    /// is linked already form one group, all moved to the pan and zoom of the source.
    pub(crate) fn link_views(&mut self, source: u64, target: u64) {
        let Some(src) = self.state.window(source).cloned() else { return };
        for w in &mut self.state.windows {
            if w.id == target || w.id == source || (w.linked && matches!(w.kind, WindowKind::Image { .. })) {
                w.linked = true;
                if w.id != source {
                    w.zoom = src.zoom;
                    w.pan = src.pan;
                    w.fit = src.fit;
                }
            }
        }
    }

    /// `LinkStrip::linkToggled`: a click on LINKED takes the view out of its group; a group
    /// left with one view is no group any more.
    pub(crate) fn unlink_view(&mut self, id: u64) {
        if let Some(w) = self.state.window_mut(id) {
            w.linked = false;
        }
        let rest: Vec<u64> = self.state.windows.iter().filter(|w| w.linked).map(|w| w.id).collect();
        if rest.len() == 1
            && let Some(w) = self.state.window_mut(rest[0])
        {
            w.linked = false;
        }
    }

    /// `ImageViewer::viewChanged` -> `syncView`: the linked views follow the pan and zoom of the
    /// active one.
    fn sync_linked_views(&mut self) {
        let Some(active) = self.state.active else { return };
        let Some(src) = self.state.window(active).filter(|w| w.linked).cloned() else { return };
        for w in &mut self.state.windows {
            if w.id != active && w.linked {
                w.zoom = src.zoom;
                w.pan = src.pan;
                w.fit = src.fit;
            }
        }
    }

    /// `CustomMdiSubWindow::requestRename`: the "Rename View" input dialog, which renames the
    /// window and its image buffer.
    pub(crate) fn rename_dialog(&mut self, ctx: &egui::Context) {
        let Some((id, mut text)) = self.rename.take() else { return };
        let mut done: Option<bool> = None;
        egui::Window::new(self.tr("Rename View"))
            .id(egui::Id::unique("rename_view"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(self.tr("New Name:"));
                let r = ui.add(egui::TextEdit::singleline(&mut text).hint_text(crate::examples::shown("M42")).desired_width(260.0));
                if ui.ctx().memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    done = Some(true);
                }
                ui.horizontal(|ui| {
                    if ui.button(self.tr("OK")).clicked() {
                        done = Some(true);
                    }
                    if ui.button(self.tr("Cancel")).clicked() {
                        done = Some(false);
                    }
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    done = Some(false);
                }
            });
        match done {
            Some(true) => {
                let name = text.trim().to_string();
                if !name.is_empty() {
                    let doc = match self.state.window(id).map(|w| w.kind.clone()) {
                        Some(WindowKind::Image { doc }) => Some(doc),
                        _ => None,
                    };
                    if let Some(w) = self.state.window_mut(id) {
                        w.title = name.clone();
                    }
                    if let Some(d) = doc.and_then(|d| self.session.docs.iter_mut().find(|x| x.id == d)) {
                        d.title = name;
                    }
                }
            }
            Some(false) => {}
            None => self.rename = Some((id, text)),
        }
    }

    /// `ImageViewer` Shift + drag: the rubber band (yellow, 2 px, dashed) becomes a new view
    /// of the selected pixels, titled `<image>_selection`, with "Crop from Selection (ROI)" in its
    /// history.
    fn selection_to_new_view(&mut self, id: u64, doc: u64, a: Pos2, b: Pos2) {
        let (x0, y0) = (a.x.min(b.x).round() as i64, a.y.min(b.y).round() as i64);
        let (w, h) = ((a.x - b.x).abs().round() as i64, (a.y - b.y).abs().round() as i64);
        if w <= 0 || h <= 0 {
            return;
        }
        let Some(d) = self.session.doc(doc) else { return };
        let cropped = match astrot_ops::crop_clamped(&d.image, x0, y0, w, h) {
            Ok(img) => img,
            Err(e) => {
                self.session.log(crate::session::LogLevel::Error, format!("Selection: {e}"));
                return;
            }
        };
        let parent = self.state.window(id).map(|w| w.title.clone()).unwrap_or_else(|| d.title.clone());
        let title = child_title(&parent, "_selection");
        let new_doc = self.session.add_image(title, cropped, None);
        if let Some(nd) = self.session.docs.iter_mut().find(|d| d.id == new_doc) {
            nd.history.push("Crop from Selection (ROI)".to_string());
        }
        self.show_doc(new_doc);
    }

    /// Preview image for `doc` from an open tool window with Preview checked. The existing
    /// stretch tools preview over the MDI image; CLAHE uses the separate canvas in its dialog.
    /// The tool window whose preview is drawn over the view of `doc`, with its command.
    fn previewing_tool(&self, doc: u64) -> Option<(u64, String)> {
        self.state.windows.iter().find_map(|w| match &w.kind {
            WindowKind::Tool { command, target: Some(t), preview: true, .. } if *t == doc && mdi_previewable(command) => {
                Some((w.id, command.clone()))
            }
            _ => None,
        })
    }

    /// The sign over a preview that is being worked out for the tool window `tool`, the one of a
    /// running Apply. Under a curve drawn live the view is right already, and while a slider moves
    /// nothing runs: neither has a sign. The full size that follows a preview leaves it readable.
    /// `cover` is the window that hides a part of `area`, if any.
    pub(crate) fn preview_sign(&mut self, p: &egui::Painter, area: Rect, cover: Option<Rect>, tool: u64, command: &str, drawing: bool) {
        let live = self.live_curves.values().any(|l| l.tool == tool);
        let first = self.preview_jobs.contains_key(&tool);
        let detecting = command == "astrospike" && !self.preview_cache.contains_key(&tool);
        let refining = drawing || self.full_previews.contains_key(&tool) || self.sharp_channels.get(&tool).is_some_and(|s| s.job.is_some());
        if live || self.slider_drag || !(first || refining || detecting) {
            self.preview_since.remove(&tool);
            return;
        }
        let since = *self.preview_since.entry(tool).or_insert(self.time);
        p.ctx().request_repaint();
        if self.time - since >= PREVIEW_SIGN_DELAY {
            let text = format!("Processing {}...", crate::dialogs::tool_title(command));
            working_sign(p, area, uncovered_middle(area, cover), self.time, &text, first || detecting);
        }
    }

    /// The last preview of a tool window while the next one is worked out, when it still shows the
    /// image as it is now.
    fn last_preview(&self, tool: u64, doc: u64, revision: u64) -> Option<(String, std::sync::Arc<astrot_core::Image>)> {
        let of = format!(":doc={doc}:rev={revision}:");
        self.preview_cache.get(&tool).filter(|(key, _)| key.contains(&of)).cloned()
    }

    pub(crate) fn preview_for(&mut self, doc: u64) -> Option<(String, std::sync::Arc<astrot_core::Image>)> {
        let tool = self.state.windows.iter().find_map(|w| match &w.kind {
            WindowKind::Tool { command, target: Some(t), values, preview: true } if *t == doc && mdi_previewable(command) => {
                Some((w.id, command.clone(), values.clone()))
            }
            _ => None,
        });
        let Some(tool) = tool else {
            self.live_curves.remove(&doc);
            return None;
        };
        if self.live_curves.get(&doc).is_some_and(|l| l.tool != tool.0) {
            self.live_curves.remove(&doc);
        }
        self.tool_preview_for(tool.0, doc, &tool.1, &tool.2, false).0
    }

    /// Calculate/cache a tool-window preview. CLAHE processes the full source (like the reference's
    /// `ClaheDialog::updatePreview`) and waits 200 ms after the last parameter change before
    /// rerunning; the other tools show their [`PREVIEW_SIDE`] proxy at once and the full frame once
    /// the values hold still.
    /// The stars AstroSpike finds in `doc` (`StarDetectionThread`): detected once per revision of
    /// the image on a thread of its own, the list is empty in the lock until the thread is done.
    pub(crate) fn spike_detection(&mut self, doc: u64) -> Option<SpikeDetection> {
        let d = self.session.doc(doc)?;
        let revision = d.revision;
        if let Some((r, found)) = self.spike_stars.get(&doc)
            && *r == revision
        {
            return Some(found.clone());
        }
        let found = SpikeDetection::default();
        let (image, out) = (d.image.clone(), found.clone());
        std::thread::spawn(move || {
            let _ = out.set(in_background(|| astrot_engine::astrospike_stars(&image)));
        });
        self.spike_stars.insert(doc, (revision, found.clone()));
        Some(found)
    }

    /// The preview of AstroSpike (`updateSpikePreview`): the stars of the whole frame, filtered by
    /// the threshold and the canvas edits, laid out on the frame and drawn scaled on a copy of at
    /// most 2048 px (`MAX_PREVIEW_DIM`); moving a slider never detects again.
    fn spike_preview(
        &mut self,
        tool_id: u64,
        doc: u64,
        values: &serde_json::Value,
        key: String,
    ) -> (Option<(String, std::sync::Arc<astrot_core::Image>)>, bool) {
        use astrot_ops::spikes::{DEFAULT_PLACED_STAR, SpikeConfig, edit_stars, filter_stars, render_spikes_scaled};
        let Some(found) = self.spike_detection(doc) else { return (None, false) };
        let Some(all) = found.get() else { return (self.preview_cache.get(&tool_id).cloned(), true) };
        let Some(source) = self.session.doc(doc) else { return (None, false) };
        let revision = source.revision;
        let base = match self.spike_base.get(&doc) {
            Some((rev, base)) if *rev == revision => base.clone(),
            _ => {
                let Some(base) = box_proxy(&source.image, 2048) else { return (None, false) };
                let base = std::sync::Arc::new(base);
                self.spike_base.insert(doc, (revision, base.clone()));
                base
            }
        };
        let Some(source) = self.session.doc(doc) else { return (None, false) };
        let scale = 1.0 / source.image.width().max(source.image.height()).div_ceil(2048).max(1) as f32;
        let number = |k: &str, default: f64| values.get(k).and_then(serde_json::Value::as_f64).unwrap_or(default) as f32;
        let points = |k: &str| -> Vec<(f32, f32)> {
            values
                .get(k)
                .and_then(serde_json::Value::as_array)
                .map(|l| l.iter().filter_map(|p| Some((p.get(0)?.as_f64()? as f32, p.get(1)?.as_f64()? as f32))).collect())
                .unwrap_or_default()
        };
        let star_size = number("star_size", f64::from(DEFAULT_PLACED_STAR));
        let add: Vec<(f32, f32, f32)> = points("add_stars").into_iter().map(|(x, y)| (x, y, star_size)).collect();
        let Ok(cfg) = serde_json::from_value::<SpikeConfig>(values.clone()) else { return (None, false) };
        let stars = edit_stars(&source.image, filter_stars(all, cfg.threshold), &add, &points("erase_stars"), number("erase_radius", 20.0));
        let mut out = (*base).clone();
        render_spikes_scaled(&mut out, &stars, &cfg, scale);
        if let Some(mask) = source.mask.as_ref().and_then(|m| mask_at(m, [source.image.width(), source.image.height()], &base)) {
            crate::session::blend_result(&mut out, &base, &mask);
        }
        let out = std::sync::Arc::new(out);
        self.preview_cache.insert(tool_id, (key.clone(), out.clone()));
        (Some((key, out)), false)
    }

    /// The preview of a tool at the full size of the frame, worked out on a thread of its own so
    /// the window never waits for it: the proxy preview stays on show until it arrives. A frame
    /// no larger than the proxy, and the tools that preview the whole frame or a proxy of their
    /// own, have nothing to add.
    /// The curve of `command` with `values` on every level of every channel of `doc`, kept in
    /// [`AstroTApp::live_curves`] for the view: the tool runs on one row of the 65536 levels.
    fn live_curve(&mut self, tool_id: u64, doc: u64, command: &str, values: &serde_json::Value, key: &str) {
        if self.live_curves.get(&doc).is_some_and(|l| l.tool == tool_id && l.key == key) {
            return;
        }
        let Some(source) = self.session.doc(doc) else { return };
        // A curve moves the numbers of the image: those of another space are not the ones on screen.
        if crate::viewcolor::differs(&source.image) {
            return;
        }
        let channels = source.image.channels();
        let levels = (0..65536u32).map(|i| i as f32 / 65535.0).collect::<Vec<f32>>().repeat(channels);
        let Ok(mut ramp) = astrot_core::Image::from_planar(65536, 1, channels, levels) else { return };
        ramp.meta = source.image.meta.clone();
        let spec = self.session.engine.find(command);
        let base = self.session.engine.dialog_defaults(command);
        let values = match spec {
            Some(spec) => crate::dialogs::normalize_lists(spec.params, base.as_ref(), values.clone()),
            None => values.clone(),
        };
        let mut engine = astrot_engine::Engine::new();
        engine.image = Some(ramp);
        if engine.exec_json(command, &values).is_err() {
            return;
        }
        let Some(curve) = engine.image.take().filter(|c| c.width() == 65536 && c.channels() == channels) else { return };
        let Some(proxy) = self.doc_proxy(doc) else { return };
        let mut sample = proxy_image(&proxy, 1024).unwrap_or_else(|| (*proxy).clone());
        for (c, plane) in sample.planes_mut().enumerate() {
            let Some(levels) = curve.plane(c) else { continue };
            crate::parx::each_mut(plane, |v| *v = levels[usize::from(astrot_stats::robust::word_of(*v))]);
        }
        self.live_curves.insert(
            doc,
            LiveCurve { tool: tool_id, key: key.to_string(), curve: std::sync::Arc::new(curve), sample: std::sync::Arc::new(sample) },
        );
    }

    fn full_preview(
        &mut self,
        tool_id: u64,
        doc: u64,
        command: &str,
        values: &serde_json::Value,
        key: &str,
    ) -> Option<(String, std::sync::Arc<astrot_core::Image>)> {
        if matches!(command, "clahe" | "solar_process" | "astrospike" | "astro_stretch") || command.starts_with("veralux_") {
            return None;
        }
        let full_key = format!("{key}:full");
        if let Some((pending, rx)) = self.full_previews.get(&tool_id) {
            match rx.try_recv() {
                Ok(result) => {
                    let current = *pending == key;
                    self.full_previews.remove(&tool_id);
                    if current && let Some(img) = result {
                        let img = std::sync::Arc::new(img);
                        self.preview_cache.insert(tool_id, (full_key.clone(), img.clone()));
                        return Some((full_key, img));
                    }
                    if current {
                        return None;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.full_previews.remove(&tool_id);
                    return None;
                }
            }
        }
        let source = self.session.doc(doc)?;
        if source.image.width().max(source.image.height()) <= PREVIEW_SIDE {
            return None;
        }
        // The copy the tool works on, its result and what it needs meanwhile: when the memory is short the
        // reduced preview stays on show.
        let reserve = astrot_core::host::total_memory_bytes().map_or(0, crate::session::memory_reserve);
        if crate::states::free_memory() < 4 * crate::session::image_bytes(source) + reserve {
            return None;
        }
        let mask = source.mask.clone();
        let (blends, limited) = (matches!(command, "clahe" | "ghs"), astrot_engine::limited_by_mask(command, values));
        let frame = self.frame_arc(doc)?;
        let spec = self.session.engine.find(command);
        let base = self.session.engine.dialog_defaults(command);
        let values = match spec {
            Some(spec) => crate::dialogs::normalize_lists(spec.params, base.as_ref(), values.clone()),
            None => values.clone(),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let command = command.to_string();
        let wake = self.repaint.clone();
        std::thread::spawn(move || {
            let out = in_background(|| {
                let mut engine = astrot_engine::Engine::new();
                engine.image = Some((*frame).clone());
                engine.mask = mask.clone().filter(|_| blends);
                let mut out = engine.exec_json(&command, &values).ok().and_then(|_| engine.image.take())?;
                if let Some(mask) = mask.filter(|_| limited) {
                    crate::session::blend_result(&mut out, &frame, &mask);
                }
                Some(out)
            });
            let _ = tx.send(out);
            if let Some(ctx) = wake {
                ctx.request_repaint();
            }
        });
        self.full_previews.insert(tool_id, (key.to_string(), rx));
        None
    }

    /// The frame of `doc` at its current revision, for the threads that work on it: it shares the
    /// pixels of the document.
    pub(crate) fn frame_arc(&mut self, doc: u64) -> Option<std::sync::Arc<astrot_core::Image>> {
        let source = self.session.doc(doc)?;
        let revision = source.revision;
        if let Some((d, r, img)) = &self.full_frame
            && *d == doc
            && *r == revision
        {
            return Some(img.clone());
        }
        let copy = std::sync::Arc::new(source.image.clone());
        self.full_frame = Some((doc, revision, copy.clone()));
        Some(copy)
    }

    /// The [`PREVIEW_SIDE`] proxy of `doc` at its current revision, taken once per revision.
    pub(crate) fn doc_proxy(&mut self, doc: u64) -> Option<std::sync::Arc<astrot_core::Image>> {
        let source_doc = self.session.doc(doc)?;
        let revision = source_doc.revision;
        if let Some((rev, proxy)) = self.proxy_cache.get(&doc)
            && *rev == revision
        {
            return Some(proxy.clone());
        }
        let proxy = std::sync::Arc::new(proxy_image(&source_doc.image, PREVIEW_SIDE)?);
        self.proxy_cache.insert(doc, (revision, proxy.clone()));
        Some(proxy)
    }

    pub(crate) fn tool_preview_for(
        &mut self,
        tool_id: u64,
        doc: u64,
        command: &str,
        values: &serde_json::Value,
        debounce: bool,
    ) -> (Option<(String, std::sync::Arc<astrot_core::Image>)>, bool) {
        use std::hash::{Hash, Hasher};

        let Some(source_doc) = self.session.doc(doc) else { return (None, false) };
        let revision = source_doc.revision;
        // CLAHE and GHS blend through the mask themselves; the result of the others is blended here,
        // as Apply does.
        let blends = matches!(command, "clahe" | "ghs");
        let limited = astrot_engine::limited_by_mask(command, values);
        let uses_mask = blends || limited;
        // The fingerprint of the mask reads 4096 samples spread over it: hashing a mask of a
        // large frame at every frame of the dialog cost more than the preview itself.
        let mut mask_hasher = std::collections::hash_map::DefaultHasher::new();
        if let Some(m) = source_doc.mask.as_ref().filter(|_| uses_mask) {
            m.len().hash(&mut mask_hasher);
            let step = (m.len() / 4096).max(1);
            for v in m.iter().step_by(step) {
                v.to_bits().hash(&mut mask_hasher);
            }
        }
        let key = format!("{command}:{values}:doc={doc}:rev={revision}:mask={:016x}", mask_hasher.finish());
        let full_key = format!("{key}:full");
        let (channels, masked, large) = {
            let i = &source_doc.image;
            (i.channels(), source_doc.mask.is_some(), i.width().max(i.height()) > PREVIEW_SIDE)
        };
        let curve = curve_preview(command, values, channels, masked);
        if let Some((cached_key, image)) = self.preview_cache.get(&tool_id)
            && (*cached_key == key || *cached_key == full_key)
        {
            let shown = (cached_key.clone(), image.clone());
            if self.live_curves.get(&doc).is_some_and(|l| l.tool == tool_id) {
                self.live_curves.remove(&doc);
            }
            // the proxy is on show: the frame at its own size follows once the values hold still
            if *cached_key == key
                && !self.slider_drag
                && let Some(full) = self.full_preview(tool_id, doc, command, values, &key)
            {
                return (Some(full), false);
            }
            return (Some(shown), false);
        }
        if command == "astrospike" {
            return self.spike_preview(tool_id, doc, values, key);
        }
        // The previews are worked out when the slider is released; the last one stays meanwhile.
        if self.slider_drag {
            return (self.preview_cache.get(&tool_id).cloned(), true);
        }
        // On a large frame a curve draws the whole frame of the view through it at once, until the
        // frame worked out at its own size arrives.
        if curve && large {
            self.live_curve(tool_id, doc, command, values, &key);
            let shown = self.preview_cache.get(&tool_id).cloned();
            if let Some(full) = self.full_preview(tool_id, doc, command, values, &key) {
                self.live_curves.remove(&doc);
                return (Some(full), false);
            }
            return (shown, true);
        }
        if curve {
            self.live_curves.remove(&doc);
        }
        if self.failed_previews.get(&tool_id).is_some_and(|k| *k == key) {
            return (None, false);
        }
        if let Some((of, rx)) = self.preview_jobs.get(&tool_id) {
            let of = of.clone();
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => return (self.last_preview(tool_id, doc, revision), true),
                result => {
                    self.preview_jobs.remove(&tool_id);
                    if let Some(ctx) = &self.repaint {
                        ctx.request_repaint();
                    }
                    match result.ok().flatten() {
                        Some(img) => {
                            let img = std::sync::Arc::new(img);
                            self.preview_cache.insert(tool_id, (of.clone(), img.clone()));
                            if of == key {
                                return (Some((key, img)), false);
                            }
                        }
                        None => {
                            self.failed_previews.insert(tool_id, of.clone());
                            if of == key {
                                return (None, false);
                            }
                        }
                    }
                }
            }
        }
        // Only a preview that has to be computed again reads the frame.
        let Some(source_doc) = self.session.doc(doc) else { return (None, false) };
        let (width, height) = (source_doc.image.width(), source_doc.image.height());
        let mask = if uses_mask { source_doc.mask.clone() } else { None };
        if command == "clahe" && debounce {
            let since = match self.preview_debounce.get(&tool_id) {
                Some((pending_key, since)) if *pending_key == key => *since,
                _ => {
                    self.preview_debounce.insert(tool_id, (key.clone(), self.time));
                    return (self.preview_cache.get(&tool_id).cloned(), true);
                }
            };
            let delay = if self.preview_cache.contains_key(&tool_id) { 0.2 } else { 0.3 };
            if self.time - since < delay {
                return (self.preview_cache.get(&tool_id).cloned(), true);
            }
            self.preview_debounce.remove(&tool_id);
        }
        // the sharpening of a solar stack, the crop of a planet and the stars of Auto Stretch work in
        // pixels of the image: the whole frame
        let (input, own_mask) = if matches!(command, "clahe" | "solar_process" | "planetproj" | "astro_stretch") {
            let Some(source_doc) = self.session.doc(doc) else { return (None, false) };
            (source_doc.image.clone(), mask.clone().filter(|_| blends))
        } else if command.starts_with("veralux_") {
            let Some(source_doc) = self.session.doc(doc) else { return (None, false) };
            let Some(proxy) = veralux_proxy(&source_doc.image) else { return (None, false) };
            (proxy, None)
        } else {
            let Some(proxy) = self.doc_proxy(doc) else { return (None, false) };
            let proxy = (*proxy).clone();
            let proxy_mask = if command == "ghs" {
                match &mask {
                    Some(mask) => match proxy_mask(mask, width, height, PREVIEW_SIDE) {
                        Some(mask) => Some(mask.into()),
                        None => return (None, false),
                    },
                    None => None,
                }
            } else {
                None
            };
            (proxy, proxy_mask)
        };
        // The text fields that stand for a list are split into the list the command expects.
        let spec = self.session.engine.find(command);
        let base = self.session.engine.dialog_defaults(command);
        let values = match spec {
            Some(spec) => crate::dialogs::normalize_lists(spec.params, base.as_ref(), values.clone()),
            None => values.clone(),
        };
        let under = mask.filter(|_| limited).and_then(|m| mask_at(&m, [width, height], &input)).map(|m| (m, input.clone()));
        let mut engine = astrot_engine::Engine::new();
        engine.image = Some(input);
        engine.mask = own_mask;
        let name = command.to_string();
        let mut work = move || {
            engine.exec_json(&name, &values).ok()?;
            let mut out = engine.image.take()?;
            if let Some((mask, before)) = &under {
                crate::session::blend_result(&mut out, before, mask);
            }
            Some(out)
        };
        // In the application the window never waits for a preview: the last one stays, under the
        // sign of the work, until the new one arrives.
        if self.background_jobs {
            let (tx, rx) = std::sync::mpsc::channel();
            let wake = self.repaint.clone();
            std::thread::spawn(move || {
                let _ = tx.send(in_background(work));
                if let Some(ctx) = wake {
                    ctx.request_repaint();
                }
            });
            self.preview_jobs.insert(tool_id, (key, rx));
            return (self.last_preview(tool_id, doc, revision), true);
        }
        let Some(out) = work() else {
            self.failed_previews.insert(tool_id, key);
            return (None, false);
        };
        let out = std::sync::Arc::new(out);
        self.preview_cache.insert(tool_id, (key.clone(), out.clone()));
        (Some((key, out)), false)
    }

    fn image_content(&mut self, ui: &mut egui::Ui, id: u64, doc: u64, content: Rect) {
        let t = PALETTE;
        let strip = Rect::from_min_size(content.min, Vec2::new(t.sub_strip_width, content.height()));
        self.image_strip(ui, id, strip);
        let area = Rect::from_min_max(Pos2::new(strip.max.x + 2.0, content.min.y + 2.0), content.max);
        let ctx = ui.ctx().clone();
        let (fit, pan) = self.state.window(id).map_or((None, [0.0, 0.0]), |w| ((!w.fit).then_some(w.zoom), w.pan));
        let density = ctx.pixels_per_point();
        // The zoom of a frame of a size, and its place in the window.
        let zoom_of = |[iw, ih]: [usize; 2]| fit.unwrap_or_else(|| (area.width() / iw.max(1) as f32).min(area.height() / ih.max(1) as f32));
        let place = |[iw, ih]: [usize; 2]| {
            let zoom = zoom_of([iw, ih]);
            let size = Vec2::new(iw as f32 * zoom, ih as f32 * zoom);
            let at = area.center() - Vec2::new(pan[0] * zoom, pan[1] * zoom) - size / 2.0;
            // The pixels of the image start with those of the screen, so they are all as wide.
            Rect::from_min_size((at.to_vec2() * density).round().to_pos2() / density, size)
        };
        let shown = self.ensure_view(&ctx, id, doc, &crate::docview::Screen { area, place: &place });
        let Some([iw, ih]) = shown else { return };
        let Some(layers) = self.textures.get(&id).and_then(|vt| vt.layers.clone()) else { return };
        if let Some(d) = self.session.doc(doc) {
            self.shown_dims.insert(doc, [d.image.width(), d.image.height()]);
        }
        let zoom = zoom_of([iw, ih]);
        let img_rect = place([iw, ih]);
        let p = ui.painter_at(area);
        // Image pixels and screen, row 0 of a FITS image at the bottom as the engine shows it.
        let flip = self.session.doc(doc).is_some_and(|d| !d.image.meta.display_top_down);
        // The picture from before a crop or a resize, for the moment the new one takes: nothing of the
        // image is under the pointer yet.
        if self.session.doc(doc).is_some_and(|d| [d.image.width(), d.image.height()] != [iw, ih]) {
            layers.paint(&p, img_rect, flip);
            self.note_rect(&format!("window.{id}.image"), img_rect);
            ui.ctx().request_repaint();
            return;
        }
        let ihf = ih as f32;
        let origin = img_rect.min;
        let to_view = move |x: f32, y: f32| Pos2::new(origin.x + x * zoom, origin.y + (if flip { ihf - y } else { y }) * zoom);
        let to_pixels = move |pos: Pos2| {
            let v = (pos.y - origin.y) / zoom;
            Pos2::new((pos.x - origin.x) / zoom, if flip { ihf - v } else { v })
        };
        layers.paint(&p, img_rect, flip);
        if self.star_overlay_doc == Some(doc) {
            for star in &self.star_overlays {
                let at = to_view(star.x as f32, star.y as f32);
                let mark = crate::snapshot::StarMark {
                    center: (at.x, at.y),
                    radius_x: (star.fwhmx * 2.0) as f32 * zoom,
                    radius_y: (star.fwhmy * 2.0) as f32 * zoom,
                    angle_deg: if flip { -star.angle_deg as f32 } else { star.angle_deg as f32 },
                    saturated: star.saturated,
                };
                let Some(points) = crate::snapshot::star_ellipse_vertices(mark) else { continue };
                let color = if star.saturated {
                    Color32::from_rgba_unmultiplied(191, 56, 255, 230)
                } else {
                    Color32::from_rgba_unmultiplied(255, 102, 0, 230)
                };
                let stroke = Stroke::new(if star.saturated { 3.0 } else { 1.5 }, color);
                for segment in points.windows(2) {
                    p.line_segment([Pos2::new(segment[0].0, segment[0].1), Pos2::new(segment[1].0, segment[1].1)], stroke);
                }
            }
        }
        if self.wcs_grid_visible
            && let Some(wcs) = self.session.doc(doc).and_then(|image| astrot_core::wcs::Wcs::from_meta(&image.image.meta))
        {
            // the grid alone: the compass is the movable one of the Annotation Tool
            if let Some(geometry) = crate::snapshot::wcs_grid_geometry(&wcs, iw, ih, 0) {
                crate::snapshot::paint_wcs_grid(&p, img_rect, zoom, &geometry, flip);
            }
        }
        if self.annotation_doc == Some(doc) {
            let color = Color32::from_rgba_unmultiplied(128, 255, 77, 230);
            let stroke = Stroke::new(1.0, color);
            let wcs = self.session.doc(doc).and_then(|d| astrot_core::wcs::Wcs::from_meta(&d.image.meta));
            for annotation in &self.session.engine.annotations {
                let Some((x, y)) = annotation.position else { continue };
                if !x.is_finite() || !y.is_finite() {
                    continue;
                }
                let center = to_view(x as f32, y as f32);
                let radius = crate::snapshot::annotation_radius_px(annotation, wcs.as_ref()).map(|r| r * zoom).filter(|r| r.is_finite());
                let mut label = center + Vec2::new(5.0, -5.0);
                if let Some((x, y)) = annotation.end_position {
                    if x.is_finite() && y.is_finite() {
                        let end = to_view(x as f32, y as f32);
                        p.line_segment([center, end], stroke);
                    }
                } else if !crate::snapshot::annotation_label_only(annotation, radius) {
                    if let Some(radius) = radius.filter(|r| *r > 5.0) {
                        p.circle_stroke(center, radius, stroke);
                        let direction = Vec2::new(2.0_f32.sqrt() * 0.5, -2.0_f32.sqrt() * 0.5);
                        let from = center + direction * radius;
                        label = center + direction * (radius * 1.3);
                        p.line_segment([from, label], stroke);
                    } else {
                        for (a, b) in [
                            (center + Vec2::new(0.0, -15.0), center + Vec2::new(0.0, -5.0)),
                            (center + Vec2::new(0.0, 5.0), center + Vec2::new(0.0, 15.0)),
                            (center + Vec2::new(-15.0, 0.0), center + Vec2::new(-5.0, 0.0)),
                            (center + Vec2::new(5.0, 0.0), center + Vec2::new(15.0, 0.0)),
                        ] {
                            p.line_segment([a, b], stroke);
                        }
                    }
                }
                if !annotation.name.is_empty() {
                    p.text(label, Align2::LEFT_BOTTOM, &annotation.name, FontId::proportional(18.0), color);
                }
            }
        }
        // The catalogue objects of the Annotation Tool, as the reference's overlay paints them.
        if self.annotation_doc == Some(doc)
            && !self.session.engine.catalog_objects.is_empty()
            && let Some(wcs) = self.session.doc(doc).and_then(|d| astrot_core::wcs::Wcs::from_meta(&d.image.meta))
        {
            let look = crate::catalog_overlay::Look::of(&wcs, flip);
            let to_screen = move |x: f64, y: f64| Pos2::new(origin.x + x as f32 * zoom, origin.y + y as f32 * zoom);
            crate::catalog_overlay::draw_screen(
                &p,
                &self.session.engine.catalog_objects,
                look,
                iw,
                ih,
                flip,
                f64::from(zoom),
                area,
                &to_screen,
            );
        }
        if self.tilt_overlay_doc == Some(doc)
            && let Some(tilt) = self.tilt_overlay
        {
            let metrics = crate::snapshot::TiltMetrics { quadrants: tilt.quadrants, centre_fwhm: tilt.centre_fwhm };
            if let Some(geometry) = crate::snapshot::tilt_overlay_geometry(iw, ih, metrics) {
                let points = geometry.points.map(|(x, y)| to_view(x, y));
                let centre = to_view(geometry.centre.0, geometry.centre.1);
                let color = Color32::from_rgb(255, 204, 179);
                let stroke = Stroke::new(2.0, color);
                for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 1), (3, 0), (0, 2)] {
                    p.line_segment([Pos2::new(points[a].x, points[a].y), Pos2::new(points[b].x, points[b].y)], stroke);
                }
                // The labels stay outside the figure, whichever way up it is.
                let (first, second) =
                    if flip { (Align2::CENTER_TOP, Align2::CENTER_BOTTOM) } else { (Align2::CENTER_BOTTOM, Align2::CENTER_TOP) };
                let labels = [(points[0], first), (points[1], first), (points[2], second), (points[3], second)];
                for (value, (point, alignment)) in geometry.labels[..4].iter().zip(labels) {
                    let offset = if alignment == Align2::CENTER_BOTTOM { Vec2::new(0.0, -20.0) } else { Vec2::new(0.0, 20.0) };
                    p.text(point + offset, alignment, format!("{value:.2}"), FontId::proportional(20.0), color);
                }
                p.text(
                    centre + Vec2::new(0.0, 20.0),
                    Align2::CENTER_TOP,
                    format!("{:.2}", geometry.labels[4]),
                    FontId::proportional(20.0),
                    color,
                );
            }
        }
        if self.session.engine.disto
            && let Some(wcs) = self.session.doc(doc).and_then(|d| astrot_core::wcs::Wcs::from_meta(&d.image.meta))
        {
            let color = Color32::from_rgb(204, 0, 0);
            let radius = if zoom < 1.0 { 3.0 * zoom } else { 3.0 };
            let stroke = Stroke::new(3.0, color);
            if let Some(image) = self.session.doc(doc) {
                for (start, end) in crate::snapshot::wcs_distortion_vectors(&wcs, image.image.width(), image.image.height()) {
                    let a = to_view(start.0, start.1);
                    let b = to_view(end.0, end.1);
                    p.circle_filled(a, radius, color);
                    p.line_segment([a, b], stroke);
                }
            }
        }
        self.note_rect(&format!("window.{id}.image"), img_rect);
        // The image a tool is working on: dimmed, with the running tool and a turning arc. the reference
        // applies in place, so a tool that finishes within a second changes the image at once and
        // the veil only comes for the long ones.
        if self.job.as_ref().is_some_and(|j| j.job.doc == doc) {
            ui.ctx().request_repaint();
        }
        if let Some(job) = self.job.as_ref().filter(|j| j.job.doc == doc && self.time - j.started >= 1.0) {
            working_sign(&p, area, area.center(), self.time, &format!("Processing {}...", job.title), true);
            if area.contains(ui.input(|i| i.pointer.hover_pos()).unwrap_or(Pos2::ZERO)) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Progress);
            }
        } else if let Some((tool, command)) = self.previewing_tool(doc) {
            let drawing = self.pending_textures.contains_key(&id);
            // the windows above are drawn later in the frame: their place is the one of the state
            let cover = self
                .widget_rects
                .get("mdi")
                .map(|r| Rect::from_min_size(Pos2::new(r[0], r[1]), Vec2::new(r[2], r[3])))
                .and_then(|mdi| self.state.window(tool).map(|w| self.outer_rect(mdi, w)));
            self.preview_sign(&p, area, cover, tool, &command, drawing);
        }
        let resp = ui.interact(area, egui::Id::unique(("view", id)), Sense::click_and_drag());
        // The magnifier (`display/hide_magnifier`), while the pointer is on this image and not on
        // a window or a menu over it. It is drawn over everything, so it can leave the window.
        if !self.settings.hide_magnifier
            && resp.hovered()
            && let Some(cursor) = ui.ctx().pointer_hover_pos()
            && img_rect.contains(cursor)
        {
            let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("magnifier"));
            let lens = lens_rect(cursor, ui.ctx().viewport_rect());
            let over = ui.ctx().layer_painter(layer).with_clip_rect(lens);
            over.rect_filled(lens, CornerRadius::ZERO, Color32::BLACK);
            // the image at four times its zoom, the point under the pointer in the middle
            use crate::docview::MAGNIFICATION;
            let c = lens.center();
            let large = Rect::from_min_size(c + (img_rect.min - cursor) * MAGNIFICATION, img_rect.size() * MAGNIFICATION);
            self.ensure_lens(ui.ctx(), id, doc, large, lens, flip);
            if let Some(layers) = self.textures.get(&id).and_then(|vt| vt.layers.as_ref()) {
                layers.paint_lens(&over, large, flip);
            }
            over.rect_stroke(lens, CornerRadius::ZERO, Stroke::new(1.0, t.sub_border_active), StrokeKind::Inside);
            // the central cross (white, 1 px, 5 px arms)
            let cross = Stroke::new(1.0, Color32::WHITE);
            over.line_segment([c - Vec2::new(5.0, 0.0), c + Vec2::new(5.0, 0.0)], cross);
            over.line_segment([c - Vec2::new(0.0, 5.0), c + Vec2::new(0.0, 5.0)], cross);
        }
        if resp.clicked() || resp.drag_started() {
            self.state.activate(id);
        }
        self.image_menu(&resp, id);
        // `ImageViewer::mouseMoveEvent`: over the image the pointer is a cross, a closed
        // hand while the drag pans. The tool modes below set their own pointer after this one.
        if resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if resp.hover_pos().is_some_and(|pos| img_rect.contains(pos)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        // Shift + drag: the rubber band of a new view (`ImageViewer::mousePressEvent`).
        if resp.drag_started()
            && ui.input(|i| i.modifiers.shift)
            && let Some(pos) = ui.input(|i| i.pointer.press_origin())
        {
            self.roi_drag = Some((id, to_pixels(pos)));
        }
        let roi = self.roi_drag.filter(|(rid, _)| *rid == id).map(|(_, start)| start);
        if let (Some(start), Some(now)) = (roi, resp.interact_pointer_pos().or_else(|| ui.input(|i| i.pointer.latest_pos()))) {
            let a = to_view(start.x, start.y);
            let r = Rect::from_two_pos(a, now);
            let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            selection_outline(&p, &pts, zoom);
            if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                self.roi_drag = None;
                let end = to_pixels(now);
                self.selection_to_new_view(id, doc, start, end);
            }
        }
        // `ImageViewer::Mode_Selection` while a tool takes a region of this image (Background
        // Neutralization): a drag draws the rectangle (yellow, 2 px, dashed, filled at 30 alpha),
        // Ctrl + drag pans as usual, and the rectangle stays on the image while the tool is open.
        let region_tool = self.state.windows.iter().rev().find_map(|w| match &w.kind {
            WindowKind::Tool { command, target: Some(t), values, .. }
                if *t == doc
                    && (matches!(command.as_str(), "background_neutralization" | "ghs")
                        || (command == "deconv" && values.get("method").and_then(serde_json::Value::as_str) == Some("ls"))) =>
            {
                Some((w.id, values.clone()))
            }
            _ => None,
        });
        let mut selecting = false;
        // Larson-Sekanina: Shift + click on the image is the centre of the rotation
        if let Some((tool, values)) = &region_tool
            && values.get("method").and_then(serde_json::Value::as_str) == Some("ls")
            && resp.clicked()
            // the held key, or the modifiers the click itself carries
            && ui.input(|i| {
                i.modifiers.shift || i.events.iter().any(|e| matches!(e, egui::Event::PointerButton { modifiers, .. } if modifiers.shift))
            })
            && let Some(pos) = resp.interact_pointer_pos()
        {
            let at = to_pixels(pos);
            if let Some(w) = self.state.window_mut(*tool)
                && let WindowKind::Tool { values, .. } = &mut w.kind
            {
                values["ls_cx"] = serde_json::json!(at.x.round());
                values["ls_cy"] = serde_json::json!(at.y.round());
            }
        }
        if let Some((tool, values)) = &region_tool {
            let n = |k: &str| values.get(k).and_then(serde_json::Value::as_f64).unwrap_or(0.0) as f32;
            // The crop of the Rotate & Crop tool is turned by its angle about the centre of the box.
            let (turn, ratio) = if values.get("rotated").and_then(serde_json::Value::as_bool).unwrap_or(false) {
                let ratio = values.get("aspect").and_then(serde_json::Value::as_str).and_then(|s| s.parse::<f32>().ok()).unwrap_or(-1.0);
                (n("angle").to_radians(), ratio)
            } else {
                (0.0, -1.0)
            };
            let paint = |p: &egui::Painter, r: Rect| {
                let c = r.center();
                let (cs, sn) = (turn.cos(), turn.sin());
                let corner = |q: Pos2| {
                    let d = q - c;
                    c + Vec2::new(d.x * cs - d.y * sn, d.x * sn + d.y * cs)
                };
                let mut pts = vec![corner(r.left_top()), corner(r.right_top()), corner(r.right_bottom()), corner(r.left_bottom())];
                p.add(egui::Shape::convex_polygon(pts.clone(), Color32::from_rgba_unmultiplied(255, 255, 0, 30), Stroke::NONE));
                pts.push(pts[0]);
                selection_outline(p, &pts, zoom);
            };
            let ctrl = ui.input(|i| i.modifiers.command);
            if resp.drag_started()
                && !ctrl
                && roi.is_none()
                && let Some(pos) = ui.input(|i| i.pointer.press_origin())
            {
                self.sel_drag = Some((id, to_pixels(pos)));
            }
            match self.sel_drag.filter(|(sid, _)| *sid == id) {
                Some((_, start)) => {
                    selecting = true;
                    let now = resp.interact_pointer_pos().or_else(|| ui.input(|i| i.pointer.latest_pos())).unwrap_or(img_rect.min);
                    let end = to_pixels(now);
                    let (iwf, ihf) = (iw as f32, ih as f32);
                    // `ImageViewer::setAspectRatio`: the height follows the width of the drag.
                    let end = if ratio > 0.0 {
                        let w = (end.x - start.x).abs();
                        let h = w / ratio;
                        Pos2::new(end.x, start.y + h * (end.y - start.y).signum())
                    } else {
                        end
                    };
                    let a = Pos2::new(start.x.min(end.x).clamp(0.0, iwf), start.y.min(end.y).clamp(0.0, ihf));
                    let b = Pos2::new(start.x.max(end.x).clamp(0.0, iwf), start.y.max(end.y).clamp(0.0, ihf));
                    paint(&p, Rect::from_two_pos(to_view(a.x, a.y), to_view(b.x, b.y)));
                    if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                        self.sel_drag = None;
                        let (w, h) = ((b.x - a.x).round(), (b.y - a.y).round());
                        // GHS: the symmetry point is the mean of the area over the active channels.
                        let sp = self.state.window(*tool).and_then(|w| match &w.kind {
                            WindowKind::Tool { command, values, .. } if command == "ghs" => {
                                let on = |k: &str| values.get(k).and_then(serde_json::Value::as_bool).unwrap_or(true);
                                let active = [on("channel_red"), on("channel_green"), on("channel_blue")];
                                self.session.doc(doc).map(|d| area_mean(&d.image, a, b, active))
                            }
                            _ => None,
                        });
                        if let Some(win) = self.state.window_mut(*tool) {
                            if let (Some(sp), WindowKind::Tool { values, .. }) = (sp, &mut win.kind) {
                                // `ImageViewer::Mode_Selection` keeps the rectangle on the image
                                // until the dialog clears the selection.
                                if w > 0.0 && h > 0.0 {
                                    values["sp"] = serde_json::json!(sp);
                                    values["sel_rect"] = serde_json::json!([a.x.round(), a.y.round(), w, h]);
                                }
                            } else if let WindowKind::Tool { values, .. } = &mut win.kind {
                                values["left"] = serde_json::json!(a.x.round() as i64);
                                values["top"] = serde_json::json!(a.y.round() as i64);
                                values["width"] = serde_json::json!(w as i64);
                                values["height"] = serde_json::json!(h as i64);
                            }
                        }
                    }
                }
                None if values.get("sel_rect").and_then(serde_json::Value::as_array).is_some_and(|r| r.len() == 4) => {
                    let r: Vec<f32> =
                        values["sel_rect"].as_array().into_iter().flatten().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect();
                    paint(&p, Rect::from_two_pos(to_view(r[0], r[1]), to_view(r[0] + r[2], r[1] + r[3])));
                }
                None if n("width") > 0.0 && n("height") > 0.0 => {
                    let a = Pos2::new(n("left"), n("top"));
                    let r = Rect::from_two_pos(to_view(a.x, a.y), to_view(a.x + n("width"), a.y + n("height")));
                    paint(&p, r);
                }
                None => {}
            }
        }
        // `ImageViewer` crop mode while the Rotate & Crop tool of this image is open.
        if let Some(tool) = self.state.windows.iter().rev().find_map(|w| match &w.kind {
            WindowKind::Tool { command, target: Some(t), .. } if *t == doc && command == "crop_rotate" => Some(w.id),
            _ => None,
        }) {
            let ctrl = ui.input(|i| i.modifiers.command);
            if !ctrl {
                selecting = true;
            }
            self.crop_mode(ui, &resp, &p, id, tool, origin, zoom, ctrl && self.crop_drag.is_none());
        }
        // `ImageViewer::setAbeMode`: while the ABE dialog of this image is open a drag draws a
        // lasso (yellow, 2 px, dashed), a right click drops it, and a lasso of more than three
        // points becomes an exclusion polygon of the dialog; Ctrl + drag pans as usual.
        let lasso_tool = self.state.windows.iter().rev().find_map(|w| match &w.kind {
            WindowKind::Tool { command, target: Some(t), values, .. } if *t == doc && crate::tstar_dialogs::draws_exclusions(command) => {
                Some((w.id, values.get("exclude").cloned().unwrap_or_default()))
            }
            _ => None,
        });
        if let Some((tool, exclude)) = &lasso_tool {
            let to_screen = |q: Pos2| to_view(q.x, q.y);
            // Filled at 30 alpha in the yellow of the outline, as the crop box.
            let outline = |p: &egui::Painter, pts: &[Pos2], close: bool| {
                let mut line: Vec<Pos2> = crate::parx::map_collect(pts, |q| to_screen(*q));
                if line.len() > 2 {
                    crate::viewzoom::fill_polygon(p, &line, Color32::from_rgba_unmultiplied(255, 255, 0, 30));
                }
                if close && let Some(first) = line.first().copied() {
                    line.push(first);
                }
                selection_outline(p, &line, zoom);
            };
            for poly in exclude.as_array().into_iter().flatten().filter_map(serde_json::Value::as_array) {
                let pts: Vec<Pos2> =
                    poly.chunks(2).filter_map(|xy| Some(Pos2::new(xy.first()?.as_f64()? as f32, xy.get(1)?.as_f64()? as f32))).collect();
                outline(&p, &pts, true);
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            let ctrl = ui.input(|i| i.modifiers.command);
            if resp.drag_started()
                && !ctrl
                && roi.is_none()
                && let Some(pos) = ui.input(|i| i.pointer.press_origin())
            {
                self.lasso = Some((id, vec![to_pixels(pos)]));
            }
            if ui.input(|i| i.pointer.secondary_pressed()) && self.lasso.as_ref().is_some_and(|(l, _)| *l == id) {
                self.lasso = None;
            }
            if let Some((_, pts)) = self.lasso.as_mut().filter(|(l, _)| *l == id) {
                selecting = true;
                if let Some(now) = ui.input(|i| i.pointer.latest_pos()) {
                    let q = to_pixels(now);
                    if pts.last().is_none_or(|l| l.distance(q) * zoom >= 1.0) {
                        pts.push(q);
                    }
                }
                outline(&p, pts, false);
                if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                    let pts = std::mem::take(pts);
                    self.lasso = None;
                    if pts.len() > 3
                        && let Some(WindowKind::Tool { values, .. }) = self.state.window_mut(*tool).map(|w| &mut w.kind)
                    {
                        let flat: Vec<f64> = pts.iter().flat_map(|q| [f64::from(q.x), f64::from(q.y)]).collect();
                        let mut list = values.get("exclude").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
                        list.push(serde_json::json!(flat));
                        values["exclude"] = serde_json::Value::Array(list);
                    }
                }
            }
        }
        // `ImageViewer` with the Annotation Tool open on this image: the WCS grid, the compass, the
        // shapes of the user, and the drawing of a new one with the tool of the dialog (a drag for
        // a circle, a rectangle or an arrow, a click for a text label). Ctrl + drag pans as usual.
        let annot_tool = self.state.windows.iter().rev().find_map(|w| match &w.kind {
            WindowKind::Tool { command, target: Some(t), values, .. } if *t == doc && command == "annotate" => Some(values.clone()),
            _ => None,
        });
        if let Some(v) = &annot_tool {
            let flag = |k: &str| v.get(k).and_then(serde_json::Value::as_bool).unwrap_or(true);
            let wcs = self.session.doc(doc).and_then(|d| astrot_core::wcs::Wcs::from_meta(&d.image.meta));
            if flag("wcs_grid")
                && !self.wcs_grid_visible
                && let Some(geometry) = wcs.as_ref().and_then(|w| crate::snapshot::wcs_grid_geometry(w, iw, ih, 0))
            {
                crate::snapshot::paint_wcs_grid(&p, img_rect, zoom, &geometry, flip);
            }
            if flag("show_compass")
                && let Some(w) = wcs.as_ref()
            {
                let pos = v.get("compass_pos").and_then(serde_json::Value::as_str).unwrap_or("Center");
                paint_compass(&p, img_rect, zoom, w, iw, ih, pos, flip, 3.0);
            }
            let to_screen = |q: [f32; 2]| to_view(q[0], q[1]);
            if let Some(layer) = self.annot.get(&doc) {
                for s in &layer.shapes {
                    paint_shape(&p, s, to_screen(s.a), to_screen(s.b), zoom);
                }
            }
            let tool = v.get("tool").and_then(serde_json::Value::as_i64).unwrap_or(0);
            let color = v
                .get("color")
                .and_then(serde_json::Value::as_str)
                .and_then(|n| crate::tstar_dialogs::ANNOT_COLORS.iter().find(|c| c.0 == n))
                .map_or([255, 255, 0], |c| c.1);
            let ctrl = ui.input(|i| i.modifiers.command);
            if (1..=4).contains(&tool) && !ctrl {
                selecting = true;
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                }
                let at = |pos: Pos2| -> [f32; 2] {
                    let q = to_pixels(pos);
                    [q.x, q.y]
                };
                if tool == 4 {
                    if resp.clicked()
                        && let Some(pos) = resp.interact_pointer_pos()
                    {
                        self.text_prompt = Some(crate::app::TextPrompt { doc, at: at(pos), text: String::new(), color });
                    }
                } else {
                    if resp.drag_started()
                        && let Some(pos) = ui.input(|i| i.pointer.press_origin())
                    {
                        self.annot_drag = Some((id, at(pos)));
                    }
                    if let Some((_, start)) = self.annot_drag.filter(|(w, _)| *w == id)
                        && let Some(now) = ui.input(|i| i.pointer.latest_pos())
                    {
                        let shape = crate::app::AnnotShape { kind: tool as u8, a: start, b: at(now), color, text: String::new() };
                        // `m_isDrawing`: the shape follows the pointer until the release.
                        paint_shape(&p, &shape, to_screen(shape.a), now, zoom);
                        if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                            self.annot_drag = None;
                            let size = ((shape.b[0] - shape.a[0]).hypot(shape.b[1] - shape.a[1])) * zoom;
                            if size > 2.0 {
                                let layer = self.annot.entry(doc).or_default();
                                layer.shapes.push(shape);
                                layer.redo.clear();
                            }
                        }
                    }
                }
            }
        }
        if resp.dragged() && roi.is_none() && !selecting {
            let d = resp.drag_delta();
            if let Some(w) = self.state.window_mut(id) {
                if w.fit {
                    w.zoom = zoom;
                    w.fit = false;
                }
                w.pan[0] -= d.x / zoom;
                w.pan[1] -= d.y / zoom;
            }
        }
        if let Some(pos) = resp.hover_pos() {
            // `ImageViewer::wheelEvent`: a wheel notch zooms by 1.25, a trackpad (pixel
            // deltas) zooms continuously by 0.8 % a pixel, between 1 % and 12000 %.
            let factor: f32 = ui.input(|i| {
                i.raw.events.iter().fold(1.0f32, |f, e| match e {
                    egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, .. } if delta.y != 0.0 => {
                        f * if delta.y > 0.0 { 1.0 + delta.y * 0.008 } else { 1.0 / (1.0 - delta.y * 0.008) }
                    }
                    egui::Event::MouseWheel { delta, .. } if delta.y != 0.0 => f * if delta.y > 0.0 { 1.25 } else { 1.0 / 1.25 },
                    _ => f,
                })
            });
            if (factor - 1.0).abs() > 1e-9 {
                let nz = (zoom * factor).clamp(0.01, 120.0);
                // keep the image point under the cursor fixed
                let img_pt = (pos - img_rect.center()) / zoom;
                if let Some(w) = self.state.window_mut(id) {
                    w.fit = false;
                    w.zoom = nz;
                    let new_center = pos - img_pt * nz;
                    let off = area.center() - new_center;
                    w.pan = [off.x / nz, off.y / nz];
                }
            }
            let at_pixel = to_pixels(pos);
            let ix = at_pixel.x.floor();
            let iy = at_pixel.y.floor();
            if ix >= 0.0 && iy >= 0.0 && (ix as usize) < iw && (iy as usize) < ih {
                let (x, y) = (ix as usize, iy as usize);
                if let Some(d) = self.session.doc(doc) {
                    let img = &d.image;
                    self.state.pixel_info = if img.channels() == 3 {
                        let v = |c| img.get(x, y, c).unwrap_or(0.0);
                        format!("x:{x} y:{y}  R:{:.4} G:{:.4} B:{:.4}", v(0), v(1), v(2))
                    } else if img.channels() == 1 {
                        format!("x:{x} y:{y}  K:{:.4}", img.get(x, y, 0).unwrap_or(0.0))
                    } else {
                        let all = (0..img.channels()).map(|c| format!("{}:{:.4}", c + 1, img.get(x, y, c).unwrap_or(0.0)));
                        format!("x:{x} y:{y}  {}", all.collect::<Vec<_>>().join(" "))
                    };
                }
            }
        } else if self.state.active == Some(id) {
            self.state.pixel_info.clear();
        }
    }
}

impl AstroTApp {
    /// The menu of a right click on an image: how it is shown, where it goes, and the two tools
    /// that start from it.
    fn image_menu(&mut self, resp: &egui::Response, id: u64) {
        use crate::menus::UiAction;
        if resp.secondary_clicked() {
            self.state.activate(id);
        }
        const ROWS: [(&str, &str, &str); 6] = [
            ("fit", "Fit to Screen", " (Ctrl+0)"),
            ("zoom100", "Zoom 100%", " (Ctrl+1)"),
            ("copy", "Copy Display Snapshot to Clipboard", ""),
            ("save", "Save...", " (Ctrl+S)"),
            ("crop", "Rotate & Crop", ""),
            ("compare", "Compare Images...", ""),
        ];
        resp.context_menu(|ui| {
            let texts: Vec<String> =
                ROWS.iter().map(|(_, text, keys)| format!("{}{}", crate::l10n::t(text), crate::l10n::keys(keys))).collect();
            Self::menu_width(ui, &texts.iter().map(String::as_str).collect::<Vec<_>>(), 0.0);
            for ((name, ..), text) in ROWS.iter().zip(&texts) {
                if matches!(*name, "copy" | "crop") {
                    ui.separator();
                }
                let r = Self::menu_row(ui, text, true);
                self.note_rect(&format!("image.menu.{name}"), r.rect);
                if r.clicked() {
                    self.state.activate(id);
                    self.pending.push(match *name {
                        "fit" => Pending::Ui(UiAction::FitToScreen),
                        "zoom100" => Pending::Ui(UiAction::Zoom100),
                        "copy" => Pending::Ui(UiAction::ClipboardSnapshot),
                        "save" => Pending::Ui(UiAction::SaveFile),
                        "crop" => Pending::OpenTool("crop_rotate".into()),
                        _ => Pending::Ui(UiAction::CompareImages),
                    });
                    ui.close();
                }
            }
        });
    }
}

/// `ImageBuffer::getDisplayImage` with `showMask`: the mask tints the displayed pixels red,
/// `r = r (1 - a) + 255 a`, `g = g (1 - a)`, `b = b (1 - a)` with `a` the mask value under the
/// pixel, `at(x, y)` of the rows of `width` pixels.
pub(crate) fn mask_overlay(rgba: &mut [u8], width: usize, at: impl Fn(usize, usize) -> f32 + Sync + Send) {
    if width == 0 {
        return;
    }
    crate::parx::chunks_exact_mut_enum(rgba, width * 4, |y, row| {
        for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let a = at(x, y).clamp(0.0, 1.0);
            if a > 0.0 {
                px[0] = (px[0] as f32 * (1.0 - a) + 255.0 * a).min(255.0) as u8;
                px[1] = (px[1] as f32 * (1.0 - a)) as u8;
                px[2] = (px[2] as f32 * (1.0 - a)) as u8;
            }
        }
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_of_a_preview_is_beside_the_window_of_the_tool() {
        let area = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0));
        assert_eq!(uncovered_middle(area, None), area.center());
        let left = Rect::from_min_size(Pos2::new(100.0, 100.0), Vec2::new(500.0, 400.0));
        assert_eq!(uncovered_middle(area, Some(left)), Pos2::new(800.0, 300.0));
        // a window over the whole view leaves no room
        assert_eq!(uncovered_middle(area, Some(area)), area.center());
    }

    #[test]
    fn the_magnifier_stays_in_the_program_and_off_the_pointer() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0));
        for at in [[10.0, 10.0], [500.0, 300.0], [995.0, 300.0], [500.0, 695.0], [995.0, 695.0]].map(Pos2::from) {
            let lens = lens_rect(at, screen);
            assert!(screen.contains_rect(lens) && !lens.contains(at), "{at:?} {lens:?}");
        }
    }

    #[test]
    fn proxy_keeps_aspect_and_bounds() {
        let img = astrot_core::Image::filled(3000, 1000, 3, 0.5).unwrap();
        let p = proxy_image(&img, 1024).unwrap();
        assert!(p.width() <= 1024 && p.height() <= 1024);
        assert_eq!(p.width(), 1000);
        assert_eq!(p.channels(), 3);
    }

    #[test]
    fn proxy_mask_uses_the_image_proxy_sampling_grid() {
        let mask: Vec<f32> = (0..32).map(|value| value as f32).collect();
        assert_eq!(proxy_mask(&mask, 8, 4, 3).unwrap(), [0.0, 3.0]);
        assert_eq!(proxy_mask(&mask, 8, 4, 8).unwrap(), mask);
        assert!(proxy_mask(&mask[..31], 8, 4, 3).is_none());
        assert!(proxy_mask(&mask, 8, 4, 0).is_none());
    }

    /// The preview of a tool shows what Apply will write: the image outside the mask stays.
    #[test]
    fn the_previews_are_limited_by_the_mask() {
        let mut app = AstroTApp::new().without_splash();
        let image = astrot_core::Image::from_planar(8, 6, 3, (0..144).map(|i| 0.1 + i as f32 / 300.0).collect()).unwrap();
        let doc = app.session.add_image("mask.fit", image.clone(), None);
        app.show_doc(doc);
        app.session.attach_mask(doc, (0..48).map(|i| if i % 8 < 4 { 0.0 } else { 1.0 }).collect::<Vec<f32>>(), "test").unwrap();
        for command in ["asinh", "mtf", "scnr", "astro_stretch", "morphology"] {
            let tool = app.open_tool(command).unwrap();
            let Some(WindowKind::Tool { values, .. }) = app.state.window(tool).map(|w| w.kind.clone()) else { panic!("{command}") };
            let mut values = values;
            match command {
                "mtf" => values = app.session.engine.parse_words("mtf", &["0".into(), "0.2".into(), "1".into()]).unwrap().1,
                "asinh" => values["beta"] = serde_json::json!(50.0),
                _ => {}
            }
            let (preview, _) = app.tool_preview_for(tool, doc, command, &values, false);
            let (_, out) = preview.unwrap_or_else(|| panic!("{command} has a preview"));
            let mut inside = false;
            for (p, o) in out.planes().zip(image.planes()) {
                for i in 0..48 {
                    assert!(i % 8 >= 4 || p[i].to_bits() == o[i].to_bits(), "{command}: pixel {i} is outside the mask");
                    inside |= i % 8 >= 4 && p[i] != o[i];
                }
            }
            assert!(inside, "{command} works inside the mask");
            app.close_window(tool);
        }
    }

    /// The reference's red tint: half a mask over a grey of 100 gives 177, 50, 50; no mask, no change.
    #[test]
    fn the_mask_overlay_tints_the_view_red_by_the_mask_value() {
        let mut rgba = vec![100, 100, 100, 255, 100, 100, 100, 255];
        mask_overlay(&mut rgba, 2, |x, _| [0.5, 0.0][x]);
        assert_eq!(rgba, vec![177, 50, 50, 255, 100, 100, 100, 255]);
    }

    /// The reference's mask menu: Create, Apply, Remove, Invert and the checkable Show Overlay; the
    /// overlay of a view starts on, the entry switches it, Remove Mask switches it off.
    #[test]
    fn the_mask_menu_is_the_one_of_tstar_and_show_overlay_toggles_the_view() {
        let entries: Vec<&str> = crate::menus::MENU.iter().filter(|m| m.path.starts_with("Mask/")).map(|m| m.path).collect();
        assert_eq!(entries, ["Mask/Create Mask...", "Mask/Apply Mask...", "Mask/Remove Mask", "Mask/Invert Mask", "Mask/Show Overlay"]);
        let mut app = AstroTApp::new().without_splash();
        let doc = app.session.add_image("mask.fit", astrot_core::Image::filled(2, 2, 1, 0.5).unwrap(), None);
        let win = app.show_doc(doc);
        app.state.activate(win);
        app.session.attach_mask(doc, vec![1.0; 4], "test").unwrap();
        assert!(!app.mask_overlay_off.contains(&win), "the overlay of a view starts on");
        app.ui_action(crate::menus::UiAction::ToggleMaskOverlay).unwrap();
        assert!(app.mask_overlay_off.contains(&win));
        app.ui_action(crate::menus::UiAction::ToggleMaskOverlay).unwrap();
        assert!(!app.mask_overlay_off.contains(&win));
        app.ui_action(crate::menus::UiAction::RemoveMask).unwrap();
        assert!(app.session.doc(doc).unwrap().mask.is_none());
        assert!(app.mask_overlay_off.contains(&win), "Remove Mask switches the overlay off");
    }

    #[test]
    fn ghs_live_preview_uses_the_target_document_mask() {
        let mut app = AstroTApp::new().without_splash();
        let image = astrot_core::Image::from_planar(1, 1, 3, vec![0.25, 0.55, 0.82]).unwrap();
        let doc = app.session.add_image("ghs_mask_preview.fit", image.clone(), None);
        app.session.docs.iter_mut().find(|document| document.id == doc).unwrap().mask = Some(vec![0.35].into());
        let image_window = app.show_doc(doc);
        app.state.activate(image_window);
        let tool = app.open_tool("ghs").unwrap();
        let values = match &app.state.window(tool).unwrap().kind {
            WindowKind::Tool { values, preview, .. } => {
                assert!(*preview, "the window opens GHS with live preview enabled");
                values.clone()
            }
            _ => unreachable!(),
        };
        let (preview, pending) = app.tool_preview_for(tool, doc, "ghs", &values, false);
        assert!(!pending);
        let preview = preview.expect("GHS preview should succeed with a same-sized target mask").1;

        let mut expected = astrot_engine::Engine::new();
        expected.image = Some(image.clone());
        expected.mask = Some(vec![0.35].into());
        expected.exec_json("ghs", &values).unwrap();
        assert_eq!(preview.data(), expected.image.as_ref().unwrap().data());
        assert_eq!(app.session.doc(doc).unwrap().image.data(), image.data(), "preview leaves the source unchanged");
    }

    #[test]
    fn mdi_frame_renders_findstar_and_sensor_tilt_layers() {
        let mut app = AstroTApp::new().without_splash();
        let mut image = astrot_core::Image::filled(64, 64, 1, 0.1).unwrap();
        for (key, value) in [
            ("CRVAL1", 10.0),
            ("CRVAL2", 20.0),
            ("CRPIX1", 32.0),
            ("CRPIX2", 32.0),
            ("CD1_1", -1.0 / 3600.0),
            ("CD1_2", 0.0),
            ("CD2_1", 0.0),
            ("CD2_2", 1.0 / 3600.0),
            ("A_2_0", 1e-3),
            ("B_0_2", 1e-3),
        ] {
            image.meta.set(key, astrot_core::CardValue::Real(value), "MDI overlay test");
        }
        let doc = app.session.add_image("mdi_overlay_test.fit", image, None);
        let window = app.show_doc(doc);
        app.state.activate(window);
        app.star_overlay_doc = Some(doc);
        app.star_overlays = vec![
            crate::app::StarOverlay { x: 28.0, y: 32.0, fwhmx: 2.0, fwhmy: 1.2, angle_deg: 25.0, saturated: false },
            crate::app::StarOverlay { x: 40.0, y: 32.0, fwhmx: 2.0, fwhmy: 1.2, angle_deg: -25.0, saturated: true },
        ];
        app.tilt_overlay_doc = Some(doc);
        app.tilt_overlay = Some(crate::app::TiltOverlay { quadrants: [1.1, 1.2, 1.3, 1.4], centre_fwhm: 1.25 });
        app.ui_action(crate::menus::UiAction::ToggleWcsGrid).expect("the View action enables MDI WCS grid and compass");
        app.exec_console_line("disto").expect("the actual command enables MDI distortion markers");

        let mut host = crate::snapshot::Headless::new(1000.0, 700.0, 1.0);
        let frame = host.snapshot(&mut app, 3);
        let orange = frame.data.as_chunks::<4>().0.iter().filter(|pixel| pixel[0] > 180 && pixel[1] < 150 && pixel[2] < 80).count();
        let violet = frame.data.as_chunks::<4>().0.iter().filter(|pixel| pixel[0] > 100 && pixel[2] > 180 && pixel[1] < 100).count();
        let peach = frame
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| u16::from(pixel[0]) > u16::from(pixel[1]) + 20 && pixel[1] > pixel[2] && pixel[2] > 80)
            .count();
        let red = frame
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| {
                pixel[0] > 80 && u16::from(pixel[0]) > u16::from(pixel[1]) + 30 && u16::from(pixel[0]) > u16::from(pixel[2]) + 30
            })
            .count();
        let blue = frame
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| {
                pixel[2] > 80 && u16::from(pixel[2]) > u16::from(pixel[0]) + 30 && u16::from(pixel[2]) > u16::from(pixel[1]) + 30
            })
            .count();
        assert!(orange > 10, "the MDI frame paints the findstar outline: {orange}");
        assert!(violet > 20, "the MDI frame distinguishes saturated stars: {violet}");
        assert!(peach > 30, "the MDI frame paints the sensor-tilt diagnostic: {peach}");
        assert!(red > 100, "the MDI frame paints the WCS distortion layer activated through `disto`: {red}");
        assert!(blue > 20, "the MDI frame also paints the right-ascension grid: {blue}");
    }
}

/// The handles of the crop box (`ImageViewer::CropDragMode`).
const CROP_NONE: u8 = 0;
const CROP_TOP_LEFT: u8 = 1;
const CROP_TOP_RIGHT: u8 = 2;
const CROP_BOTTOM_LEFT: u8 = 3;
const CROP_BOTTOM_RIGHT: u8 = 4;
const CROP_LEFT: u8 = 5;
const CROP_RIGHT: u8 = 6;
const CROP_TOP: u8 = 7;
const CROP_BOTTOM: u8 = 8;
const CROP_MOVE: u8 = 9;

/// The box of the crop: centre, size (pixels of the frame as shown, row 0 at the top) and angle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CropBox {
    pub cx: f64,
    pub cy: f64,
    pub w: f64,
    pub h: f64,
    pub angle: f64,
}

impl CropBox {
    /// The box in the values of the Rotate & Crop window.
    pub(crate) fn of(values: &serde_json::Value) -> Self {
        let n = |k: &str| values.get(k).and_then(serde_json::Value::as_f64).unwrap_or(0.0);
        Self { cx: n("cx"), cy: n("cy"), w: n("crop_w"), h: n("crop_h"), angle: n("angle") }
    }

    /// Its place and its size under their names in those values.
    pub(crate) fn parts(&self) -> [(&'static str, f64); 4] {
        [("cx", self.cx), ("cy", self.cy), ("crop_w", self.w), ("crop_h", self.h)]
    }

    /// The box in whole pixels, as it is cut.
    fn settle(&mut self) {
        (self.cx, self.cy, self.w, self.h, _) = astrot_ops::whole_crop(self.cx, self.cy, self.w, self.h, self.angle);
    }

    /// After a width (`wide`) or a height typed in the window: the other side follows the ratio, a
    /// box that was not there yet goes in the middle of the image, and one that is not turned stays
    /// inside it.
    pub(crate) fn typed(&mut self, wide: bool, ratio: f64, frame: Option<(f64, f64)>) {
        let follow = |b: &mut Self, wide: bool| {
            if ratio > 0.0 {
                if wide { b.h = (b.w / ratio).round() } else { b.w = (b.h * ratio).round() }
            }
        };
        follow(self, wide);
        let Some((fw, fh)) = frame else { return };
        if self.cx == 0.0 && self.cy == 0.0 {
            (self.cx, self.cy) = (fw / 2.0, fh / 2.0);
        }
        if self.angle == 0.0 {
            if self.w > fw {
                self.w = fw;
                follow(self, true);
            }
            if self.h > fh {
                self.h = fh;
                follow(self, false);
            }
            self.cx = self.cx.clamp(self.w / 2.0, fw - self.w / 2.0);
            self.cy = self.cy.clamp(self.h / 2.0, fh - self.h / 2.0);
        }
        self.settle();
    }

    /// A point of the frame in the coordinates of the box, unturned, from its centre.
    fn local(&self, q: (f64, f64)) -> (f64, f64) {
        let (s, c) = self.angle.to_radians().sin_cos();
        let (vx, vy) = (q.0 - self.cx, q.1 - self.cy);
        (vx * c + vy * s, -vx * s + vy * c)
    }

    /// A point of the box (unturned, from its centre) in the frame.
    fn frame(&self, l: (f64, f64)) -> (f64, f64) {
        let (s, c) = self.angle.to_radians().sin_cos();
        (self.cx + l.0 * c - l.1 * s, self.cy + l.0 * s + l.1 * c)
    }

    /// `getCropDragMode`: the handle under a point, within `tol` pixels of the frame.
    fn handle_at(&self, q: (f64, f64), tol: f64) -> u8 {
        if self.w <= 0.0 || self.h <= 0.0 {
            return CROP_NONE;
        }
        let (x, y) = self.local(q);
        let (l, r, t, b) = (-self.w / 2.0, self.w / 2.0, -self.h / 2.0, self.h / 2.0);
        if x < l - tol || x > r + tol || y < t - tol || y > b + tol {
            return CROP_NONE;
        }
        let (left, right, top, bottom) = ((x - l).abs() <= tol, (x - r).abs() <= tol, (y - t).abs() <= tol, (y - b).abs() <= tol);
        match (top, bottom, left, right) {
            (true, _, true, _) => CROP_TOP_LEFT,
            (true, _, _, true) => CROP_TOP_RIGHT,
            (_, true, true, _) => CROP_BOTTOM_LEFT,
            (_, true, _, true) => CROP_BOTTOM_RIGHT,
            (_, _, true, _) => CROP_LEFT,
            (_, _, _, true) => CROP_RIGHT,
            (true, ..) => CROP_TOP,
            (_, true, ..) => CROP_BOTTOM,
            _ if x >= l && x <= r && y >= t && y <= b => CROP_MOVE,
            _ => CROP_NONE,
        }
    }

    /// The resize of `mouseMoveEvent` for a handle moved by `d` (pixels of the frame): the edges
    /// of the handle follow the pointer in the coordinates of the box, the size keeps at least one
    /// pixel and the ratio, and the centre stays where it is (the item is moved back by the shift
    /// of its centre, as the reference does).
    fn resize(&mut self, handle: u8, d: (f64, f64), ratio: f64) {
        let (s, c) = self.angle.to_radians().sin_cos();
        let (dx, dy) = (d.0 * c + d.1 * s, -d.0 * s + d.1 * c);
        let (mut l, mut r, mut t, mut b) = (-self.w / 2.0, self.w / 2.0, -self.h / 2.0, self.h / 2.0);
        let left_side = matches!(handle, CROP_LEFT | CROP_TOP_LEFT | CROP_BOTTOM_LEFT);
        let right_side = matches!(handle, CROP_RIGHT | CROP_TOP_RIGHT | CROP_BOTTOM_RIGHT);
        let top_side = matches!(handle, CROP_TOP | CROP_TOP_LEFT | CROP_TOP_RIGHT);
        let bottom_side = matches!(handle, CROP_BOTTOM | CROP_BOTTOM_LEFT | CROP_BOTTOM_RIGHT);
        if left_side {
            l += dx;
        }
        if right_side {
            r += dx;
        }
        if top_side {
            t += dy;
        }
        if bottom_side {
            b += dy;
        }
        if r - l < 1.0 {
            if left_side { l = r - 1.0 } else { r = l + 1.0 }
        }
        if b - t < 1.0 {
            if top_side { t = b - 1.0 } else { b = t + 1.0 }
        }
        if ratio > 0.0 {
            let (w, h) = (r - l, b - t);
            let pulled_x = matches!(handle, CROP_LEFT | CROP_RIGHT);
            let pulled_y = matches!(handle, CROP_TOP | CROP_BOTTOM);
            if pulled_y && !pulled_x {
                let diff = h * ratio - w;
                l -= diff / 2.0;
                r += diff / 2.0;
            } else {
                let diff = w / ratio - h;
                if top_side {
                    t -= diff;
                } else if bottom_side {
                    b += diff;
                } else {
                    t -= diff / 2.0;
                    b += diff / 2.0;
                }
            }
        }
        self.w = r - l;
        self.h = b - t;
    }

    /// `setAspectRatio` on a drawn box: the longer side shortened to the ratio about the centre,
    /// then kept inside the frame (the unturned approximation of the reference).
    fn constrain(&mut self, ratio: f64, fw: f64, fh: f64) {
        if self.w <= 0.0 || self.h <= 0.0 || ratio <= 0.0 {
            return;
        }
        if self.w / self.h > ratio {
            self.w = self.h * ratio;
        } else {
            self.h = self.w / ratio;
        }
        if self.w > fw {
            self.w = fw;
            self.h = fw / ratio;
        }
        if self.h > fh {
            self.h = fh;
            self.w = fh * ratio;
        }
        self.cx = self.cx.clamp(self.w / 2.0, (fw - self.w / 2.0).max(self.w / 2.0));
        self.cy = self.cy.clamp(self.h / 2.0, (fh - self.h / 2.0).max(self.h / 2.0));
    }
}

/// `updateCropCursor`: the resize cursor nearest to the handle turned by the angle of the box.
fn crop_cursor(handle: u8, angle: f64) -> egui::CursorIcon {
    let base = match handle {
        CROP_TOP => 0.0,
        CROP_TOP_RIGHT => 45.0,
        CROP_RIGHT => 90.0,
        CROP_BOTTOM_RIGHT => 135.0,
        CROP_BOTTOM => 180.0,
        CROP_BOTTOM_LEFT => 225.0,
        CROP_LEFT => 270.0,
        CROP_TOP_LEFT => 315.0,
        CROP_MOVE => return egui::CursorIcon::AllScroll,
        _ => return egui::CursorIcon::Default,
    };
    let total = (base + angle).rem_euclid(360.0);
    let a = total % 180.0;
    if !(22.5..157.5).contains(&a) {
        egui::CursorIcon::ResizeVertical
    } else if a < 67.5 {
        egui::CursorIcon::ResizeNeSw
    } else if a < 112.5 {
        egui::CursorIcon::ResizeHorizontal
    } else {
        egui::CursorIcon::ResizeNwSe
    }
}

impl AstroTApp {
    /// `ImageViewer` crop mode: a drag outside the box draws a new one (turned by the angle,
    /// held to the ratio), a drag on an edge or a corner resizes it, a drag inside moves it; the
    /// box is the yellow dashed rectangle filled at 30 alpha with the yellow cross at its centre.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn crop_mode(
        &mut self,
        ui: &egui::Ui,
        resp: &egui::Response,
        p: &egui::Painter,
        window: u64,
        tool: u64,
        origin: Pos2,
        zoom: f32,
        panning: bool,
    ) {
        let Some(values) = self.state.window(tool).and_then(|w| match &w.kind {
            WindowKind::Tool { values, .. } => Some(values.clone()),
            _ => None,
        }) else {
            return;
        };
        let ratio = values.get("aspect").and_then(serde_json::Value::as_str).and_then(|s| s.parse::<f64>().ok()).unwrap_or(-1.0);
        let mut b = CropBox::of(&values);
        let before = b;
        let z = f64::from(zoom);
        let to_frame = |pos: Pos2| (f64::from(pos.x - origin.x) / z, f64::from(pos.y - origin.y) / z);
        let to_screen = |q: (f64, f64)| Pos2::new(origin.x + (q.0 * z) as f32, origin.y + (q.1 * z) as f32);
        // `setAspectRatio`: a change of the ratio reshapes the box that is there
        let ratio_id = egui::Id::unique(("crop.ratio", tool));
        let last_ratio: Option<f64> = ui.data(|d| d.get_temp(ratio_id));
        if last_ratio.is_some_and(|r| r != ratio)
            && let Some(d) = self
                .session
                .docs
                .iter()
                .find(|d| self.state.window(window).is_some_and(|w| matches!(w.kind, WindowKind::Image { doc } if doc == d.id)))
        {
            b.constrain(ratio, d.image.width() as f64, d.image.height() as f64);
            b.settle();
        }
        ui.data_mut(|d| d.insert_temp(ratio_id, ratio));
        let tol = 10.0 / z;
        if !panning {
            if resp.drag_started()
                && let Some(start) = ui.input(|i| i.pointer.press_origin())
            {
                let q = to_frame(start);
                let handle = b.handle_at(q, tol);
                if handle != CROP_NONE {
                    self.crop_drag = Some((window, handle, q, q));
                } else {
                    // a new box from the press point, turned by the angle of the dialog
                    self.crop_drag = Some((window, CROP_NONE, q, q));
                    b.cx = q.0;
                    b.cy = q.1;
                    b.w = 0.0;
                    b.h = 0.0;
                }
            }
            if let Some((w, handle, start, last)) = self.crop_drag.filter(|d| d.0 == window) {
                if let Some(now) = ui.input(|i| i.pointer.latest_pos()) {
                    let q = to_frame(now);
                    match handle {
                        CROP_NONE => {
                            let wd = q.0 - start.0;
                            let mut ht = q.1 - start.1;
                            if ratio > 0.0 {
                                ht = wd.abs() / ratio * if ht >= 0.0 { 1.0 } else { -1.0 };
                            }
                            b.cx = start.0 + wd / 2.0;
                            b.cy = start.1 + ht / 2.0;
                            b.w = wd.abs();
                            b.h = ht.abs();
                        }
                        CROP_MOVE => {
                            b.cx += q.0 - last.0;
                            b.cy += q.1 - last.1;
                        }
                        _ => b.resize(handle, (q.0 - last.0, q.1 - last.1), ratio),
                    }
                    self.crop_drag = Some((w, handle, start, q));
                    let cursor = if handle == CROP_NONE { egui::CursorIcon::Crosshair } else { crop_cursor(handle, b.angle) };
                    ui.ctx().set_cursor_icon(cursor);
                }
                if resp.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
                    self.crop_drag = None;
                    b.settle();
                }
            } else if let Some(hover) = resp.hover_pos() {
                ui.ctx().set_cursor_icon(crop_cursor(b.handle_at(to_frame(hover), tol), b.angle));
            }
        }
        if b != before
            && let Some(WindowKind::Tool { values, .. }) = self.state.window_mut(tool).map(|w| &mut w.kind)
        {
            for (key, v) in b.parts() {
                values[key] = serde_json::json!(v);
            }
        }
        if b.w <= 0.0 || b.h <= 0.0 {
            return;
        }
        // the yellow box (pen 2 and the cross 4 wide, in pixels of the frame), filled at 30 alpha
        let corners: Vec<Pos2> = [(-b.w / 2.0, -b.h / 2.0), (b.w / 2.0, -b.h / 2.0), (b.w / 2.0, b.h / 2.0), (-b.w / 2.0, b.h / 2.0)]
            .iter()
            .map(|l| to_screen(b.frame(*l)))
            .collect();
        p.add(egui::Shape::convex_polygon(corners.clone(), Color32::from_rgba_unmultiplied(255, 255, 0, 30), Stroke::NONE));
        let mut outline = corners;
        outline.push(outline[0]);
        selection_outline(p, &outline, zoom);
        let c = to_screen((b.cx, b.cy));
        let (arm, width) = (30.0 * zoom, (4.0 * zoom).max(1.0));
        p.line_segment([c - Vec2::new(arm, 0.0), c + Vec2::new(arm, 0.0)], Stroke::new(width, Color32::YELLOW));
        p.line_segment([c - Vec2::new(0.0, arm), c + Vec2::new(0.0, arm)], Stroke::new(width, Color32::YELLOW));
    }
}

#[cfg(test)]
mod crop_box_tests {
    use super::*;

    #[test]
    fn a_handle_resizes_about_the_centre_as_tstar_does() {
        let mut b = CropBox { cx: 100.0, cy: 80.0, w: 40.0, h: 20.0, angle: 0.0 };
        assert_eq!(b.handle_at((80.0, 80.0), 2.0), CROP_LEFT);
        assert_eq!(b.handle_at((120.0, 90.0), 2.0), CROP_BOTTOM_RIGHT);
        assert_eq!(b.handle_at((100.0, 80.0), 2.0), CROP_MOVE);
        assert_eq!(b.handle_at((200.0, 80.0), 2.0), CROP_NONE);
        // the left edge pulled 10 px left: the box grows by 10, the centre stays
        b.resize(CROP_LEFT, (-10.0, 0.0), -1.0);
        assert_eq!((b.cx, b.cy, b.w, b.h), (100.0, 80.0, 50.0, 20.0));
        // held to 2:1, pulling the top edge widens the box too
        b.resize(CROP_TOP, (0.0, -5.0), 2.0);
        assert!((b.w / b.h - 2.0).abs() < 1e-9, "{b:?}");
    }

    #[test]
    fn a_turned_box_takes_the_drag_in_its_own_axes() {
        // turned by 90 degrees: a drag down the screen is a drag right along the box
        let mut b = CropBox { cx: 0.0, cy: 0.0, w: 40.0, h: 20.0, angle: 90.0 };
        b.resize(CROP_RIGHT, (0.0, 10.0), -1.0);
        assert!((b.w - 50.0).abs() < 1e-9, "{b:?}");
        assert_eq!(crop_cursor(CROP_RIGHT, 90.0), egui::CursorIcon::ResizeVertical);
        assert_eq!(crop_cursor(CROP_RIGHT, 0.0), egui::CursorIcon::ResizeHorizontal);
    }

    #[test]
    fn a_typed_size_moves_the_box_and_stays_inside_the_image() {
        let frame = Some((300.0, 200.0));
        let mut b = CropBox { cx: 0.0, cy: 0.0, w: 120.0, h: 0.0, angle: 0.0 };
        // no box yet: it goes in the middle, and its other side follows the ratio
        b.typed(true, 1.5, frame);
        assert_eq!((b.cx, b.cy, b.w, b.h), (150.0, 100.0, 120.0, 80.0));
        // larger than the image: as large as it allows, the ratio kept
        b.h = 900.0;
        b.typed(false, 1.5, frame);
        assert_eq!((b.cx, b.cy, b.w, b.h), (150.0, 100.0, 300.0, 200.0));
        // near a corner it moves inside, free of the ratio
        let mut b = CropBox { cx: 290.0, cy: 190.0, w: 100.0, h: 15.0, angle: 0.0 };
        b.typed(true, -1.0, frame);
        assert_eq!((b.cx, b.cy, b.w, b.h), (250.0, 190.5, 100.0, 15.0));
    }

    #[test]
    fn a_new_ratio_reshapes_the_box_inside_the_frame() {
        let mut b = CropBox { cx: 50.0, cy: 50.0, w: 80.0, h: 20.0, angle: 0.0 };
        b.constrain(1.0, 100.0, 100.0);
        assert_eq!((b.w, b.h), (20.0, 20.0));
    }
}

#[cfg(test)]
mod help_tests {
    #[test]
    fn a_card_tells_each_parameter_once() {
        let named = ["Stars:", "Color:", "Black and White:"].map(super::plain_name);
        assert!(super::told_below("- **Stars and Color:** one", &named) && super::told_below("- **Black and White:** two", &named));
        assert!(!super::told_below("- **Stars and Sky:** three", &named) && !super::told_below("Use the **Stars** once", &named));
        assert!(super::told_below("- **SP (Symmetry Point):** four", &["symmetry (sp)".to_string()]));
        assert!(super::told_below("- **SCNR:** five", &["remove green via scnr (optional)".to_string()]));
        let (intro, points) = super::split_lines(&["Intro:", "- **Stars:** one", "- Advice"]);
        assert_eq!((intro, points), (vec!["Intro:"], vec!["- **Stars:** one"]));
    }

    #[test]
    fn a_control_already_described_is_recognised() {
        let names = super::names_told("- **Red, Green, Blue:** one\n- **Linear Fit (Match medians):** two\n- **Loop and Format :** three");
        for name in ["red", "blue", "linear fit", "loop", "format"] {
            assert!(names.iter().any(|n| n == name), "{name}: {names:?}");
        }
        assert!(!names.contains(&"weight".to_string()));
    }
}
