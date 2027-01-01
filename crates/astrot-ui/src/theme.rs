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

use egui::{Color32, CornerRadius, Stroke, Vec2};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Named colours and metrics of the reference interface.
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
    /// `QListWidget` alternating-row stripe (HistoryPanel).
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
    // Dialog clip statistics (ArcsinhStretchDialog)
    pub clip_low: Color32,
    pub clip_high: Color32,
    // Sidebar bottom actions (SidebarWidget::addBottomAction) and Help/About dialogs
    pub sidebar_action_hover: Color32,
    pub help_bg: Color32,
    /// The only blue of the texts: titles, names, links, the actions of the console.
    pub text_blue: Color32,
    pub help_body: Color32,
    pub help_shortcut: Color32,
    pub help_close: Color32,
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

/// The tokens of the interface: the dark greys of the reference halved towards black, orange accents.
pub const PALETTE: Tokens = Tokens {
    window: rgb(27, 27, 27),
    base: rgb(13, 13, 13),
    text: Color32::WHITE,
    highlight: rgb(255, 120, 0),
    toolbar_bg: rgb(18, 18, 18),
    toolbar_border: rgb(10, 10, 10),
    tool_btn_bg: rgb(28, 28, 28),
    tool_btn_border: rgb(48, 48, 48),
    tool_btn_hover: rgb(40, 40, 40),
    tool_btn_hover_border: rgb(255, 120, 0),
    tool_btn_text: rgb(0xe8, 0xe8, 0xe8),
    menu_btn_bg: rgb(22, 22, 22),
    menu_btn_hover: rgb(38, 38, 38),
    combo_bg: rgb(28, 28, 28),
    combo_hover: rgb(40, 40, 40),
    menu_bg: rgb(20, 20, 20),
    menu_border: rgb(48, 48, 48),
    menu_selected: rgb(96, 46, 4),
    mdi_bg: rgb(15, 15, 15),
    mdi_logo_text: rgb(51, 51, 51),
    mdi_hint_text: rgb(136, 136, 136),
    status_bg: rgb(13, 13, 13),
    status_text: rgb(0xaa, 0xaa, 0xaa),
    status_border: rgb(26, 26, 26),
    pixel_info_text: rgb(0xcc, 0xcc, 0xcc),
    strip_bg: rgb(18, 18, 18),
    strip_border: rgb(10, 10, 10),
    tab_checked: rgb(180, 84, 0),
    tab_hover: rgb(40, 40, 40),
    tab_text: rgb(0xcc, 0xcc, 0xcc),
    // The reference's `rgba(0, 0, 0, 128)` cascades to the three nested widgets that paint it.
    panel_bg: Color32::from_black_alpha(224),
    panel_header_bg: rgb(0x20, 0x20, 0x20),
    panel_header_text: rgb(0xaa, 0xaa, 0xaa),
    alt_row: Color32::from_black_alpha(18),
    console_text: rgb(0xdc, 0xdc, 0xdc),
    sub_border: rgb(46, 46, 46),
    sub_border_active: rgb(152, 77, 9),
    sub_bg: rgb(16, 16, 16),
    title_active: rgb(48, 33, 18),
    title_inactive: rgb(21, 21, 21),
    title_text: rgb(0xdd, 0xdd, 0xdd),
    zoom_text: rgb(0xaa, 0xaa, 0xaa),
    strip_label_bg: rgb(30, 30, 30),
    strip_label_linked: rgb(0x2a, 0x5a, 0x2a),
    btn_hover_window: rgb(92, 52, 14),
    btn_hover_close: rgb(0xcc, 0x00, 0x00),
    log_info: Color32::WHITE,
    log_success: rgb(0x90, 0xee, 0x90),
    log_warning: rgb(0xff, 0xa5, 0x00),
    log_error: rgb(0xff, 0x00, 0x00),
    clip_low: rgb(0xff, 0x88, 0x88),
    clip_high: rgb(0x88, 0x88, 0xff),
    sidebar_action_hover: rgb(0x3d, 0x3d, 0x3d),
    help_bg: rgb(0x1e, 0x1e, 0x1e),
    text_blue: rgb(0x4a, 0x9e, 0xff),
    help_body: rgb(0xe0, 0xe0, 0xe0),
    help_shortcut: rgb(0xff, 0xcc, 0x00),
    help_close: rgb(0x3a, 0x7d, 0x44),
    tooltip_bg: rgb(34, 34, 34),
    scroll_bg: rgb(20, 20, 20),
    scroll_handle: rgb(64, 64, 64),
    combo_popup_bg: rgb(20, 20, 20),
    combo_popup_sel: rgb(120, 58, 4),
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

/// Size of the text of the interface, in points: no label, value, table or chart is smaller.
pub const TEXT: f32 = 13.0;

/// Apply the reference look to an egui context (Fusion dark palette + the reference stylesheet).
pub fn apply(ctx: &egui::Context) {
    let t = PALETTE;
    // A window finds its size in two or three layouts (`qt::remember_size`): only the last is shown.
    if let Some(passes) = std::num::NonZeroUsize::new(4) {
        ctx.options_mut(|o| o.max_passes = passes);
    }
    ctx.all_styles_mut(|style| {
        style.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(TEXT));
        let v = &mut style.visuals;
        v.dark_mode = true;
        v.override_text_color = None;
        v.panel_fill = t.window;
        v.window_fill = t.window;
        v.window_stroke = Stroke::new(1.0, t.menu_border);
        v.window_corner_radius = CornerRadius::same(4);
        v.menu_corner_radius = CornerRadius::same(4);
        v.extreme_bg_color = t.base;
        v.faint_bg_color = t.panel_header_bg;
        v.code_bg_color = t.base;
        v.hyperlink_color = t.highlight;
        v.selection.bg_fill = t.menu_selected;
        v.selection.stroke = Stroke::new(1.0, rgb(255, 176, 96));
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
            (&mut w.inactive, t.menu_bg, t.menu_border),
            (&mut w.hovered, t.menu_selected, t.highlight),
            (&mut w.active, t.menu_selected, t.highlight),
            (&mut w.open, t.tool_btn_hover, t.tool_btn_hover_border),
        ] {
            wv.bg_fill = bg;
            wv.weak_bg_fill = bg;
            wv.bg_stroke = Stroke::new(1.0, border);
            wv.fg_stroke = Stroke::new(1.0, t.tool_btn_text);
            wv.corner_radius = CornerRadius::same(4);
            wv.expansion = 0.0;
        }
        style.spacing.item_spacing = Vec2::new(6.0, 4.0);
        style.spacing.button_padding = Vec2::new(8.0, 3.0);
        style.spacing.interact_size = Vec2::new(24.0, 20.0);
        style.spacing.slider_width = 220.0;
        style.spacing.combo_width = 120.0;
        style.spacing.scroll.bar_width = 5.0;
        style.spacing.scroll.floating_width = 1.5;
        style.interaction.tooltip_delay = 0.25;
    });
}

/// The texture coordinates of an image shown as the engine shows it: row 0 of a FITS image at the
/// bottom, row 0 of a top-down raster (`display_top_down`) at the top.
pub(crate) fn image_uv(top_down: bool) -> egui::Rect {
    if top_down {
        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0))
    } else {
        egui::Rect::from_min_max(egui::Pos2::new(0.0, 1.0), egui::Pos2::new(1.0, 0.0))
    }
}
