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

//! The widgets of the dialogs, in the layout of the reference's Qt dialogs (`QDoubleSpinBox` with its
//! arrow column, `QSlider`, `QGroupBox`, push buttons, the 6 px spacing of the box layouts) and a
//! flat modern look: dark fields with rounded corners, a thin outline that turns orange on hover
//! and focus, an orange track and a round handle on the sliders, filled check boxes.

use egui::{Align, Color32, CornerRadius, FontId, Layout, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

/// The background of every dialog.
pub const WINDOW: Color32 = Color32::from_rgb(27, 27, 27);
/// The background of the editable fields.
pub const BASE: Color32 = Color32::from_rgb(13, 13, 13);
/// The accent: selections, focus, the filled part of the sliders, the default button.
pub const HIGHLIGHT: Color32 = Color32::from_rgb(255, 120, 0);
/// The accent under the pointer.
pub const HIGHLIGHT_HOVER: Color32 = Color32::from_rgb(255, 146, 46);
/// The outline of buttons and fields.
pub const OUTLINE: Color32 = Color32::from_rgb(56, 56, 56);
/// Face of the buttons.
pub const BUTTON_FACE: Color32 = Color32::from_rgb(38, 38, 38);
/// Face of a button under the pointer.
pub const BUTTON_HOVER: Color32 = Color32::from_rgb(50, 50, 50);
/// Frame of a group box.
pub const GROUP_FRAME: Color32 = Color32::from_rgb(48, 48, 48);
/// Corner radius of the fields and buttons.
pub const RADIUS: u8 = 4;
/// Height of a line edit, spin box, combo box or push button at the default font.
pub const ROW_H: f32 = 22.0;
/// `QLayout` spacing.
pub const SPACING: f32 = 6.0;

/// Sets the visuals of `ui` to the dark palette of the dialogs.
pub fn style(ui: &mut Ui) {
    let v = ui.visuals_mut();
    v.override_text_color = Some(Color32::WHITE);
    v.extreme_bg_color = BASE;
    v.text_edit_bg_color = Some(BASE);
    v.selection.bg_fill = ROW_SELECTED;
    v.selection.stroke = Stroke::new(1.0, Color32::from_rgb(255, 176, 96));
    for (w, face, stroke) in [
        (&mut v.widgets.inactive, BUTTON_FACE, OUTLINE),
        (&mut v.widgets.hovered, BUTTON_HOVER, HIGHLIGHT),
        (&mut v.widgets.active, Color32::from_rgb(30, 30, 30), HIGHLIGHT),
        (&mut v.widgets.open, Color32::from_rgb(30, 30, 30), HIGHLIGHT),
    ] {
        w.bg_fill = face;
        w.weak_bg_fill = face;
        w.bg_stroke = Stroke::new(1.0, stroke);
        w.corner_radius = CornerRadius::same(RADIUS);
        w.fg_stroke = Stroke::new(1.0, Color32::WHITE);
        w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, GROUP_FRAME);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    let s = ui.spacing_mut();
    s.item_spacing = Vec2::new(SPACING, SPACING);
    s.button_padding = Vec2::new(10.0, 3.0);
    s.interact_size.y = ROW_H;
    s.slider_rail_height = 4.0;
}

/// A `QLabel`.
pub fn label(ui: &mut Ui, text: &str) -> Response {
    let text = crate::l10n::t_dyn(text);
    let resp = ui.add(egui::Label::new(egui::RichText::new(text.as_ref()).color(Color32::WHITE)).wrap_mode(egui::TextWrapMode::Extend));
    ui.data_mut(|d| d.insert_temp(last_label_id(), (resp.id, resp.rect)));
    resp
}

fn last_label_id() -> egui::Id {
    egui::Id::unique("qt_last_label")
}

/// Ties a control to the label drawn before it in its row: a screen reader says its text.
fn with_row_label(ui: &Ui, resp: Response) -> Response {
    match ui.data(|d| d.get_temp::<(egui::Id, Rect)>(last_label_id())) {
        Some((id, label)) if label.y_range().contains(resp.rect.center().y) && label.max.x <= resp.rect.min.x + 1.0 => resp.labelled_by(id),
        _ => resp,
    }
}

/// The name a screen reader says for a button drawn by hand.
pub fn named(resp: &Response, text: &str) {
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, resp.enabled(), crate::l10n::t_dyn(text)));
}

/// A `QDoubleSpinBox` (or a `QSpinBox` with `decimals == 0`): the value on the field background,
/// the up and down arrows in a column of their own, wheel and drag to change it.
/// A paragraph of explanation, wrapped at the width of its column.
pub fn note(ui: &mut Ui, text: &str) {
    let text = crate::l10n::t_dyn(text);
    ui.add(egui::Label::new(egui::RichText::new(text.as_ref()).color(Color32::from_rgb(0xaa, 0xaa, 0xaa))).wrap());
}

pub fn spin(ui: &mut Ui, value: &mut f64, min: f64, max: f64, decimals: usize, step: f64, width: f32) -> Response {
    spin_suffix(ui, value, (min, max, decimals, step), width, "")
}

/// A chevron pointing up or down, centred on `c`.
fn chevron(ui: &Ui, c: Pos2, up: bool, color: Color32) {
    let dy = if up { -1.6 } else { 1.6 };
    let pts = vec![c + Vec2::new(-3.2, -dy), c + Vec2::new(0.0, dy), c + Vec2::new(3.2, -dy)];
    ui.painter().add(egui::Shape::line(pts, Stroke::new(1.4, color)));
}

