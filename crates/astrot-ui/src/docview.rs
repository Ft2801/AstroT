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

//! The picture of an image window: a small one of the whole frame, and over it the part on screen
//! with the pixels the zoom asks for. A frame of any size is shown at the full detail of its pixels,
//! and a change of the stretch or of a tool draws what the screen can show, not every pixel.

use std::sync::Arc;

use astrot_core::Image;
use astrot_stretch::display::DisplayOptions;
use egui::{self, Color32, Pos2, Rect, TextureHandle, Vec2};

use crate::app::{AstroTApp, ViewTex};
use crate::viewcolor::View;

/// The long side of the picture of the whole frame, at most.
const OVERVIEW_SIDE: usize = 2048;

/// From this size a view is drawn on a thread of its own (see [`AstroTApp::pending_textures`]).
const ASYNC_VIEW_PIXELS: usize = 8 << 20;

/// The part drawn beyond each side of the one on screen, in shares of it: a short move of the
/// image finds its pixels ready.
const MARGIN: f32 = 0.15;

/// The magnifier shows the image at this many times its zoom.
pub(crate) const MAGNIFICATION: f32 = 4.0;

/// One pixel every `step` of the part `[x, y, width, height]` of the frame.
#[derive(Clone)]
pub(crate) struct Part {
    tex: TextureHandle,
    region: [usize; 4],
    step: usize,
}

impl Part {
    fn covers(&self, want: &Wanted) -> bool {
        let ([l, t, w, h], [x, y, vw, vh]) = (self.region, want.seen);
        self.step == want.step && l <= x && t <= y && x + vw <= l + w && y + vh <= t + h
    }
}

/// What the view of a window keeps besides the picture of the whole frame.
#[derive(Clone)]
pub(crate) struct Layers {
    view: Arc<View>,
    /// The size of the frame the parts are read on: that of the small copy while a tool previews on it.
    size: [usize; 2],
    whole: Part,
    detail: Option<Part>,
    lens: Option<Part>,
}

/// The part of a frame a place of the screen asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wanted {
    /// The pixels on screen.
    seen: [usize; 4],
    /// Those to draw, on the grid of the step.
    region: [usize; 4],
    step: usize,
}

/// The part of a frame of `size` that `seen`, in shares of the frame, asks for on a screen that gives
/// `density` of its pixels to each one of the frame; no texture is larger than `side`.
fn wanted(size: [usize; 2], seen: Rect, density: f32, margin: f32, side: usize) -> Option<Wanted> {
    let span = |from: f32, to: f32, n: usize, beyond: f32| {
        let beyond = (to - from) * beyond;
        let at = |v: f32| (v.clamp(0.0, 1.0) * n as f32) as usize;
        let (a, b) = (at(from - beyond), (at(to + beyond) + 1).min(n));
        (b > a).then_some((a, b))
    };
    let ((x0, x1), (y0, y1)) = (span(seen.min.x, seen.max.x, size[0], 0.0)?, span(seen.min.y, seen.max.y, size[1], 0.0)?);
    let ((l, r), (t, b)) = (span(seen.min.x, seen.max.x, size[0], margin)?, span(seen.min.y, seen.max.y, size[1], margin)?);
    let mut step = ((1.0 / density.max(1e-6)) as usize).max(1);
    while (r - l).max(b - t) / step + 2 > side.max(16) {
        step += 1;
    }
    let grid = |a: usize, b: usize| (a / step * step, (b - a / step * step).next_multiple_of(step));
    let ((l, w), (t, h)) = (grid(l, r), grid(t, b));
    Some(Wanted { seen: [x0, y0, x1 - x0, y1 - y0], region: [l, t, w, h], step })
}

/// The step of the picture of a whole frame.
fn overview_step(size: [usize; 2]) -> usize {
    size[0].max(size[1]).div_ceil(OVERVIEW_SIDE).max(1)
}

/// What a view is drawn from.
struct Source<'a> {
    img: &'a Image,
    mask: Option<&'a [f32]>,
}

