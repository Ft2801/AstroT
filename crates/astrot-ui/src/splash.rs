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

//! The startup splash of the reference (`widgets/SplashScreen.cpp` and the sequence of `main.cpp`): a
//! frameless 500x320 window that stays on top, centred on the screen, fading in over 800 ms
//! (OutQuad) while the staged messages fill the progress bar, then fading out over 400 ms when
//! the main window shows maximized (`window->showMaximized()`, `MainWindow::startFadeIn`, 800 ms
//! OutQuad). The application window plays the splash window first and then turns into the main
//! window: the opacity of the window is the alpha of everything the splash paints over a
//! transparent window.

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

/// `SplashScreen::m_splashWidth`, `m_splashHeight`.
pub const SPLASH_SIZE: [f32; 2] = [500.0, 320.0];

/// The least size of the main window: below it the tools do not fit.
pub const MIN_SIZE: [f32; 2] = [640.0, 420.0];

/// The size of the main window when it is not maximized: three quarters of the screen, at least
/// 900 x 600 where the screen has the room.
pub fn normal_size(monitor: Option<egui::Vec2>) -> egui::Vec2 {
    let Some(m) = monitor.filter(|m| m.x > 0.0 && m.y > 0.0) else { return egui::vec2(1100.0, 700.0) };
    (m * 0.75).max(egui::vec2(900.0, 600.0)).min(m * 0.9)
}

/// What makes the main window of the splash window, in order, once the splash has faded out.
///
/// On Linux a window that cannot be resized has its size as the least and the greatest one, and the
/// greatest stays when it can be resized again. It has to go first: Wayland ends a program that asks
/// for a least size above the greatest, and X11 never maximizes a window that has one. The borders
/// come before the maximized state there, since some window managers ignore them after it; elsewhere
/// they come after it, which leaves out the zoom of the borders.
pub fn main_window(monitor: Option<egui::Vec2>, splash: Option<egui::Rect>, linux: bool) -> Vec<egui::ViewportCommand> {
    use egui::ViewportCommand as Cmd;
    let mut commands = vec![Cmd::WindowLevel(egui::WindowLevel::Normal)];
    if linux {
        commands.extend([Cmd::MaxInnerSize(egui::Vec2::INFINITY), Cmd::Resizable(true), Cmd::Decorations(true)]);
    }
    // The size it had before is the one the system gives back to a window that leaves the
    // maximized state: the normal one, not the one of the splash.
    let size = normal_size(monitor);
    commands.extend([Cmd::MinInnerSize(MIN_SIZE.into()), Cmd::InnerSize(size)]);
    commands.extend(splash.map(|r| Cmd::OuterPosition(r.center() - size / 2.0)));
    commands.push(Cmd::Maximized(true));
    commands
}

const FADE_IN: f64 = 0.8;
const SPLASH_FADE_OUT: f64 = 0.4;
/// `MainWindow::startFadeIn`.
const MAIN_FADE_IN: f64 = 0.8;
/// `MainWindow::startFadeOut`.
const WINDOW_FADE_OUT: f64 = 0.8;
/// `main.cpp`: 50 x 10 ms of events after `startFadeIn` before the first step.
const STEPS_AFTER: f64 = 0.5;

pub fn splash_fade_out_opacity(now: f64, fade_start: f64) -> f32 {
    let t = ((now - fade_start) / SPLASH_FADE_OUT).clamp(0.0, 1.0);
    (1.0 - crate::anim::out_quad(t)) as f32
}

/// The exact 800 ms OutQuad fade-out curve of the closing main window.
pub fn window_fade_out_opacity(now: f64, fade_start: f64) -> f32 {
    let t = ((now - fade_start) / WINDOW_FADE_OUT).clamp(0.0, 1.0);
    (1.0 - crate::anim::out_quad(t)) as f32
}

/// The staged messages of `main.cpp::splashStep` (100 ms each) and the final "Ready!" (150 ms).
const STEPS: &[(&str, f32, f64)] = &[
    ("Initializing Core Systems...", 10.0, 0.10),
    ("Loading Configuration...", 15.0, 0.10),
    ("Initializing Memory Manager...", 20.0, 0.10),
    ("Loading Image Processing Algorithms...", 30.0, 0.10),
    ("Initializing OpenCV Backend...", 35.0, 0.10),
    ("Loading Color Management...", 40.0, 0.10),
    ("Setting up Dark Theme...", 50.0, 0.10),
    ("Configuring UI Colors...", 55.0, 0.10),
    ("Loading Stylesheets...", 60.0, 0.10),
    ("Applying Custom Widgets...", 65.0, 0.10),
    ("Loading Icons & Resources...", 70.0, 0.10),
    ("Initializing Tool Dialogs...", 75.0, 0.10),
    ("Constructing Main Window...", 80.0, 0.10),
    ("Configuring Workspace...", 90.0, 0.10),
    ("Finalizing Setup...", 95.0, 0.10),
    ("Ready!", 100.0, 0.15),
];