/// [`spin`] with the `setSuffix` text after the number (" px").
pub fn spin_suffix(ui: &mut Ui, value: &mut f64, (min, max, decimals, step): (f64, f64, usize, f64), width: f32, suffix: &str) -> Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, ROW_H), Sense::hover());
    let radius = CornerRadius::same(RADIUS);
    ui.painter().rect_filled(rect, radius, BASE);
    let arrows = Rect::from_min_max(Pos2::new(rect.max.x - 18.0, rect.min.y), rect.max);
    let up = Rect::from_min_max(arrows.min, Pos2::new(arrows.max.x, arrows.center().y));
    let down = Rect::from_min_max(Pos2::new(arrows.min.x, arrows.center().y), arrows.max);
    let field = Rect::from_min_max(rect.min, Pos2::new(arrows.min.x, rect.max.y)).shrink2(Vec2::new(4.0, 1.0));
    let before = *value;
    // The field is a child of the box: the layout cursor stays after the whole box.
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field).layout(Layout::left_to_right(Align::Center)));
    child.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    child.visuals_mut().widgets.hovered.weak_bg_fill = Color32::TRANSPARENT;
    child.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
    child.visuals_mut().widgets.hovered.bg_stroke = Stroke::NONE;
    let mut resp = child.add_sized(
        field.size(),
        egui::DragValue::new(value)
            .range(min..=max)
            .speed(step.max(f64::EPSILON))
            .fixed_decimals(decimals)
            .suffix(suffix)
            .update_while_editing(false),
    );
    let enabled = ui.is_enabled();
    let mut over_arrows = false;
    for (r, dir) in [(up, 1.0), (down, -1.0)] {
        let a = ui.interact(r, resp.id.with(dir as i32), Sense::click());
        over_arrows |= a.hovered();
        if a.hovered() && enabled {
            let corners = if dir > 0.0 {
                CornerRadius { ne: RADIUS, ..CornerRadius::ZERO }
            } else {
                CornerRadius { se: RADIUS, ..CornerRadius::ZERO }
            };
            ui.painter().rect_filled(r.shrink(1.0), corners, BUTTON_HOVER);
        }
        let col = if a.hovered() && enabled { HIGHLIGHT_HOVER } else { Color32::from_gray(190) };
        chevron(ui, r.center() + Vec2::new(0.0, if dir > 0.0 { 1.0 } else { -1.0 }), dir > 0.0, col);
        if a.clicked() {
            *value = (*value + dir * step).clamp(min, max);
        }
    }
    if enabled && resp.hovered() {
        let steps = wheel_steps(ui, resp.id);
        if steps != 0.0 {
            *value = (*value + steps * step).clamp(min, max);
        }
    }
    let hot = enabled && (resp.has_focus() || resp.hovered() || over_arrows);
    ui.painter().vline(arrows.min.x, arrows.y_range().shrink(4.0), Stroke::new(1.0, OUTLINE));
    ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, if hot { HIGHLIGHT } else { OUTLINE }), StrokeKind::Inside);
    if *value != before {
        resp.mark_changed();
    }
    with_row_label(ui, resp)
}

/// The notches of the wheel over the box `id` in this frame: one step of the value each, whatever
/// the length of the animation the scroll areas make of them. A trackpad, which sends pixels, moves
/// a step every 40 of them. The wheel is taken, so the rows under the box do not scroll with it.
fn wheel_steps(ui: &Ui, id: egui::Id) -> f64 {
    let turned: f32 = ui.input_mut(|i| {
        i.smooth_scroll_delta = Vec2::ZERO;
        i.events
            .iter()
            .map(|e| match e {
                egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, .. } => delta.y / 40.0,
                egui::Event::MouseWheel { delta, .. } => delta.y,
                _ => 0.0,
            })
            .sum()
    });
    let key = id.with("wheel");
    ui.data_mut(|d| {
        let left = d.get_temp::<f32>(key).filter(|l| l * turned >= 0.0).unwrap_or(0.0) + turned;
        d.insert_temp(key, left.fract());
        f64::from(left.trunc())
    })
}

/// A part of the rows shorter than this is the rounding of the layout, not a row out of sight.
const UNSEEN: f32 = 3.0;
/// Rows that end this far from the side of the window, or less, are the rows of the window itself;
/// the lists inside its groups end further, and keep the bar in their own frame.
const BAR_REACH: f32 = 14.0;
/// How far the bar of a column is from its rows, in the space before the next column.
const BAR_GAP: f32 = 4.0;

/// Where the scroll bars of the window being drawn go: at its right side.
#[derive(Debug, Clone, Copy, Default)]
pub struct BarSide {
    /// The place of the right side of the bar.
    pub x: f32,
    /// Whether the window has a bar there.
    pub used: bool,
}

pub fn bar_side_id() -> egui::Id {
    egui::Id::unique("qt.bar_side")
}

