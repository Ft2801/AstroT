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
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

//! The widgets of TStar's dialogs as Qt's Fusion style draws them with the dark palette of
//! `main.cpp` (Window 53, Base 25, Button 53, Highlight 42/130/218, white text): the
//! `QDoubleSpinBox` / `QSpinBox` with its arrow column, the `QSlider` with the highlighted groove
//! up to the handle, the `QGroupBox` frame with its title, the push buttons and the layout
//! spacing of `QVBoxLayout` / `QHBoxLayout` (6 px).

use egui::{Align, Color32, CornerRadius, FontId, Layout, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

/// `QPalette::Window`: the background of every dialog.
pub const WINDOW: Color32 = Color32::from_rgb(53, 53, 53);
/// `QPalette::Base`: the background of the editable fields.
pub const BASE: Color32 = Color32::from_rgb(25, 25, 25);
/// `QPalette::Highlight`.
pub const HIGHLIGHT: Color32 = Color32::from_rgb(42, 130, 218);
/// The outline Fusion draws around buttons and fields on the dark palette.
pub const OUTLINE: Color32 = Color32::from_rgb(32, 32, 32);
/// Face of the buttons and of the slider handle.
pub const BUTTON_FACE: Color32 = Color32::from_rgb(64, 64, 64);
/// Frame of a `QGroupBox`.
pub const GROUP_FRAME: Color32 = Color32::from_rgb(82, 82, 82);
/// Height of a Fusion line edit, spin box, combo box or push button at the default font.
pub const ROW_H: f32 = 22.0;
/// `QLayout` spacing.
pub const SPACING: f32 = 6.0;

/// Sets the visuals of `ui` to the Fusion dark palette.
pub fn style(ui: &mut Ui) {
    let v = ui.visuals_mut();
    v.override_text_color = Some(Color32::WHITE);
    v.extreme_bg_color = BASE;
    v.text_edit_bg_color = Some(BASE);
    v.selection.bg_fill = HIGHLIGHT;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    for (w, face, stroke) in [
        (&mut v.widgets.inactive, BUTTON_FACE, OUTLINE),
        (&mut v.widgets.hovered, Color32::from_rgb(74, 74, 74), HIGHLIGHT),
        (&mut v.widgets.active, Color32::from_rgb(44, 44, 44), HIGHLIGHT),
        (&mut v.widgets.open, Color32::from_rgb(44, 44, 44), HIGHLIGHT),
    ] {
        w.bg_fill = face;
        w.weak_bg_fill = face;
        w.bg_stroke = Stroke::new(1.0, stroke);
        w.corner_radius = CornerRadius::same(2);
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
    ui.add(egui::Label::new(egui::RichText::new(text).color(Color32::WHITE)).wrap_mode(egui::TextWrapMode::Extend))
}

/// A `QDoubleSpinBox` (or a `QSpinBox` with `decimals == 0`): the value on the Base background,
/// the up and down arrows in a 16 px column, wheel and drag to change it.
pub fn spin(ui: &mut Ui, value: &mut f64, min: f64, max: f64, decimals: usize, step: f64, width: f32) -> Response {
    spin_suffix(ui, value, (min, max, decimals, step), width, "")
}

/// [`spin`] with the `setSuffix` text after the number (" px").
pub fn spin_suffix(ui: &mut Ui, value: &mut f64, (min, max, decimals, step): (f64, f64, usize, f64), width: f32, suffix: &str) -> Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, ROW_H), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(2), BASE);
    p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.0, OUTLINE), StrokeKind::Inside);
    let arrows = Rect::from_min_max(Pos2::new(rect.max.x - 16.0, rect.min.y), rect.max);
    let up = Rect::from_min_max(arrows.min, Pos2::new(arrows.max.x, arrows.center().y));
    let down = Rect::from_min_max(Pos2::new(arrows.min.x, arrows.center().y), arrows.max);
    let field = Rect::from_min_max(rect.min, Pos2::new(arrows.min.x, rect.max.y)).shrink2(Vec2::new(3.0, 1.0));
    let before = *value;
    // The field is a child of the box: the layout cursor stays after the whole box.
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field).layout(Layout::left_to_right(Align::Center)));
    let mut resp = child.add_sized(
        field.size(),
        egui::DragValue::new(value)
            .range(min..=max)
            .speed(step.max(f64::EPSILON))
            .fixed_decimals(decimals)
            .suffix(suffix)
            .update_while_editing(false),
    );
    for (r, dir) in [(up, 1.0), (down, -1.0)] {
        let a = ui.interact(r, resp.id.with(dir as i32), Sense::click());
        let col = if a.hovered() { HIGHLIGHT } else { Color32::from_gray(200) };
        let c = r.center();
        let tri = if dir > 0.0 {
            vec![c + Vec2::new(-3.5, 2.0), c + Vec2::new(3.5, 2.0), c + Vec2::new(0.0, -2.0)]
        } else {
            vec![c + Vec2::new(-3.5, -2.0), c + Vec2::new(3.5, -2.0), c + Vec2::new(0.0, 2.0)]
        };
        ui.painter().add(egui::Shape::convex_polygon(tri, col, Stroke::NONE));
        if a.clicked() {
            *value = (*value + dir * step).clamp(min, max);
        }
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            *value = (*value + scroll.signum() as f64 * step).clamp(min, max);
        }
    }
    if *value != before {
        resp.mark_changed();
    }
    resp
}