/// Where the startup is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The splash window fades in and runs its steps.
    Splash,
    /// The splash window fades out.
    FadeOut,
    /// Maximizing the window silently while transparent before starting main fade in.
    Maximize,
    /// The window has become the main window, which fades in.
    MainFadeIn,
    /// The main window is up.
    Done,
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

/// `c` with its alpha multiplied by `alpha` (the window opacity).
fn faded(c: Color32, alpha: f32) -> Color32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * alpha).round() as u8)
}

/// `QLinearGradient` from the top to the bottom of `rect` (or from left to right), drawn as one
/// mesh with a vertex pair per stop so the colours interpolate like Qt's.
fn gradient(p: &egui::Painter, rect: Rect, stops: &[(f32, Color32)], alpha: f32, horizontal: bool) {
    let mut mesh = egui::Mesh::default();
    for (k, (t, c)) in stops.iter().enumerate() {
        let c = faded(*c, alpha);
        let (a, b) = if horizontal {
            let x = rect.min.x + rect.width() * t;
            (Pos2::new(x, rect.min.y), Pos2::new(x, rect.max.y))
        } else {
            let y = rect.min.y + rect.height() * t;
            (Pos2::new(rect.min.x, y), Pos2::new(rect.max.x, y))
        };
        mesh.colored_vertex(a, c);
        mesh.colored_vertex(b, c);
        if k > 0 {
            let i = (2 * k) as u32;
            mesh.add_triangle(i - 2, i - 1, i);
            mesh.add_triangle(i - 1, i + 1, i);
        }
    }
    p.add(mesh);
}

/// The splash and the fades around it.
pub struct Splash {
    phase: Phase,
    /// Start of the current fade.
    fade_start: f64,
    started: f64,
    step: Option<usize>,
    step_start: f64,
    displayed: f32,
    target: f32,
    message: String,
    last: f64,
    logo: Option<egui::TextureHandle>,
    /// The photograph under everything but the black base.
    backdrop: Option<egui::TextureHandle>,
}

impl std::fmt::Debug for Splash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Splash").field("phase", &self.phase).field("progress", &self.displayed).field("message", &self.message).finish()
    }
}