/// The scroll areas of the rows of a window: the bar is there only when rows are really out of sight.
pub trait QuietScroll {
    fn quiet<R>(
        self,
        ui: &mut Ui,
        key: impl std::hash::Hash + std::fmt::Debug,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> egui::scroll_area::ScrollAreaOutput<R>;

    /// The bar at the side of the window, in its margin, and not over the right side of the rows.
    fn aside<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R>;

    /// As [`Self::aside`], for the columns of a window: the bar of one that is not at the side of
    /// the window goes in the space after it.
    fn beside<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R>;

    /// As [`Self::aside`], for rows that end up to `reach` from the side of the window.
    fn aside_from<R>(self, ui: &mut Ui, reach: f32, add: impl FnOnce(&mut Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R>;
}

/// Shows a scroll area with its bar at the side of the window when its rows end within `reach` of
/// it, else `gap` after the rows.
fn bar_out<R>(
    area: egui::ScrollArea,
    ui: &mut Ui,
    reach: f32,
    gap: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let side: Option<BarSide> = ui.data(|d| d.get_temp(bar_side_id()));
    let room = side.map_or(f32::MAX, |s| s.x - ui.max_rect().max.x);
    let at_side = (0.0..=reach).contains(&room);
    let out_by = if at_side { room } else { gap };
    let margin = std::mem::replace(&mut ui.spacing_mut().scroll.bar_outer_margin, -out_by);
    let out = area.show(ui, |ui| {
        ui.spacing_mut().scroll.bar_outer_margin = margin;
        add(ui)
    });
    ui.spacing_mut().scroll.bar_outer_margin = margin;
    if at_side && out.content_size.y > out.inner_rect.height() + UNSEEN {
        ui.data_mut(|d| d.get_temp_mut_or_default::<BarSide>(bar_side_id()).used = true);
    }
    out
}

impl QuietScroll for egui::ScrollArea {
    fn aside<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
        bar_out(self, ui, BAR_REACH, 0.0, add)
    }

    fn beside<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
        bar_out(self, ui, BAR_REACH, BAR_GAP, add)
    }

    fn aside_from<R>(self, ui: &mut Ui, reach: f32, add: impl FnOnce(&mut Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
        bar_out(self, ui, reach, 0.0, add)
    }

    fn quiet<R>(
        self,
        ui: &mut Ui,
        key: impl std::hash::Hash + std::fmt::Debug,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> egui::scroll_area::ScrollAreaOutput<R> {
        use egui::scroll_area::ScrollBarVisibility::{AlwaysHidden, VisibleWhenNeeded};
        let id = egui::Id::unique(("qt.quiet", key));
        let hidden: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
        #[cfg(test)]
        if hidden > UNSEEN {
            let bars = egui::Id::unique("qt.bars");
            ui.data_mut(|d| d.get_temp_mut_or_default::<Vec<String>>(bars).push(format!("{hidden:.0} px")));
        }
        let bar = if hidden > UNSEEN { VisibleWhenNeeded } else { AlwaysHidden };
        let out = self.id_salt(id).scroll_bar_visibility(bar).beside(ui, add);
        let now = out.content_size.y - out.inner_rect.height();
        ui.data_mut(|d| d.insert_temp(id, now));
        if (now > UNSEEN) != (hidden > UNSEEN) {
            lay_out_again(ui.ctx());
        }
        out
    }
}

/// The shortest a slider gets: a window whose labels leave less room grows wider instead.
pub const SLIDER_MIN: f32 = 200.0;

/// The sliders of one window: where the sliders of each column start (the end of the longest
/// label of the column, from the frame before) and the width the window lacks to keep every
/// slider `SLIDER_MIN` wide.
#[derive(Clone, Default)]
struct SliderColumns {
    /// The left edge of the window content, the origin of the columns.
    left: f32,
    pass: u64,
    /// The width missing in this frame.
    deficit: f32,
    /// The width added to the columns of fixed width of the window (`column_extra`).
    extra: f32,
    /// Per column: the left edge of its rows, the start of its sliders in the frame before and
    /// in this one (all from `left`).
    columns: Vec<[f32; 3]>,
}

fn slider_columns_id(window: u64) -> egui::Id {
    egui::Id::unique(("qt.sliders", window))
}

fn slider_scope_id() -> egui::Id {
    egui::Id::unique("qt.slider_scope")
}

fn row_left_id() -> egui::Id {
    egui::Id::unique("qt.row_left")
}

/// The sliders drawn next belong to the window `window`, whose content starts at the left edge
/// of `ui`: they line up per column and report the width they lack (`slider_deficit`).
pub fn slider_scope(ui: &Ui, window: u64) {
    let left = ui.max_rect().min.x;
    ui.ctx().data_mut(|d| {
        d.insert_temp(slider_scope_id(), window);
        let cols = d.get_temp_mut_or_default::<SliderColumns>(slider_columns_id(window));
        cols.left = left;
        cols.deficit = 0.0;
    });
}

/// The sliders drawn next belong to no window.
pub fn slider_scope_end(ui: &Ui) {
    ui.ctx().data_mut(|d| d.remove::<u64>(slider_scope_id()));
}

/// The width the sliders of `window` lacked in this frame to be `SLIDER_MIN` wide.
pub fn slider_deficit(ctx: &egui::Context, window: u64) -> f32 {
    ctx.data(|d| d.get_temp::<SliderColumns>(slider_columns_id(window)).map_or(0.0, |c| c.deficit))
}

/// The width the window drawn now adds to its columns of fixed width, so the sliders they hold
/// reach `SLIDER_MIN` (`add_column_extra`).
pub fn column_extra(ui: &Ui) -> f32 {
    ui.ctx()
        .data(|d| {
            let window = d.get_temp::<u64>(slider_scope_id())?;
            d.get_temp::<SliderColumns>(slider_columns_id(window)).map(|c| c.extra)
        })
        .unwrap_or(0.0)
}

/// Widens the columns of fixed width of `window` by `more`, up to 400 px in all. False once
/// they reached that.
pub fn add_column_extra(ctx: &egui::Context, window: u64, more: f32) -> bool {
    ctx.data_mut(|d| {
        let cols = d.get_temp_mut_or_default::<SliderColumns>(slider_columns_id(window));
        if cols.extra >= 400.0 {
            return false;
        }
        cols.extra = (cols.extra + more.ceil()).min(400.0);
        true
    })
}

/// Where a slider of a row starting at `row_left` starts: the furthest start of the sliders of
/// the same column of the window, so they all begin at the same x whatever their labels.
fn slider_start(ui: &Ui, row_left: f32, natural: f32) -> f32 {
    let pass = ui.ctx().cumulative_pass_nr();
    ui.ctx().data_mut(|d| {
        let Some(window) = d.get_temp::<u64>(slider_scope_id()) else { return natural };
        let cols = d.get_temp_mut_or_default::<SliderColumns>(slider_columns_id(window));
        if cols.pass != pass {
            cols.pass = pass;
            for c in &mut cols.columns {
                if c[2] > 0.0 {
                    c[1] = c[2];
                }
                c[2] = 0.0;
            }
        }
        let (row, own) = (row_left - cols.left, natural - cols.left);
        // The rows of a group box sit a few pixels right of the rows outside it: one column.
        let i = cols.columns.iter().position(|c| (c[0] - row).abs() <= 30.0).unwrap_or_else(|| {
            cols.columns.push([row, own, 0.0]);
            cols.columns.len() - 1
        });
        let col = &mut cols.columns[i];
        col[2] = col[2].max(own);
        cols.left + col[1].max(own)
    })
}

fn note_slider_deficit(ui: &Ui, lack: f32) {
    if lack <= 0.0 {
        return;
    }
    ui.ctx().data_mut(|d| {
        if let Some(window) = d.get_temp::<u64>(slider_scope_id()) {
            let cols = d.get_temp_mut_or_default::<SliderColumns>(slider_columns_id(window));
            cols.deficit = cols.deficit.max(lack);
        }
    });
}

/// A horizontal `QSlider`: a rounded track filled in orange up to a round handle. In a row it
/// starts where the other sliders of its column start and is at least `SLIDER_MIN` wide.
pub fn slider(ui: &mut Ui, value: &mut f64, min: f64, max: f64) -> Response {
    let avail = ui.available_rect_before_wrap();
    let mut left = avail.min.x;
    match ui.layout().main_dir() {
        egui::Direction::RightToLeft => {
            let row_left = ui.ctx().data(|d| d.get_temp::<f32>(row_left_id())).unwrap_or(left);
            left = slider_start(ui, row_left, left).max(left);
        }
        egui::Direction::LeftToRight => {
            let start = slider_start(ui, ui.max_rect().min.x, left);
            if start > left {
                ui.add_space(start - left);
                left = start;
            }
        }
        _ => {}
    }
    let width = avail.max.x - left;
    note_slider_deficit(ui, SLIDER_MIN - width);
    slider_of_width(ui, value, min, max, width.max(40.0))
}

/// The width of the number box of a range: the same for the usual ranges, so the sliders of a
/// window end on one line.
pub fn spin_width(min: f64, max: f64, decimals: usize) -> f32 {
    spin_suffix_width(min, max, decimals, "")
}

/// The same with a unit after the number.
pub fn spin_suffix_width(min: f64, max: f64, decimals: usize, suffix: &str) -> f32 {
    let digits = |x: f64| if x.abs() < 1.0 { 1 } else { x.abs().log10().floor() as usize + 1 };
    let sign = usize::from(min < 0.0);
    let chars = sign + digits(min).max(digits(max)) + if decimals > 0 { decimals + 1 } else { 0 };
    (chars as f32 * 8.5 + suffix.chars().count() as f32 * 8.0 + 30.0).max(90.0)
}

/// The widest range a slider covers with useful steps.
pub const SLIDER_RANGE: f64 = 65_535.0;

/// A slider and its number box over the rest of the row: the value moves by `step` on the
/// slider and takes any number of the range in the box. True when it changed.
pub fn value_slider(ui: &mut Ui, v: &mut f64, (min, max, decimals, step): (f64, f64, usize, f64), suffix: &str) -> bool {
    right(ui, |ui| {
        let width = spin_suffix_width(min, max, decimals, suffix);
        let mut changed = spin_suffix(ui, v, (min, max, decimals, step), width, suffix).changed();
        if max > min && max - min <= SLIDER_RANGE {
            let mut moved = *v;
            if slider(ui, &mut moved, min, max).changed() {
                *v = if step > 0.0 { (min + ((moved - min) / step).round() * step).clamp(min, max) } else { moved };
                changed = true;
            }
        }
        changed
    })
}

/// A small slider of a toolbar, `width` px wide: it keeps its size and lines up with nothing.
pub fn toolbar_slider(ui: &mut Ui, value: &mut f64, min: f64, max: f64, width: f32) -> Response {
    slider_of_width(ui, value, min, max, width)
}

fn slider_of_width(ui: &mut Ui, value: &mut f64, min: f64, max: f64, width: f32) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(width, ROW_H), Sense::click_and_drag());
    let handle_r = 7.0;
    let track = Rect::from_min_max(
        Pos2::new(rect.min.x + handle_r, rect.center().y - 2.0),
        Pos2::new(rect.max.x - handle_r, rect.center().y + 2.0),
    );
    let span = (max - min).max(f64::EPSILON);
    if let Some(pos) = resp.interact_pointer_pos()
        && (resp.dragged() || resp.clicked())
    {
        let t = ((pos.x - track.min.x) / track.width().max(1.0)).clamp(0.0, 1.0) as f64;
        let v = min + t * span;
        if v != *value {
            *value = v;
            resp.mark_changed();
        }
    }
    let t = ((*value - min) / span).clamp(0.0, 1.0) as f32;
    let x = track.min.x + t * track.width();
    let enabled = ui.is_enabled();
    let p = ui.painter();
    p.rect_filled(track, CornerRadius::same(2), Color32::from_gray(52));
    let filled = Rect::from_min_max(track.min, Pos2::new(x, track.max.y));
    p.rect_filled(filled, CornerRadius::same(2), if enabled { HIGHLIGHT } else { Color32::from_gray(80) });
    let hot = enabled && (resp.hovered() || resp.dragged());
    let centre = Pos2::new(x, rect.center().y);
    p.circle_filled(centre, handle_r, if hot { Color32::WHITE } else { Color32::from_gray(225) });
    p.circle_stroke(centre, handle_r, Stroke::new(if hot { 2.0 } else { 1.0 }, if hot { HIGHLIGHT } else { Color32::from_gray(20) }));
    resp.widget_info(|| egui::WidgetInfo::slider(enabled, *value, ""));
    with_row_label(ui, resp)
}

/// A `QCheckBox`: a rounded box, filled in orange with a white tick when checked.
pub fn check(ui: &mut Ui, value: &mut bool, text: &str) -> Response {
    let text = crate::l10n::t(text);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, Color32::WHITE);
    let box_side = 16.0;
    let size = Vec2::new(box_side + 8.0 + galley.size().x, ROW_H.max(galley.size().y));
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    let enabled = ui.is_enabled();
    let hot = enabled && resp.hovered();
    let b = Rect::from_center_size(Pos2::new(rect.min.x + box_side / 2.0, rect.center().y), Vec2::splat(box_side));
    let p = ui.painter();
    if *value {
        let fill = if !enabled {
            Color32::from_gray(80)
        } else if hot {
            HIGHLIGHT_HOVER
        } else {
            HIGHLIGHT
        };
        p.rect_filled(b, CornerRadius::same(RADIUS), fill);
        let tick = vec![b.min + Vec2::new(3.8, 8.4), b.min + Vec2::new(6.8, 11.4), b.min + Vec2::new(12.4, 5.0)];
        p.add(egui::Shape::line(tick, Stroke::new(2.0, Color32::WHITE)));
    } else {
        p.rect_filled(b, CornerRadius::same(RADIUS), BASE);
        p.rect_stroke(
            b,
            CornerRadius::same(RADIUS),
            Stroke::new(1.0, if hot { HIGHLIGHT } else { Color32::from_gray(90) }),
            StrokeKind::Inside,
        );
    }
    let text_color = if enabled { Color32::WHITE } else { Color32::from_gray(120) };
    p.galley(Pos2::new(b.max.x + 8.0, rect.center().y - galley.size().y / 2.0), galley, text_color);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *value, text));
    resp
}