/// Draws a part of the frame and gives it to the graphics card.
fn draw(ctx: &egui::Context, name: String, view: &View, src: &Source<'_>, region: [usize; 4], step: usize) -> Option<Part> {
    let shown = view.part(src.img, src.mask, region, step);
    if shown.width == 0 || shown.height == 0 {
        return None;
    }
    // The pixels of the image stay sharp at any magnification.
    let picture = crate::mdi::color_image([shown.width, shown.height], &shown.rgba);
    Some(Part { tex: ctx.load_texture(name, picture, egui::TextureOptions::NEAREST), region, step })
}

/// Paints the parts of a frame of `size` in the place `at` of the whole frame.
fn paint_part(p: &egui::Painter, part: &Part, size: [usize; 2], at: Rect, flip: bool) {
    let [l, t, w, h] = part.region.map(|v| v as f32);
    let (sw, sh) = (size[0] as f32, size[1] as f32);
    // a part goes past the edge of the frame by less than a step
    let (r, b) = ((l + w).min(sw), (t + h).min(sh));
    let (u, v) = ((r - l) / w, (b - t) / h);
    let x = |x: f32| at.min.x + x / sw * at.width();
    let y = |y: f32| if flip { at.max.y - y / sh * at.height() } else { at.min.y + y / sh * at.height() };
    let (place, uv) = if flip {
        (Rect::from_min_max(Pos2::new(x(l), y(b)), Pos2::new(x(r), y(t))), Rect::from_min_max(Pos2::new(0.0, v), Pos2::new(u, 0.0)))
    } else {
        (Rect::from_min_max(Pos2::new(x(l), y(t)), Pos2::new(x(r), y(b))), Rect::from_min_max(Pos2::ZERO, Pos2::new(u, v)))
    };
    p.image(part.tex.id(), place, uv, Color32::WHITE);
}

impl Layers {
    /// Paints the frame in `at`, the picture of the whole and the detail over it.
    pub(crate) fn paint(&self, p: &egui::Painter, at: Rect, flip: bool) {
        paint_part(p, &self.whole, self.size, at, flip);
        if let Some(detail) = &self.detail {
            paint_part(p, detail, self.size, at, flip);
        }
    }

    /// The same in the magnifier.
    pub(crate) fn paint_lens(&self, p: &egui::Painter, at: Rect, flip: bool) {
        self.paint(p, at, flip);
        if let Some(lens) = &self.lens {
            paint_part(p, lens, self.size, at, flip);
        }
    }
}

/// The part of `whole`, the place of a frame, that `area` shows, in shares of the frame, row 0 first.
fn seen_in(whole: Rect, area: Rect, flip: bool) -> Rect {
    let size = whole.size().max(Vec2::splat(1e-6));
    let (a, b) = ((area.min - whole.min) / size, (area.max - whole.min) / size);
    let (y0, y1) = if flip { (1.0 - b.y, 1.0 - a.y) } else { (a.y, b.y) };
    Rect::from_min_max(Pos2::new(a.x, y0), Pos2::new(b.x, y1))
}

/// Where the view of a frame is on screen: `place` gives the place of a frame of a size.
pub(crate) struct Screen<'a> {
    pub area: Rect,
    pub place: &'a dyn Fn([usize; 2]) -> Rect,
}