impl Splash {
    pub fn new(now: f64) -> Self {
        Self {
            phase: Phase::Splash,
            fade_start: now,
            started: now,
            step: None,
            step_start: now,
            displayed: 0.0,
            target: 0.0,
            message: "Starting...".to_string(),
            last: now,
            logo: None,
            backdrop: None,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Opacity of the splash window (`windowOpacity` of `startFadeIn` / `startFadeOut`).
    pub fn splash_opacity(&self, now: f64) -> f32 {
        match self.phase {
            Phase::Splash => {
                let t = ((now - self.fade_start) / FADE_IN).clamp(0.0, 1.0);
                crate::anim::out_quad(t) as f32
            }
            Phase::FadeOut => splash_fade_out_opacity(now, self.fade_start),
            _ => 0.0,
        }
    }

    /// Opacity of the main window while it fades in.
    pub fn main_opacity(&self, now: f64) -> f32 {
        match self.phase {
            Phase::MainFadeIn => crate::anim::out_quad((now - self.fade_start) / MAIN_FADE_IN) as f32,
            Phase::Done => 1.0,
            _ => 0.0,
        }
    }

    /// Advances the startup to `now`. Returns true on the frame the splash window has faded out
    /// and must become the main window.
    pub fn update(&mut self, now: f64) -> bool {
        // `updateSmoothProgress` every 16 ms: 20 % of the remaining distance per tick.
        let ticks = ((now - self.last) / 0.016).max(0.0);
        self.last = now;
        if (self.displayed - self.target).abs() < 0.1 {
            self.displayed = self.target;
        } else {
            self.displayed += (self.target - self.displayed) * (1.0 - 0.8f32.powf(ticks as f32));
        }
        match self.phase {
            Phase::Splash => {
                // The steps keep their schedule whatever the frame rate: each one starts when
                // the one before it is due, not on the frame that notices it.
                loop {
                    let (next, due) = match self.step {
                        None => (0, self.started + STEPS_AFTER),
                        Some(i) => (i + 1, self.step_start + STEPS.get(i).map_or(0.0, |s| s.2)),
                    };
                    if now < due {
                        break;
                    }
                    if let Some((message, progress, _)) = STEPS.get(next) {
                        self.step = Some(next);
                        self.step_start = due;
                        self.message = (*message).to_string();
                        self.target = *progress;
                    } else {
                        self.phase = Phase::FadeOut;
                        self.fade_start = due;
                        break;
                    }
                }
                false
            }
            Phase::FadeOut => {
                if now - self.fade_start >= SPLASH_FADE_OUT {
                    self.phase = Phase::Maximize;
                    self.fade_start = now;
                    return true;
                }
                false
            }
            Phase::Maximize => {
                if now - self.fade_start >= 0.12 {
                    self.phase = Phase::MainFadeIn;
                    self.fade_start = now;
                }
                false
            }
            Phase::MainFadeIn => {
                if now - self.fade_start >= MAIN_FADE_IN {
                    self.phase = Phase::Done;
                }
                false
            }
            Phase::Done => false,
        }
    }

    fn ensure_textures(&mut self, ctx: &egui::Context) {
        if self.logo.is_none()
            && let Some(img) = crate::assets::render_logo(240)
        {
            self.logo = Some(ctx.load_texture("splash_logo", img, egui::TextureOptions::LINEAR));
        }
        if self.backdrop.is_none()
            && let Some(img) = crate::assets::decode_png(crate::assets::SPLASH_PNG)
        {
            self.backdrop = Some(ctx.load_texture("splash_backdrop", img, egui::TextureOptions::LINEAR));
        }
    }

    /// `SplashScreen::paintEvent` into `rect` (the 500x320 window), at the opacity of `now`.
    pub fn paint(&mut self, ui: &mut egui::Ui, rect: Rect, now: f64) {
        let alpha = self.splash_opacity(now);
        if alpha <= 0.0 {
            return;
        }
        self.ensure_textures(ui.ctx());
        let p = ui.painter_at(rect);
        let (w, h) = (rect.width(), rect.height());
        let at = |x: f32, y: f32| rect.min + Vec2::new(x, y);
        // Pure black base background.
        p.rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha((alpha * 255.0).round() as u8));
        // The photograph of the Pleiades over the whole window at 65 % opacity, under the rest.
        if let Some(backdrop) = &self.backdrop {
            p.image(backdrop.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), faded(Color32::WHITE, 0.65 * alpha));
        }
        // Orange gradient from bottom (25% opacity) to top (0% opacity) with RGB(255, 120, 0).
        gradient(
            &p,
            rect,
            &[(0.0, Color32::from_rgba_unmultiplied(255, 120, 0, 0)), (1.0, Color32::from_rgba_unmultiplied(255, 120, 0, 64))],
            alpha,
            false,
        );
        p.rect_stroke(
            rect.shrink(0.5),
            CornerRadius::ZERO,
            Stroke::new(1.0, faded(Color32::from_rgb(50, 50, 50), alpha)),
            egui::StrokeKind::Middle,
        );
        // The logo scaled to 120 px (KeepAspectRatio) at y = 40.
        if let Some(logo) = &self.logo {
            let [lw, lh] = logo.size();
            let s = (120.0 / lw as f32).min(120.0 / lh as f32);
            let size = Vec2::new(lw as f32 * s, lh as f32 * s);
            let r = Rect::from_min_size(at(((w - size.x) / 2.0).floor(), 40.0), size);
            p.image(logo.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), faded(Color32::WHITE, alpha));
        }
        // Every text in SemiBold, at the Qt point sizes at 96 dpi: 24 pt, 16 pt, 9 pt, 8 pt.
        let font = |size: f32| crate::assets::semibold(ui.ctx(), size);
        let title = format!("AstroT v{}", env!("CARGO_PKG_VERSION"));
        p.text(at(w / 2.0, 170.0 + 17.5), Align2::CENTER_CENTER, &title, font(32.0), faded(Color32::WHITE, alpha));
        p.text(
            at(w / 2.0, 205.0 + 15.0),
            Align2::CENTER_CENTER,
            crate::l10n::t("Professional astro editing app"),
            font(21.0),
            faded(Color32::from_rgb(180, 180, 200), alpha),
        );
        // The progress bar: 4 px track, rounded 2 px, gradient fill.
        let (margin, bar_h) = (50.0, 4.0);
        let bar_y = h - 60.0;
        let bar_w = w - margin * 2.0;
        p.rect_filled(
            Rect::from_min_size(at(margin, bar_y), Vec2::new(bar_w, bar_h)),
            CornerRadius::same(2),
            faded(Color32::from_rgb(40, 40, 60), alpha),
        );
        if self.displayed > 0.0 {
            let fill = Rect::from_min_size(at(margin, bar_y), Vec2::new((bar_w * self.displayed / 100.0).floor(), bar_h));
            let colors = [Color32::from_rgb(80, 140, 220), Color32::from_rgb(140, 180, 255)];
            // The gradient spans the whole bar; the fill shows the part of it it covers.
            let end = lerp_color(colors[0], colors[1], (fill.width() / bar_w).clamp(0.0, 1.0));
            gradient(&p.with_clip_rect(fill), fill, &[(0.0, colors[0]), (1.0, end)], alpha, true);
        }
        p.text(
            at(margin, bar_y + 20.0),
            Align2::LEFT_CENTER,
            crate::l10n::t(&self.message),
            font(crate::theme::TEXT),
            faded(Color32::from_rgb(150, 150, 180), alpha),
        );
        p.text(
            at(w / 2.0, h - 15.0),
            Align2::CENTER_CENTER,
            "\u{a9} 2026 Fabio Tempera",
            font(crate::theme::TEXT),
            faded(Color32::from_rgb(160, 160, 160), alpha),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_linux_the_limits_of_the_splash_go_before_the_new_ones() {
        use egui::ViewportCommand as Cmd;
        let commands = main_window(Some(egui::vec2(1920.0, 1080.0)), None, true);
        let at = |f: &dyn Fn(&Cmd) -> bool| commands.iter().position(f).unwrap();
        let free = at(&|c| matches!(c, Cmd::MaxInnerSize(s) if !s.is_finite()));
        let resizable = at(&|c| matches!(c, Cmd::Resizable(true)));
        let least = at(&|c| matches!(c, Cmd::MinInnerSize(_)));
        let borders = at(&|c| matches!(c, Cmd::Decorations(true)));
        let maximized = at(&|c| matches!(c, Cmd::Maximized(true)));
        assert!(free < resizable && resizable < least && least < maximized && borders < maximized);
        let others = main_window(None, None, false);
        assert!(!others.iter().any(|c| matches!(c, Cmd::Resizable(_) | Cmd::Decorations(_) | Cmd::MaxInnerSize(_))));
    }

    #[test]
    fn main_fade_in_matches_the_reverse_close_curve() {
        let mut s = Splash::new(0.0);
        s.phase = Phase::MainFadeIn;
        s.fade_start = 0.0;
        assert_eq!(s.main_opacity(0.0), 0.0);
        assert!((s.main_opacity(0.4) - 0.75).abs() < 1e-6);
        assert_eq!(s.main_opacity(0.8), 1.0);
    }

    #[test]
    fn fade_out_matches_the_splash_curve() {
        assert_eq!(splash_fade_out_opacity(0.0, 0.0), 1.0);
        assert!((splash_fade_out_opacity(0.2, 0.0) - 0.25).abs() < 1e-6);
        assert_eq!(splash_fade_out_opacity(0.4, 0.0), 0.0);
        assert_eq!(splash_fade_out_opacity(0.8, 0.0), 0.0);
    }

    #[test]
    fn closing_and_opening_share_the_800ms_window_curve() {
        assert_eq!(window_fade_out_opacity(0.0, 0.0), 1.0);
        assert!((window_fade_out_opacity(0.4, 0.0) - 0.25).abs() < 1e-6);
        assert_eq!(window_fade_out_opacity(0.8, 0.0), 0.0);

        let mut s = Splash::new(0.0);
        s.phase = Phase::MainFadeIn;
        s.fade_start = 0.0;
        assert_eq!(s.main_opacity(0.0), 0.0);
        assert!((s.main_opacity(0.4) - 0.75).abs() < 1e-6);
        assert_eq!(s.main_opacity(0.8), 1.0);
    }

    #[test]
    fn the_startup_runs_the_tstar_sequence() {
        let mut s = Splash::new(0.0);
        assert_eq!(s.splash_opacity(0.0), 0.0);
        assert!((s.splash_opacity(0.4) - 0.75).abs() < 1e-6, "800 ms OutQuad fade in");
        let mut t = 0.0;
        let mut morph_at = None;
        while t < 5.0 && s.phase() != Phase::Done {
            if s.update(t) {
                morph_at = Some(t);
            }
            t += 1.0 / 60.0;
        }
        // 0.5 s, 15 steps of 100 ms, "Ready!" 150 ms, then 400 ms of fade out.
        let morph = morph_at.unwrap_or(0.0);
        assert!((morph - 2.55).abs() < 0.05, "the window turns into the main window at {morph}");
        assert_eq!(s.phase(), Phase::Done);
        assert_eq!(s.displayed, 100.0);
    }

    #[test]
    fn the_normal_window_is_never_the_size_of_the_splash() {
        assert_eq!(normal_size(Some(egui::vec2(1920.0, 1080.0))), egui::vec2(1440.0, 810.0));
        assert_eq!(normal_size(Some(egui::vec2(1100.0, 700.0))), egui::vec2(900.0, 600.0));
        assert_eq!(normal_size(Some(egui::vec2(800.0, 600.0))), egui::vec2(720.0, 540.0));
        assert_eq!(normal_size(None), egui::vec2(1100.0, 700.0));
    }
}