/// A `QPushButton`. Every push button of the dialogs has the same dark face, the default one
/// (`setDefault(true)`) included.
pub fn button(ui: &mut Ui, text: &str, _default: bool) -> Response {
    let text = crate::l10n::t(text);
    ui.add(
        egui::Button::new(egui::RichText::new(text).color(Color32::WHITE))
            .min_size(Vec2::new(75.0, ROW_H))
            .corner_radius(CornerRadius::same(RADIUS)),
    )
}

/// A `QComboBox` with the items of `options` (value, label); returns true when the choice changes.
pub fn combo(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    current: &mut String,
    options: &[(String, String)],
    width: f32,
) -> bool {
    combo_with_response(ui, id, current, options, width).0
}

/// A combo box that also returns its selected-value response for a field-specific tooltip.
pub fn combo_with_response(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    current: &mut String,
    options: &[(String, String)],
    width: f32,
) -> (bool, Response) {
    combo_within(ui, id, current, options, width, COMBO_GROW)
}

/// A box narrower than its choice grows up to this width before the text is cut.
const COMBO_GROW: f32 = 240.0;

/// The combo in a row that holds other things after it: it takes exactly `width`.
pub fn combo_fixed(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    current: &mut String,
    options: &[(String, String)],
    width: f32,
) -> (bool, Response) {
    combo_within(ui, id, current, options, width, 0.0)
}