impl AstroTApp {
    /// Keeps the view of the window `id` up to date with its document and with the place the window
    /// shows. It gives the size of the frame drawn, which is the previous one while a large frame
    /// that changed is being drawn.
    pub(crate) fn ensure_view(&mut self, ctx: &egui::Context, id: u64, doc: u64, screen: &Screen<'_>) -> Option<[usize; 2]> {
        let d = self.session.doc(doc)?;
        let full = [d.image.width(), d.image.height()];
        let (rev, has_mask, flip) = (d.revision, d.mask.is_some(), !d.image.meta.display_top_down);
        let mut preview = self.preview_for(doc);
        // the size of the pictures is chosen part by part
        let opt = DisplayOptions { max_width: 0, max_height: 0, hd: self.settings.stf_24bit, ..self.state.display_of(id) };
        let overlay = has_mask && !self.mask_overlay_off.contains(&id);
        // a curve on the move draws the frame itself through it
        let live = self.live_curves.get(&doc).filter(|_| self.session.doc(doc).is_some_and(|d| d.preview_tables.is_none()));
        let shown = match live {
            Some(l) => format!("live:{}", l.key),
            None => preview.as_ref().map(|p| p.0.clone()).unwrap_or_default(),
        };
        let live = live.map(|l| (l.curve.clone(), l.sample.clone()));
        if live.is_some() {
            preview = None;
        }
        let key = format!("{doc}:{rev}:{opt:?}:{shown}:{overlay}");
        let mut busy = false;
        if let Some((_, rx)) = self.pending_textures.get(&id) {
            match rx.try_recv() {
                // a picture the values have already left behind is shown until the next one
                Ok(Some(vt)) => {
                    self.pending_textures.remove(&id);
                    let current = self.textures.get(&id).is_some_and(|t| t.key == key);
                    if vt.key == key || (!current && vt.key.starts_with(&format!("{doc}:"))) {
                        self.textures.insert(id, vt);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => busy = true,
                _ => {
                    self.pending_textures.remove(&id);
                }
            }
        }
        let size = preview.as_ref().map_or(full, |(_, i)| [i.width(), i.height()]);
        let (density, side) = (ctx.pixels_per_point(), ctx.input(|i| i.max_texture_side));
        let place = (screen.place)(full);
        let want = wanted(size, seen_in(place, screen.area, flip), place.width() * density / size[0].max(1) as f32, MARGIN, side)
            .filter(|w| w.step < overview_step(size));
        let known = self.textures.get(&id).filter(|vt| vt.key == key).and_then(|vt| vt.layers.clone());
        if let Some(l) = &known
            && want.is_none_or(|w| l.detail.as_ref().is_some_and(|d| d.covers(&w)))
        {
            return Some(full);
        }
        let previous = self.textures.get(&id).map(|vt| vt.image_size);
        if busy {
            return previous;
        }
        let large = full[0] * full[1] > ASYNC_VIEW_PIXELS;
        let frame = match (&preview, large) {
            (Some((_, image)), _) => Some(image.clone()),
            (None, true) => Some(self.frame_arc(doc)?),
            _ => None,
        };
        let d = self.session.doc(doc)?;
        let mask = d.mask.clone().filter(|_| overlay);
        let known = known.map(|l| (l.view, l.whole, l.lens));
        let tables = match (&known, &live) {
            (None, Some((curve, sample))) => Some(Arc::new(crate::mdi::live_tables(curve, sample, &opt))),
            _ => d.preview_tables.clone(),
        };
        let lut = d.preview_lut;
        let make = {
            let (ctx, key) = (ctx.clone(), key.clone());
            move |img: &Image| -> Option<ViewTex> {
                let src = Source { img, mask: mask.as_deref().map(|m| &m[..]) };
                let (view, whole, lens) = match known {
                    Some(k) => k,
                    None => {
                        let view = Arc::new(View::new(img, &opt, tables.as_ref().map(|t| t.as_slice()), lut));
                        let step = overview_step(size);
                        let region = [0, 0, size[0].next_multiple_of(step), size[1].next_multiple_of(step)];
                        let whole = draw(&ctx, format!("view:{id}"), &view, &src, region, step)?;
                        (view, whole, None)
                    }
                };
                let detail = want.and_then(|w| draw(&ctx, format!("view:{id}:detail"), &view, &src, w.region, w.step));
                let tex = whole.tex.clone();
                Some(ViewTex { key, tex, image_size: full, layers: Some(Layers { view, size, whole, detail, lens }) })
            }
        };
        if let Some(frame) = frame.filter(|_| large) {
            // A large frame is drawn on a thread of its own: the window keeps its pace and shows the
            // previous view until the new one arrives, at the size it had when the command changed it.
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(crate::mdi::in_background(|| make(&frame)));
                ctx.request_repaint();
            });
            self.pending_textures.insert(id, (key, rx));
            return previous;
        }
        let made = match &preview {
            Some((_, image)) => make(image),
            None => make(&d.image),
        };
        self.textures.insert(id, made?);
        Some(full)
    }