/// A horizontal `QSlider`: the groove highlighted up to the handle, the handle in the button face.
pub fn slider(ui: &mut Ui, value: &mut f64, min: f64, max: f64) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = ui.available_width().max(40.0);
        let v = ui.visuals_mut();
        v.widgets.inactive.bg_fill = BUTTON_FACE;
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, OUTLINE);
        ui.add(
            egui::Slider::new(value, min..=max)
                .show_value(false)
                .trailing_fill(true)
                .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: 0.6 }),
        )
    })
    .inner
}

/// A `QCheckBox`.
pub fn check(ui: &mut Ui, value: &mut bool, text: &str) -> Response {
    ui.checkbox(value, egui::RichText::new(text).color(Color32::WHITE))
}

/// A `QPushButton`; the default button (`setDefault(true)`) carries the highlight outline.
pub fn button(ui: &mut Ui, text: &str, default: bool) -> Response {
    let b = egui::Button::new(egui::RichText::new(text).color(Color32::WHITE)).min_size(Vec2::new(75.0, ROW_H));
    let b = if default { b.stroke(Stroke::new(1.0, HIGHLIGHT)) } else { b };
    ui.add(b)
}

/// A `QComboBox` with the items of `options` (value, label); returns true when the choice changes.
pub fn combo(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    current: &mut String,
    options: &[(String, String)],
    width: f32,
) -> bool {
    let shown = options.iter().find(|(v, _)| v == current).map(|(_, l)| l.clone()).unwrap_or_else(|| current.clone());
    let mut changed = false;
    egui::ComboBox::from_id_salt(id).width(width).selected_text(shown).show_ui(ui, |ui| {
        for (v, l) in options {
            if ui.selectable_label(v == current, l).clicked() && v != current {
                *current = v.clone();
                changed = true;
            }
        }
    });
    changed
}

/// A `QGroupBox`: the title over the top line of a 1 px frame, the content inside with the
/// layout margins.
pub fn group<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let font = FontId::proportional(13.0);
    let title_h = if title.is_empty() { 0.0 } else { 8.0 };
    ui.add_space(title_h);
    let out = egui::Frame::NONE
        .stroke(Stroke::new(1.0, GROUP_FRAME))
        .corner_radius(CornerRadius::same(3))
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

/// The right part of a row after `addStretch()`.
pub fn right<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.with_layout(Layout::right_to_left(Align::Center), add).inner
}

/// A bold `QLabel` run: the bundled face has no bold weight, so the text is drawn twice, the second
/// time 0.6 px to the right, as the splash does with its title.
pub fn bold_label(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(0.6, 0.0), Sense::hover());
    ui.painter().galley(rect.min, galley.clone(), color);
    ui.painter().galley(rect.min + Vec2::new(0.6, 0.0), galley, color);
    resp
}