/// `text` without its middle part when it is wider than `width`, as much from its start as from its
/// end: every program names its files in its own way. For the choice of a box, the rows of a list
/// and the labels that show the name of a file, which would otherwise widen their window.
pub fn elide(ui: &Ui, text: &str, width: f32) -> String {
    elide_in(ui.painter(), text, egui::TextStyle::Button.resolve(ui.style()), width)
}

/// [`elide`] for a text painted in `font`.
pub fn elide_in(p: &egui::Painter, text: &str, font: egui::FontId, width: f32) -> String {
    let wide = |s: String| p.layout_no_wrap(s, font.clone(), Color32::WHITE).size().x > width;
    if !wide(text.to_string()) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let cut = |keep: usize| -> String {
        let tail = keep / 2;
        chars[..keep - tail].iter().chain(['\u{2026}'].iter()).chain(chars[chars.len() - tail..].iter()).collect()
    };
    let (mut low, mut high) = (2.min(chars.len()), chars.len());
    while low + 1 < high {
        let mid = (low + high) / 2;
        if wide(cut(mid)) {
            high = mid;
        } else {
            low = mid;
        }
    }
    cut(low)
}

/// The distance between the start of the highlight of a list row and its text.
pub const LIST_PAD: f32 = 8.0;

/// The highlight of the selected row of a list or of a menu, and of the row under the pointer.
const ROW_SELECTED: Color32 = Color32::from_rgb(120, 58, 4);