    /// The pixels of the frame under the magnifier, which shows it in `at` through `lens`.
    pub(crate) fn ensure_lens(&mut self, ctx: &egui::Context, id: u64, doc: u64, at: Rect, lens: Rect, flip: bool) {
        let Some(layers) = self.textures.get(&id).and_then(|vt| vt.layers.as_ref()) else { return };
        let (density, side) = (ctx.pixels_per_point(), ctx.input(|i| i.max_texture_side));
        let size = layers.size;
        let Some(want) = wanted(size, seen_in(at, lens, flip), at.width() * density / size[0].max(1) as f32, 1.0, side) else { return };
        if want.step >= layers.whole.step || [&layers.detail, &layers.lens].into_iter().flatten().any(|p| p.covers(&want)) {
            return;
        }
        let view = layers.view.clone();
        let preview = self.preview_for(doc).map(|p| p.1).filter(|_| !self.live_curves.contains_key(&doc));
        let Some(d) = self.session.doc(doc) else { return };
        let img = preview.as_deref().unwrap_or(&d.image);
        // the view on show may still be the one before a change
        if [img.width(), img.height()] != size {
            return;
        }
        let mask = d.mask.as_ref().filter(|_| !self.mask_overlay_off.contains(&id)).map(|m| &m[..]);
        let part = draw(ctx, format!("view:{id}:lens"), &view, &Source { img, mask }, want.region, want.step);
        if let Some(layers) = self.textures.get_mut(&id).and_then(|vt| vt.layers.as_mut()) {
            layers.lens = part;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_view_asks_for_the_pixels_the_screen_can_show() {
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        // a quarter of the size: one pixel in four, on the grid of the step
        let w = wanted([6248, 4176], whole, 0.25, 0.15, 8192).unwrap();
        assert_eq!((w.step, w.region), (4, [0, 0, 6248, 4176]));
        // the middle of a huge frame at its own size: every pixel, of that part alone
        let middle = Rect::from_min_max(Pos2::new(0.5, 0.5), Pos2::new(0.6, 0.6));
        let w = wanted([20_000, 10_000], middle, 1.0, 0.15, 8192).unwrap();
        assert_eq!(w.step, 1);
        assert!(w.region[0] <= w.seen[0] && w.region[2] < 2700 && w.region[3] < 1400, "{w:?}");
        // no texture is larger than the graphics card takes
        let w = wanted([20_000, 10_000], whole, 1.0, 0.15, 4096).unwrap();
        assert!(w.region[2] / w.step <= 4096, "{w:?}");
        // out of the screen
        assert!(
            wanted([100, 100], Rect::from_min_max(Pos2::new(1.2, 0.0), Pos2::new(1.5, 1.0)), 1.0, 0.15, 8192)
                .is_none_or(|w| w.seen[2] <= 1)
        );
        assert_eq!((overview_step([2048, 100]), overview_step([2049, 100]), overview_step([6248, 4176])), (1, 2, 4));
    }

    #[test]
    fn the_part_on_screen_follows_the_side_the_rows_start_from() {
        let whole = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(200.0, 100.0));
        let area = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(100.0, 25.0));
        assert_eq!(seen_in(whole, area, false), Rect::from_min_max(Pos2::ZERO, Pos2::new(0.5, 0.25)));
        assert_eq!(seen_in(whole, area, true), Rect::from_min_max(Pos2::new(0.0, 0.75), Pos2::new(0.5, 1.0)));
    }
}
