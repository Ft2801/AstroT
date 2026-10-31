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

use egui::{Color32, CornerRadius, Stroke, Vec2};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Named colours and metrics of TStar interface.
#[derive(Debug, Clone, Copy)]
pub struct Tokens {
    // Fusion dark palette (main.cpp)
    pub window: Color32,
    pub base: Color32,
    pub text: Color32,
    pub highlight: Color32,
    // Main toolbar (MainWindow.cpp)
    pub toolbar_bg: Color32,
    pub toolbar_border: Color32,
    pub tool_btn_bg: Color32,
    pub tool_btn_border: Color32,
    pub tool_btn_hover: Color32,
    pub tool_btn_hover_border: Color32,
    pub tool_btn_text: Color32,
    pub menu_btn_bg: Color32,
    pub menu_btn_hover: Color32,
    pub combo_bg: Color32,
    pub combo_hover: Color32,
    pub menu_bg: Color32,
    pub menu_border: Color32,
    pub menu_selected: Color32,
    // MDI area background (MdiArea::paintEvent)
    pub mdi_bg: Color32,
    pub mdi_logo_text: Color32,
    pub mdi_hint_text: Color32,
    // Status bar
    pub status_bg: Color32,
    pub status_text: Color32,
    pub status_border: Color32,
    pub pixel_info_text: Color32,
    // Sidebars (SidebarWidget / RightSidebarWidget)
    pub strip_bg: Color32,
    pub strip_border: Color32,
    pub tab_checked: Color32,
    pub tab_hover: Color32,
    pub tab_text: Color32,
    pub panel_bg: Color32,
    pub panel_header_bg: Color32,
    pub panel_header_text: Color32,
    /// TStar `QListWidget` alternating-row stripe (HistoryPanel).
    pub alt_row: Color32,
    pub console_text: Color32,
    // Sub-windows (CustomMdiSubWindow)
    pub sub_border: Color32,
    pub sub_border_active: Color32,
    pub sub_bg: Color32,
    pub title_active: Color32,
    pub title_inactive: Color32,
    pub title_text: Color32,
    pub zoom_text: Color32,
    pub strip_label_bg: Color32,
    pub strip_label_linked: Color32,
    pub btn_hover_window: Color32,
    pub btn_hover_close: Color32,
    // Log levels (MainWindow::log)
    pub log_info: Color32,
    pub log_success: Color32,
    pub log_warning: Color32,
    pub log_error: Color32,
    pub log_action: Color32,
    // Dialog clip statistics (ArcsinhStretchDialog)
    pub clip_low: Color32,
    pub clip_high: Color32,
    // Sidebar bottom actions (SidebarWidget::addBottomAction) and Help/About dialogs
    pub sidebar_action_hover: Color32,
    pub help_bg: Color32,
    pub help_h1: Color32,
    pub help_h2: Color32,
    pub help_h3: Color32,
    pub help_body: Color32,
    pub help_shortcut: Color32,
    pub help_close: Color32,
    pub about_link: Color32,
    // Global stylesheet
    pub tooltip_bg: Color32,
    pub scroll_bg: Color32,
    pub scroll_handle: Color32,
    pub combo_popup_bg: Color32,
    pub combo_popup_sel: Color32,
    // Metrics
    pub toolbar_height: f32,
    pub status_height: f32,
    pub left_strip_width: f32,
    pub right_strip_width: f32,
    pub title_bar_height: f32,
    pub sub_border_width: f32,
    pub sub_strip_width: f32,
    pub sub_button_size: f32,
    pub sub_icon_size: f32,
}