/// A row of a list: the highlight fills the room of the list from side to side, with the text at
/// [`LIST_PAD`] from its start; a text longer than the row is cut and shown whole on hover.
pub fn list_row(ui: &mut Ui, selected: bool, text: impl Into<egui::RichText>) -> Response {
    let text = text.into();
    let whole = text.text().to_string();
    row_of(ui, selected, text, &whole, false)
}

/// The widest a menu or the list of a box grows for the name of a file, which is cut beyond it.
pub const MENU_MAX: f32 = 460.0;

/// The width of a menu made of [`menu_item`] rows: its longest text, up to [`MENU_MAX`].
pub fn menu_fit(ui: &mut Ui, texts: &[&str]) {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let long = |t: &&str| ui.painter().layout_no_wrap((*t).to_string(), font.clone(), Color32::WHITE).size().x;
    let w = (texts.iter().map(long).fold(0.0, f32::max) + 2.0 * LIST_PAD).ceil().min(MENU_MAX);
    ui.set_min_width(w);
    ui.set_max_width(w);
}

/// A row of a menu or of the list of a combo box, which grows to the longest of its rows.
pub fn menu_item(ui: &mut Ui, selected: bool, text: impl Into<egui::RichText>) -> Response {
    let text = text.into();
    let whole = text.text().to_string();
    let shown = elide(ui, &whole, ui.available_width().max(MENU_MAX) - 2.0 * LIST_PAD);
    row_of(ui, selected, if shown == whole { text } else { shown.into() }, &whole, true)
}

/// A row of the list of a combo box that sets `current` to `value`.
pub fn menu_pick<T: PartialEq>(ui: &mut Ui, current: &mut T, value: T, text: impl Into<egui::RichText>) -> Response {
    let mut r = menu_item(ui, *current == value, text);
    if r.clicked() && *current != value {
        *current = value;
        r.mark_changed();
    }
    r
}

/// `whole` is the text before it was cut: what a screen reader says and what the hover shows.
fn row_of(ui: &mut Ui, selected: bool, text: egui::RichText, whole: &str, grow: bool) -> Response {
    let cut = text.text() != whole;
    // a panel sliding in clips what passes its edge
    let room = ui.available_width().min(if grow { f32::INFINITY } else { ui.clip_rect().right() - ui.cursor().left() });
    let wrap = if grow { egui::TextWrapMode::Extend } else { egui::TextWrapMode::Truncate };
    let galley = egui::WidgetText::from(text).into_galley(ui, Some(wrap), (room - 2.0 * LIST_PAD).max(1.0), egui::TextStyle::Button);
    let cut = cut || galley.elided;
    let width = if grow { room.max(galley.size().x + 2.0 * LIST_PAD) } else { room.max(2.0 * LIST_PAD) };
    let height = (galley.size().y + 6.0).max(ROW_H);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, whole));
    let back = if selected { Some(ROW_SELECTED) } else { (r.hovered() || r.has_focus()).then_some(crate::theme::PALETTE.menu_selected) };
    if let Some(back) = back {
        ui.painter().rect_filled(rect, CornerRadius::same(RADIUS), back);
    }
    let color = if selected { Color32::from_rgb(255, 176, 96) } else { ui.visuals().text_color() };
    let at = egui::pos2(rect.left() + LIST_PAD, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, color);
    if cut { r.on_hover_text(whole) } else { r }
}

/// A row of a list with the name of a file.
pub fn name_row(ui: &mut Ui, selected: bool, name: &str, color: Option<Color32>, width: f32) -> Response {
    let width = width.min(ui.available_width());
    ui.scope(|ui| {
        ui.set_max_width(width);
        let room = ui.available_width().min(ui.clip_rect().right() - ui.cursor().left());
        let mut text = egui::RichText::new(elide(ui, name, room - 2.0 * LIST_PAD));
        if let Some(c) = color {
            text = text.color(c);
        }
        row_of(ui, selected, text, name, false)
    })
    .inner
}

/// A label with the name of a file, cut to the room left and shown whole on hover.
pub fn name_label(ui: &mut Ui, text: &str) -> Response {
    let color = ui.visuals().text_color();
    name_label_in(ui, text, color)
}

/// [`name_label`] in a colour of its own.
pub fn name_label_in(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let shown = elide(ui, text, ui.available_width() - 2.0);
    let cut = shown != text;
    let r = ui.label(egui::RichText::new(shown).color(color));
    if cut { r.on_hover_text(text) } else { r }
}

fn combo_within(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    current: &mut String,
    options: &[(String, String)],
    width: f32,
    grow: f32,
) -> (bool, Response) {
    let shown = options.iter().find(|(v, _)| v == current).map(|(_, l)| crate::l10n::t(l).to_string()).unwrap_or_else(|| current.clone());
    // an empty box says why it is empty
    let hint = shown.is_empty().then_some(if options.is_empty() { "Nothing in the list yet" } else { "Choose..." });
    let mut changed = false;
    // The list shows every option up to 400 px (egui stops at 200 and scrolls the rest).
    let list_h = (options.len() as f32 * (ROW_H + ui.spacing().item_spacing.y) + 12.0).clamp(200.0, 400.0);
    // A choice longer than the box (a file name) is cut with an ellipsis and shown whole on hover:
    // without it the box grows past the window and pushes the buttons of the last row out.
    let font = egui::TextStyle::Button.resolve(ui.style());
    let text_w = ui.painter().layout_no_wrap(shown.clone(), font, Color32::WHITE).size().x;
    let need = text_w + 2.0 * ui.spacing().button_padding.x + ui.spacing().icon_width + ui.spacing().icon_spacing;
    let room = width.max(need.min(grow));
    let full = (need > room).then(|| shown.clone());
    let list = |ui: &mut Ui| {
        for (v, l) in options {
            if menu_item(ui, v == current, crate::l10n::t(l)).clicked() && v != current {
                *current = v.clone();
                changed = true;
            }
        }
    };
    let combo = egui::ComboBox::from_id_salt(id).width(width).height(list_h);
    let response = if full.is_some() {
        // What is left is cut at the room of the interface around the box, which is the row.
        let shown = elide(ui, &shown, room - (need - text_w) - 4.0);
        ui.scope(|ui| {
            ui.set_max_width(room);
            combo.truncate().selected_text(shown).show_ui(ui, list)
        })
        .inner
    } else {
        let shown = match hint {
            Some(hint) => egui::RichText::new(crate::l10n::t(hint)).weak(),
            None => shown.into(),
        };
        combo.selected_text(shown).show_ui(ui, list)
    };
    let response = match full {
        Some(text) => response.response.on_hover_text(text),
        None => response.response,
    };
    (changed, with_row_label(ui, response))
}

/// The width of the column of a table that takes the room the others leave, so that the table
/// reaches the right edge: what [`fill_column_end`] learned in the frame before.
pub fn fill_column(ui: &Ui, key: egui::Id) -> f32 {
    ui.data(|d| d.get_temp(key)).unwrap_or(FILL_COLUMN_MIN)
}

const FILL_COLUMN_MIN: f32 = 40.0;

/// After the table: `room` is the width of its area less the one it took (negative when wider).
pub fn fill_column_end(ui: &Ui, key: egui::Id, width: f32, room: f32) {
    let next = (width + room.floor()).max(FILL_COLUMN_MIN);
    if (next - width).abs() >= 1.0 {
        ui.data_mut(|d| d.insert_temp(key, next));
        ui.ctx().request_repaint();
    }
}

/// The head of the last column of a table, as wide as the room left: the rows reach the edge.
/// The grid must know its number of columns.
pub fn last_head(ui: &mut Ui, text: egui::RichText) {
    ui.horizontal(|ui| {
        ui.set_min_width(ui.available_width());
        ui.label(text);
    });
}

/// The height of a bar of one row of text with `margin` above and below it.
pub fn text_bar(ui: &Ui, margin: f32) -> f32 {
    let font = egui::FontId::proportional(crate::theme::TEXT);
    (ui.fonts_mut(|f| f.row_height(&font)) + 2.0 * margin).ceil()
}

/// The width of `text` in the font of the rows.
pub fn text_width(ui: &Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    ui.painter().layout_no_wrap(text.to_string(), font, Color32::WHITE).size().x
}

/// The width a button with `text` takes in a row, its spacing included: a field that fills the
/// row before it leaves that much, in every language.
pub fn button_width(ui: &Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, Color32::WHITE);
    galley.size().x + 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x
}

/// The room [`button`] with `text` takes at the end of a row, the space before it included.
pub fn button_room(ui: &Ui, text: &str) -> f32 {
    button_width(ui, crate::l10n::t(text)).max(75.0 + ui.spacing().item_spacing.x)
}

/// Keeps under `key` a size measured in this frame, which the next one is laid out with. When it
/// changed, this frame was laid out with the wrong one: it is laid out again before it is shown.
pub fn remember_size(ui: &Ui, key: egui::Id, now: f32) {
    if ui.data(|d| d.get_temp::<f32>(key)).is_none_or(|old| (old - now).abs() > 0.5) {
        ui.data_mut(|d| d.insert_temp(key, now));
        lay_out_again(ui.ctx());
    }
}

/// The frame in hand is not shown: it is laid out once more with the sizes it has just found.
pub fn lay_out_again(ctx: &egui::Context) {
    ctx.request_discard("a size changed");
    ctx.request_repaint();
}

/// The height of a table, a list or a log that fills what a window has left, so that the last
/// row of the window ends on its bottom edge: the room left where it is asked less the height of
/// everything else from there to the end (the group titles and margins, the rows before the
/// element inside its group and the rows after it) as measured in the frame before (`guess` in
/// the first frame), at least `min`. [`fill_end`] goes after the last row of the window. A fixed
/// guess would leave a gap or push the last row out, and the window would scroll it.
pub fn fill_height(ui: &Ui, key: egui::Id, guess: f32, min: f32) -> f32 {
    let rest: f32 = ui.data(|d| d.get_temp(key.with("fill.rest"))).unwrap_or(guess);
    let height = (ui.available_height() - rest).max(min);
    let top = ui.cursor().min.y;
    ui.data_mut(|d| d.insert_temp(key.with("fill.start"), (top, height)));
    height
}