/// TStar tokens.
pub const PALETTE: Tokens = Tokens {
    window: rgb(53, 53, 53),
    base: rgb(25, 25, 25),
    text: Color32::WHITE,
    highlight: rgb(42, 130, 218),
    toolbar_bg: rgb(0x25, 0x25, 0x25),
    toolbar_border: rgb(0x1a, 0x1a, 0x1a),
    tool_btn_bg: rgb(0x33, 0x33, 0x33),
    tool_btn_border: rgb(0x55, 0x55, 0x55),
    tool_btn_hover: rgb(0x44, 0x44, 0x44),
    tool_btn_hover_border: rgb(0x66, 0x66, 0x66),
    tool_btn_text: rgb(0xe0, 0xe0, 0xe0),
    menu_btn_bg: rgb(0x2b, 0x2b, 0x2b),
    menu_btn_hover: rgb(0x3a, 0x3a, 0x3a),
    combo_bg: rgb(0x33, 0x33, 0x33),
    combo_hover: rgb(0x44, 0x44, 0x44),
    menu_bg: rgb(0x2b, 0x2b, 0x2b),
    menu_border: rgb(0x55, 0x55, 0x55),
    menu_selected: rgb(0x44, 0x44, 0x44),
    mdi_bg: rgb(30, 30, 30),
    mdi_logo_text: rgb(51, 51, 51),
    mdi_hint_text: rgb(136, 136, 136),
    status_bg: rgb(0x1a, 0x1a, 0x1a),
    status_text: rgb(0xaa, 0xaa, 0xaa),
    status_border: rgb(0x33, 0x33, 0x33),
    pixel_info_text: rgb(0xcc, 0xcc, 0xcc),
    strip_bg: rgb(0x25, 0x25, 0x25),
    strip_border: rgb(0x1a, 0x1a, 0x1a),
    tab_checked: rgb(0x00, 0x55, 0xaa),
    tab_hover: rgb(0x44, 0x44, 0x44),
    tab_text: rgb(0xcc, 0xcc, 0xcc),
    panel_bg: Color32::from_rgba_premultiplied(0, 0, 0, 128),
    panel_header_bg: rgb(0x20, 0x20, 0x20),
    panel_header_text: rgb(0xaa, 0xaa, 0xaa),
    alt_row: Color32::from_black_alpha(18),
    console_text: rgb(0xdc, 0xdc, 0xdc),
    sub_border: rgb(0x44, 0x44, 0x44),
    sub_border_active: rgb(0x00, 0xaa, 0xff),
    sub_bg: rgb(0x20, 0x20, 0x20),
    title_active: rgb(0x3a, 0x4b, 0x5b),
    title_inactive: rgb(0x2a, 0x2a, 0x2a),
    title_text: rgb(0xdd, 0xdd, 0xdd),
    zoom_text: rgb(0xaa, 0xaa, 0xaa),
    strip_label_bg: rgb(0x3a, 0x3a, 0x3a),
    strip_label_linked: rgb(0x2a, 0x5a, 0x2a),
    btn_hover_window: rgb(0x4a, 0x6b, 0x7b),
    btn_hover_close: rgb(0xcc, 0x00, 0x00),
    log_info: Color32::WHITE,
    log_success: rgb(0x90, 0xee, 0x90),
    log_warning: rgb(0xff, 0xa5, 0x00),
    log_error: rgb(0xff, 0x00, 0x00),
    log_action: rgb(0xad, 0xd8, 0xe6),
    clip_low: rgb(0xff, 0x88, 0x88),
    clip_high: rgb(0x88, 0x88, 0xff),
    sidebar_action_hover: rgb(0x3d, 0x3d, 0x3d),
    help_bg: rgb(0x1e, 0x1e, 0x1e),
    help_h1: rgb(0x4a, 0x9e, 0xff),
    help_h2: rgb(0x7e, 0xc8, 0xe3),
    help_h3: rgb(0xa0, 0xd0, 0xff),
    help_body: rgb(0xe0, 0xe0, 0xe0),
    help_shortcut: rgb(0xff, 0xcc, 0x00),
    help_close: rgb(0x3a, 0x7d, 0x44),
    about_link: rgb(0x4d, 0xa6, 0xff),
    tooltip_bg: rgb(0x2a, 0x82, 0xda),
    scroll_bg: rgb(0x2b, 0x2b, 0x2b),
    scroll_handle: rgb(0x55, 0x55, 0x55),
    combo_popup_bg: rgb(0x2a, 0x2a, 0x2a),
    combo_popup_sel: rgb(0x4a, 0x7b, 0xa7),
    toolbar_height: 36.0,
    status_height: 22.0,
    left_strip_width: 36.0,
    right_strip_width: 32.0,
    title_bar_height: 25.0,
    sub_border_width: 2.0,
    sub_strip_width: 20.0,
    sub_button_size: 24.0,
    sub_icon_size: 16.0,
};

/// Apply TStar look to an egui context (Fusion dark palette + TStar stylesheet).
pub fn apply(ctx: &egui::Context) {
    let t = PALETTE;
    ctx.all_styles_mut(|style| {
        let v = &mut style.visuals;
        v.dark_mode = true;
        v.override_text_color = None;
        v.panel_fill = t.window;
        v.window_fill = t.window;
        v.window_stroke = Stroke::new(1.0, t.menu_border);
        v.window_corner_radius = CornerRadius::ZERO;
        v.menu_corner_radius = CornerRadius::ZERO;
        v.extreme_bg_color = t.base;
        v.faint_bg_color = t.panel_header_bg;
        v.code_bg_color = t.base;
        v.hyperlink_color = t.highlight;
        v.selection.bg_fill = t.highlight;
        v.selection.stroke = Stroke::new(1.0, Color32::BLACK);
        v.warn_fg_color = t.log_warning;
        v.error_fg_color = t.log_error;
        v.window_shadow = egui::Shadow::NONE;
        v.popup_shadow = egui::Shadow::NONE;
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = t.window;
        w.noninteractive.weak_bg_fill = t.window;
        w.noninteractive.bg_stroke = Stroke::new(1.0, t.tool_btn_border);
        w.noninteractive.fg_stroke = Stroke::new(1.0, t.text);
        w.noninteractive.corner_radius = CornerRadius::ZERO;
        for (wv, bg, border) in [
            (&mut w.inactive, t.combo_bg, t.tool_btn_border),
            (&mut w.hovered, t.tool_btn_hover, t.highlight),
            (&mut w.active, t.tool_btn_hover, t.highlight),
            (&mut w.open, t.tool_btn_hover, t.tool_btn_hover_border),
        ] {
            wv.bg_fill = bg;
            wv.weak_bg_fill = bg;
            wv.bg_stroke = Stroke::new(1.0, border);
            wv.fg_stroke = Stroke::new(1.0, t.tool_btn_text);
            wv.corner_radius = CornerRadius::same(3);
            wv.expansion = 0.0;
        }
        style.spacing.item_spacing = Vec2::new(6.0, 4.0);
        style.spacing.button_padding = Vec2::new(8.0, 3.0);
        style.spacing.interact_size = Vec2::new(24.0, 20.0);
        style.spacing.slider_width = 220.0;
        style.spacing.combo_width = 120.0;
        style.spacing.scroll.bar_width = 10.0;
        style.interaction.tooltip_delay = 0.4;
    });
}