/// After the last row: what the window took besides the filling element, for the next frame.
pub fn fill_end(ui: &Ui, key: egui::Id) {
    if let Some((top, height)) = ui.data(|d| d.get_temp::<(f32, f32)>(key.with("fill.start"))) {
        let rest = (ui.min_rect().bottom() - top - height).max(0.0);
        remember_size(ui, key.with("fill.rest"), rest);
    }
}

/// A read-only log that can be selected and copied whole, as a `QTextEdit` (a drag, Ctrl+A and
/// Ctrl+C): one text, every run in its own colour, wrapped on the width.
pub fn log_text(ui: &mut Ui, id: egui::Id, runs: &[(String, egui::Color32)], font: egui::FontId) -> egui::Response {
    let text: String = runs.iter().map(|(s, _)| s.as_str()).collect();
    let mut layouter = |ui: &Ui, _text: &dyn egui::TextBuffer, wrap: f32| {
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = wrap;
        for (s, c) in runs {
            job.append(s, 0.0, egui::TextFormat::simple(font.clone(), *c));
        }
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let mut view = text.as_str();
    ui.add(egui::TextEdit::multiline(&mut view).id(id).frame(egui::Frame::NONE).desired_width(f32::INFINITY).layouter(&mut layouter))
}

/// A `QGroupBox`: the title over the top line of a 1 px frame, the content inside with the
/// layout margins.
pub fn group<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let title = crate::l10n::t(title);
    let font = FontId::proportional(13.0);
    let title_h = if title.is_empty() { 0.0 } else { 8.0 };
    ui.add_space(title_h);
    let out = egui::Frame::NONE
        .stroke(Stroke::new(1.0, GROUP_FRAME))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin { left: 9, right: 9, top: if title.is_empty() { 9 } else { 14 }, bottom: 9 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    if !title.is_empty() {
        let r = out.response.rect;
        let galley = ui.painter().layout_no_wrap(title.to_string(), font, Color32::WHITE);
        let pos = Pos2::new(r.min.x + 8.0, r.min.y - galley.size().y / 2.0);
        let bg = Rect::from_min_size(pos - Vec2::new(3.0, 0.0), galley.size() + Vec2::new(6.0, 0.0));
        ui.painter().rect_filled(bg, CornerRadius::ZERO, WINDOW);
        ui.painter().galley(pos, galley, Color32::WHITE);
    }
    out.inner
}

/// A row of a `QHBoxLayout` whose children keep their size (labels, spin boxes, combos).
pub fn row<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let w = ui.available_width();
    ui.allocate_ui_with_layout(Vec2::new(w, ROW_H), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_size(Vec2::new(w, ROW_H));
        add(ui)
    })
    .inner
}

/// A message that darkens the rest of the window, with air around its text.
pub fn modal(ctx: &egui::Context, name: &str) -> egui::Modal {
    egui::Modal::new(egui::Id::unique(name)).frame(egui::Frame::popup(&ctx.global_style()).inner_margin(20))
}

/// The right part of a row after `addStretch()`.
pub fn right<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    // The sliders of the right part line up with the column of the row (`slider`).
    let row_left = ui.max_rect().min.x;
    ui.ctx().data_mut(|d| d.insert_temp(row_left_id(), row_left));
    ui.with_layout(Layout::right_to_left(Align::Center), add).inner
}

/// A bold `QLabel` run: the bundled face has no bold weight, so the text is drawn twice, the second
/// time 0.6 px to the right, as the splash does with its title.
pub fn bold_label(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let text = crate::l10n::t(text);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(0.6, 0.0), Sense::hover());
    ui.painter().galley(rect.min, galley.clone(), color);
    ui.painter().galley(rect.min + Vec2::new(0.6, 0.0), galley, color);
    resp
}

/// A scroll area of a tool window reports, every frame, the height of the rows it hides: the
/// window grows by it while it opens.
pub(crate) fn note_hidden(ui: &egui::Ui, window: u64, hidden: f32) {
    ui.data_mut(|d| d.insert_temp(egui::Id::unique(("tool.hidden", window)), hidden.max(0.0)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A size that changed is laid out again before the frame is shown, not in the next one.
    #[test]
    fn a_changed_size_is_right_in_the_frame_that_shows_it() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let key = egui::Id::unique("remembered");
        let mut shown = Vec::new();
        for now in [40.0f32, 40.0, 90.0, 20.0] {
            let mut used = 0.0;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                used = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or(0.0);
                remember_size(ui, key, now);
            });
            shown.push(used);
            output.textures_delta.clear();
        }
        assert_eq!(shown, [40.0, 40.0, 90.0, 20.0]);
    }

    /// A list keeps its width, whatever is asked for its rows: the column at its side stays in.
    #[test]
    fn a_row_of_a_list_never_widens_its_column() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        for asked in [120.0, 900.0, f32::INFINITY] {
            let mut used = 0.0;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.allocate_ui(egui::vec2(300.0, 200.0), |ui| {
                    name_row(ui, false, "a_very_long_name_of_a_frame_that_does_not_fit_in_the_list_0001.fit", None, asked);
                    used = ui.min_rect().width();
                });
            });
            output.textures_delta.clear();
            assert!(used <= asked.min(300.0) + 1.0, "{asked}: {used}");
        }
    }
}
